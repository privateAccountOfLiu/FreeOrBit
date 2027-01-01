use freeorbit_core::*;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
fn document(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}
fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        source: source.into(),
        modules: BTreeMap::new(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    }
}
fn run(source: &str) -> Result<ScriptExecution, ScriptError> {
    execute_script_request(&document(&[0, 1, 2, 3, 4, 5]), &request(source), None)
}
#[test]
fn predicate_loops_build_exact_fields_and_publish_values_without_writing() {
    let bytes = [2, 1, 65, 2, 66, 67, 238];
    let doc = document(&bytes);
    let result = execute_script_request(
        &doc,
        &request(include_str!(
            "../../../examples/scripts/guarded-flow.fobscript"
        )),
        None,
    )
    .unwrap();
    assert_eq!(
        result.values["payload_bytes"],
        ScriptValue::Unsigned { value: 3 }
    );
    assert_eq!(result.structure[1].children.len(), 2);
    assert_eq!(
        (
            result.structure[1].children[0].offset,
            result.structure[1].children[1].offset
        ),
        (1, 3)
    );
    assert_eq!(result.structure.last().unwrap().offset, 6);
    assert!(result.planned_edits().is_empty());
    assert!(!doc.can_undo());
}
#[test]
fn numeric_truth_and_short_circuit_conditions_share_typed_expression_semantics() {
    let r=run("let n 0\nif -1 && (1 || 1/0)\nlet n 1\nelse\nlet n 2\nendif\nif 0.5\nlet n $n+1\nendif\nwhile 0 && $missing\nlet n 99\nendwhile\nassert_value $n==2").unwrap();
    assert_eq!(r.values["n"], ScriptValue::Unsigned { value: 2 });
    for source in [
        "if \"yes\"\nendif",
        "while []\nendwhile",
        "assert_value {flag:1}",
    ] {
        assert!(run(source).is_err(), "{source}");
    }
}
#[test]
fn while_continue_retests_and_break_skips_the_next_predicate() {
    let r=run("let n 0\nlet sum 0\nwhile $n<4\nlet n $n+1\nif $n<3\ncontinue\nendif\nlet sum $sum+$n\nendwhile\nassert_value $sum==7\nlet d 1\nwhile 1/$d\nlet d 0\nbreak\nendwhile").unwrap();
    assert_eq!(r.values["sum"], ScriptValue::Unsigned { value: 7 });
    assert_eq!(r.values["d"], ScriptValue::Unsigned { value: 0 });
}
#[test]
fn mixed_loops_transfer_to_the_nearest_target_and_unwind_open_groups() {
    let r=run("array items\nrepeat 2 outer\nwhile 1\nstruct item\nfield value u8\nif 1\nbreak\nendif\nendstruct\nendwhile\nendrepeat\nendarray\nfield tail u8").unwrap();
    assert_eq!(r.structure[0].children.len(), 2);
    assert_eq!(r.structure[1].offset, 2);
    assert_eq!(r.values["outer"], ScriptValue::Unsigned { value: 1 });
}
#[test]
fn predicate_visits_have_exact_budgets_and_poll_cancellation() {
    let doc = document(&[]);
    let mut visits = Vec::new();
    let error = execute_script_with_progress(
        &doc,
        "while 1\nendwhile",
        0,
        ScriptLimits {
            statements: 7,
            ..Default::default()
        },
        None,
        |done, _| visits.push(done),
    )
    .unwrap_err();
    assert!(matches!(error, ScriptError::StatementLimit { limit: 7 }));
    assert_eq!(visits, [1, 2, 3, 4, 5, 6, 7]);
    let cancel = AtomicBool::new(false);
    assert!(matches!(
        execute_script_with_progress(
            &doc,
            "while 1\nendwhile",
            0,
            ScriptLimits::default(),
            Some(&cancel),
            |done, _| {
                if done == 3 {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
        ),
        Err(ScriptError::Cancelled)
    ));
}
#[test]
fn condition_failure_discards_all_prior_overlay_edits_and_has_a_typed_location() {
    let doc = document(&[0]);
    let error =
        execute_script_request(&doc, &request("write 0 AA\nassert_value 0"), None).unwrap_err();
    assert!(matches!(error, ScriptError::ConditionFailed { line: 2 }));
    let diagnostic = error.diagnostic();
    assert_eq!(diagnostic.kind, ScriptDiagnosticKind::Assertion);
    assert_eq!(diagnostic.line, Some(2));
    assert_eq!(doc.read(0, 1).unwrap(), [0]);
    assert!(!doc.can_undo());
}
#[test]
fn conditions_check_all_syntax_and_matching_blocks_even_in_untaken_branches() {
    for source in [
        "if 0\nwhile (1+)\nendwhile\nendif",
        "while 0\nendrepeat",
        "repeat 1\nendwhile",
        "while\nendwhile",
        "if\nendif",
        "assert_value",
        "while 1\nbreak extra\nendwhile",
        "endwhile",
    ] {
        assert!(run(source).is_err(), "{source}");
    }
}
#[test]
fn module_condition_failures_keep_original_namespaces_and_locations() {
    let mut req = request("import \"lib/check.fobscript\" as checks\ncall result checks::check 0");
    req.modules.insert(
        "lib/check.fobscript".into(),
        "function check value\nassert_value $value!=0\nreturn $value\nendfunction".into(),
    );
    let error = execute_script_request(&document(&[]), &req, None).unwrap_err();
    let diagnostic = error.diagnostic();
    assert_eq!(diagnostic.source.as_deref(), Some("lib/check.fobscript"));
    assert_eq!(diagnostic.line, Some(2));
    assert_eq!(diagnostic.kind, ScriptDiagnosticKind::Assertion);
}
#[test]
fn diagnostic_text_is_utf8_bounded_and_optional_locations_are_not_guessed() {
    let error = ScriptError::Syntax {
        line: 5,
        message: "猫".repeat(2000),
    };
    let d = error.diagnostic();
    assert!(d.message.len() <= 1024);
    assert_eq!(d.line, Some(5));
    assert_eq!(
        serde_json::from_str::<ScriptDiagnostic>(&serde_json::to_string(&d).unwrap()).unwrap(),
        d
    );
    assert_eq!(
        ScriptError::AccessLimit { limit: 1 }.diagnostic().line,
        None
    );
}

#[test]
fn indexed_json_layouts_share_predicate_loops_and_bounded_record_assertions() {
    let doc = document(include_bytes!(
        "../../../examples/layout-array/guarded/data.txt"
    ));
    let template = load_template_json(include_str!(
        "../../../examples/layout-array/guarded/template.json"
    ))
    .unwrap();
    let a = parse_document_with_template(&doc, &template, ParseLimits::default());
    let definition = a.layout_arrays["records"].definition.clone();
    let mut index = LayoutArrayView::open(&doc, &definition).unwrap();
    let request = LayoutArrayReadRequest {
        index_id: index.descriptor().index_id,
        binding: index.descriptor().binding,
        start: 1,
        page_size: 1,
        budget: Default::default(),
    };
    let result = index.read(&doc, &request, None).unwrap();
    assert_eq!(result.items.len(), 1);
    assert_eq!((result.items[0].offset, result.items[0].size), (3, 2));
    assert_eq!(result.items[0].field.children[1].children[0].value, "67");
}

#[test]
fn debugger_steps_repeated_predicates_and_ends_as_the_same_uncommitted_plan() {
    let doc = document(&[0]);
    let req = request("let n 0\nwhile $n<2\nlet n $n+1\nendwhile\nassert_value $n==2");
    let metadata = SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: "flow".into(),
        source_generation: 0,
    };
    let env = ScriptEnvironment::capture(&doc, metadata, ScriptPermissions::READ_ONLY);
    let normal = execute_script_request_in_environment(&doc, &req, &env, None).unwrap();
    let mut lines = Vec::new();
    let debug = debug_script_with_progress_in_environment(
        &doc,
        &req,
        &env,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                lines.push(state.line);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(normal, debug);
    assert_eq!(lines.iter().filter(|line| **line == 2).count(), 3);
    assert_eq!(debug.statements, 9);
    assert!(!doc.can_undo());
}
