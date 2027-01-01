use super::tests::{environment, finish, setup};
use super::*;
use freeorbit_core::{Document, MemorySource, ScriptDebugCommand};
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const SOURCE: &str =
    include_str!("../../../../../examples/scripts/layouts/record-inspector.fobscript");
const LIBRARY: &str = include_str!("../../../../../examples/scripts/layouts/lib/records.fobscript");
const FIXTURE: &[u8] = b"\x02\x03One\x01\x64\x00\x03Two\x00";

#[test]
fn parameterized_layout_file_loads_and_previews_before_a_single_atomic_apply() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/scripts/layouts/record-inspector.fobscript");
    let loaded = source_files::load(&path, None, &AtomicBool::new(false)).unwrap();
    assert_eq!(loaded.modules.len(), 1);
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
        tool.generated_structure()[0].children[1].children[0].size,
        7
    );
    assert_eq!(
        tool.generated_structure()[0].children[1].children[1].size,
        5
    );
    assert!(tool.values.contains_key("packet"));
    assert!(!doc.can_undo());
    tool.apply_preview(Some(&mut doc)).unwrap();
    assert!(!doc.can_undo());
    tool.set_source_bundle(
        &format!("write_u16le 6 300\n{SOURCE}"),
        BTreeMap::from([("lib/records.fobscript".into(), LIBRARY.into())]),
    );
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
    assert_eq!(doc.read(0, FIXTURE.len()).unwrap(), FIXTURE);
    tool.apply_preview(Some(&mut doc)).unwrap();
    assert_eq!(doc.read(6, 2).unwrap(), 300_u16.to_le_bytes());
    doc.undo().unwrap();
    assert!(!doc.can_undo());
    assert_eq!(doc.read(0, FIXTURE.len()).unwrap(), FIXTURE);
}

#[test]
fn layout_worker_pauses_in_library_with_real_frames_and_compact_window_bounds() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    let (mut tool, mut jobs, _, owner) = setup();
    let mut doc = Document::new(Arc::new(MemorySource::new(FIXTURE.to_vec())));
    tool.set_source_bundle(
        SOURCE,
        BTreeMap::from([("lib/records.fobscript".into(), LIBRARY.into())]),
    );
    let line = LIBRARY
        .lines()
        .position(|line| line == "field code u16le")
        .unwrap()
        + 1;
    tool.set_debug_configuration(&format!("lib/records.fobscript:{line}"), false);
    tool.set_watch_expression("$name_length + $version");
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
    assert_eq!(state.frames.len(), 3);
    assert_eq!(state.frames[2].name, "Wire::Entry");
    assert_eq!(state.evaluate_watch("$name_length + $version").unwrap(), 5);
    tool.open();
    for language in [Language::English, Language::SimplifiedChinese] {
        let context = egui::Context::default();
        crate::ui::theme::configure(&context);
        let mut initial = None;
        for frame in 0..6 {
            tool.structure[0].r#type =
                format!("{}Packet", "long_layout_namespace::".repeat(frame * 4));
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
                delta: egui::vec2(0.0, -120.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            });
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
    assert_eq!(tool.generated_structure()[0].r#type, "Wire::Packet");
    assert!(!doc.can_undo());
}
