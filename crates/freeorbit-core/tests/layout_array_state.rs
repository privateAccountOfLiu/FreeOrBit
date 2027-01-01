use freeorbit_core::*;
use std::sync::Arc;

const DATA: &[u8] = include_bytes!("../../../examples/layout-array/carry/data.txt");
const DEFINITION: &str = include_str!("../../../examples/layout-array/carry/definition.json");
const TEMPLATE: &str = include_str!("../../../templates/layout-carry-array.json");

fn doc(data: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(data.to_vec())))
}
fn definition() -> LayoutArrayDefinition {
    load_layout_array_definition_json(DEFINITION).unwrap()
}
fn request(index: &LayoutArrayView, start: u64, page_size: usize) -> LayoutArrayReadRequest {
    LayoutArrayReadRequest {
        index_id: index.descriptor().index_id,
        binding: index.descriptor().binding,
        start,
        page_size,
        budget: Default::default(),
    }
}

#[test]
fn cold_tail_resume_and_backwards_seek_restore_both_offset_and_state() {
    let doc = doc(DATA);
    let mut index = LayoutArrayView::open(&doc, &definition()).unwrap();
    let mut req = request(&index, 3, 1);
    req.budget.records = 1;
    for (position, offset) in [(1, 2), (2, 6), (3, 9)] {
        let batch = index.read(&doc, &req, None).unwrap();
        assert_eq!(batch.state, LayoutArrayReadState::Seeking);
        assert_eq!(
            batch.position,
            LayoutArrayPosition {
                index: position,
                offset
            }
        );
        assert!(batch.items.is_empty());
        let wire = serde_json::to_value(&batch).unwrap();
        assert!(wire["position"].get("carry").is_none());
        assert!(wire.get("checkpoints").is_none());
    }
    let tail = index.read(&doc, &req, None).unwrap();
    assert_eq!(tail.state, LayoutArrayReadState::ArrayEnd);
    assert_eq!(tail.position.offset, 11);
    assert_eq!(tail.items[0].field.children[0].value, "G");
    assert_eq!(index.indexed_byte_len(), Some(11));
    let back = request(&index, 1, 1);
    let page = index.read(&doc, &back, None).unwrap();
    assert_eq!(page.records_scanned, 1);
    assert_eq!((page.items[0].offset, page.items[0].size), (2, 4));
    assert_eq!(page.items[0].field.children[0].value, "BCD");
}

#[test]
fn budget_interrupting_reducer_retries_from_the_last_complete_state() {
    let doc = doc(DATA);
    let mut index = LayoutArrayView::open(&doc, &definition()).unwrap();
    let mut req = request(&index, 0, 4);
    req.budget.statements = 11;
    let batch = index.read(&doc, &req, None).unwrap();
    assert_eq!(batch.state, LayoutArrayReadState::BudgetExhausted);
    assert_eq!(batch.statements, 11);
    assert_eq!(
        batch.position,
        LayoutArrayPosition {
            index: 1,
            offset: 2
        }
    );
    assert_eq!(batch.next_start, Some(1));
    let next = request(&index, 1, 3);
    let rest = index.read(&doc, &next, None).unwrap();
    assert_eq!(
        rest.items.iter().map(|item| item.size).collect::<Vec<_>>(),
        [4, 3, 2]
    );
}

#[test]
fn failed_item_or_oversized_state_rolls_back_the_entire_batch() {
    let short = doc(b"A3BCD2");
    let mut index = LayoutArrayView::open(&short, &definition()).unwrap();
    let req = request(&index, 3, 1);
    assert!(matches!(
        index.read(&short, &req, None),
        Err(LayoutArrayError::Item { index: 2, .. })
    ));
    assert_eq!(index.checkpoint_count(), 1);
    assert_eq!(index.checkpoint_state_bytes(), 8);
    let mut def = definition();
    def.source = "layout Row state\nendlayout\nfunction Next state item index\nreturn $state + \"X\"\nendfunction".into();
    def.carry.as_mut().unwrap().initial = ScriptValue::Text {
        value: "X".repeat(MAX_LAYOUT_ARRAY_STATE_BYTES),
    };
    let doc = doc(b"");
    let mut index = LayoutArrayView::open(&doc, &def).unwrap();
    let req = request(&index, 0, 1);
    assert!(matches!(
        index.read(&doc, &req, None),
        Err(LayoutArrayError::Item { index: 0, .. })
    ));
    assert_eq!(index.checkpoint_count(), 1);
    assert_eq!(index.checkpoint_state_bytes(), MAX_LAYOUT_ARRAY_STATE_BYTES);
}

#[test]
fn reducer_calls_are_value_only_even_inside_helpers() {
    let doc = doc(DATA);
    for forbidden in [
        "read_next 1",
        "let n read_u8",
        "let n tell",
        "let n session_length",
        "seek 0",
        "write 0 FF",
        "publish value 1",
        "field x u8",
        "field_layout x Row 1",
        "message nope",
    ] {
        let mut def = definition();
        def.source.push_str(&format!("\nfunction Hidden\n{forbidden}\nreturn 1\nendfunction\nfunction Bad state item index\ncall n Hidden\nreturn $n\nendfunction\n"));
        def.carry.as_mut().unwrap().reducer = "Bad".into();
        let mut index = LayoutArrayView::open(&doc, &def).unwrap();
        let req = request(&index, 0, 1);
        assert!(
            matches!(
                index.read(&doc, &req, None),
                Err(LayoutArrayError::Item { index: 0, .. })
            ),
            "{forbidden}"
        );
        assert_eq!(index.checkpoint_count(), 1);
    }
    assert_eq!(doc.read(0, 11).unwrap(), b"A3BCD2EF1G0");
    assert!(!doc.can_undo());
}

#[test]
fn a_linked_module_cannot_bypass_the_value_only_phase() {
    let doc = doc(DATA);
    let mut def = definition();
    def.source = "import \"state.fobscript\" as S".into();
    def.modules.insert("state.fobscript".into(),
        "layout Row width\nfield_utf8 payload $width\nfield next_ascii u8\nendlayout\nfunction Helper\nread 0 1\nreturn 1\nendfunction\nfunction Next state item index\ncall n Helper\nreturn $n\nendfunction".into());
    def.layout = "S::Row".into();
    def.carry.as_mut().unwrap().reducer = "S::Next".into();
    let mut index = LayoutArrayView::open(&doc, &def).unwrap();
    let req = request(&index, 0, 1);
    assert!(matches!(index.read(&doc,&req,None),
        Err(LayoutArrayError::Item { index:0,error:ScriptError::Module {module,line:6,error} })
        if module == "state.fobscript" && matches!(*error, ScriptError::PermissionDenied {capability:"layout_array_reducer_value_only",..})));
    assert_eq!(index.checkpoint_count(), 1);
}

#[test]
fn exceeding_the_page_budget_does_not_commit_the_candidate_state() {
    let doc = doc(b"ABCDEFGHIJ");
    let mut def = definition();
    def.source = "layout Row state\nfield_utf8 payload $state\nrepeat 100\nfield_bytes z 0\nendrepeat\nendlayout\nfunction Next state item index\nreturn $state + 1\nendfunction".into();
    let mut index = LayoutArrayView::open(&doc, &def).unwrap();
    let req = request(&index, 0, 4);
    let page = index.read(&doc, &req, None).unwrap();
    assert_eq!(page.state, LayoutArrayReadState::BudgetExhausted);
    let next = page.next_start.unwrap();
    assert!(next > 0 && next < 4);
    assert_eq!(page.records_scanned, next as usize);
    let req = request(&index, next, 1);
    let page = index.read(&doc, &req, None).unwrap();
    assert_eq!(page.items[0].size, next + 1);
    assert_eq!(page.items[0].offset, next * (next + 1) / 2);
}

#[test]
fn named_reducers_can_use_composite_state_control_flow_and_pure_helpers() {
    let doc = doc(b"ABCDE");
    let mut def = definition();
    def.source = "import \"state.fobscript\" as S".into();
    def.modules.insert("state.fobscript".into(),
        "layout Row index state suffix\nfield_utf8 text $state.width\nfield_bytes padding $suffix\nendlayout\nfunction Increment n\nreturn $n + 1\nendfunction\nfunction Next state item index\nlet n $state.width\nif_eq $index 0\ncall n Increment $n\nendif\nreturn set($state,\"width\",$n)\nendfunction".into());
    def.layout = "S::Row".into();
    def.arguments = vec![0.into()];
    def.index_argument = true;
    def.count = 2;
    def.carry = Some(LayoutArrayCarry {
        initial: ScriptValue::Record {
            fields: [("width".into(), 1.into())].into(),
        },
        reducer: "S::Next".into(),
    });
    let mut index = LayoutArrayView::open(&doc, &def).unwrap();
    let req = request(&index, 1, 1);
    let page = index.read(&doc, &req, None).unwrap();
    assert_eq!(page.items[0].field.children[0].value, "BC");
    assert_eq!((page.items[0].offset, page.items[0].size), (1, 2));
}

#[test]
fn checkpoint_state_memory_is_bounded_and_evicted_boundaries_replay() {
    let doc = doc(b"");
    let mut def = definition();
    def.count = 40;
    def.source =
        "layout Row state\nendlayout\nfunction Next state item index\nreturn $state\nendfunction"
            .into();
    def.carry.as_mut().unwrap().initial = ScriptValue::Text {
        value: "X".repeat(MAX_LAYOUT_ARRAY_STATE_BYTES),
    };
    let mut index = LayoutArrayView::open(&doc, &def).unwrap();
    for start in 0..def.count {
        let req = request(&index, start, 1);
        assert_eq!(index.read(&doc, &req, None).unwrap().records_scanned, 1);
        assert!(index.checkpoint_state_bytes() <= MAX_LAYOUT_ARRAY_CHECKPOINT_STATE_BYTES);
    }
    assert!(index.checkpoint_count() < 40);
    assert_eq!(index.indexed_byte_len(), Some(0));
    let req = request(&index, 1, 1);
    assert_eq!(index.read(&doc, &req, None).unwrap().records_scanned, 2);
    assert_eq!(index.indexed_byte_len(), Some(0));
}

#[test]
fn template_and_cli_definition_match_without_serializing_checkpoint_authority() {
    let doc = doc(DATA);
    let template = load_template_json(TEMPLATE).unwrap();
    let analysis = parse_document_with_template(&doc, &template, ParseLimits::default());
    assert_eq!(analysis.layout_arrays["records"].definition, definition());
    let mut json: serde_json::Value = serde_json::from_str(DEFINITION).unwrap();
    json["carry"]["checkpoints"] = serde_json::json!([[1, 2]]);
    assert!(load_layout_array_definition_json(&json.to_string()).is_err());
    let mut def = definition();
    def.carry.as_mut().unwrap().reducer = "Next\nwrite 0 FF".into();
    assert!(LayoutArrayView::open(&doc, &def).is_err());
    def.carry.as_mut().unwrap().reducer = "Row".into();
    assert!(LayoutArrayView::open(&doc, &def).is_err());
    def.carry.as_mut().unwrap().reducer = "Next".into();
    def.carry.as_mut().unwrap().initial = ScriptValue::Text {
        value: "X".repeat(MAX_LAYOUT_ARRAY_STATE_BYTES + 1),
    };
    assert!(LayoutArrayView::open(&doc, &def).is_err());
}
