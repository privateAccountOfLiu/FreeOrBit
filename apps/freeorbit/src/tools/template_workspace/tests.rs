use super::*;
use freeorbit_core::{
    Document, JobEvent, JobManager, MemorySource, SessionId, TemplateDebugReason,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const SOURCE: &str = include_str!("../../../../../templates/reusable-sequence.json");

fn setup() -> (TemplateWorkspace, JobManager, Document, JobOwner) {
    let document = Document::new(Arc::new(MemorySource::new(vec![
        2, b'x', 0, 3, 0, b'y', 0, 4, 0,
    ])));
    let owner = JobOwner {
        session_id: SessionId::new(),
        revision: document.revision(),
        source_generation: document.source_generation(),
    };
    (
        TemplateWorkspace::default(),
        JobManager::new(1, 4),
        document,
        owner,
    )
}

fn terminal(jobs: &mut JobManager) -> JobEvent {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        for event in jobs.poll() {
            if event.is_terminal() {
                return event;
            }
        }
        assert!(Instant::now() < deadline, "job did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn pause(tool: &mut TemplateWorkspace, jobs: &mut JobManager) -> String {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        for event in jobs.poll() {
            assert!(!event.is_terminal(), "debugger ended before pause");
            tool.handle_event(event, true);
        }
        tool.poll();
        if let Some(state) = &tool.state {
            return state.path.clone();
        }
        assert!(Instant::now() < deadline, "debugger did not pause");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn asynchronous_preview_is_read_only_and_has_a_distinct_result_type() {
    let (mut tool, mut jobs, document, owner) = setup();
    tool.submit(&mut jobs, document.snapshot(), owner, SOURCE.into(), false)
        .unwrap();
    let event = terminal(&mut jobs);
    assert!(tool.accepts(&event));
    assert!(matches!(&event,JobEvent::Finished {result,..} if result.is::<DraftResult>()));
    let completion = tool
        .handle_event(event, tool.matches(&document, Some(SOURCE)))
        .unwrap();
    assert_eq!(completion.owner, owner);
    assert_eq!(completion.source, SOURCE);
    assert!(completion.preview.unwrap().analysis.diagnostics.is_empty());
    assert!(!document.can_undo());
    assert!(!tool.running());
}

#[test]
fn field_step_over_and_out_use_real_worker_suspension() {
    let (mut tool, mut jobs, document, owner) = setup();
    tool.submit(&mut jobs, document.snapshot(), owner, SOURCE.into(), true)
        .unwrap();
    assert_eq!(pause(&mut tool, &mut jobs), "records");
    assert!(!document.can_undo());
    tool.resume(TemplateDebugCommand::StepInto).unwrap();
    assert_eq!(pause(&mut tool, &mut jobs), "records[0]");
    tool.resume(TemplateDebugCommand::StepOver).unwrap();
    assert_eq!(pause(&mut tool, &mut jobs), "records[1]");
    tool.resume(TemplateDebugCommand::StepInto).unwrap();
    assert_eq!(pause(&mut tool, &mut jobs), "records[1].label");
    tool.resume(TemplateDebugCommand::StepOut).unwrap();
    let completion = tool.handle_event(terminal(&mut jobs), true).unwrap();
    assert!(completion.preview.is_ok());
    assert!(!tool.running());
    assert!(tool.state.is_none());
}

#[test]
fn wildcard_breakpoint_configuration_can_skip_entry() {
    let (mut tool, mut jobs, document, owner) = setup();
    tool.breakpoints = "records[*].code".into();
    tool.pause_on_entry = false;
    tool.submit(&mut jobs, document.snapshot(), owner, SOURCE.into(), true)
        .unwrap();
    assert_eq!(pause(&mut tool, &mut jobs), "records[0].code");
    assert_eq!(
        tool.state.as_ref().unwrap().reason,
        TemplateDebugReason::Breakpoint
    );
    tool.resume(TemplateDebugCommand::Continue).unwrap();
    assert_eq!(pause(&mut tool, &mut jobs), "records[1].code");
    tool.cancel(&jobs);
    let event = terminal(&mut jobs);
    assert!(tool.accepts(&event));
    assert!(tool.handle_event(event, true).is_none());
    assert!(!tool.running());
    assert!(!document.can_undo());
}

#[test]
fn stale_document_replaced_document_and_changed_or_closed_draft_are_rejected() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.submit(&mut jobs, document.snapshot(), owner, SOURCE.into(), false)
        .unwrap();
    assert!(!tool.matches(&document, Some("{}")));
    assert!(!tool.matches(&document, None));
    let replaced = Document::new(Arc::new(MemorySource::new(vec![0; 9])));
    assert!(!tool.matches(&replaced, Some(SOURCE)));
    document.overwrite(0, &[1]).unwrap();
    assert!(!tool.matches(&document, Some(SOURCE)));
    let completion = tool.handle_event(terminal(&mut jobs), false).unwrap();
    assert!(completion.preview.is_err());
}

#[test]
fn replacing_a_paused_task_reclaims_worker_and_ignores_retired_result() {
    let (mut tool, mut jobs, document, owner) = setup();
    tool.submit(&mut jobs, document.snapshot(), owner, SOURCE.into(), true)
        .unwrap();
    pause(&mut tool, &mut jobs);
    tool.submit(&mut jobs, document.snapshot(), owner, SOURCE.into(), false)
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut completed = 0;
    while jobs.active_count() > 0 {
        for event in jobs.poll() {
            if let Some(result) = tool.handle_event(event, true) {
                assert!(result.preview.is_ok());
                completed += 1;
            }
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(completed, 1);
    assert!(!tool.running());
}

#[test]
fn shutdown_reclaims_a_paused_worker_without_a_ui_command() {
    let (mut tool, mut jobs, document, owner) = setup();
    tool.submit(&mut jobs, document.snapshot(), owner, SOURCE.into(), true)
        .unwrap();
    pause(&mut tool, &mut jobs);
    let start = Instant::now();
    drop(jobs);
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn malformed_json_and_oversized_requests_do_not_install_results() {
    let (mut tool, mut jobs, document, owner) = setup();
    assert!(
        tool.submit(
            &mut jobs,
            document.snapshot(),
            owner,
            " ".repeat(1024 * 1024 + 1),
            false
        )
        .is_err()
    );
    assert!(!tool.running());
    tool.submit(&mut jobs, document.snapshot(), owner, "{}".into(), false)
        .unwrap();
    assert!(
        tool.handle_event(terminal(&mut jobs), true)
            .unwrap()
            .preview
            .is_err()
    );
}

#[test]
fn compact_debug_window_width_stays_fixed_when_observations_grow_and_scroll() {
    use eframe::egui;
    let (mut tool, mut jobs, document, owner) = setup();
    tool.submit(&mut jobs, document.snapshot(), owner, SOURCE.into(), true)
        .unwrap();
    pause(&mut tool, &mut jobs);
    let context = egui::Context::default();
    let mut initial_width = None;
    for length in [8, 8, 8192, 8192, 8192] {
        let state = tool.state.as_mut().unwrap();
        state.path = "x".repeat(length);
        state.name = "N".repeat(256);
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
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
                tool.show(&context, crate::ui::i18n::Language::English, true);
            })
            .drop_without_applying_deltas();
        let rect = context
            .memory(|memory| memory.area_rect(egui::Id::new("template_debugger")))
            .unwrap();
        assert!(rect.width() <= 704.1, "window grew to {}", rect.width());
        assert!(
            rect.left() >= 0.0
                && rect.right() <= 800.1
                && rect.top() >= 0.0
                && rect.bottom() <= 600.1,
            "window escaped viewport: {rect:?}"
        );
        let baseline = *initial_width.get_or_insert(rect.width());
        assert!(
            rect.width() <= baseline + 0.1,
            "content widened the debugger"
        );
    }
    tool.cancel(&jobs);
    tool.handle_event(terminal(&mut jobs), true);
}
