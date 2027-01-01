use super::tests::{environment, finish, setup};
use super::*;
use freeorbit_core::{Document, MemorySource, ScriptDebugCommand};
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const SOURCE: &str = include_str!("../../../../../examples/scripts/dynamic-record-array.fobscript");
const FIXTURE: &[u8] = &[2, 100, 0, 1, 10, 0, 200, 0, 3, 20, 0];

#[test]
fn dynamic_record_example_runs_through_loader_preview_and_atomic_apply() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/scripts/dynamic-record-array.fobscript");
    let loaded = source_files::load(&path, None, &AtomicBool::new(false)).unwrap();
    let (mut tool, mut jobs, _, owner) = setup();
    let mut doc = Document::new(Arc::new(MemorySource::new(FIXTURE.to_vec())));
    tool.set_source_bundle(&loaded.source, loaded.modules);
    tool.preview(
        &mut jobs,
        doc.snapshot(),
        0,
        owner,
        environment(&doc, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut doc))
        .unwrap();
    assert_eq!(
        tool.generated_structure()[0].children[1].children[1].offset,
        6
    );
    assert_eq!(tool.values["entries"].type_name(), "array");
    tool.apply_preview(Some(&mut doc)).unwrap();
    assert!(!doc.can_undo());
    tool.set_source(&format!("write_u16le 1 300\n{SOURCE}"));
    tool.preview(
        &mut jobs,
        doc.snapshot(),
        0,
        owner,
        environment(&doc, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut doc))
        .unwrap();
    assert_eq!(
        tool.generated_structure()[0].children[1].children[0].children[0].value,
        "300"
    );
    assert_eq!(doc.read(0, FIXTURE.len()).unwrap(), FIXTURE);
    tool.apply_preview(Some(&mut doc)).unwrap();
    assert_eq!(doc.read(1, 2).unwrap(), 300_u16.to_le_bytes());
    doc.undo().unwrap();
    assert!(!doc.can_undo());
    assert_eq!(doc.read(0, FIXTURE.len()).unwrap(), FIXTURE);
}

#[test]
fn desktop_debugger_observes_nested_array_and_compact_views_remain_bounded() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    let (mut tool, mut jobs, _, owner) = setup();
    let mut doc = Document::new(Arc::new(MemorySource::new(FIXTURE.to_vec())));
    tool.set_source(SOURCE);
    let line = SOURCE.lines().position(|line| line == "endstruct").unwrap() + 1;
    tool.set_debug_configuration(&line.to_string(), false);
    tool.set_watch_expression("$entries[1].payload.count");
    tool.debug(
        &mut jobs,
        doc.snapshot(),
        0,
        owner,
        environment(&doc, owner),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !tool.debug_paused() {
        tool.poll_debug(&jobs, Some(&doc));
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let state = tool.debug.as_ref().unwrap().state.as_ref().unwrap();
    assert_eq!(
        state.evaluate_watch("$entries[1].payload.count").unwrap(),
        20
    );
    assert_eq!(state.structure[0].children[1].children.len(), 2);
    tool.open();
    for language in [Language::English, Language::SimplifiedChinese] {
        let context = egui::Context::default();
        crate::ui::theme::configure(&context);
        let mut initial = None;
        for frame in 0..6 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(420.0, 460.0),
                )),
                ..Default::default()
            };
            input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(280.0, 280.0)));
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -100.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            });
            // Presentation-only stress: progressively longer nested type labels
            // do not alter the suspended worker's actual observations.
            tool.structure[0].children[1].r#type =
                format!("{}Entry[2]", "LongLibraryName::".repeat(frame * 4));
            context
                .run_ui(input, |_| {
                    tool.show(&context, language, false);
                })
                .drop_without_applying_deltas();
            let rect = context
                .memory(|m| m.area_rect(egui::Id::new("script_workspace")))
                .unwrap();
            let width = *initial.get_or_insert(rect.width());
            assert!(
                rect.width() <= width + 0.1 && rect.right() <= 420.1 && rect.bottom() <= 460.1,
                "{rect:?}"
            );
        }
    }
    tool.resume_debug(ScriptDebugCommand::Continue).unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut doc))
        .unwrap();
    assert_eq!(tool.generated_structure()[0].children[1].r#type, "Entry[2]");
    assert!(!doc.can_undo());
}
