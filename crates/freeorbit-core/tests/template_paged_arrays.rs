use freeorbit_core::*;
use serde_json::json;
use std::sync::{Arc, Mutex};

struct VirtualView {
    id: SourceId,
    length: u64,
    reads: Mutex<Vec<(u64, usize)>>,
}
impl VirtualView {
    fn new(length: u64) -> Self {
        Self {
            id: SourceId::new(),
            length,
            reads: Mutex::new(Vec::new()),
        }
    }
}
impl ByteView for VirtualView {
    fn len(&self) -> u64 {
        self.length
    }
    fn revision(&self) -> u64 {
        0
    }
    fn source_id(&self) -> SourceId {
        self.id
    }
    fn source_generation(&self) -> u64 {
        0
    }
    fn read_into(&self, offset: u64, bytes: &mut [u8]) -> Result<usize, DocumentError> {
        self.reads.lock().unwrap().push((offset, bytes.len()));
        for (n, byte) in bytes.iter_mut().enumerate() {
            *byte = (offset + n as u64) as u8;
        }
        Ok(bytes.len())
    }
}
fn template(count: u64) -> TemplateDocument {
    serde_json::from_value(json!({"schema_version":1,"id":"paged","name":"Paged", "types":{
        "Entry":{"kind":"record","fields":[{"name":"value","type":"u16be"},{"name":"state","type":"u8"}]}
    },"fields":[{"id":"rows","name":"Rows","at":2,"kind":{"type":"paged_array","element":"Entry","count":count}}]})).unwrap()
}
fn parse(view: &dyn ByteView, template: TemplateDocument) -> StructureAnalysis {
    parse_document_with_template_request(
        view,
        &TemplateParseRequest {
            template,
            limits: ParseLimits::default(),
        },
    )
    .unwrap()
}

#[test]
fn trillion_item_json_declaration_is_metadata_only_and_one_node() {
    let count = 1_u64 << 40;
    let view = VirtualView::new(count * 3 + 2);
    let template = template(count);
    let compiled = compile_template(template.clone()).unwrap();
    assert_eq!(compiled.span(), count * 3 + 2);
    let analysis = parse_document_with_template_request(
        &view,
        &TemplateParseRequest {
            template,
            limits: ParseLimits {
                max_nodes: 1,
                max_total_read: 1,
                max_repeat: 1,
                ..ParseLimits::default()
            },
        },
    )
    .unwrap();
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields.len(), 1);
    assert!(analysis.fields[0].children.is_empty());
    assert_eq!(analysis.fields[0].size, count * 3);
    assert_eq!(analysis.paged_arrays["rows"].count, count);
    assert!(view.reads.lock().unwrap().is_empty());
}

#[test]
fn counted_array_uses_parent_source_and_sequence_advances_without_reading_items() {
    let mut doc = template(100);
    doc.fields[0].kind=serde_json::from_value(json!({"type":"paged_array","element":"Entry","count":100,"count_from":{"at":0,"dtype":"u8"}})).unwrap();
    doc.fields=serde_json::from_value(json!([{"id":"packet","name":"Packet","at":0,"kind":{"type":"sequence","fields":doc.fields}}])).unwrap();
    let view = VirtualView::new(1000);
    let result = parse(&view, doc);
    assert_eq!(result.paged_arrays["packet.rows"].count, 0);
    assert_eq!(result.fields[0].size, 2);
    assert_eq!(*view.reads.lock().unwrap(), [(0, 1)]);
}

#[test]
fn descriptor_drives_exact_absolute_range_fields_and_normal_scalar_encoding() {
    let document = Document::new(Arc::new(MemorySource::new((0..=255).collect())));
    let template = template(80);
    let analysis = parse(&document, template.clone());
    let array = &analysis.paged_arrays["rows"];
    let request = PackedArrayPageRequest {
        binding: array.binding,
        layout: PackedArrayLayout {
            types: template.types,
            element: array.element.clone(),
            offset: array.offset,
            count: array.count,
        },
        start: 70,
        page_size: 2,
    };
    let result = read_packed_array_field_page(&document, &request, "rows", None).unwrap();
    assert_eq!(result.page.bytes_read, 6);
    assert_eq!(result.fields[0].name, "[70]");
    assert_eq!(result.fields[0].path, "rows[70]");
    assert_eq!((result.fields[0].offset, result.fields[0].size), (212, 3));
    let value = &result.fields[0].children[0];
    assert_eq!((value.offset, value.size), (212, 2));
    assert_eq!(value.dtype, Some(ScalarType::U16be));
    assert_eq!(
        encode_scalar_value(value.dtype.unwrap(), "300").unwrap(),
        [1, 44]
    );
    assert_eq!(
        serde_json::from_value::<StructureAnalysis>(serde_json::to_value(&analysis).unwrap())
            .unwrap(),
        analysis
    );
    assert!(!document.can_undo());
}

#[test]
fn zero_empty_eof_and_invalid_ranges_never_materialize_or_read_elements() {
    for (length, count, valid) in [(2, 0, true), (1, 0, false), (4, 1, false)] {
        let view = VirtualView::new(length);
        let result = parse(&view, template(count));
        assert_eq!(result.paged_arrays.contains_key("rows"), valid);
        assert_eq!(result.fields[0].status == FieldStatus::Complete, valid);
        assert!(view.reads.lock().unwrap().is_empty());
    }
}

#[test]
fn metadata_is_recomputed_and_untrusted_cache_unknown_type_and_overflow_fail() {
    let mut forged = template(3);
    let TemplateFieldKind::PagedArray { stride, .. } = &mut forged.fields[0].kind else {
        panic!()
    };
    *stride = 999;
    let view = VirtualView::new(11);
    let result = parse(&view, forged);
    assert_eq!(result.paged_arrays["rows"].stride, 3);
    assert!(compile_template(template(u64::MAX)).is_err());
    let mut unknown = template(0);
    let TemplateFieldKind::PagedArray { element, .. } = &mut unknown.fields[0].kind else {
        panic!()
    };
    *element = "DynamicLayout".into();
    assert!(compile_template(unknown).is_err());
    let mut raw = serde_json::to_value(template(1)).unwrap();
    raw["fields"][0]["kind"]["stride"] = json!(100);
    assert!(load_template_json(&raw.to_string()).is_err());
}

#[test]
fn legacy_analysis_json_remains_compatible_without_array_metadata() {
    let parsed:StructureAnalysis=serde_json::from_value(json!({"format":"unknown","fields":[],"template":null,"status":"complete","diagnostics":[]})).unwrap();
    assert!(parsed.paged_arrays.is_empty());
    assert!(
        serde_json::to_value(parsed)
            .unwrap()
            .get("paged_arrays")
            .is_none()
    );
}

#[test]
fn count_prefix_is_the_only_read_and_bad_counts_have_no_descriptor() {
    let mut template = template(10);
    let TemplateFieldKind::PagedArray { count_from, .. } = &mut template.fields[0].kind else {
        panic!()
    };
    *count_from = Some(serde_json::from_value(json!({"at":0,"dtype":"u8"})).unwrap());
    for count in [3, 11] {
        let mut bytes = vec![0; 100];
        bytes[0] = count;
        let doc = Document::new(Arc::new(MemorySource::new(bytes)));
        let result = parse(&doc, template.clone());
        assert_eq!(result.paged_arrays.contains_key("rows"), count <= 10);
        if count <= 10 {
            assert_eq!(result.paged_arrays["rows"].count, 3);
            assert_eq!(result.fields[0].size, 9);
        }
    }
}

#[test]
fn long_valid_catalog_names_and_bounded_field_projection_share_schema_limits() {
    let alias = (0..10)
        .map(|_| "A".repeat(120))
        .collect::<Vec<_>>()
        .join("::");
    assert!(alias.len() > 1024);
    let doc = Document::new(Arc::new(MemorySource::new(vec![1, 2, 3, 4])));
    let request = PackedArrayPageRequest {
        binding: AnalysisDocumentBinding::capture(&doc),
        layout: PackedArrayLayout {
            types: std::collections::BTreeMap::from([(
                alias.clone(),
                NamedTypeDefinition::Alias {
                    target: "u8".into(),
                },
            )]),
            element: alias,
            offset: 0,
            count: 4,
        },
        start: 2,
        page_size: 1,
    };
    let projected = read_packed_array_field_page(&doc, &request, "array", None).unwrap();
    assert_eq!(projected.fields[0].dtype, Some(ScalarType::U8));
    assert_eq!(projected.fields[0].value, "3");
    assert!(read_packed_array_field_page(&doc, &request, &"x".repeat(8193), None).is_err());
}

#[test]
fn overlapping_serialized_field_paths_cannot_redirect_a_page_to_another_array() {
    let mut template = template(1);
    let mut other = template.fields[0].clone();
    other.id = "packet.rows".into();
    other.at = 40;
    let child = template.fields.remove(0);
    template.fields = serde_json::from_value(
        json!([{"id":"packet","name":"Packet","at":0,"kind":{"type":"struct","fields":[child]}}]),
    )
    .unwrap();
    template.fields.push(other);
    let view = VirtualView::new(100);
    let result = parse(&view, template);
    assert!(result.paged_arrays.is_empty());
    assert_eq!(result.status, FieldStatus::Invalid);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("Ambiguous"))
    );
    assert!(view.reads.lock().unwrap().is_empty());
}

#[test]
fn refreshing_a_source_during_count_io_cannot_bless_a_stale_declaration() {
    use std::sync::atomic::{AtomicU64, Ordering};
    struct Changing {
        view: VirtualView,
        generation: AtomicU64,
    }
    impl ByteView for Changing {
        fn len(&self) -> u64 {
            self.view.len()
        }
        fn revision(&self) -> u64 {
            0
        }
        fn source_id(&self) -> SourceId {
            self.view.id
        }
        fn source_generation(&self) -> u64 {
            self.generation.load(Ordering::Relaxed)
        }
        fn read_into(&self, offset: u64, bytes: &mut [u8]) -> Result<usize, DocumentError> {
            let actual = self.view.read_into(offset, bytes)?;
            self.generation.fetch_add(1, Ordering::Relaxed);
            Ok(actual)
        }
    }
    let view = Changing {
        view: VirtualView::new(100),
        generation: AtomicU64::new(0),
    };
    let mut template = template(10);
    let TemplateFieldKind::PagedArray { count_from, .. } = &mut template.fields[0].kind else {
        panic!()
    };
    *count_from = Some(serde_json::from_value(json!({"at":0,"dtype":"u8"})).unwrap());
    let compiled = compile_template(template.clone()).unwrap();
    let result = parse_document_with_template(&view, &compiled, ParseLimits::default());
    assert!(result.paged_arrays.is_empty());
    assert_eq!(result.status, FieldStatus::Invalid);
    assert!(matches!(
        parse_document_with_template_request(
            &view,
            &TemplateParseRequest {
                template,
                limits: ParseLimits::default()
            }
        ),
        Err(TemplateError::StaleDocument)
    ));
}
