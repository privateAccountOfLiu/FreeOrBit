use super::{
    ScriptTool,
    debugger::parse_breakpoints,
    tests::{environment, finish, setup},
};
use freeorbit_core::{Document, JobManager, MemorySource, ScriptDebugCommand, ScriptDebugReason};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

fn wait_for_pause(tool: &mut ScriptTool, jobs: &mut JobManager, document: &mut Document) -> usize {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        for event in jobs.poll() {
            let terminal = event.is_terminal();
            let result = tool.handle_event(event, Some(document));
            assert!(!terminal, "debugger terminated before pausing: {result:?}");
            result.unwrap();
        }
        tool.poll_debug(jobs, Some(document));
        if let Some(state) = tool.debug.as_ref().and_then(|debug| debug.state.as_ref()) {
            return state.line;
        }
        assert!(Instant::now() < deadline, "debugger did not pause");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn desktop_debugging_observes_open_structure_and_cancel_clears_it() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source("struct root\nfield value u8\nendstruct");
    tool.set_debug_configuration("3", false);
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 3);
    assert_eq!(tool.generated_structure()[0].value, "open");
    assert_eq!(tool.generated_structure()[0].children.len(), 1);
    assert!(tool.preview_owner().is_none());
    tool.cancel(&jobs);
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert!(tool.generated_structure().is_empty());
    assert!(!document.can_undo());
}

#[test]
fn desktop_debugging_copies_typed_scope_values_and_clears_them_on_cancel() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source("function echo label\nlet delta -2\nreturn $label + text($delta)\nendfunction\nlet label \"caller\"\ncall result echo \"callee\"");
    tool.set_debug_configuration("3", false);
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 3);
    assert_eq!(
        tool.values["delta"],
        freeorbit_core::ScriptValue::Signed { value: -2 }
    );
    assert_eq!(
        tool.values["label"],
        freeorbit_core::ScriptValue::Text {
            value: "callee".into()
        }
    );
    let state = tool.debug.as_ref().unwrap().state.as_ref().unwrap();
    assert_eq!(
        state.evaluate_frame_value_watch(0, "$label").unwrap(),
        freeorbit_core::ScriptValue::Text {
            value: "caller".into()
        }
    );
    tool.cancel(&jobs);
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert!(tool.values.is_empty());
    assert!(!document.can_undo());
}

#[test]
fn desktop_enum_debugging_copies_catalog_and_clears_it_on_cancel() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source("enum State i8\nmember Error -1\nendenum\nfunction f x\nreturn $x+$State.Error\nendfunction\ncall result f 4");
    tool.set_debug_configuration("5", false);
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 5);
    assert_eq!(tool.types.len(), 1);
    let state = tool.debug.as_ref().unwrap().state.as_ref().unwrap();
    assert_eq!(
        state.evaluate_value_watch("$x-$State.Error").unwrap(),
        freeorbit_core::ScriptValue::Signed { value: 5 }
    );
    assert_eq!(
        state.evaluate_frame_value_watch(0, "$State.Error").unwrap(),
        freeorbit_core::ScriptValue::Signed { value: -1 }
    );
    tool.cancel(&jobs);
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert!(tool.types.is_empty());
    assert!(!document.can_undo());
}

#[test]
fn desktop_debugging_steps_without_mutation_and_finishes_as_an_applyable_preview() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "write 0 AA BB\npublish_scalar byte 0 u8\nseek 2".into();
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 1);
    assert!(!document.can_undo());
    assert!(tool.preview_owner().is_none());
    tool.resume_debug(ScriptDebugCommand::Step).unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 2);
    assert_eq!(
        tool.debug
            .as_ref()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .bytes_planned,
        2
    );
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
    tool.resume_debug(ScriptDebugCommand::Continue).unwrap();
    let event = finish(&mut jobs);
    assert_eq!(tool.handle_event(event, Some(&mut document)).unwrap(), None);
    assert!(tool.debug.is_none());
    assert_eq!(tool.preview_owner(), Some(owner));
    assert!(tool.output.contains("Debugged"));
    assert!(!document.can_undo());
    assert_eq!(tool.apply_preview(Some(&mut document)).unwrap(), 2);
    assert_eq!(document.read(0, 2).unwrap(), [0xAA, 0xBB]);
    document.undo().unwrap();
    assert!(!document.can_undo());
}

#[test]
fn desktop_breakpoint_channels_preserve_each_loop_pause_and_observed_variables() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "repeat 2 index\npublish index $index\nendrepeat".into();
    tool.breakpoint_source = "2".into();
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 1);
    for index in 0..2 {
        tool.resume_debug(ScriptDebugCommand::Continue).unwrap();
        assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 2);
        assert_eq!(tool.variables["index"], index);
        assert_eq!(tool.published.len(), index as usize);
        assert_eq!(
            tool.debug.as_ref().unwrap().state.as_ref().unwrap().reason,
            ScriptDebugReason::Breakpoint
        );
    }
    tool.cancel(&jobs);
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
    assert!(tool.published.is_empty());
    assert!(tool.preview.is_none());
}

#[test]
fn desktop_debug_start_can_run_directly_to_the_selected_breakpoint() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "let n 3\nwrite_u8 0 $n\npublish_scalar item 0 u8".into();
    tool.set_debug_configuration("3", false);
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 3);
    assert_eq!(tool.variables["n"], 3);
    assert_eq!(document.read(0, 1).unwrap(), [0]);
    assert_eq!(
        tool.debug.as_ref().unwrap().state.as_ref().unwrap().reason,
        ScriptDebugReason::Breakpoint
    );
    tool.cancel(&jobs);
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert!(!document.can_undo());
}

#[test]
fn changed_source_document_or_closed_session_cancels_a_suspended_worker() {
    for change in 0..4 {
        let (mut tool, mut jobs, mut document, owner) = setup();
        tool.debug(
            &mut jobs,
            document.snapshot(),
            0,
            owner,
            environment(&document, owner),
        )
        .unwrap();
        wait_for_pause(&mut tool, &mut jobs, &mut document);
        let replacement = Document::new(Arc::new(MemorySource::new(vec![0; 8])));
        match change {
            0 => {
                tool.source.push_str("\nmessage edited");
                tool.poll_debug(&jobs, Some(&document));
            }
            1 => {
                document.overwrite(7, &[0x55]).unwrap();
                tool.poll_debug(&jobs, Some(&document));
            }
            2 => tool.poll_debug(&jobs, Some(&replacement)),
            _ => tool.poll_debug(&jobs, None),
        }
        assert!(tool.debug.is_none());
        let event = finish(&mut jobs);
        assert!(matches!(event, freeorbit_core::JobEvent::Cancelled { .. }));
        tool.handle_event(event, Some(&mut document)).unwrap();
        assert!(tool.preview.is_none());
        assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
        if change == 1 {
            assert_eq!(document.read(7, 1).unwrap(), [0x55]);
            document.undo().unwrap();
        }
        assert!(!document.can_undo());
    }
}

#[test]
fn shutdown_reclaims_a_worker_even_when_the_debug_window_is_paused() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    wait_for_pause(&mut tool, &mut jobs, &mut document);
    let started = Instant::now();
    drop(jobs);
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(!document.can_undo());
}

#[test]
fn malformed_breakpoint_configuration_never_submits_a_job() {
    let (mut tool, mut jobs, document, owner) = setup();
    tool.breakpoint_source = "1,,2".into();
    assert!(
        tool.debug(
            &mut jobs,
            document.snapshot(),
            0,
            owner,
            environment(&document, owner)
        )
        .is_err()
    );
    assert!(tool.job.is_none());
    assert_eq!(jobs.active_count(), 0);
    assert_eq!(parse_breakpoints(" 2, 7 ").unwrap().breakpoints, [2, 7]);
    for text in ["0", "-1", "abc", "1,", "184467440737095516160"] {
        assert!(parse_breakpoints(text).is_err(), "accepted {text:?}");
    }
    assert!(parse_breakpoints(&vec!["1"; 65].join(",")).is_err());
    assert!(parse_breakpoints(&"1".repeat(1025)).is_err());
}

#[test]
fn a_runtime_error_after_stepping_cannot_turn_into_a_partial_preview() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "write 0 AA\nunknown_command".into();
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    wait_for_pause(&mut tool, &mut jobs, &mut document);
    tool.resume_debug(ScriptDebugCommand::Step).unwrap();
    wait_for_pause(&mut tool, &mut jobs, &mut document);
    tool.resume_debug(ScriptDebugCommand::Continue).unwrap();
    let event = finish(&mut jobs);
    assert!(tool.handle_event(event, Some(&mut document)).is_err());
    assert!(tool.debug.is_none());
    assert!(tool.preview.is_none());
    assert!(!document.can_undo());
}

#[test]
fn desktop_function_stack_steps_preserve_scopes_and_require_explicit_apply() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "function add n\nlet value $n+1\nreturn $value\nendfunction\nlet value 40\ncall result add $value\npublish result $result".into();
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 5);
    tool.resume_debug(ScriptDebugCommand::Step).unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 6);
    tool.resume_debug(ScriptDebugCommand::Step).unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 2);
    tool.resume_debug(ScriptDebugCommand::Step).unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 3);
    let state = tool.debug.as_ref().unwrap().state.as_ref().unwrap();
    assert_eq!(state.frames.len(), 2);
    assert_eq!(state.evaluate_frame_watch(0, "$value").unwrap(), 40);
    assert_eq!(state.evaluate_frame_watch(1, "$value").unwrap(), 41);
    assert_eq!(state.frames[0].line, 6);
    tool.watch_frame = Some(0);
    tool.resume_debug(ScriptDebugCommand::StepOut).unwrap();
    assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 7);
    assert!(
        tool.watch_frame.is_none(),
        "new pauses observe the active scope"
    );
    assert_eq!(tool.variables["value"], 40);
    assert_eq!(tool.variables["result"], 41);
    tool.resume_debug(ScriptDebugCommand::Continue).unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert!(tool.preview.is_some());
    assert_eq!(
        tool.published[0].value,
        freeorbit_core::ScriptResultValue::Unsigned { value: 41 }
    );
    assert!(!document.can_undo());
}

#[test]
fn desktop_step_over_skips_function_but_honors_its_breakpoint() {
    for breakpoint in ["6", "6, 2"] {
        let (mut tool, mut jobs, mut document, owner) = setup();
        tool.source = "function add n\nreturn $n+1\nendfunction\n\nlet value 40\ncall result add $value\npublish result $result".into();
        tool.set_debug_configuration(breakpoint, false);
        tool.debug(
            &mut jobs,
            document.snapshot(),
            0,
            owner,
            environment(&document, owner),
        )
        .unwrap();
        assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 6);
        tool.resume_debug(ScriptDebugCommand::StepOver).unwrap();
        let line = wait_for_pause(&mut tool, &mut jobs, &mut document);
        if breakpoint.contains(',') {
            assert_eq!(line, 2);
            assert_eq!(
                tool.debug.as_ref().unwrap().state.as_ref().unwrap().reason,
                ScriptDebugReason::Breakpoint
            );
            tool.resume_debug(ScriptDebugCommand::StepOut).unwrap();
            assert_eq!(wait_for_pause(&mut tool, &mut jobs, &mut document), 7);
        } else {
            assert_eq!(line, 7);
        }
        tool.cancel(&jobs);
        tool.handle_event(finish(&mut jobs), Some(&mut document))
            .unwrap();
        assert!(tool.preview.is_none());
        assert!(!document.can_undo());
    }
}

#[test]
fn compact_function_stack_dialog_does_not_widen_on_content_growth_or_scrolling() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    for (language, viewport) in [
        (Language::English, egui::vec2(800.0, 600.0)),
        (Language::SimplifiedChinese, egui::vec2(800.0, 600.0)),
        (Language::English, egui::vec2(420.0, 460.0)),
        (Language::SimplifiedChinese, egui::vec2(420.0, 460.0)),
    ] {
        let (mut tool, mut jobs, mut document, owner) = setup();
        tool.open();
        tool.source = "function f\nreturn 1\nendfunction\ncall value f".into();
        tool.set_debug_configuration("2", false);
        tool.debug(
            &mut jobs,
            document.snapshot(),
            0,
            owner,
            environment(&document, owner),
        )
        .unwrap();
        wait_for_pause(&mut tool, &mut jobs, &mut document);
        let context = egui::Context::default();
        let mut width = None;
        for size in [8, 8, 8192, 8192, 8192] {
            let state = tool.debug.as_mut().unwrap().state.as_mut().unwrap();
            state.statement = "x".repeat(size);
            for frame in &mut state.frames {
                frame.name = "N".repeat(64);
                frame.variables.insert("V".repeat(64), u64::MAX);
            }
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, viewport)),
                ..Default::default()
            };
            input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(300.0, 300.0)));
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            });
            context
                .run_ui(input, |_| {
                    tool.show(&context, language, true);
                })
                .drop_without_applying_deltas();
            let rect = context
                .memory(|memory| memory.area_rect(egui::Id::new("script_workspace")))
                .unwrap();
            let initial = *width.get_or_insert(rect.width());
            assert!(
                rect.width() <= initial + 0.1,
                "content widened window: {rect:?}"
            );
            assert!(
                rect.left() >= 0.0
                    && rect.right() <= viewport.x + 0.1
                    && rect.top() >= 0.0
                    && rect.bottom() <= viewport.y + 0.1,
                "window escaped viewport: {rect:?}"
            );
        }
        tool.cancel(&jobs);
        tool.handle_event(finish(&mut jobs), Some(&mut document))
            .unwrap();
    }
}
