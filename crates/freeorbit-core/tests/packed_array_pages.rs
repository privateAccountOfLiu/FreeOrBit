use freeorbit_core::*;
use serde_json::json;
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

#[derive(Clone, Copy)]
enum ReadMode {
    Dense,
    Short,
    Hole,
    ChangeGeneration,
    Cancel,
    Error,
}

struct ProbeView {
    id: SourceId,
    length: u64,
    generation: AtomicU64,
    calls: Mutex<Vec<(u64, usize)>>,
    cancelled: AtomicBool,
    current: AtomicBool,
    mode: ReadMode,
}
impl ProbeView {
    fn new(length: u64, mode: ReadMode) -> Self {
        Self {
            id: SourceId::new(),
            length,
            generation: AtomicU64::new(0),
            calls: Mutex::new(Vec::new()),
            cancelled: AtomicBool::new(false),
            current: AtomicBool::new(true),
            mode,
        }
    }
}
impl ByteView for ProbeView {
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
        self.generation.load(Ordering::Relaxed)
    }
    fn source_is_current(&self) -> bool {
        self.current.load(Ordering::Relaxed)
    }
    fn read_into(&self, offset: u64, output: &mut [u8]) -> Result<usize, DocumentError> {
        self.calls.lock().unwrap().push((offset, output.len()));
        assert!(offset.checked_add(output.len() as u64).unwrap() <= self.length);
        if matches!(self.mode, ReadMode::Error) {
            return Err(SourceError::Unreadable.into());
        }
        for (index, byte) in output.iter_mut().enumerate() {
            *byte = (offset + index as u64) as u8;
        }
        if matches!(self.mode, ReadMode::ChangeGeneration) {
            self.generation.fetch_add(1, Ordering::Relaxed);
        }
        if matches!(self.mode, ReadMode::Cancel) {
            self.cancelled.store(true, Ordering::Relaxed);
        }
        Ok(if matches!(self.mode, ReadMode::Short) {
            output.len().saturating_sub(1)
        } else {
            output.len()
        })
    }
    fn read_with_availability(
        &self,
        offset: u64,
        length: usize,
    ) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
        let bytes = self.read(offset, length)?;
        let mut available = vec![true; bytes.len()];
        if matches!(self.mode, ReadMode::Hole) {
            available[length / 2] = false;
        }
        Ok((bytes, available))
    }
}
fn layout(element: &str, offset: u64, count: u64) -> PackedArrayLayout {
    PackedArrayLayout {
        types: BTreeMap::new(),
        element: element.into(),
        offset,
        count,
    }
}
fn definitions(value: serde_json::Value) -> BTreeMap<String, NamedTypeDefinition> {
    serde_json::from_value(value).unwrap()
}
fn document(bytes: Vec<u8>) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes)))
}
fn metadata(doc: &Document) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "fixture".into(),
        source_generation: doc.source_generation(),
    }
}

#[test]
fn trillion_item_view_reads_only_the_requested_tail_page() {
    let count = 1_u64 << 40;
    let source = ProbeView::new(4096 + count * 8, ReadMode::Dense);
    let array = PackedArrayView::open(&source, &layout("u64be", 4096, count)).unwrap();
    assert!(source.calls.lock().unwrap().is_empty());
    assert_eq!(array.descriptor().count, count);
    assert_eq!(array.descriptor().byte_len, count * 8);
    let page = array.read_page(&source, count - 3, 128, None).unwrap();
    let offset = 4096 + (count - 3) * 8;
    assert_eq!(*source.calls.lock().unwrap(), [(offset, 24)]);
    assert_eq!(page.values.len(), 3);
    assert_eq!(page.bytes_read, 24);
    assert_eq!(page.next_start, None);
    for (index, value) in page.values.iter().enumerate() {
        let bytes = std::array::from_fn(|n| (offset + index as u64 * 8 + n as u64) as u8);
        assert_eq!(*value, ScriptValue::from(u64::from_be_bytes(bytes)));
    }
}

#[test]
fn page_boundaries_are_exact_and_empty_end_performs_no_read() {
    let source = ProbeView::new(600, ReadMode::Dense);
    let array = PackedArrayView::open(&source, &layout("u16le", 2, 257)).unwrap();
    for (start, len, next) in [
        (0, 128, Some(128)),
        (128, 128, Some(256)),
        (256, 1, None),
        (257, 0, None),
    ] {
        let page = array.read_page(&source, start, 128, None).unwrap();
        assert_eq!(page.start, start);
        assert_eq!(page.values.len(), len);
        assert_eq!(page.next_start, next);
        assert_eq!(page.bytes_read, len as u64 * 2);
    }
    assert_eq!(
        *source.calls.lock().unwrap(),
        [(2, 256), (258, 256), (514, 2)]
    );
    assert!(array.read_page(&source, 258, 1, None).is_err());
    for size in [0, 129, usize::MAX] {
        assert!(array.read_page(&source, 0, size, None).is_err());
    }
    assert_eq!(source.calls.lock().unwrap().len(), 3);
}

#[test]
fn checked_full_range_supports_u64_endpoints_without_dense_allocation() {
    let source = ProbeView::new(u64::MAX, ReadMode::Dense);
    let array = PackedArrayView::open(&source, &layout("u8", 0, u64::MAX)).unwrap();
    let page = array.read_page(&source, u64::MAX - 1, 128, None).unwrap();
    assert_eq!(page.values, [ScriptValue::from(254)]);
    for spec in [
        layout("u16be", 0, u64::MAX),
        layout("u8", u64::MAX, 1),
        layout("u64le", 1, u64::MAX / 8 + 1),
    ] {
        assert!(matches!(
            PackedArrayView::open(&source, &spec),
            Err(PackedArrayError::InvalidRequest(_))
        ));
    }
    assert_eq!(source.calls.lock().unwrap().len(), 1);
}

#[test]
fn empty_and_zero_stride_arrays_keep_shape_without_backend_io() {
    let source = ProbeView::new(0, ReadMode::Error);
    let empty = PackedArrayView::open(&source, &layout("u8", 0, 0)).unwrap();
    assert!(
        empty
            .read_page(&source, 0, 64, None)
            .unwrap()
            .values
            .is_empty()
    );
    let mut spec = layout("Empty", 0, u64::MAX);
    spec.types = definitions(json!({"Empty":{"kind":"record","fields":[]}}));
    let array = PackedArrayView::open(&source, &spec).unwrap();
    let page = array.read_page(&source, u64::MAX - 2, 128, None).unwrap();
    assert_eq!(page.values.len(), 2);
    assert_eq!(page.array.stride, 0);
    assert_eq!(page.next_start, None);
    assert!(source.calls.lock().unwrap().is_empty());
}

#[test]
fn packed_alias_union_enum_flags_and_float_values_share_the_existing_decoder() {
    let mut spec = layout("Wire::Alias", 0, 2);
    spec.types = definitions(json!({
        "Wire::Alias":{"kind":"alias","target":"Wire::Entry"},
        "Wire::Entry":{"kind":"record","fields":[{"name":"z_state","type":"Wire::State"},{"name":"a_views","type":"Wire::Views"},{"name":"flags","type":"Wire::Flags"}]},
        "Wire::State":{"kind":"enum","storage":"i8","members":{"Error":"-1","Ready":"1"}},
        "Wire::Views":{"kind":"union","fields":[{"name":"integer","type":"u32be"},{"name":"floating","type":"f32be"}]},
        "Wire::Flags":{"kind":"flags","storage":"u8","members":{"Read":"1","Write":"2"}}
    }));
    let doc = document(vec![255, 0x7f, 0xc0, 0, 0, 3, 1, 0x3f, 0x80, 0, 0, 1]);
    let array = PackedArrayView::open(&doc, &spec).unwrap();
    let page = array.read_page(&doc, 0, 2, None).unwrap();
    assert_eq!(page.array.stride, 6);
    let ScriptValue::Record { fields } = &page.values[0] else {
        panic!()
    };
    assert_eq!(fields["z_state"], ScriptValue::Signed { value: -1 });
    assert_eq!(fields["flags"], ScriptValue::from(3));
    let ScriptValue::Record { fields } = &fields["a_views"] else {
        panic!()
    };
    assert_eq!(fields["integer"], ScriptValue::from(0x7fc0_0000));
    assert_eq!(
        fields["floating"],
        ScriptValue::Float {
            value: "NaN".into()
        }
    );
    assert_eq!(
        serde_json::from_str::<PackedArrayPage>(&serde_json::to_string(&page).unwrap()).unwrap(),
        page
    );
    assert!(!doc.can_undo());
}

#[test]
fn malformed_unused_types_and_unknown_dynamic_layouts_fail_before_io() {
    let source = ProbeView::new(100, ReadMode::Dense);
    for types in [
        json!({"Bad":{"kind":"alias","target":"Bad"}}),
        json!({"Bad":{"kind":"array","element":"u8","count":1025}}),
    ] {
        let mut spec = layout("u8", 0, 10);
        spec.types = definitions(types);
        assert!(matches!(
            PackedArrayView::open(&source, &spec),
            Err(PackedArrayError::Type(_))
        ));
    }
    assert!(PackedArrayView::open(&source, &layout("DynamicLayout", 0, 10)).is_err());
    assert!(source.calls.lock().unwrap().is_empty());
}

#[test]
fn node_budget_is_per_page_not_per_total_array_and_rejects_before_io() {
    let source = ProbeView::new(8000, ReadMode::Dense);
    let mut spec = layout("Entry", 0, 2000);
    spec.types = definitions(
        json!({"Entry":{"kind":"record","fields":[{"name":"a","type":"u8"},{"name":"b","type":"u8"},{"name":"c","type":"u8"},{"name":"d","type":"u8"}]}}),
    );
    let array = PackedArrayView::open(&source, &spec).unwrap();
    assert!(matches!(
        array.read_page(&source, 0, 52, None),
        Err(PackedArrayError::InvalidRequest(_))
    ));
    assert!(source.calls.lock().unwrap().is_empty());
    let page = array.read_page(&source, 1000, 51, None).unwrap();
    assert_eq!(page.values.len(), 51);
    assert_eq!(page.next_start, Some(1051));
    assert_eq!(*source.calls.lock().unwrap(), [(4000, 204)]);
}

#[test]
fn retained_metadata_budget_still_bounds_small_byte_large_value_pages() {
    let source = ProbeView::new(252, ReadMode::Dense);
    let mut spec = layout("Entry", 0, 2);
    spec.types.insert(
        "Entry".into(),
        NamedTypeDefinition::Record {
            fields: (0..126)
                .map(|n| NamedTypeField::new(format!("f{n:03}{}", "x".repeat(124)), "u8"))
                .collect(),
        },
    );
    let array = PackedArrayView::open(&source, &spec).unwrap();
    assert!(matches!(
        array.read_page(&source, 0, 2, None),
        Err(PackedArrayError::Value(_))
    ));
    assert_eq!(
        array.read_page(&source, 0, 1, None).unwrap().values.len(),
        1
    );
    assert!(
        source
            .calls
            .lock()
            .unwrap()
            .iter()
            .all(|(_, size)| *size <= MAX_PACKED_ARRAY_PAGE_BYTES)
    );
}

#[test]
fn projected_member_descriptions_share_the_page_publication_budget() {
    let source = ProbeView::new(24, ReadMode::Dense);
    let mut spec = layout("Entry", 0, 24);
    let mut member = NamedTypeField::new("value", "u8");
    member.label = Some("Display label".into());
    member.description = Some("x".repeat(4096));
    spec.types.insert(
        "Entry".into(),
        NamedTypeDefinition::Record {
            fields: vec![member],
        },
    );
    let mut request = PackedArrayPageRequest {
        binding: AnalysisDocumentBinding::capture(&source),
        layout: spec,
        start: 0,
        page_size: 24,
    };
    assert!(matches!(
        read_packed_array_field_page(&source, &request, "rows", None),
        Err(PackedArrayError::Value(_))
    ));
    request.page_size = 1;
    let page = read_packed_array_field_page(&source, &request, "rows", None).unwrap();
    let value = &page.fields[0].children[0];
    assert_eq!(value.name, "Display label");
    assert_eq!(value.path, "rows[0].value[0]");
    assert_eq!(value.description.as_ref().unwrap().len(), 4096);
}

#[test]
fn document_identity_revision_and_snapshot_freshness_are_not_authority_tokens() {
    let backing = Arc::new(MemorySource::new(vec![1, 2, 3, 4]));
    let mut doc = Document::new(backing.clone());
    let other = Document::new(backing);
    let array = PackedArrayView::open(&doc, &layout("u8", 0, 4)).unwrap();
    assert!(matches!(
        array.read_page(&other, 0, 1, None),
        Err(PackedArrayError::Stale)
    ));
    doc.overwrite(0, &[9]).unwrap();
    assert!(matches!(
        array.read_page(&doc, 0, 1, None),
        Err(PackedArrayError::Stale)
    ));
    let snapshot = doc.snapshot();
    let array = PackedArrayView::open(&snapshot, &layout("u8", 0, 4)).unwrap();
    assert_eq!(
        array.read_page(&snapshot, 0, 1, None).unwrap().values,
        [ScriptValue::from(9)]
    );
    doc.undo().unwrap();
    assert!(!doc.can_undo());
    assert_eq!(
        array.read_page(&snapshot, 0, 1, None).unwrap().values,
        [ScriptValue::from(9)]
    );
}

#[test]
fn generation_and_backing_freshness_are_checked_before_and_after_io() {
    for mode in [ReadMode::Dense, ReadMode::ChangeGeneration] {
        let source = ProbeView::new(100, mode);
        let array = PackedArrayView::open(&source, &layout("u8", 0, 100)).unwrap();
        if matches!(mode, ReadMode::Dense) {
            source.generation.fetch_add(1, Ordering::Relaxed);
        }
        assert!(matches!(
            array.read_page(&source, 0, 4, None),
            Err(PackedArrayError::Stale)
        ));
        assert_eq!(
            source.calls.lock().unwrap().len(),
            usize::from(matches!(mode, ReadMode::ChangeGeneration))
        );
    }
    let source = ProbeView::new(10, ReadMode::Dense);
    let array = PackedArrayView::open(&source, &layout("u8", 0, 10)).unwrap();
    source.current.store(false, Ordering::Relaxed);
    assert!(matches!(
        array.read_page(&source, 0, 1, None),
        Err(PackedArrayError::Stale)
    ));
    assert!(matches!(
        PackedArrayView::open(&source, &layout("u8", 0, 10)),
        Err(PackedArrayError::Stale)
    ));
    assert!(source.calls.lock().unwrap().is_empty());
}

#[test]
fn cancellation_before_and_during_io_never_returns_a_page() {
    for mode in [ReadMode::Dense, ReadMode::Cancel] {
        let source = ProbeView::new(100, mode);
        let array = PackedArrayView::open(&source, &layout("u8", 0, 100)).unwrap();
        if matches!(mode, ReadMode::Dense) {
            source.cancelled.store(true, Ordering::Relaxed);
        }
        assert!(matches!(
            array.read_page(&source, 0, 4, Some(&source.cancelled)),
            Err(PackedArrayError::Cancelled)
        ));
        assert_eq!(
            source.calls.lock().unwrap().len(),
            usize::from(matches!(mode, ReadMode::Cancel))
        );
    }
}

#[test]
fn partial_unreadable_and_failed_reads_are_not_fabricated_as_zero_values() {
    for mode in [ReadMode::Short, ReadMode::Hole, ReadMode::Error] {
        let source = ProbeView::new(100, mode);
        let array = PackedArrayView::open(&source, &layout("u8", 0, 100)).unwrap();
        let error = array.read_page(&source, 4, 8, None).unwrap_err();
        match mode {
            ReadMode::Short => assert!(matches!(
                error,
                PackedArrayError::IncompleteRead {
                    offset: 4,
                    expected: 8,
                    actual: 7
                }
            )),
            ReadMode::Hole => assert!(matches!(error, PackedArrayError::Unavailable { offset: 8 })),
            ReadMode::Error => assert!(matches!(error, PackedArrayError::Document(_))),
            _ => unreachable!(),
        }
    }
}

#[test]
fn structured_roundtrip_is_bound_read_only_and_rejects_unknown_fields() {
    let doc = document(vec![1, 2, 3, 4]);
    let page_request = PackedArrayPageRequest {
        binding: AnalysisDocumentBinding::capture(&doc),
        layout: layout("u16be", 0, 2),
        start: 1,
        page_size: 1,
    };
    let request = StructuredAnalysisRequest {
        version: STRUCTURED_ANALYSIS_VERSION,
        operation: StructuredAnalysisOperation::ReadPackedArrayPage(page_request),
    };
    let json = serde_json::to_string(&request).unwrap();
    let loaded = load_structured_analysis_request_json(&json).unwrap();
    assert_eq!(loaded, request);
    let result = execute_structured_analysis(&doc, metadata(&doc), &loaded, None).unwrap();
    let StructuredAnalysisResult::PackedArrayPage(page) = &result else {
        panic!()
    };
    assert_eq!(page.values, [ScriptValue::from(0x0304)]);
    assert_eq!(page.bytes_read, 2);
    assert_eq!(
        serde_json::from_str::<StructuredAnalysisResult>(&serde_json::to_string(&result).unwrap())
            .unwrap(),
        result
    );
    let mut denied = metadata(&doc);
    denied.capabilities = SessionCapabilities::empty();
    assert!(matches!(
        execute_structured_analysis(&doc, denied, &loaded, None),
        Err(StructuredAnalysisError::PackedArray(
            PackedArrayError::ReadDenied
        ))
    ));
    let mut tampered: serde_json::Value = serde_json::from_str(&json).unwrap();
    tampered["operation"]["request"]["native_path"] = json!("not permitted");
    assert!(load_structured_analysis_request_json(&tampered.to_string()).is_err());
    assert!(!doc.can_undo());
}

#[test]
fn direct_structured_requests_cannot_bypass_limits_binding_or_cancellation() {
    let mut doc = document(vec![1, 2, 3, 4]);
    let mut page = PackedArrayPageRequest {
        binding: AnalysisDocumentBinding::capture(&doc),
        layout: layout("u8", 0, 4),
        start: 0,
        page_size: 129,
    };
    assert!(page.validate().is_err());
    page.page_size = 1;
    let cancelled = AtomicBool::new(true);
    assert!(matches!(
        read_packed_array_page(&doc, &page, Some(&cancelled)),
        Err(PackedArrayError::Cancelled)
    ));
    doc.overwrite(0, &[5]).unwrap();
    assert!(matches!(
        read_packed_array_page(&doc, &page, None),
        Err(PackedArrayError::Stale)
    ));
    let request = StructuredAnalysisRequest {
        version: 1,
        operation: StructuredAnalysisOperation::ReadPackedArrayPage(page),
    };
    assert!(matches!(
        execute_structured_analysis(&doc, metadata(&doc), &request, None),
        Err(StructuredAnalysisError::PackedArray(
            PackedArrayError::Stale
        ))
    ));
}
