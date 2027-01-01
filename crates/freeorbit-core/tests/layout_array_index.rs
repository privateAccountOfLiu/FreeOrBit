use freeorbit_core::*;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
};

const ROW: &str = "layout Row\nfield length u8\nfield_utf8 text $length\nendlayout";
fn definition(source: &str, count: u64) -> LayoutArrayDefinition {
    LayoutArrayDefinition {
        source: source.into(),
        modules: BTreeMap::new(),
        layout: "Row".into(),
        arguments: vec![],
        index_argument: false,
        carry: None,
        offset: 0,
        count,
        byte_len: None,
    }
}
fn request(index: &LayoutArrayView, start: u64, size: usize) -> LayoutArrayReadRequest {
    LayoutArrayReadRequest {
        index_id: index.descriptor().index_id,
        binding: index.descriptor().binding,
        start,
        page_size: size,
        budget: Default::default(),
    }
}
fn document(data: Vec<u8>) -> Document {
    Document::new(Arc::new(MemorySource::new(data)))
}
fn bytes(count: usize) -> Vec<u8> {
    (0..count)
        .flat_map(|index| {
            let mut row = vec![(index % 4) as u8];
            row.extend(std::iter::repeat_n(b'A' + (index % 26) as u8, index % 4));
            row
        })
        .collect()
}
struct Probe {
    data: Vec<u8>,
    id: SourceId,
    reads: AtomicUsize,
    generation: AtomicU64,
    hole: bool,
    short: bool,
    refresh: bool,
    cancel: Option<Arc<AtomicBool>>,
}
impl Probe {
    fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            id: SourceId::new(),
            reads: AtomicUsize::new(0),
            generation: AtomicU64::new(0),
            hole: false,
            short: false,
            refresh: false,
            cancel: None,
        }
    }
}
impl ByteView for Probe {
    fn len(&self) -> u64 {
        self.data.len() as u64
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
    fn read_into(&self, _: u64, _: &mut [u8]) -> Result<usize, DocumentError> {
        panic!("record decoder must check availability")
    }
    fn read_with_availability(
        &self,
        at: u64,
        size: usize,
    ) -> Result<(Vec<u8>, Vec<bool>), DocumentError> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let start = usize::try_from(at).map_err(|_| DocumentError::OutOfBounds)?;
        let size = size
            .min(self.data.len().saturating_sub(start))
            .saturating_sub(usize::from(self.short));
        let data = self
            .data
            .get(start..start + size)
            .ok_or(DocumentError::OutOfBounds)?
            .to_vec();
        if self.refresh {
            self.generation.fetch_add(1, Ordering::Relaxed);
        }
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
        Ok((data, vec![!self.hole; size]))
    }
}

#[test]
fn variable_records_have_exact_ranges_values_and_original_indexes() {
    let doc = document(bytes(10));
    let mut index = LayoutArrayView::open(&doc, &definition(ROW, 10)).unwrap();
    assert_eq!(index.indexed_byte_len(), None);
    let result = index.read(&doc, &request(&index, 3, 2), None).unwrap();
    assert_eq!(result.state, LayoutArrayReadState::PageFull);
    assert_eq!(
        result
            .items
            .iter()
            .map(|item| (item.index, item.offset, item.size))
            .collect::<Vec<_>>(),
        [(3, 6, 4), (4, 10, 1)]
    );
    assert_eq!(result.items[0].field.path, "items[3]");
    assert!(
        result.items[0].field.children[1]
            .path
            .starts_with("items[3].text[")
    );
    assert_eq!(result.items[0].field.children[1].offset, 7);
    let ordinary = execute_script_request(
        &doc,
        &ScriptRequest {
            source: format!("{ROW}\nfield_layout row Row"),
            modules: BTreeMap::new(),
            initial_cursor: 6,
            limits: Default::default(),
        },
        None,
    )
    .unwrap();
    assert_eq!(result.items[0].value, ordinary.values["row"]);
    fn readonly(field: &StructureField) {
        assert!(field.dtype.is_none() && field.display.is_none() && field.bit_slice.is_none());
        for child in &field.children {
            readonly(child);
        }
    }
    readonly(&result.items[0].field);
    assert!(!doc.can_undo());
}

#[test]
fn seeking_yields_progress_and_reuses_verified_boundaries() {
    let probe = Probe::new(bytes(20));
    let mut index = LayoutArrayView::open(&probe, &definition(ROW, 20)).unwrap();
    assert_eq!(probe.reads.load(Ordering::Relaxed), 0);
    let mut req = request(&index, 5, 2);
    req.budget.records = 2;
    for boundary in [2, 4] {
        let result = index.read(&probe, &req, None).unwrap();
        assert_eq!(result.state, LayoutArrayReadState::Seeking);
        assert_eq!(result.position.index, boundary);
        assert!(result.items.is_empty() && result.next_start.is_none());
    }
    let partial = index.read(&probe, &req, None).unwrap();
    assert_eq!(partial.state, LayoutArrayReadState::BudgetExhausted);
    assert_eq!(partial.items[0].index, 5);
    assert_eq!(partial.next_start, Some(6));
    let repeated = index.read(&probe, &request(&index, 5, 1), None).unwrap();
    assert_eq!(
        repeated.records_scanned, 1,
        "a requested page start is also a checkpoint"
    );
    assert_eq!(repeated.items[0], partial.items[0]);
}

#[test]
fn reaching_the_target_on_the_last_scan_record_still_has_a_resumable_seeking_state() {
    let doc = document(bytes(3));
    let mut index = LayoutArrayView::open(&doc, &definition(ROW, 3)).unwrap();
    let mut req = request(&index, 1, 1);
    req.budget.records = 1;
    let first = index.read(&doc, &req, None).unwrap();
    assert_eq!(first.state, LayoutArrayReadState::Seeking);
    assert_eq!(first.position.index, 1);
    let next = index.read(&doc, &req, None).unwrap();
    assert_eq!(next.state, LayoutArrayReadState::PageFull);
    assert_eq!(next.items[0].index, 1);
    assert_eq!(next.records_scanned, 1);
}

#[test]
fn known_end_requires_real_indexing_and_cached_tail_reads_only_its_records() {
    let data = bytes(130);
    let doc = document(data.clone());
    let mut index = LayoutArrayView::open(&doc, &definition(ROW, 130)).unwrap();
    let mut req = request(&index, 130, 1);
    req.budget.records = 256;
    let end = index.read(&doc, &req, None).unwrap();
    assert_eq!(end.state, LayoutArrayReadState::ArrayEnd);
    assert!(end.items.is_empty());
    assert_eq!(index.indexed_byte_len(), Some(data.len() as u64));
    let tail = index.read(&doc, &request(&index, 128, 8), None).unwrap();
    assert_eq!(tail.items.len(), 2);
    assert_eq!(tail.records_scanned, 2);
    assert_eq!(tail.state, LayoutArrayReadState::ArrayEnd);
    assert_eq!(tail.next_start, None);
}

#[test]
fn a_byte_budget_interrupted_record_is_retried_from_its_start_not_partial_cursor() {
    let doc = document(vec![1, b'A', 3, b'B', b'C', b'D']);
    let mut index = LayoutArrayView::open(&doc, &definition(ROW, 2)).unwrap();
    let mut req = request(&index, 0, 2);
    req.budget.bytes_read = 3;
    let first = index.read(&doc, &req, None).unwrap();
    assert_eq!(
        (first.items.len(), first.position.offset, first.bytes_read),
        (1, 2, 3)
    );
    assert_eq!(first.next_start, Some(1));
    req.start = 1;
    let checkpoints = index.checkpoint_count();
    assert!(
        index.read(&doc, &req, None).is_err(),
        "one record cannot fit this fresh budget"
    );
    assert_eq!(index.checkpoint_count(), checkpoints);
    let retry = index.read(&doc, &request(&index, 1, 2), None).unwrap();
    assert_eq!((retry.items[0].offset, retry.items[0].size), (2, 4));
}

#[test]
fn node_and_serialized_page_limits_return_explicit_partial_pages() {
    let doc = document(bytes(200));
    let mut index = LayoutArrayView::open(&doc, &definition(ROW, 200)).unwrap();
    let mut req = request(&index, 0, 128);
    req.budget.records = 256;
    let result = index.read(&doc, &req, None).unwrap();
    assert_eq!(result.state, LayoutArrayReadState::BudgetExhausted);
    assert!(!result.items.is_empty() && result.items.len() < 128);
    assert!(serde_json::to_vec(&result).unwrap().len() <= MAX_LAYOUT_ARRAY_PAGE_BYTES);
    fn nodes(field: &StructureField) -> usize {
        1 + field.children.iter().map(nodes).sum::<usize>()
    }
    assert!(
        result
            .items
            .iter()
            .map(|item| nodes(&item.field))
            .sum::<usize>()
            <= MAX_LAYOUT_ARRAY_PAGE_NODES
    );
    let start = result.next_start.unwrap();
    let next = index.read(&doc, &request(&index, start, 1), None).unwrap();
    assert_eq!(next.records_scanned, 1);
    assert_eq!(next.items[0].index, start);
}

#[test]
fn cancellation_refresh_sparse_holes_and_short_reads_publish_no_checkpoint() {
    for mode in 0..4 {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut probe = Probe::new(vec![1, 2, 3, 4]);
        probe.hole = mode == 0;
        probe.short = mode == 1;
        probe.refresh = mode == 2;
        if mode == 3 {
            probe.cancel = Some(cancel.clone());
        }
        let mut index = LayoutArrayView::open(
            &probe,
            &definition("layout Row\nfield x u16le\nendlayout", 2),
        )
        .unwrap();
        let result = index.read(&probe, &request(&index, 0, 2), Some(&cancel));
        assert!(result.is_err());
        if mode == 2 {
            assert!(matches!(result, Err(LayoutArrayError::Stale)));
        }
        if mode == 3 {
            assert!(matches!(result, Err(LayoutArrayError::Cancelled)));
        }
        assert_eq!(index.checkpoint_count(), 1);
        assert_eq!(index.indexed_byte_len(), None);
    }
}

#[test]
fn document_edits_same_revision_replacement_and_forged_bindings_are_rejected() {
    let source = Arc::new(MemorySource::new(bytes(4)));
    let mut doc = Document::new(source.clone());
    let mut index = LayoutArrayView::open(&doc, &definition(ROW, 4)).unwrap();
    let mut req = request(&index, 0, 2);
    req.binding.source_id += 1;
    assert!(matches!(
        index.read(&doc, &req, None),
        Err(LayoutArrayError::Stale)
    ));
    req.binding = index.descriptor().binding;
    let other = Document::new(source);
    assert_eq!(doc.source_id(), other.source_id());
    assert!(matches!(
        index.read(&other, &req, None),
        Err(LayoutArrayError::Stale)
    ));
    doc.overwrite(0, &[1]).unwrap();
    assert!(matches!(
        index.read(&doc, &req, None),
        Err(LayoutArrayError::Stale)
    ));
}

#[test]
fn empty_arrays_and_empty_layouts_need_no_backend_reads() {
    let probe = Probe::new(vec![]);
    let mut empty = LayoutArrayView::open(&probe, &definition("layout Row\nendlayout", 0)).unwrap();
    assert_eq!(
        empty
            .read(&probe, &request(&empty, 0, 1), None)
            .unwrap()
            .state,
        LayoutArrayReadState::ArrayEnd
    );
    let mut many =
        LayoutArrayView::open(&probe, &definition("layout Row\nendlayout", u64::MAX)).unwrap();
    let mut req = request(&many, u64::MAX, 1);
    req.budget.records = 1;
    req.budget.bytes_read = 0;
    let result = many.read(&probe, &req, None).unwrap();
    assert_eq!(result.state, LayoutArrayReadState::Seeking);
    assert_eq!(
        result.position,
        LayoutArrayPosition {
            index: 1,
            offset: 0
        }
    );
    assert_eq!(probe.reads.load(Ordering::Relaxed), 0);
    assert_eq!(
        serde_json::from_str::<LayoutArrayReadRequest>(&serde_json::to_string(&req).unwrap())
            .unwrap()
            .start,
        u64::MAX
    );
}

#[test]
fn checkpoint_storage_is_bounded_and_keeps_the_origin_and_known_end() {
    let doc = document(vec![0; 300]);
    let mut index =
        LayoutArrayView::open(&doc, &definition("layout Row\nfield x u8\nendlayout", 300)).unwrap();
    for start in 0..300 {
        let result = index.read(&doc, &request(&index, start, 1), None).unwrap();
        assert_eq!(result.records_scanned, 1);
        assert!(index.checkpoint_count() <= MAX_LAYOUT_ARRAY_CHECKPOINTS);
    }
    assert_eq!(index.indexed_byte_len(), Some(300));
    assert_eq!(
        index
            .read(&doc, &request(&index, 0, 1), None)
            .unwrap()
            .items[0]
            .offset,
        0
    );
    assert_eq!(index.indexed_byte_len(), Some(300));
}

#[test]
fn declaration_only_arity_and_json_guards_fail_without_byte_access() {
    let probe = Probe::new(vec![0; 32]);
    for source in [
        "layout Row\nendlayout\nseek 0",
        "function Row\nreturn 0\nendfunction",
        "layout Other\nendlayout",
        "layout Row argument\nendlayout",
    ] {
        assert!(
            LayoutArrayView::open(&probe, &definition(source, 0)).is_err(),
            "{source}"
        );
    }
    let mut def = definition(ROW, 0);
    def.layout = "Row\nwrite_u8 0 7".into();
    assert!(LayoutArrayView::open(&probe, &def).is_err());
    assert!(
        load_layout_array_definition_json(&" ".repeat(MAX_LAYOUT_ARRAY_DEFINITION_JSON_BYTES + 1))
            .is_err()
    );
    let json = serde_json::to_string(&definition(ROW, 0)).unwrap();
    assert!(
        load_layout_array_definition_json(&json.replacen('{', "{\"checkpoints\":[],", 1)).is_err()
    );
    let index = LayoutArrayView::open(&probe, &definition(ROW, 0)).unwrap();
    let json = serde_json::to_string(&request(&index, 0, 1)).unwrap();
    assert!(
        serde_json::from_str::<LayoutArrayReadRequest>(&json.replacen(
            '{',
            "{\"resume_offset\":7,",
            1
        ))
        .is_err()
    );
    assert_eq!(probe.reads.load(Ordering::Relaxed), 0);
}

#[test]
fn read_capability_gate_and_layout_bodies_cannot_obtain_write_or_metadata_authority() {
    let doc = document(vec![1, 2, 3, 4]);
    for (command, capability) in [
        ("write_u8 0 7", "edit_overlay"),
        ("session", "inspect_session"),
        ("region_count", "inspect_regions"),
    ] {
        let mut index = LayoutArrayView::open(
            &doc,
            &definition(&format!("layout Row\n{command}\nendlayout"), 1),
        )
        .unwrap();
        assert!(
            matches!(index.read(&doc, &request(&index, 0, 1), None),Err(LayoutArrayError::Item {
            error:ScriptError::PermissionDenied {capability:denied,..},..
        }) if denied==capability)
        );
        assert_eq!(index.checkpoint_count(), 1);
    }
    let mut index = LayoutArrayView::open(&doc, &definition(ROW, 1)).unwrap();
    let req = request(&index, 0, 1);
    let session = SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::empty(),
        display_name: String::new(),
        source_generation: 0,
    };
    assert!(matches!(
        execute_layout_array_read(&doc, &session, &mut index, &req, None),
        Err(LayoutArrayError::ReadDenied)
    ));
    assert_eq!(doc.read(0, 4).unwrap(), [1, 2, 3, 4]);
    assert!(!doc.can_undo());
}

#[test]
fn backwards_reads_or_final_cursors_are_not_valid_sequential_record_boundaries() {
    let doc = document(vec![1, 2]);
    for body in ["field x u8\nseek 0", "seek 0\nfield x u8"] {
        let mut index = LayoutArrayView::open(
            &doc,
            &definition(&format!("layout Row\n{body}\nendlayout"), 2),
        )
        .unwrap();
        assert!(index.read(&doc, &request(&index, 0, 2), None).is_err());
        assert_eq!(index.checkpoint_count(), 1);
    }
}

#[test]
fn modules_parameters_and_typed_arguments_reuse_the_existing_programmable_layout_engine() {
    let doc = document(b"\x03One\x01\x64\x00\x03Two\x00".to_vec());
    let mut def = definition("import \"records.fobscript\" as Wire", 2);
    def.modules.insert(
        "records.fobscript".into(),
        include_str!("../../../examples/scripts/layouts/lib/records.fobscript").into(),
    );
    def.layout = "Wire::Entry".into();
    def.arguments = vec![2.into()];
    let mut index = LayoutArrayView::open(&doc, &def).unwrap();
    let result = index.read(&doc, &request(&index, 0, 2), None).unwrap();
    assert_eq!(
        result
            .items
            .iter()
            .map(|item| (item.offset, item.size))
            .collect::<Vec<_>>(),
        [(0, 7), (7, 5)]
    );
    assert_eq!(result.items[0].field.r#type, "Wire::Entry");
    let mut def = definition(
        "layout Row i label\nfield x u8\nif_eq $i 1\nfield y u8\nendif\nendlayout",
        2,
    );
    def.index_argument = true;
    def.arguments = vec![ScriptValue::Text {
        value: "\"\nwrite_u8 0 7".into(),
    }];
    let doc = document(vec![1, 2, 3]);
    let mut index = LayoutArrayView::open(&doc, &def).unwrap();
    let result = index.read(&doc, &request(&index, 0, 2), None).unwrap();
    assert_eq!(
        result
            .items
            .iter()
            .map(|item| item.size)
            .collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(!doc.can_undo());
}

#[test]
fn external_ascii_example_reaches_the_tail_through_bounded_real_checkpoints() {
    let def = load_layout_array_definition_json(include_str!(
        "../../../examples/layout-array/definition.json"
    ))
    .unwrap();
    let doc = document(include_bytes!("../../../examples/layout-array/data.txt").to_vec());
    let mut index = LayoutArrayView::open(&doc, &def).unwrap();
    let mut req = request(&index, 6, 2);
    req.budget.records = 2;
    for boundary in [2, 4, 6] {
        let progress = index.read(&doc, &req, None).unwrap();
        assert_eq!(progress.state, LayoutArrayReadState::Seeking);
        assert_eq!(progress.position.index, boundary);
    }
    let tail = index.read(&doc, &req, None).unwrap();
    assert_eq!(
        tail.items
            .iter()
            .map(|item| (item.index, item.offset, item.size))
            .collect::<Vec<_>>(),
        [(6, 16, 3), (7, 19, 5)]
    );
    assert_eq!(tail.bytes_read, 8);
    assert_eq!(index.indexed_byte_len(), Some(24));
}

#[test]
fn statement_work_is_cumulative_and_an_insufficient_fresh_budget_is_an_error() {
    let probe = Probe::new(vec![0; 8]);
    let mut index =
        LayoutArrayView::open(&probe, &definition("layout Row\nfield x u8\nendlayout", 8)).unwrap();
    let mut req = request(&index, 0, 8);
    req.budget.statements = 5;
    let partial = index.read(&probe, &req, None).unwrap();
    assert_eq!(partial.state, LayoutArrayReadState::BudgetExhausted);
    assert_eq!(partial.statements, 5);
    assert_eq!(partial.items.len(), 1);
    assert_eq!(partial.position.index, 1);
    req.start = 1;
    req.budget.statements = 2;
    assert!(matches!(
        index.read(&probe, &req, None),
        Err(LayoutArrayError::Item {
            error: ScriptError::StatementLimit { limit: 2 },
            ..
        })
    ));
    let restored = index.read(&probe, &request(&index, 1, 1), None).unwrap();
    assert_eq!(restored.items[0].offset, 1);
}

#[test]
fn absolute_alignment_and_offsets_above_floating_point_precision_remain_exact() {
    struct Huge(SourceId);
    impl ByteView for Huge {
        fn len(&self) -> u64 {
            u64::MAX
        }
        fn revision(&self) -> u64 {
            0
        }
        fn source_id(&self) -> SourceId {
            self.0
        }
        fn source_generation(&self) -> u64 {
            0
        }
        fn read_into(&self, _: u64, _: &mut [u8]) -> Result<usize, DocumentError> {
            panic!("alignment must not read bytes")
        }
    }
    let view = Huge(SourceId::new());
    let mut def = definition("layout Row\nalign 8\nendlayout", 2);
    def.offset = (1u64 << 60) + 3;
    let mut index = LayoutArrayView::open(&view, &def).unwrap();
    let result = index.read(&view, &request(&index, 0, 2), None).unwrap();
    assert_eq!(
        (result.items[0].offset, result.items[0].size),
        (def.offset, 5)
    );
    assert_eq!(
        (result.items[1].offset, result.items[1].size),
        (def.offset + 5, 0)
    );
    assert_eq!(result.bytes_read, 0);
    let decoded: LayoutArrayRead =
        serde_json::from_str(&serde_json::to_string(&result).unwrap()).unwrap();
    assert_eq!(decoded, result);
    def.source = "layout Row\nskip 1\nendlayout".into();
    def.offset = u64::MAX;
    let mut overflowing = LayoutArrayView::open(&view, &def).unwrap();
    assert!(
        overflowing
            .read(&view, &request(&overflowing, 0, 1), None)
            .is_err()
    );
    assert_eq!(overflowing.checkpoint_count(), 1);
}

#[test]
fn module_failures_keep_the_original_file_and_line_not_the_generated_invocation() {
    let doc = document(vec![1]);
    let mut def = definition("import \"lib.fobscript\" as W", 1);
    def.layout = "W::Row".into();
    def.modules.insert(
        "lib.fobscript".into(),
        "layout Row\nfield x u16le\nendlayout".into(),
    );
    let mut index = LayoutArrayView::open(&doc, &def).unwrap();
    assert!(
        matches!(index.read(&doc,&request(&index,0,1),None),Err(LayoutArrayError::Item {
        index:0,error:ScriptError::Module {module,line:2,..}
    }) if module=="lib.fobscript")
    );
}

#[test]
fn source_and_arguments_are_frozen_at_open_and_requests_cannot_import_positions() {
    let probe = Probe::new(bytes(4));
    let mut def = definition(
        "layout Row length\nfield_bytes payload $length\nendlayout",
        4,
    );
    def.arguments = vec![1.into()];
    let mut index = LayoutArrayView::open(&probe, &def).unwrap();
    def.source = "layout Row\nwrite_u8 0 7\nendlayout".into();
    def.count = u64::MAX;
    def.offset = u64::MAX;
    def.arguments[0] = 3.into();
    let result = index.read(&probe, &request(&index, 0, 2), None).unwrap();
    assert_eq!(result.array.count, 4);
    assert_eq!(result.items.len(), 2);
    assert!(result.items.iter().all(|item| item.size == 1));
    let checkpoints = index.checkpoint_count();
    for (start, size) in [(5, 1), (0, 0), (0, 129)] {
        assert!(
            index
                .read(&probe, &request(&index, start, size), None)
                .is_err()
        );
        assert_eq!(index.checkpoint_count(), checkpoints);
    }
}

#[test]
fn replacing_even_an_identical_layout_index_rejects_old_requests_before_io() {
    let probe = Probe::new(bytes(2));
    let old = LayoutArrayView::open(&probe, &definition(ROW, 2)).unwrap();
    let mut replacement = LayoutArrayView::open(&probe, &definition(ROW, 2)).unwrap();
    assert_eq!(old.descriptor().binding, replacement.descriptor().binding);
    let req = request(&old, 0, 1);
    assert!(matches!(
        replacement.read(&probe, &req, None),
        Err(LayoutArrayError::TargetChanged)
    ));
    assert_eq!(probe.reads.load(Ordering::Relaxed), 0);
    let current = request(&replacement, 0, 1);
    assert_eq!(
        replacement
            .read(&probe, &current, None)
            .unwrap()
            .items
            .len(),
        1
    );
}
