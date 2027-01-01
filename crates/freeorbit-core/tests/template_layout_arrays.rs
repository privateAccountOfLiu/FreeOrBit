use freeorbit_core::*;
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

const TEMPLATE: &str = include_str!("../../../templates/layout-record-array.json");
const DATA: &[u8] = include_bytes!("../../../examples/layout-array/data.txt");

fn parse(
    view: &dyn ByteView,
    value: Value,
    limits: ParseLimits,
) -> Result<StructureAnalysis, TemplateError> {
    parse_document_with_template_request(
        view,
        &TemplateParseRequest {
            template: serde_json::from_value(value).unwrap(),
            limits,
        },
    )
}
struct NoRead {
    id: SourceId,
    reads: AtomicUsize,
}
impl ByteView for NoRead {
    fn len(&self) -> u64 {
        24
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
    fn read_into(&self, _: u64, _: &mut [u8]) -> Result<usize, DocumentError> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        panic!("a declaration must not read record bytes")
    }
}

#[test]
fn variable_declaration_is_metadata_only_even_for_u64_max_count() {
    let mut template: Value = serde_json::from_str(TEMPLATE).unwrap();
    template["fields"][0]["kind"]["count"] = json!(u64::MAX);
    let compiled = load_template_json(&template.to_string()).unwrap();
    assert_eq!(compiled.span(), 0);
    let view = NoRead {
        id: SourceId::new(),
        reads: AtomicUsize::new(0),
    };
    let analysis = parse(
        &view,
        template,
        ParseLimits {
            max_nodes: 1,
            max_total_read: 0,
            max_repeat: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(view.reads.load(Ordering::Relaxed), 0);
    assert_eq!(analysis.status, FieldStatus::Complete);
    assert_eq!(analysis.fields.len(), 1);
    assert_eq!(analysis.fields[0].size, 0);
    assert!(analysis.fields[0].value.contains("extent unknown"));
    assert!(analysis.fields[0].children.is_empty());
    assert!(analysis.paged_arrays.is_empty());
    assert_eq!(analysis.layout_arrays["records"].definition.count, u64::MAX);
}

#[test]
fn external_template_definition_reuses_the_exact_layout_index() {
    let document = Document::new(Arc::new(MemorySource::new(DATA.to_vec())));
    let analysis = parse(
        &document,
        serde_json::from_str(TEMPLATE).unwrap(),
        Default::default(),
    )
    .unwrap();
    let declaration = &analysis.layout_arrays["records"];
    assert!(declaration.binding.is_current(&document));
    let mut index = LayoutArrayView::open(&document, &declaration.definition).unwrap();
    let page = index
        .read(
            &document,
            &LayoutArrayReadRequest {
                index_id: index.descriptor().index_id,
                binding: declaration.binding,
                start: 6,
                page_size: 16,
                budget: Default::default(),
            },
            None,
        )
        .unwrap();
    assert_eq!(
        page.items
            .iter()
            .map(|item| (item.index, item.offset, item.size))
            .collect::<Vec<_>>(),
        [(6, 16, 3), (7, 19, 5)]
    );
    assert_eq!(index.indexed_byte_len(), Some(24));
    assert!(!document.can_undo());
}

#[test]
fn count_source_and_pointer_are_resolved_before_deferred_record_reads() {
    let mut template: Value = serde_json::from_str(TEMPLATE).unwrap();
    template["fields"][0]["at"] = json!(2);
    template["fields"][0]["at_from"] = json!({"at":0,"dtype":"u8","base":"document"});
    template["fields"][0]["kind"]["count_from"] = json!({"at":1,"dtype":"u8"});
    let document = Document::new(Arc::new(MemorySource::new(
        [&[2, 8, 0, 0][..], DATA].concat(),
    )));
    let analysis = parse(&document, template, Default::default()).unwrap();
    assert_eq!(analysis.layout_arrays["records"].definition.offset, 4);
    assert_eq!(analysis.layout_arrays["records"].definition.count, 8);
}

#[test]
fn unknown_extent_cannot_silently_advance_nested_cursors_or_reserve_parent_ranges() {
    for kind in ["sequence", "struct"] {
        let mut template: Value = serde_json::from_str(TEMPLATE).unwrap();
        let field = template["fields"][0].clone();
        template["fields"] =
            json!([{"id":"parent","name":"Parent","at":0,"kind":{"type":kind,"fields":[field]}}]);
        let document = Document::new(Arc::new(MemorySource::new(DATA.to_vec())));
        let parsed = parse(&document, template, Default::default()).unwrap();
        assert_eq!(parsed.status, FieldStatus::Deferred);
        assert_eq!(parsed.fields[0].size, 0);
        assert_eq!(parsed.fields[0].children[0].status, FieldStatus::Deferred);
        assert!(parsed.layout_arrays["parent.records"].deferred);
    }
}

#[test]
fn invalid_code_and_unknown_definition_authority_are_rejected_before_io() {
    let original: Value = serde_json::from_str(TEMPLATE).unwrap();
    for modification in 0..4 {
        let mut template = original.clone();
        let program = &mut template["fields"][0]["kind"]["program"];
        match modification {
            0 => program["source"] = json!("seek 0\nlayout Entry\nendlayout"),
            1 => program["layout"] = json!("Missing"),
            2 => program["checkpoints"] = json!([[0, 0]]),
            _ => program["source"] = json!(" ".repeat(65537)),
        }
        assert!(load_template_json(&template.to_string()).is_err());
    }
}

#[test]
fn invalid_counts_offsets_and_result_budget_leave_no_orphan_declarations() {
    let document = Document::new(Arc::new(MemorySource::new(DATA.to_vec())));
    let mut template: Value = serde_json::from_str(TEMPLATE).unwrap();
    template["fields"][0]["at"] = json!(100);
    let analysis = parse(&document, template, Default::default()).unwrap();
    assert!(analysis.layout_arrays.is_empty());
    assert_eq!(analysis.fields[0].status, FieldStatus::Invalid);
    let analysis = parse(
        &document,
        serde_json::from_str(TEMPLATE).unwrap(),
        ParseLimits {
            max_nodes: 0,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(analysis.layout_arrays.is_empty());
}
