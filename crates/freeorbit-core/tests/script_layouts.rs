use freeorbit_core::*;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const LIBRARY: &str = include_str!("../../../examples/scripts/layouts/lib/records.fobscript");
const EXAMPLE: &str = include_str!("../../../examples/scripts/layouts/record-inspector.fobscript");
const FIXTURE: &[u8] = b"\x02\x03One\x01\x64\x00\x03Two\x00";
fn doc(bytes: &[u8]) -> Document {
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
    let mut req = request(EXAMPLE);
    req.modules
        .insert("lib/records.fobscript".into(), LIBRARY.into());
    req
}
fn metadata(doc: &Document) -> SessionMetadata {
    SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "layout.bin".into(),
        source_generation: doc.source_generation(),
    }
}
fn env(doc: &Document, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(doc, metadata(doc), permissions)
}
fn record(value: &ScriptValue) -> &BTreeMap<String, ScriptValue> {
    let ScriptValue::Record { fields } = value else {
        panic!("record expected: {value:?}")
    };
    fields
}
fn array(value: &ScriptValue) -> &[ScriptValue] {
    let ScriptValue::Array { values } = value else {
        panic!("array expected: {value:?}")
    };
    values
}

#[test]
fn external_parameterized_layouts_parse_differently_sized_entries_and_owned_values() {
    let doc = doc(FIXTURE);
    let result = execute_script_request(&doc, &example(), None).unwrap();
    assert_eq!(result.cursor, 13);
    assert_eq!(result.structure[0].r#type, "Wire::Packet");
    let root = &result.structure[0];
    assert_eq!((root.offset, root.size), (0, 13));
    let rows = &root.children[1];
    assert_eq!(rows.r#type, "array");
    assert_eq!((rows.offset, rows.size), (1, 12));
    assert_eq!((rows.children[0].offset, rows.children[0].size), (1, 7));
    assert_eq!((rows.children[1].offset, rows.children[1].size), (8, 5));
    let packet = record(&result.values["packet"]);
    assert_eq!(
        packet.keys().map(String::as_str).collect::<Vec<_>>(),
        ["count", "entries"]
    );
    let entries = array(&packet["entries"]);
    assert_eq!(record(&entries[0])["code"], 100.into());
    assert!(!record(&entries[0]).contains_key("scratch"));
    assert!(!record(&entries[1]).contains_key("code"));
    assert_eq!(
        record(&entries[1])["name"],
        ScriptValue::Text {
            value: "Two".into()
        }
    );
    assert_eq!(result.values.len(), 1);
    assert!(result.types.is_empty());
    assert!(!doc.can_undo());
}

#[test]
fn arrays_keep_their_shape_for_zero_one_and_multiple_variable_records() {
    for count in 0..=3 {
        let mut bytes = vec![count];
        for index in 0..count {
            bytes.extend_from_slice(&[1, b'A' + index]);
        }
        let doc = doc(&bytes);
        let mut req = example();
        req.source =
            "import \"lib/records.fobscript\" as W\nfield_layout packet W::Packet 1".into();
        let result = execute_script_request(&doc, &req, None).unwrap();
        assert_eq!(
            array(&record(&result.values["packet"])["entries"]).len(),
            count as usize
        );
        assert_eq!(result.cursor, bytes.len() as u64);
    }
}

#[test]
fn repeated_record_members_collect_all_observations_without_flattening_array_values() {
    let source = "layout Repeated\nrepeat 3 index\nfield_array pair u8 2\nendrepeat\nendlayout\nfield_layout result Repeated";
    let result = execute_script_request(&doc(&[1, 2, 3, 4, 5, 6]), &request(source), None).unwrap();
    let pairs = array(&record(&result.values["result"])["pair"]);
    assert_eq!(pairs.len(), 3);
    assert_eq!(array(&pairs[0]), &[1.into(), 2.into()]);
    assert_eq!(array(&pairs[2]), &[5.into(), 6.into()]);
}

#[test]
fn nested_groups_and_function_emitted_fields_are_captured_but_ordinary_results_are_not() {
    let source = "function helper\nstruct nested\nfield x u8\nreturn 7\nendstruct\nendfunction\nlayout Header p\nlet local 2\ncall scratch helper\npublish value 9\nstruct extra\nfield y u8\nendstruct\nendlayout\nfield_layout parsed Header 1";
    let result = execute_script_request(&doc(&[10, 20]), &request(source), None).unwrap();
    let parsed = record(&result.values["parsed"]);
    assert_eq!(parsed.len(), 2);
    assert_eq!(record(&parsed["nested"])["x"], 10.into());
    assert_eq!(record(&parsed["extra"])["y"], 20.into());
    assert_eq!(result.results.len(), 1);
    assert_eq!(result.structure[0].children.len(), 2);
}

#[test]
fn bare_return_closes_inner_groups_without_losing_the_layout_record() {
    let source = "layout Header\nstruct data\nfield x u8\nreturn\nfield unreachable u8\nendstruct\nendlayout\nstruct outer\nfield_layout parsed Header\nfield after u8\nendstruct";
    let result = execute_script_request(&doc(&[1, 2]), &request(source), None).unwrap();
    assert_eq!(
        record(&record(&result.values["parsed"])["data"])["x"],
        1.into()
    );
    assert_eq!(result.variables["after"], 2);
    assert_eq!(result.structure[0].children.len(), 2);
    assert_eq!(result.structure[0].children[0].size, 1);
}

#[test]
fn break_and_continue_close_only_groups_opened_inside_the_loop() {
    for jump in ["break", "continue"] {
        let source = format!(
            "layout Header\narray items\nrepeat 3 index\nstruct entry\nfield x u8\n{jump}\nendstruct\nendrepeat\nendarray\nfield after u8\nendlayout\nfield_layout parsed Header"
        );
        let result = execute_script_request(&doc(&[1, 2, 3, 4]), &request(&source), None).unwrap();
        let count = if jump == "break" { 1 } else { 3 };
        assert_eq!(
            array(&record(&result.values["parsed"])["items"]).len(),
            count
        );
        assert_eq!(result.cursor, count as u64 + 1);
    }
}

#[test]
fn array_groups_outside_layouts_are_range_groups_not_implicit_variable_scopes() {
    let result = execute_script_request(
        &doc(&[1, 2]),
        &request("array rows\nfield x u8\nfield y u8\nendarray"),
        None,
    )
    .unwrap();
    assert_eq!(result.structure[0].r#type, "array");
    assert_eq!(result.structure[0].size, 2);
    assert!(!result.values.contains_key("rows"));
    assert_eq!(result.variables["x"], 1);
}

#[test]
fn namespaced_layouts_preserve_relative_types_and_explicit_root_function_references() {
    let mut req = request(
        "function helper\nreturn 3\nendfunction\nimport \"lib.fobscript\" as A\nimport \"lib.fobscript\" as B\nfield_layout a A::Header\nfield_layout b B::Header",
    );
    req.modules.insert(
        "lib.fobscript".into(),
        "typedef Word u16be\nlayout Header\ncall scratch ::helper\nfield code Word\nendlayout"
            .into(),
    );
    let result = execute_script_request(&doc(&[1, 2, 3, 4]), &req, None).unwrap();
    assert_eq!(result.structure[0].children[0].r#type, "A::Word");
    assert_eq!(result.structure[1].children[0].r#type, "B::Word");
    assert_eq!(record(&result.values["a"])["code"], 258.into());
    assert_eq!(record(&result.values["b"])["code"], 772.into());
}

#[test]
fn malformed_layouts_calls_and_group_markers_are_rejected_before_execution() {
    for source in [
        "layout Header\nendfunction",
        "function f\nendlayout",
        "layout Header\nreturn 1\nendlayout",
        "layout Header\nfield x u8",
        "layout Header p p\nendlayout",
        "layout Header p\nendlayout\nfield_layout x Header",
        "layout Header\nendlayout\ncall x Header",
        "function f\nendfunction\nfield_layout x f",
        "if_eq 0 1\nfield_layout x Missing\nendif",
        "layout A\nlayout B\nendlayout\nendlayout",
        "array rows\nendstruct",
        "struct rows\nendarray",
        "endlayout",
        "field_layout bad.name Missing",
    ] {
        assert!(
            matches!(
                execute_script_request(
                    &doc(&[1, 2]),
                    &request(&format!("write 0 FF\n{source}")),
                    None
                ),
                Err(ScriptError::Syntax { .. })
            ),
            "{source}"
        );
    }
    assert!(script_imports("layout Header\nimport \"lib.fobscript\"\nendlayout").is_err());
}

#[test]
fn layout_library_bodies_never_execute_on_import_and_keep_physical_diagnostics() {
    let mut req = request("import \"lib.fobscript\" as W\npublish n 1");
    req.modules.insert(
        "lib.fobscript".into(),
        "layout Header\nwrite 0 FF\nfield x u64le\nendlayout".into(),
    );
    let doc = doc(&[1, 2]);
    execute_script_request(&doc, &req, None).unwrap();
    req.source = "import \"lib.fobscript\" as W\nfield_layout p W::Header".into();
    assert!(
        matches!(execute_script_request(&doc, &req, None), Err(ScriptError::Module { module, line: 3, error }) if module=="lib.fobscript" && matches!(*error, ScriptError::OutOfBounds { line: 3 }))
    );
    assert_eq!(doc.read(0, 2).unwrap(), [1, 2]);
    assert!(!doc.can_undo());
}

#[test]
fn functions_and_layouts_share_definition_call_depth_and_statement_budgets() {
    let recursive = "layout A\nfield_layout nested A\nendlayout\nfield_layout root A";
    assert!(matches!(
        execute_script_request(&doc(&[]), &request(recursive), None),
        Err(ScriptError::CallDepthLimit { .. })
    ));
    let mut req = request(recursive);
    req.limits.statements = 3;
    assert!(matches!(
        execute_script_request(&doc(&[]), &req, None),
        Err(ScriptError::StatementLimit { limit: 3 })
    ));
    let mut source = (0..32)
        .map(|i| format!("function f{i}\nendfunction\nlayout L{i}\nendlayout\n"))
        .collect::<String>();
    execute_script_request(&doc(&[]), &request(&source), None).unwrap();
    source.push_str("layout Overflow\nendlayout");
    assert!(matches!(
        execute_script_request(&doc(&[]), &request(&source), None),
        Err(ScriptError::Syntax { .. })
    ));
}

#[test]
fn captured_fields_share_retained_value_budget_with_suspended_callers() {
    let doc = doc(&[b'A'; 24_000]);
    let mut req = request(
        "layout Data\nfield_utf8 text 24000\nendlayout\nlet retained bytes(\"00000000\")\nfield_layout root Data",
    );
    execute_script_request(&doc, &req, None).unwrap();
    req.source="layout Data\nfield_utf8 text 24000\nendlayout\nlet retained array(0)\nrepeat 5 index\nlet retained append($retained, bytes(\"00\"))\nendrepeat\nlet large read_bytes 0 20000\nfield_layout root Data".into();
    assert!(matches!(
        execute_script_request(&doc, &req, None),
        Err(ScriptError::ValueBytesLimit { .. })
    ));
    assert!(!doc.can_undo());
}

#[test]
fn layout_read_write_permissions_and_exact_io_budgets_are_unchanged() {
    let doc = doc(FIXTURE);
    let mut permissions = ScriptPermissions::READ_ONLY;
    permissions.read_bytes = false;
    assert!(matches!(
        execute_script_request_in_environment(&doc, &example(), &env(&doc, permissions), None),
        Err(ScriptError::PermissionDenied {
            capability: "read_bytes",
            ..
        })
    ));
    let mut req = example();
    req.limits.bytes_accessed = 13;
    execute_script_request_in_environment(
        &doc,
        &req,
        &env(&doc, ScriptPermissions::READ_ONLY),
        None,
    )
    .unwrap();
    req.limits.bytes_accessed = 12;
    assert!(execute_script_request(&doc, &req, None).is_err());
    let req = request("layout Dirty\nwrite 0 FF\nendlayout\nfield_layout root Dirty");
    assert!(matches!(
        execute_script_request_in_environment(
            &doc,
            &req,
            &env(&doc, ScriptPermissions::READ_ONLY),
            None
        ),
        Err(ScriptError::PermissionDenied {
            capability: "edit_overlay",
            ..
        })
    ));
}

#[test]
fn overlay_observations_apply_once_and_stale_layout_plans_cannot_commit() {
    let mut doc = doc(&[1, 2]);
    let req =
        request("layout Header\nwrite 0 FF\nfield byte u8\nendlayout\nfield_layout root Header");
    let result = execute_script_request(&doc, &req, None).unwrap();
    assert_eq!(record(&result.values["root"])["byte"], 255.into());
    assert_eq!(doc.read(0, 2).unwrap(), [1, 2]);
    apply_script_execution(&mut doc, &result).unwrap();
    doc.undo().unwrap();
    assert!(!doc.can_undo());
    assert!(matches!(
        apply_script_execution(&mut doc, &result),
        Err(ScriptError::StaleDocument)
    ));
}

#[test]
fn debugger_steps_into_layouts_and_watches_frame_locals_and_complete_return_values() {
    let doc = doc(FIXTURE);
    let req = example();
    let mut observed = Vec::new();
    let debugged = debug_script_with_progress_in_environment(
        &doc,
        &req,
        &env(&doc, ScriptPermissions::READ_ONLY),
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                if state.frames.len() == 3 && state.values.contains_key("name") {
                    assert_eq!(state.namespace, "Wire");
                    assert_eq!(state.evaluate_watch("$version").unwrap(), 2);
                }
                if state.values.contains_key("packet") {
                    assert_eq!(
                        state.evaluate_watch("$packet.entries[0].code").unwrap(),
                        100
                    );
                }
                let json = serde_json::to_string(&state).unwrap();
                assert_eq!(
                    serde_json::from_str::<ScriptDebugState>(&json).unwrap(),
                    state
                );
                observed.push(state);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(debugged, execute_script_request(&doc, &req, None).unwrap());
    assert!(
        observed
            .iter()
            .any(|s| s.frames.len() == 3 && s.frames[2].name == "Wire::Entry")
    );
    assert!(observed.iter().any(|s| s.values.contains_key("packet")));
}

#[test]
fn cancellation_at_an_inner_layout_pause_never_returns_or_commits_partial_results() {
    let doc = doc(FIXTURE);
    let cancelled = AtomicBool::new(false);
    let result = debug_script_with_progress_in_environment(
        &doc,
        &example(),
        &env(&doc, ScriptPermissions::READ_ONLY),
        Some(&cancelled),
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                if state.frames.len() == 3 {
                    cancelled.store(true, Ordering::Relaxed);
                }
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
    assert!(!doc.can_undo());
}

#[test]
fn structured_readonly_execution_returns_layout_records_and_ranges_with_no_new_authority() {
    let doc = doc(FIXTURE);
    let json =
        serde_json::json!({"version":1,"operation":{"kind":"run_script","request":example()}});
    let req = load_structured_analysis_request_json(&json.to_string()).unwrap();
    let result = execute_structured_analysis(&doc, metadata(&doc), &req, None).unwrap();
    let StructuredAnalysisResult::Script(plan) = &result else {
        panic!("script result expected")
    };
    assert!(plan.edits.is_empty());
    assert_eq!(plan.structure[0].size, 13);
    assert_eq!(array(&record(&plan.values["packet"])["entries"]).len(), 2);
    assert_eq!(
        serde_json::from_str::<StructuredAnalysisResult>(&serde_json::to_string(&result).unwrap())
            .unwrap(),
        result
    );
}

#[test]
fn step_over_honors_inner_layout_breakpoints_and_step_out_returns_to_the_caller() {
    let source = "layout Inner\nfield x u8\nendlayout\nlayout Outer\nfield_layout item Inner\nfield tail u8\nendlayout\nfield_layout root Outer\nlet after $root.item.x";
    let doc = doc(&[5, 6]);
    let mut stops = Vec::new();
    let result = debug_script_with_progress_in_environment(
        &doc,
        &request(source),
        &env(&doc, ScriptPermissions::READ_ONLY),
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions {
                breakpoints: vec![2],
                ..Default::default()
            },
            pause_requested: None,
            on_pause: &mut |state| {
                let command = match stops.len() {
                    0 => {
                        assert_eq!(state.line, 8);
                        ScriptDebugCommand::StepOver
                    }
                    1 => {
                        assert_eq!(state.line, 2);
                        assert_eq!(state.frames.len(), 3);
                        assert_eq!(state.reason, ScriptDebugReason::Breakpoint);
                        ScriptDebugCommand::StepOut
                    }
                    2 => {
                        assert_eq!(state.line, 6);
                        assert_eq!(state.frames.len(), 2);
                        assert_eq!(state.evaluate_watch("$item.x").unwrap(), 5);
                        ScriptDebugCommand::Continue
                    }
                    _ => panic!("unexpected pause"),
                };
                stops.push(state);
                Ok(command)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(stops.len(), 3);
    assert_eq!(result.variables["after"], 5);
}

#[test]
fn implicit_layout_roots_share_the_node_and_metadata_limits_with_all_other_results() {
    let source = "layout Empty\nendlayout\nrepeat 256 index\nfield_layout item Empty\nendrepeat";
    let doc = doc(&[]);
    let result = execute_script_request(&doc, &request(source), None).unwrap();
    assert_eq!(result.structure.len(), MAX_SCRIPT_RESULTS);
    assert!(matches!(
        execute_script_request(&doc, &request(&format!("publish n 1\n{source}")), None),
        Err(ScriptError::ResultCountLimit {
            limit: MAX_SCRIPT_RESULTS
        })
    ));
    let mut req = request("layout Empty\nendlayout\nfield_layout item Empty");
    req.limits.output_bytes = 32;
    assert!(matches!(
        execute_script_request(&doc, &req, None),
        Err(ScriptError::ResultBytesLimit { limit: 32 })
    ));
}
