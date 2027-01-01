use freeorbit_core::*;
use std::{collections::BTreeMap, sync::Arc};

const LIB: &str = include_str!("../../../examples/scripts/unions/views.fobscript");
const SOURCE: &str = include_str!("../../../examples/scripts/unions/inspect.fobscript");
const DATA: &[u8] = include_bytes!("../../../examples/scripts/unions/data.txt");

fn document(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}

fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        source: source.into(),
        modules: BTreeMap::new(),
        initial_cursor: 0,
        limits: Default::default(),
    }
}

fn example() -> ScriptRequest {
    let mut req = request(SOURCE);
    req.modules.insert("views.fobscript".into(), LIB.into());
    req
}

fn record(value: &ScriptValue) -> &BTreeMap<String, ScriptValue> {
    let ScriptValue::Record { fields } = value else {
        panic!("expected record")
    };
    fields
}

#[test]
fn namespaced_programmable_views_overlap_and_the_short_last_view_does_not_shrink_extent() {
    let doc = document(DATA);
    let result = execute_script_request(&doc, &example(), None).unwrap();
    assert_eq!(result.cursor, 8);
    let payload = &result.structure[0].children[1];
    assert_eq!(payload.r#type, "union_layout<Wire::Payload>");
    assert_eq!((payload.offset, payload.size), (1, 3));
    assert_eq!(
        payload
            .children
            .iter()
            .map(|f| (f.name.as_str(), f.offset, f.size))
            .collect::<Vec<_>>(),
        [("raw", 1, 3), ("text", 1, 3), ("lead", 1, 1)]
    );
    assert_eq!(result.structure[0].children[2].offset, 4);
    assert_eq!(result.structure[1].offset, 5);
    let value = record(&record(&result.values["first"])["payload"]);
    assert_eq!(
        record(&value["text"])["name"],
        ScriptValue::Text {
            value: "ABC".into()
        }
    );
    assert_eq!(record(&value["lead"])["first"], 65.into());
    assert!(!value.contains_key("width"));
    assert_eq!(result.results[0].name, "label");
    assert!(!doc.can_undo());
}

#[test]
fn nested_unions_keep_high_water_across_rewinds_and_early_returns() {
    let source = "layout Wide\nskip 5\nskip -5\nstruct group\nfield x u8\nreturn\nendstruct\nendlayout\nlayout Short\nfield x u8\nendlayout\nunion_layout Inner\nview wide Wide\nview short Short\nendunion_layout\nunion_layout Outer\nview inner Inner\nview short Short\nendunion_layout\nseek 3\nfield_layout item Outer\nfield after u8";
    let result = execute_script_request(&document(b"0123456789"), &request(source), None).unwrap();
    assert_eq!(result.cursor, 9);
    let root = &result.structure[0];
    assert_eq!((root.offset, root.size), (3, 5));
    assert_eq!((root.children[0].offset, root.children[0].size), (3, 5));
    assert_eq!((root.children[1].offset, root.children[1].size), (3, 1));
    assert_eq!(
        (result.structure[1].offset, result.variables["after"]),
        (8, 56)
    );
}

#[test]
fn zero_byte_views_and_nested_call_scopes_are_independent() {
    let source = "layout Empty arg\nlet arg 99\nendlayout\nlayout Value arg\nfield_bytes x $arg\nendlayout\nunion_layout U n\nview empty Empty $n\nview value Value $n\nendunion_layout\nfield_layout one U 0\nfield_layout two U 1";
    let result = execute_script_request(&document(b"A"), &request(source), None).unwrap();
    assert_eq!(result.cursor, 1);
    assert_eq!(result.structure[0].size, 0);
    assert_eq!(result.structure[1].size, 1);
    assert!(record(&record(&result.values["one"])["empty"]).is_empty());
    assert_eq!(
        record(&record(&result.values["two"])["value"])["x"],
        ScriptValue::Bytes { value: vec![65] }
    );
}

#[test]
fn ordinary_group_rewinds_keep_the_existing_observed_extent() {
    let source = "seek 3\nstruct ordinary\nseek 1\nendstruct";
    let plan = execute_script_request(&document(b"123"), &request(source), None).unwrap();
    assert_eq!(plan.cursor, 1);
    assert_eq!((plan.structure[0].offset, plan.structure[0].size), (1, 2));
}

#[test]
fn union_metadata_rejects_bad_arms_and_never_executes_imported_definitions() {
    for source in [
        "view a L",
        "union_layout U\nendunion_layout",
        "union_layout U\nseek 0\nendunion_layout",
        "union_layout U\nview a L\nview a L\nendunion_layout",
        "layout L\nendlayout\nunion_layout U\nview a L 1\nendunion_layout",
        "function F\nendfunction\nunion_layout U\nview a F\nendunion_layout",
        "union_layout U\nview a Missing\nendlayout",
        "union_layout U\nview a U\nendunion_layout\ncall n U",
        "layout L\nview a L\nendlayout",
    ] {
        assert!(
            matches!(
                execute_script_request(&document(&[]), &request(source), None),
                Err(ScriptError::Syntax { .. })
            ),
            "{source}"
        );
    }
    let mut req = request("import \"views.fobscript\" as Wire");
    req.modules.insert("views.fobscript".into(), LIB.into());
    let plan = execute_script_request(&document(&[]), &req, None).unwrap();
    assert!(plan.structure.is_empty() && plan.values.is_empty());
    assert!(script_imports("union_layout U\nimport \"other.fobscript\"\nendunion_layout").is_err());
}

#[test]
fn cursor_cannot_escape_backward_and_overlap_does_not_discount_io_cost() {
    let invalid = "layout L\nseek 0\nendlayout\nunion_layout U\nview a L\nendunion_layout\nseek 1\nfield_layout u U";
    assert!(matches!(
        execute_script_request(&document(b"A"), &request(invalid), None),
        Err(ScriptError::Syntax { line: 2, .. })
    ));
    let mut req = example();
    let doc = document(DATA);
    req.limits.bytes_accessed = 14;
    execute_script_request(&doc, &req, None).unwrap();
    req.limits.bytes_accessed = 13;
    assert!(execute_script_request(&doc, &req, None).is_err());
    assert!(!doc.can_undo());
}

#[test]
fn json_template_indexes_the_next_record_by_the_union_extent_not_the_sum_of_views() {
    let template =
        load_template_json(include_str!("../../../templates/layout-union-array.json")).unwrap();
    let doc = document(DATA);
    let analysis = parse_document_with_template(&doc, &template, ParseLimits::default());
    let definition = &analysis.layout_arrays["records"].definition;
    let mut index = LayoutArrayView::open(&doc, definition).unwrap();
    let desc = index.descriptor().clone();
    let page = index
        .read(
            &doc,
            &LayoutArrayReadRequest {
                index_id: desc.index_id,
                binding: desc.binding,
                start: 1,
                page_size: 1,
                budget: Default::default(),
            },
            None,
        )
        .unwrap();
    assert_eq!(page.state, LayoutArrayReadState::ArrayEnd);
    assert_eq!(page.position.offset, 8);
    assert_eq!(page.bytes_read, 14);
    let item = &page.items[0];
    assert_eq!((item.index, item.offset, item.size), (1, 5, 3));
    let payload = &item.field.children[1];
    assert!(
        payload
            .children
            .iter()
            .all(|view| view.offset == 6 && view.size == 1)
    );
    assert_eq!(payload.children[1].children[0].value, "Z");
    assert!(
        payload.children[1].children[0]
            .path
            .starts_with("items[1].payload")
    );
    assert!(!doc.can_undo());
}

fn session(doc: &Document) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "union fixture".into(),
        source_generation: doc.source_generation(),
    }
}

#[test]
fn debugger_enters_views_at_the_same_origin_with_the_prior_view_visible() {
    let doc = document(DATA);
    let req = example();
    let environment = ScriptEnvironment::capture(&doc, session(&doc), ScriptPermissions::READ_ONLY);
    let mut checked = false;
    let result = debug_script_with_progress_in_environment(
        &doc,
        &req,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                if state
                    .frames
                    .last()
                    .is_some_and(|frame| frame.name == "Wire::Text")
                    && state.cursor == 1
                {
                    assert_eq!(state.source.as_deref(), Some("views.fobscript"));
                    assert_eq!(state.namespace, "Wire");
                    assert_eq!(state.evaluate_watch("$width").unwrap(), 3);
                    let union = &state.structure[0].children[1];
                    assert_eq!((union.offset, union.size), (1, 3));
                    assert_eq!(union.children[0].name, "raw");
                    assert_eq!(union.children[1].offset, 1);
                    checked = true;
                }
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert!(checked);
    assert_eq!(result.cursor, 8);
}

#[test]
fn structured_transport_preserves_union_ranges_and_existing_permissions() {
    let doc = document(DATA);
    let wire = |request: ScriptRequest| {
        load_structured_analysis_request_json(
            &serde_json::json!({"version":1,"operation":{"kind":"run_script","request":request}})
                .to_string(),
        )
        .unwrap()
    };
    let output = execute_structured_analysis(&doc, session(&doc), &wire(example()), None).unwrap();
    let StructuredAnalysisResult::Script(plan) = &output else {
        panic!("script result")
    };
    assert_eq!(plan.structure[0].children[1].size, 3);
    assert!(plan.edits.is_empty());
    assert_eq!(
        serde_json::from_str::<StructuredAnalysisResult>(&serde_json::to_string(&output).unwrap())
            .unwrap(),
        output
    );
    let dirty = request(
        "layout L\nwrite 0 FF\nendlayout\nunion_layout U\nview a L\nendunion_layout\nfield_layout root U",
    );
    assert!(matches!(
        execute_structured_analysis(&doc, session(&doc), &wire(dirty), None),
        Err(StructuredAnalysisError::Script(
            ScriptError::PermissionDenied {
                capability: "edit_overlay",
                ..
            }
        ))
    ));
    assert_eq!(doc.read(0, 8).unwrap(), b"3ABC!1Z!");
    assert!(!doc.can_undo());
}
