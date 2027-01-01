use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

use freeorbit_core::{
    AddressSpace, ByteSource, Document, MemorySource, ScriptDebugCommand, ScriptDebugControl,
    ScriptDebugOptions, ScriptDebugReason, ScriptDebugState, ScriptEnvironment, ScriptError,
    ScriptLimits, ScriptPermissions, ScriptRequest, SessionCapabilities, SessionId, SessionKind,
    SessionMetadata, SourceError, SourceId, apply_script_execution,
    debug_script_with_progress_in_environment, execute_script_request_in_environment,
};

fn setup(source: &str) -> (Document, ScriptRequest, ScriptEnvironment) {
    let document = Document::new(Arc::new(MemorySource::new((0..16).collect())));
    let environment = environment(&document, ScriptPermissions::DESKTOP);
    (
        document,
        ScriptRequest {
            modules: Default::default(),
            source: source.into(),
            initial_cursor: 0,
            limits: ScriptLimits::default(),
        },
        environment,
    )
}

fn environment(document: &Document, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(
        document,
        SessionMetadata {
            id: SessionId::new(),
            kind: SessionKind::File,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ,
            display_name: "debug.bin".into(),
            source_generation: document.source_generation(),
        },
        permissions,
    )
}

#[test]
fn stepping_uses_the_normal_interpreter_and_only_final_apply_edits_the_document() {
    let source = "# a comment\nlet count 3\nrepeat $count index\nif_eq $index 1\ncontinue\nendif\nwrite_u8 $index $index+10\npublish_scalar item $index u8\nendrepeat\nseek 8";
    let (mut document, request, environment) = setup(source);
    let normal =
        execute_script_request_in_environment(&document, &request, &environment, None).unwrap();
    let mut states = Vec::new();
    let debug = debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                states.push(state);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(normal, debug);
    assert_eq!(states.len() + 2, debug.statements);
    assert_eq!(states[0].line, 2);
    assert_eq!(states[0].reason, ScriptDebugReason::Entry);
    assert!(
        states
            .iter()
            .filter(|state| state.line == 5)
            .all(|state| state.branch_active)
    );
    assert_eq!(states.last().unwrap().bytes_planned, 2);
    assert_eq!(states.last().unwrap().results.len(), 2);
    assert!(states.iter().all(|state| state.is_current(&document)));
    assert!(!document.can_undo());
    assert_eq!(document.read(0, 3).unwrap(), [0, 1, 2]);
    apply_script_execution(&mut document, &debug).unwrap();
    assert_eq!(document.read(0, 3).unwrap(), [10, 1, 12]);
    document.undo().unwrap();
    assert!(!document.can_undo());
}

#[test]
fn continue_hits_a_breakpoint_on_every_loop_visit_without_reexecuting_the_entry_line() {
    let (document, request, environment) =
        setup("repeat 3 index\npublish index $index\nendrepeat\ntell");
    let options = ScriptDebugOptions {
        module_breakpoints: Default::default(),
        breakpoints: vec![2, 2],
        ..Default::default()
    };
    let mut states = Vec::new();
    let execution = debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut |state| {
                states.push(state);
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(
        states.iter().map(|state| state.line).collect::<Vec<_>>(),
        [1, 2, 2, 2]
    );
    assert!(
        states[1..]
            .iter()
            .all(|state| state.reason == ScriptDebugReason::Breakpoint)
    );
    assert_eq!(states[3].variables["index"], 2);
    assert_eq!(execution.results.len(), 3);
}

#[test]
fn pause_request_is_consumed_at_the_next_statement_boundary() {
    let (document, request, environment) = setup("let n 2\nwrite_u8 0 $n\ntell");
    let flag = AtomicBool::new(false);
    let mut states = Vec::new();
    debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: Some(&flag),
            on_pause: &mut |state| {
                if states.is_empty() {
                    flag.store(true, Ordering::Relaxed);
                }
                states.push(state);
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(states.len(), 2);
    assert_eq!(states[1].line, 2);
    assert_eq!(states[1].reason, ScriptDebugReason::Pause);
    assert_eq!(states[1].variables["n"], 2);
    assert!(!flag.load(Ordering::Relaxed));
}

#[test]
fn stop_after_a_planned_write_discards_all_edits() {
    let (document, request, environment) = setup("write 0 AA BB\npublish_scalar byte 0 u8");
    let mut stops = 0;
    let result = debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                stops += 1;
                if stops == 1 {
                    Ok(ScriptDebugCommand::Step)
                } else {
                    assert_eq!(state.bytes_planned, 2);
                    Ok(ScriptDebugCommand::Stop)
                }
            },
        },
        |_, _| {},
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
    assert_eq!(document.read(0, 2).unwrap(), [0, 1]);
    assert!(!document.can_undo());
}

#[test]
fn cancellation_during_a_pause_prevents_the_current_statement_from_executing() {
    let (document, request, environment) = setup("write 0 AA");
    let flag = AtomicBool::new(false);
    let mut progress_calls = 0;
    let result = debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        Some(&flag),
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |_| {
                flag.store(true, Ordering::Relaxed);
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {
            progress_calls += 1;
        },
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
    assert_eq!(progress_calls, 0);
}

#[test]
fn debug_execution_enforces_host_permissions_and_cumulative_limits() {
    let (document, mut request, _) = setup("write 0 AA\ntell");
    let environment = environment(&document, ScriptPermissions::READ_ONLY);
    let result = debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |_| Ok(ScriptDebugCommand::Continue),
        },
        |_, _| {},
    );
    assert!(matches!(
        result,
        Err(ScriptError::PermissionDenied {
            line: 1,
            capability: "edit_overlay"
        })
    ));

    request.source = "repeat 99 index\nread_u8\nendrepeat".into();
    request.limits.statements = 4;
    let mut states = Vec::new();
    let result = debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                states.push(state);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    );
    assert!(matches!(
        result,
        Err(ScriptError::StatementLimit { limit: 4 })
    ));
    assert_eq!(states.len(), 4);
    assert_eq!(states.last().unwrap().bytes_accessed, 1);
    assert!(!document.can_undo());
}

#[test]
fn invalid_or_excessive_breakpoints_fail_before_any_pause_or_statement() {
    let (document, request, environment) = setup("# comment\ntell\n\nmessage done");
    for lines in [vec![0], vec![1], vec![3], vec![8], vec![2; 65]] {
        let mut called = false;
        let result = debug_script_with_progress_in_environment(
            &document,
            &request,
            &environment,
            None,
            ScriptDebugControl {
                options: &ScriptDebugOptions {
                    module_breakpoints: Default::default(),
                    breakpoints: lines,
                    ..Default::default()
                },
                pause_requested: None,
                on_pause: &mut |_| {
                    called = true;
                    Ok(ScriptDebugCommand::Continue)
                },
            },
            |_, _| {},
        );
        assert!(matches!(result, Err(ScriptError::Syntax { .. })));
        assert!(!called);
    }
}

#[test]
fn breakpoints_do_not_stop_in_skipped_branches() {
    let (document, request, environment) =
        setup("if_eq 1 2\nlet skipped 9\nelse\nlet taken 7\nendif\ntell");
    let mut lines = Vec::new();
    debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions {
                module_breakpoints: Default::default(),
                breakpoints: vec![2, 4],
                ..Default::default()
            },
            pause_requested: None,
            on_pause: &mut |state| {
                lines.push(state.line);
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(lines, [1, 4]);
}

#[test]
fn starting_at_breakpoints_can_skip_the_entry_pause() {
    let (document, request, environment) =
        setup("let n 7\nwrite_u8 0 $n\npublish_scalar item 0 u8");
    let options = ScriptDebugOptions {
        module_breakpoints: Default::default(),
        breakpoints: vec![3],
        pause_on_entry: false,
    };
    let mut states = Vec::new();
    let result = debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut |state| {
                states.push(state);
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(states.len(), 1);
    assert_eq!(states[0].line, 3);
    assert_eq!(states[0].reason, ScriptDebugReason::Breakpoint);
    assert_eq!(states[0].variables["n"], 7);
    assert_eq!(states[0].bytes_planned, 1);
    assert_eq!(result.results.len(), 1);
    assert!(!document.can_undo());
    let mut called = false;
    debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions {
                module_breakpoints: Default::default(),
                breakpoints: Vec::new(),
                pause_on_entry: false,
            },
            pause_requested: None,
            on_pause: &mut |_| {
                called = true;
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert!(!called);
    let defaults: ScriptDebugOptions = serde_json::from_str("{}").unwrap();
    assert!(defaults.pause_on_entry);
}

#[test]
fn watched_expressions_are_checked_pure_and_bounded() {
    let (document, request, environment) = setup("let n 7\ntell");
    let mut state = None;
    debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |value| {
                state = Some(value);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    let state = state.unwrap();
    let original = state.clone();
    assert_eq!(state.evaluate_watch("($n + 1) * 2").unwrap(), 16);
    assert_eq!(state.evaluate_watch("$n & 0x03").unwrap(), 3);
    for invalid in [
        "$missing",
        "$n/0",
        "0-1",
        "18446744073709551615+1",
        "write 0 FF",
        "$n=8",
        "read_u8",
    ] {
        assert!(
            state.evaluate_watch(invalid).is_err(),
            "accepted {invalid:?}"
        );
    }
    assert!(state.evaluate_watch(&"1".repeat(1025)).is_err());
    assert!(
        state
            .evaluate_watch(&format!("{}1{}", "(".repeat(65), ")".repeat(65)))
            .is_err()
    );
    assert_eq!(state, original);
    assert!(!document.can_undo());
}

struct ChangingSource {
    inner: MemorySource,
    generation: AtomicU64,
}
impl ByteSource for ChangingSource {
    fn capabilities(&self) -> freeorbit_core::SourceCapabilities {
        self.inner.capabilities()
    }
    fn id(&self) -> SourceId {
        self.inner.id()
    }
    fn len(&self) -> u64 {
        self.inner.len()
    }
    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }
    fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
        self.inner.read_at(offset, output)
    }
}

#[test]
fn a_changed_source_is_rejected_immediately_on_resume() {
    let source = Arc::new(ChangingSource {
        inner: MemorySource::new(vec![0; 8]),
        generation: AtomicU64::new(0),
    });
    let document = Document::new(source.clone());
    let environment = environment(&document, ScriptPermissions::DESKTOP);
    let request = ScriptRequest {
        modules: Default::default(),
        source: "write 0 AA".into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    };
    let mut progress_calls = 0;
    let result = debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                assert!(state.is_current(&document));
                source.generation.fetch_add(1, Ordering::Relaxed);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {
            progress_calls += 1;
        },
    );
    assert!(matches!(result, Err(ScriptError::StaleDocument)));
    assert_eq!(progress_calls, 0);
    assert!(!document.can_undo());
}

#[test]
fn paused_states_are_structured_values_not_mutation_authority() {
    let (document, request, environment) = setup("let n 7\npublish n $n\ntell");
    let mut last = None;
    debug_script_with_progress_in_environment(
        &document,
        &request,
        &environment,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                last = Some(state);
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    let state = last.unwrap();
    let restored: ScriptDebugState =
        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
    assert_eq!(state, restored);
    assert_eq!(restored.variables["n"], 7);
    assert_eq!(restored.results.len(), 1);
    let replacement = Document::new(Arc::new(MemorySource::new((0..16).collect())));
    assert!(!restored.is_current(&replacement));
}

#[test]
fn script_snapshot_resume_also_checks_the_shared_backing_source_fence() {
    let source = Arc::new(ChangingSource {
        inner: MemorySource::new(vec![0; 8]),
        generation: AtomicU64::new(0),
    });
    let document = Document::new(source.clone());
    let snapshot = document.snapshot();
    let request = ScriptRequest {
        modules: Default::default(),
        source: "write 0 AA".into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    };
    let result = debug_script_with_progress_in_environment(
        &snapshot,
        &request,
        &environment(&document, ScriptPermissions::DESKTOP),
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |_| {
                source.generation.fetch_add(1, Ordering::Relaxed);
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    );
    assert!(matches!(result, Err(ScriptError::StaleDocument)));
    assert!(!document.can_undo());
}
