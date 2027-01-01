use freeorbit_core::*;
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

const NESTED: &str = "function inner value\nreturn $value+1\nendfunction\nfunction outer value\ncall inside inner $value+5\nreturn $inside+1\nendfunction\nlet value 10\ncall result outer $value\npublish result $result";

fn document() -> Document {
    Document::new(Arc::new(MemorySource::new((0..32).collect())))
}
fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        modules: Default::default(),
        source: source.into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    }
}
fn environment(document: &Document, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(
        document,
        SessionMetadata {
            id: SessionId::new(),
            kind: SessionKind::File,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ,
            display_name: "function-example.bin".into(),
            source_generation: document.source_generation(),
        },
        permissions,
    )
}
fn debug(
    document: &Document,
    source: &str,
    options: &ScriptDebugOptions,
    callback: &mut dyn FnMut(ScriptDebugState) -> Result<ScriptDebugCommand, ScriptError>,
) -> Result<ScriptExecution, ScriptError> {
    debug_script_with_progress_in_environment(
        document,
        &request(source),
        &environment(document, ScriptPermissions::DESKTOP),
        None,
        ScriptDebugControl {
            options,
            pause_requested: None,
            on_pause: callback,
        },
        |_, _| {},
    )
}

#[test]
fn forward_calls_skip_declarations_and_restore_caller_locals() {
    let source = "let shared 99\ncall result add 2 3\npublish result $result\nfunction add a b\nlet shared 7\nreturn $a+$b\nendfunction\nfunction unused\nunknown_command\nendfunction";
    let document = document();
    let execution = execute_script_request(&document, &request(source), None).unwrap();
    assert_eq!(
        execution.variables,
        BTreeMap::from([("shared".into(), 99), ("result".into(), 5)])
    );
    assert_eq!(execution.statements, 5);
    assert_eq!(
        execution.results[0].value,
        ScriptResultValue::Unsigned { value: 5 }
    );
    assert!(!document.can_undo());
}

#[test]
fn recursive_parameters_and_return_values_do_not_leak_scopes() {
    let source = "function factorial n\nif_le $n 1\nreturn 1\nendif\ncall previous factorial $n-1\nreturn $n*$previous\nendfunction\ncall result factorial 5\npublish result $result";
    let execution = execute_script_request(&document(), &request(source), None).unwrap();
    assert_eq!(
        execution.variables,
        BTreeMap::from([("result".into(), 120)])
    );
    assert_eq!(
        execution.results[0].value,
        ScriptResultValue::Unsigned { value: 120 }
    );
}

#[test]
fn early_returns_unwind_function_blocks_but_preserve_callers_loop_and_condition() {
    let source = "function first arg\nrepeat 9 index\nif_eq $index 1\nreturn $arg\nendif\nendrepeat\nreturn 99\nendfunction\nrepeat 3 index\nif_gt $index 0\ncall value first $index\npublish value $value\nendif\nendrepeat";
    let execution = execute_script_request(&document(), &request(source), None).unwrap();
    assert_eq!(execution.variables["index"], 2);
    assert_eq!(execution.variables["value"], 2);
    assert_eq!(
        execution
            .results
            .iter()
            .map(|result| result.value.clone())
            .collect::<Vec<_>>(),
        [
            ScriptResultValue::Unsigned { value: 1 },
            ScriptResultValue::Unsigned { value: 2 }
        ]
    );
}

#[test]
fn implicit_and_empty_returns_are_zero_and_inactive_calls_do_not_evaluate_arguments() {
    let source = "function empty\nendfunction\nfunction zero\nreturn\nendfunction\ncall a empty\ncall b zero\nif_eq 0 1\ncall c plus $missing\nendif\nfunction plus value\nreturn $value+1\nendfunction";
    let execution = execute_script_request(&document(), &request(source), None).unwrap();
    assert_eq!(
        execution.variables,
        BTreeMap::from([("a".into(), 0), ("b".into(), 0)])
    );
}

#[test]
fn functions_share_overlay_and_success_still_commits_one_undo_step() {
    let source = "function change offset delta\nlet old read_u8_at $offset\nwrite_u8 $offset $old+$delta\nreturn $old\nendfunction\nrepeat 3 index\ncall previous change $index 10\nendrepeat\ncall value change 0 1";
    let mut document = document();
    let normal = execute_script_request(&document, &request(source), None).unwrap();
    let stepped = debug(
        &document,
        source,
        &ScriptDebugOptions::default(),
        &mut |_| Ok(ScriptDebugCommand::Step),
    )
    .unwrap();
    assert_eq!(normal, stepped);
    assert_eq!(normal.variables["value"], 10);
    assert_eq!(normal.variables["previous"], 2);
    assert_eq!(document.read(0, 3).unwrap(), [0, 1, 2]);
    apply_script_execution(&mut document, &normal).unwrap();
    assert_eq!(document.read(0, 3).unwrap(), [11, 11, 12]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 3).unwrap(), [0, 1, 2]);
    assert!(!document.can_undo());
}

#[test]
fn functions_cannot_see_unpassed_caller_variables_or_elevate_permissions() {
    let document = document();
    let source =
        "let secret 7\ncall result read_secret\nfunction read_secret\nreturn $secret\nendfunction";
    assert!(matches!(
        execute_script_request(&document, &request(source), None),
        Err(ScriptError::Syntax { .. })
    ));
    let source = "function edit\nwrite 0 AA\nendfunction\ncall result edit";
    assert!(matches!(
        execute_script_request_in_environment(
            &document,
            &request(source),
            &environment(&document, ScriptPermissions::READ_ONLY),
            None
        ),
        Err(ScriptError::PermissionDenied {
            capability: "edit_overlay",
            ..
        })
    ));
    assert!(!document.can_undo());
}

#[test]
fn malformed_function_blocks_and_call_signatures_fail_before_execution() {
    for source in [
        "return 1",
        "endfunction",
        "function f\nreturn 1",
        "function f a a\nendfunction",
        "function f\nfunction g\nendfunction\nendfunction",
        "if_eq 1 1\nfunction f\nendfunction\nendif",
        "function f\nif_eq 1 1\nendfunction\nendif",
        "function f\nendfunction\nfunction f\nendfunction",
        "call result missing",
        "function f a\nendfunction\ncall result f",
        "function f\nendfunction\ncall result f 1",
        "function f\nendfunction\ncall 3bad f",
        "function f\nbreak\nendfunction",
        "function f\ncontinue\nendfunction",
    ] {
        assert!(
            matches!(
                execute_script_request(&document(), &request(source), None),
                Err(ScriptError::Syntax { .. })
            ),
            "accepted {source}"
        );
    }
}

#[test]
fn definition_parameter_depth_and_cumulative_statement_limits_are_enforced() {
    let source = (0..65)
        .map(|i| format!("function f{i}\nendfunction\n"))
        .collect::<String>();
    assert!(execute_script_request(&document(), &request(&source), None).is_err());
    assert!(
        execute_script_request(
            &document(),
            &request("function f a b c d e f g h i\nendfunction"),
            None
        )
        .is_err()
    );
    let source =
        "function recurse\ncall next recurse\nendfunction\nwrite 0 AA\ncall result recurse";
    assert!(matches!(
        execute_script_request(&document(), &request(source), None),
        Err(ScriptError::CallDepthLimit {
            limit: MAX_SCRIPT_CALL_DEPTH,
            ..
        })
    ));
    let mut request = request(NESTED);
    request.limits.statements = 3;
    assert!(matches!(
        execute_script_request(&document(), &request, None),
        Err(ScriptError::StatementLimit { limit: 3 })
    ));
    request.limits = ScriptLimits::default();
    request.limits.bytes_accessed = 1;
    request.source = "function read\nread_u16le\nendfunction\ncall result read".into();
    assert!(matches!(
        execute_script_request(&document(), &request, None),
        Err(ScriptError::AccessLimit { limit: 1 })
    ));
}

#[test]
fn debugger_enters_functions_and_out_returns_to_correct_scopes() {
    let document = document();
    let mut states = Vec::new();
    let result = debug(
        &document,
        NESTED,
        &ScriptDebugOptions::default(),
        &mut |state| {
            let command = match state.line {
                2 | 6 => ScriptDebugCommand::StepOut,
                _ => ScriptDebugCommand::Step,
            };
            states.push(state);
            Ok(command)
        },
    )
    .unwrap();
    assert_eq!(
        states.iter().map(|state| state.line).collect::<Vec<_>>(),
        [8, 9, 5, 2, 6, 10]
    );
    let inner = &states[3];
    assert_eq!(
        inner
            .frames
            .iter()
            .map(|frame| frame.name.as_str())
            .collect::<Vec<_>>(),
        ["<main>", "outer", "inner"]
    );
    assert_eq!(
        inner
            .frames
            .iter()
            .map(|frame| frame.line)
            .collect::<Vec<_>>(),
        [9, 5, 2]
    );
    assert_eq!(inner.frames[1].definition_line, Some(4));
    assert_eq!(inner.evaluate_watch("$value").unwrap(), 15);
    assert_eq!(inner.evaluate_frame_watch(0, "$value").unwrap(), 10);
    assert!(inner.evaluate_frame_watch(3, "1").is_err());
    assert_eq!(states[4].variables["inside"], 16);
    assert_eq!(states[5].frames.len(), 1);
    assert_eq!(result.variables["result"], 17);
}

#[test]
fn over_skips_call_descendants_but_explicit_breakpoints_override_it() {
    let document = document();
    let options = ScriptDebugOptions {
        module_breakpoints: Default::default(),
        breakpoints: vec![9],
        pause_on_entry: false,
    };
    let mut states = Vec::new();
    debug(&document, NESTED, &options, &mut |state| {
        states.push(state);
        Ok(ScriptDebugCommand::StepOver)
    })
    .unwrap();
    assert_eq!(
        states.iter().map(|state| state.line).collect::<Vec<_>>(),
        [9, 10]
    );
    let options = ScriptDebugOptions {
        module_breakpoints: Default::default(),
        breakpoints: vec![9, 2],
        pause_on_entry: false,
    };
    states.clear();
    debug(&document, NESTED, &options, &mut |state| {
        let command = if state.line == 9 {
            ScriptDebugCommand::StepOver
        } else {
            ScriptDebugCommand::StepOut
        };
        states.push(state);
        Ok(command)
    })
    .unwrap();
    assert_eq!(
        states.iter().map(|state| state.line).collect::<Vec<_>>(),
        [9, 2, 6, 10]
    );
    assert_eq!(states[1].reason, ScriptDebugReason::Breakpoint);
}

#[test]
fn declarations_cannot_hold_breakpoints_and_frames_roundtrip_with_legacy_default() {
    let document = document();
    assert!(matches!(
        debug(
            &document,
            NESTED,
            &ScriptDebugOptions {
                module_breakpoints: Default::default(),
                breakpoints: vec![1],
                pause_on_entry: true
            },
            &mut |_| panic!()
        ),
        Err(ScriptError::Syntax { line: 1, .. })
    ));
    let mut state = None;
    debug(
        &document,
        NESTED,
        &ScriptDebugOptions {
            module_breakpoints: Default::default(),
            breakpoints: vec![2],
            pause_on_entry: false,
        },
        &mut |paused| {
            state = Some(paused);
            Ok(ScriptDebugCommand::Continue)
        },
    )
    .unwrap();
    let state = state.unwrap();
    let mut json = serde_json::to_value(&state).unwrap();
    assert_eq!(
        serde_json::from_value::<ScriptDebugState>(json.clone()).unwrap(),
        state
    );
    json.as_object_mut().unwrap().remove("frames");
    assert!(
        serde_json::from_value::<ScriptDebugState>(json)
            .unwrap()
            .frames
            .is_empty()
    );
    assert!(state.evaluate_frame_watch(0, &"1".repeat(1025)).is_err());
}

#[test]
fn cancellation_inside_a_called_function_discards_the_entire_overlay() {
    let document = document();
    let flag = AtomicBool::new(false);
    let source = "function f\nreturn 1\nendfunction\nwrite 0 AA\ncall result f";
    let result = debug_script_with_progress_in_environment(
        &document,
        &request(source),
        &environment(&document, ScriptPermissions::DESKTOP),
        Some(&flag),
        ScriptDebugControl {
            options: &ScriptDebugOptions {
                module_breakpoints: Default::default(),
                breakpoints: vec![2],
                pause_on_entry: false,
            },
            pause_requested: None,
            on_pause: &mut |state| {
                assert_eq!(state.bytes_planned, 1);
                assert_eq!(state.frames.len(), 2);
                flag.store(true, Ordering::Relaxed);
                Ok(ScriptDebugCommand::StepOut)
            },
        },
        |_, _| {},
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
    assert_eq!(document.read(0, 1).unwrap(), [0]);
    assert!(!document.can_undo());
}

#[test]
fn external_counted_record_example_parses_with_reusable_functions() {
    let document = Document::new(Arc::new(MemorySource::new(vec![2, 100, 0, 200, 0])));
    let execution = execute_script_request(
        &document,
        &request(include_str!(
            "../../../examples/scripts/reusable-records.fobscript"
        )),
        None,
    )
    .unwrap();
    assert_eq!(execution.variables["total"], 300);
    assert_eq!(execution.variables["count"], 2);
    assert_eq!(execution.cursor, 5);
    assert_eq!(execution.results.len(), 3);
    assert_eq!(
        execution.results[0].range,
        Some(ScriptResultRange { offset: 1, size: 2 })
    );
    assert_eq!(
        execution.results[1].range,
        Some(ScriptResultRange { offset: 3, size: 2 })
    );
    assert_eq!(
        execution.results[2].value,
        ScriptResultValue::Unsigned { value: 300 }
    );
    assert_eq!(execution.bytes_changed, 0);
    assert!(!document.can_undo());
}

#[test]
fn cancellation_before_empty_source_and_at_last_statement_never_returns_a_plan() {
    let document = document();
    let flag = AtomicBool::new(true);
    assert!(matches!(
        execute_script_request(&document, &request("# comment"), Some(&flag)),
        Err(ScriptError::Cancelled)
    ));
    flag.store(false, Ordering::Relaxed);
    let result = execute_script_with_progress(
        &document,
        "write 0 AA",
        0,
        ScriptLimits::default(),
        Some(&flag),
        |_, _| {
            flag.store(true, Ordering::Relaxed);
        },
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
    assert_eq!(document.read(0, 1).unwrap(), [0]);
    assert!(!document.can_undo());
}
