use freeorbit_core::*;
use serde_json::json;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

struct Probe {
    id: SourceId,
    len: u64,
    prefix: Vec<u8>,
    tail: Vec<u8>,
    reads: Mutex<Vec<(u64, usize)>>,
    revision: AtomicU64,
    hole: AtomicBool,
    cancel: AtomicBool,
    cancel_on_tail: AtomicBool,
}
impl Probe {
    fn new(prefix: Vec<u8>, tail: Vec<u8>, len: u64) -> Self {
        Self {
            id: SourceId::new(),
            len,
            prefix,
            tail,
            reads: Mutex::new(vec![]),
            revision: AtomicU64::new(0),
            hole: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            cancel_on_tail: AtomicBool::new(false),
        }
    }
    fn reads(&self) -> Vec<(u64, usize)> {
        std::mem::take(&mut self.reads.lock().unwrap())
    }
}
impl ByteView for Probe {
    fn len(&self) -> u64 {
        self.len
    }
    fn revision(&self) -> u64 {
        self.revision.load(Ordering::Relaxed)
    }
    fn source_id(&self) -> SourceId {
        self.id
    }
    fn source_generation(&self) -> u64 {
        0
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        self.reads.lock().unwrap().push((offset, output.len()));
        let end = offset
            .checked_add(output.len() as u64)
            .ok_or(DocumentError::OutOfBounds)?;
        if end > self.len {
            return Err(DocumentError::OutOfBounds);
        }
        if end <= self.prefix.len() as u64 {
            output.copy_from_slice(&self.prefix[offset as usize..end as usize]);
        } else if offset >= self.len - self.tail.len() as u64 {
            let start = (offset - (self.len - self.tail.len() as u64)) as usize;
            output.copy_from_slice(&self.tail[start..start + output.len()]);
            if self.cancel_on_tail.load(Ordering::Relaxed) {
                self.cancel.store(true, Ordering::Relaxed);
            }
        } else {
            return Err(DocumentError::OutOfBounds);
        }
        Ok(output.len())
    }
    fn read_with_availability(
        &self,
        offset: u64,
        length: usize,
    ) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
        let mut bytes = vec![0; length];
        self.read_into(offset, &mut bytes)?;
        let flags = vec![
            !(self.hole.load(Ordering::Relaxed) && offset >= self.prefix.len() as u64);
            length
        ];
        Ok((bytes, flags))
    }
}

const SOURCE: &str = include_str!("../../../examples/template-array/rows.bt");

#[test]
fn record_reader_budget_counts_hidden_expanded_named_layouts() {
    let members = (0..128)
        .map(|n| {
            (
                format!("Value{n:03}{}", "X".repeat(70)),
                json!(n.to_string()),
            )
        })
        .collect::<serde_json::Map<_, _>>();
    let fields = (0..128)
        .map(|n| json!({"name":format!("v{n}"),"type":"Labels"}))
        .collect::<Vec<_>>();
    let template: TemplateDocument = serde_json::from_value(json!({"schema_version":1,"id":"budget","name":"Budget",
        "types":{"Labels":{"kind":"enum","storage":"u8","members":members}, "Record":{"kind":"record","fields":fields}},
        "fields":[{"id":"rows","name":"Rows","at":0,"kind":{"type":"record_array","count":1,
            "item":{"id":"row","name":"Row","at":0,"kind":{"type":"named","name":"Record"}}}}]})).unwrap();
    let compiled = compile_template(template).unwrap();
    let view = Probe::new(vec![], vec![], 128);
    let analysis = parse_document_with_template(&view, &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Invalid);
    assert!(analysis.record_arrays.is_empty());
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|d| d.message.contains("retained-data budget")),
        "{:?}",
        analysis.diagnostics
    );
    assert!(view.reads().is_empty());
}

#[test]
fn nested_record_alignment_participates_in_the_outer_stride_proof() {
    let template: TemplateDocument = serde_json::from_value(
        json!({"schema_version":1,"id":"alignment","name":"Alignment",
        "fields":[{"id":"outer","name":"Outer","at":1,"kind":{"type":"record_array","count":2,
            "item":{"id":"row","name":"Row","at":0,"kind":{"type":"record_array","count":1,
                "item":{"id":"nested","name":"Nested","at":0,"kind":{"type":"sequence","fields":[
                    {"id":"value","name":"Value","at":0,"kind":{"type":"scalar","dtype":"u8"}},
                    {"id":"align","name":"Align","at":0,"kind":{"type":"align","boundary":4}}
                ]}}}}}}]}),
    )
    .unwrap();
    let compiled = compile_template(template).unwrap();
    let view = Probe::new(vec![], vec![], 16);
    let analysis = parse_document_with_template(&view, &compiled, ParseLimits::default());
    assert_eq!(analysis.status, FieldStatus::Invalid);
    assert!(analysis.record_arrays.is_empty());
    assert!(view.reads().is_empty());
}

#[test]
fn fixed_record_bounds_fit_reserved_struct_storage_without_rejecting_valid_templates() {
    let template: TemplateDocument = serde_json::from_value(json!({"schema_version":1,"id":"storage","name":"Storage",
        "fields":[{"id":"frame","name":"Frame","at":0,"kind":{"type":"struct","size":5,"fields":[
            {"id":"rows","name":"Rows","at":1,"kind":{"type":"record_array","count":2,
                "item":{"id":"row","name":"Row","at":0,"kind":{"type":"sequence","fields":[
                    {"id":"tag","name":"Tag","at":0,"kind":{"type":"scalar","dtype":"u8"}},
                    {"id":"data","name":"Data","at":0,"kind":{"type":"paged_array","element":"u8","count":1}}
                ]}}}}
        ]}}, {"id":"tail","name":"Tail","at":5,"kind":{"type":"scalar","dtype":"u8"}}]})).unwrap();
    let compiled = compile_template(template).unwrap();
    assert_eq!(compiled.span(), 6);
    let view = Probe::new(vec![0, 1, 2, 3, 4, 5], vec![], 6);
    let analysis = parse_document_with_template(&view, &compiled, ParseLimits::default());
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(view.reads(), [(5, 1)]);
    let array = &analysis.record_arrays["frame.rows"];
    let page = array
        .read(
            &view,
            &TemplateArrayReadRequest {
                binding: array.descriptor.binding,
                start: 1,
                page_size: 1,
            },
            "frame.rows",
            None,
        )
        .unwrap();
    assert_eq!(page.fields[0].offset, 3);
    assert_eq!(page.paged_arrays["frame.rows[1].data"].offset, 4);
    assert_eq!(view.reads(), [(3, 1)]);
}
fn definition() -> TemplateArrayDefinition {
    import_bt_template_array(SOURCE, "Rows", "rows", ByteOrder::Little).unwrap()
}

#[test]
fn ordinary_import_publishes_uniform_record_arrays_without_expansion_or_replay() {
    let count = 1_000_000u64;
    let mut prefix = count.to_le_bytes().to_vec();
    prefix.extend([2, 0, 1]);
    let view = Probe::new(prefix, vec![171, 1, 2, 3, 4, 5, 6, 127], 11 + count * 7 + 1);
    let template = import_bt_template(SOURCE, "Installed rows", ByteOrder::Little).unwrap();
    let compiled = compile_template(template.clone()).unwrap();
    let analysis = parse_document_with_template_request_cancellable(
        &view,
        &TemplateParseRequest {
            template: template.clone(),
            limits: ParseLimits::default(),
        },
        None,
    )
    .unwrap();
    assert_eq!(
        analysis.status,
        FieldStatus::Complete,
        "{:?}",
        analysis.diagnostics
    );
    assert!(compiled.span() >= view.len());
    let array = &analysis.record_arrays["layout.rows"];
    assert_eq!(
        (
            array.descriptor.count,
            array.descriptor.stride,
            array.descriptor.offset
        ),
        (count, 7, 11)
    );
    assert!(analysis.fields[0].children[1].children.is_empty());
    assert_eq!(analysis.fields[0].children[2].offset, view.len() - 1);
    assert_eq!(view.reads(), [(0, 8), (8, 2), (10, 1), (view.len() - 1, 1)]);
    let page = array
        .read(
            &view,
            &TemplateArrayReadRequest {
                binding: array.descriptor.binding,
                start: count - 1,
                page_size: 1,
            },
            "layout.rows",
            None,
        )
        .unwrap();
    assert_eq!(page.fields[0].children[0].value, "171");
    assert_eq!(view.reads(), [(11 + (count - 1) * 7, 1)]);
    let (path, pixels) = page.paged_arrays.iter().next().unwrap();
    assert_eq!(pixels.offset, 12 + (count - 1) * 7);
    let inner = read_packed_array_field_page(
        &view,
        &PackedArrayPageRequest {
            binding: pixels.binding,
            layout: PackedArrayLayout {
                types: template.types,
                element: pixels.element.clone(),
                offset: pixels.offset,
                count: pixels.count,
            },
            start: 1,
            page_size: 1,
        },
        path,
        None,
    )
    .unwrap();
    assert_eq!(inner.fields[0].value, "04:0605");
    assert_eq!(view.reads(), [(15 + (count - 1) * 7, 3)]);
    let json = serde_json::to_string(array).unwrap();
    assert!(!json.contains("captures"));
    let copy: TemplateArrayDeclaration = serde_json::from_str(&json).unwrap();
    assert!(matches!(
        copy.read(
            &view,
            &TemplateArrayReadRequest {
                binding: copy.descriptor.binding,
                start: 0,
                page_size: 1
            },
            "layout.rows",
            None
        ),
        Err(TemplateArrayError::InvalidRequest(_))
    ));
    assert!(view.reads().is_empty());
}
fn request(array: &TemplateArrayView, start: u64, page_size: usize) -> TemplateArrayReadRequest {
    TemplateArrayReadRequest {
        binding: array.descriptor().binding,
        start,
        page_size,
    }
}

#[test]
fn huge_outer_records_seek_directly_and_keep_inner_pixel_pages() {
    let count = 1_000_000u64;
    let mut header = count.to_le_bytes().to_vec();
    header.extend([2, 0, 1]);
    let view = Probe::new(header, vec![171, 1, 2, 3, 4, 5, 6], 11 + count * 7);
    let definition = definition();
    let array = TemplateArrayView::open(&view, &definition, None).unwrap();
    assert_eq!(
        (array.descriptor().count, array.descriptor().stride),
        (count, 7)
    );
    assert_eq!(array.descriptor().prefix_bytes_read, 11);
    assert_eq!(view.reads(), [(0, 8), (8, 2), (10, 1)]);
    let page = array
        .read(&view, &request(&array, count - 1, 1), "rows", None)
        .unwrap();
    let offset = 11 + (count - 1) * 7;
    assert_eq!(page.fields[0].offset, offset);
    assert_eq!(page.fields[0].children[0].value, "171");
    assert_eq!(page.bytes_read, 1);
    assert_eq!(view.reads(), [(offset, 1)]);
    let path = format!("rows[{}].bt-if-0.then.pixels", count - 1);
    let inner = &page.paged_arrays[&path];
    let pixel = read_packed_array_field_page(
        &view,
        &PackedArrayPageRequest {
            binding: inner.binding,
            layout: PackedArrayLayout {
                types: definition.prefix.types,
                element: inner.element.clone(),
                offset: inner.offset,
                count: inner.count,
            },
            start: 1,
            page_size: 1,
        },
        &path,
        None,
    )
    .unwrap();
    assert_eq!(pixel.fields[0].value, "04:0605");
    assert_eq!(view.reads(), [(offset + 4, 3)]);
}

#[test]
fn virtual_counts_above_double_precision_never_scan_prior_records() {
    let count = (1u64 << 53) + 1;
    let mut header = count.to_le_bytes().to_vec();
    header.extend([1, 0, 1]);
    let view = Probe::new(header, vec![7, 1, 2, 3], 11 + count * 4);
    let array = TemplateArrayView::open(&view, &definition(), None).unwrap();
    assert_eq!(array.descriptor().count, count);
    assert_eq!(view.reads(), [(0, 8), (8, 2), (10, 1)]);
    let page = array
        .read(&view, &request(&array, count - 1, 1), "items", None)
        .unwrap();
    assert_eq!(page.fields[0].offset, 11 + (count - 1) * 4);
    assert_eq!(page.fields[0].size, 4);
    assert_eq!(view.reads(), [(11 + (count - 1) * 4, 1)]);
}

fn manual(item: serde_json::Value, count: u64, offset: Option<u64>) -> TemplateArrayDefinition {
    serde_json::from_value(json!({"prefix":{"schema_version":1,"id":"prefix","name":"Prefix","fields":[]},"item":item,"count":count,"offset":offset})).unwrap()
}
fn scalar() -> serde_json::Value {
    json!({"id":"row","name":"Row","at":0,"kind":{"type":"scalar","dtype":"u8"}})
}

#[test]
fn geometry_never_uses_first_item_bytes_or_outer_values_through_local_shadowing() {
    let mut definition = manual(
        json!({"id":"row","name":"Row","at":0,"kind":{"type":"sequence","fields":[
            {"id":"n","name":"Local N","at":0,"kind":{"type":"scalar","dtype":"u8"}},
            {"id":"data","name":"Data","at":0,"kind":{"type":"paged_array","element":"u8","count":10,"count_from":{"at":0,"dtype":"u8","field":"n"}}}
        ]}}),
        2,
        None,
    );
    definition.prefix.fields = vec![
        serde_json::from_value(
            json!({"id":"n","name":"N","at":0,"kind":{"type":"scalar","dtype":"u8"}}),
        )
        .unwrap(),
    ];
    let view = Probe::new(vec![2], vec![0; 10], 11);
    assert!(TemplateArrayView::open(&view, &definition, None).is_err());
    assert_eq!(view.reads(), [(0, 1)]);
    let definition = manual(
        json!({"id":"row","name":"Row","at":0,"kind":{"type":"cstring","max_bytes":8,"display":"ascii"}}),
        2,
        None,
    );
    assert!(TemplateArrayView::open(&view, &definition, None).is_err());
    assert!(view.reads().is_empty());
}

#[test]
fn record_range_fences_availability_revision_cancel_and_read_capability() {
    let definition = manual(scalar(), 3, None);
    let view = Probe::new(vec![], vec![1, 2, 3], 3);
    let array = TemplateArrayView::open(&view, &definition, None).unwrap();
    assert!(view.reads().is_empty());
    let req = request(&array, 2, 1);
    view.hole.store(true, Ordering::Relaxed);
    assert!(matches!(
        array.read(&view, &req, "items", None),
        Err(TemplateArrayError::Item { .. })
    ));
    assert_eq!(view.reads(), [(2, 1)]);
    view.hole.store(false, Ordering::Relaxed);
    view.revision.store(1, Ordering::Relaxed);
    assert!(matches!(
        array.read(&view, &req, "items", None),
        Err(TemplateArrayError::Stale)
    ));
    assert!(view.reads().is_empty());
    view.revision.store(0, Ordering::Relaxed);
    view.cancel_on_tail.store(true, Ordering::Relaxed);
    assert!(matches!(
        array.read(&view, &req, "items", Some(&view.cancel)),
        Err(TemplateArrayError::Cancelled)
    ));
    assert_eq!(view.reads(), [(2, 1)]);
    let session = SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::empty(),
        display_name: String::new(),
        source_generation: 0,
    };
    assert!(matches!(
        execute_template_array_read(&view, &session, &array, &req, "items", None),
        Err(TemplateArrayError::ReadDenied)
    ));
    assert!(view.reads().is_empty());
}

#[test]
fn selected_content_is_validated_lazily_and_unstable_alignment_is_rejected() {
    let item = json!({"id":"row","name":"Row","at":0,"kind":{"type":"sequence","fields":[
        {"id":"magic","name":"Magic","at":0,"kind":{"type":"assert_bytes","hex":"AA"}},scalar()
    ]}});
    let view = Probe::new(vec![], vec![170, 1, 0, 2], 4);
    let array = TemplateArrayView::open(&view, &manual(item, 2, None), None).unwrap();
    assert_eq!(array.descriptor().stride, 2);
    assert!(view.reads().is_empty());
    assert!(matches!(
        array.read(&view, &request(&array, 1, 1), "items", None),
        Err(TemplateArrayError::Item { index: 1, .. })
    ));
    let aligned = json!({"id":"aligned","name":"Aligned","at":0,"kind":{"type":"sequence","fields":[
        {"id":"pad","name":"Pad","at":0,"kind":{"type":"align","boundary":4}},scalar()
    ]}});
    assert!(TemplateArrayView::open(&view, &manual(aligned.clone(), 2, Some(0)), None).is_err());
    let view = Probe::new(vec![], (0..13).collect(), 13);
    let array = TemplateArrayView::open(&view, &manual(aligned, 3, Some(1)), None).unwrap();
    assert_eq!(array.descriptor().stride, 4);
    let page = array
        .read(&view, &request(&array, 2, 1), "items", None)
        .unwrap();
    assert_eq!(page.fields[0].offset, 9);
    assert_eq!(view.reads(), [(12, 1)]);
}

#[test]
fn bounded_pages_empty_arrays_and_definition_limits_remain_explicit() {
    let view = Probe::new(vec![], vec![1; 1000], 1000);
    let array = TemplateArrayView::open(&view, &manual(scalar(), 1000, None), None).unwrap();
    let page = array
        .read(&view, &request(&array, 0, 128), "items", None)
        .unwrap();
    assert_eq!(page.fields.len(), 128);
    assert_eq!(page.next_start, Some(128));
    assert!(serde_json::to_vec(&page).unwrap().len() <= MAX_TEMPLATE_ARRAY_PAGE_BYTES);
    assert!(
        array
            .read(&view, &request(&array, 0, 129), "items", None)
            .is_err()
    );
    let empty = TemplateArrayView::open(&view, &manual(scalar(), 0, Some(1000)), None).unwrap();
    let page = empty
        .read(&view, &request(&empty, 0, 1), "items", None)
        .unwrap();
    assert!(page.fields.is_empty());
    assert!(page.next_start.is_none());
    assert!(
        load_template_array_definition_json(&" ".repeat(MAX_TEMPLATE_ARRAY_DEFINITION_BYTES + 1))
            .is_err()
    );
}
