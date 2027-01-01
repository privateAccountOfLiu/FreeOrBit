use super::tests::{environment, finish, setup};
use super::*;
use freeorbit_core::{ScriptDebugCommand, ScriptDebugReason};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn fixture() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/scripts/modules/record-inspector.fobscript")
}

#[test]
fn namespace_examples_load_once_per_physical_file_and_run_through_the_desktop_worker() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/scripts/namespaces/record-inspector.fobscript");
    let loaded = source_files::load(&path, None, &AtomicBool::new(false)).unwrap();
    assert_eq!(loaded.modules.len(), 3);
    let (mut tool, mut jobs, mut document, owner) = setup();
    document.overwrite(0, &[1, 2, 3]).unwrap();
    let owner = freeorbit_core::JobOwner {
        revision: document.revision(),
        ..owner
    };
    tool.set_source_bundle(&loaded.source, loaded.modules);
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert_eq!(tool.types.len(), 8);
    assert_eq!(tool.variables["little_width"], 3);
    assert!(tool.output.contains("Little=513, Big=258"));
    assert_eq!(document.read(0, 3).unwrap(), [1, 2, 3]);
}

#[test]
fn namespace_debug_pause_exposes_scoped_watches_and_does_not_grow_on_long_labels() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source_bundle(
        "import \"lib.fobscript\" as N\ncall n N::f",
        std::collections::BTreeMap::from([(
            "lib.fobscript".into(),
            "typedef Word u8\nfunction f\nreturn sizeof(\"Word\")\nendfunction".into(),
        )]),
    );
    tool.set_debug_configuration("lib.fobscript:3", false);
    tool.set_watch_expression("sizeof(\"Word\")");
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !tool.debug_paused() {
        tool.poll_debug(&jobs, Some(&document));
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let state = tool.debug.as_ref().unwrap().state.as_ref().unwrap();
    assert_eq!(state.namespace, "N");
    assert_eq!(state.evaluate_watch("sizeof(\"Word\")").unwrap(), 1);
    tool.open();
    for language in [Language::English, Language::SimplifiedChinese] {
        let context = egui::Context::default();
        crate::ui::theme::configure(&context);
        let mut initial = None;
        for index in 1..=6 {
            // Synthetic presentation stress: the paused worker itself remains unchanged.
            tool.debug
                .as_mut()
                .unwrap()
                .state
                .as_mut()
                .unwrap()
                .namespace = std::iter::repeat_n("long_namespace_".repeat(8), index)
                .collect::<Vec<_>>()
                .join("::");
            context
                .run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(420.0, 460.0),
                        )),
                        ..Default::default()
                    },
                    |_| {
                        tool.show(&context, language, false);
                    },
                )
                .drop_without_applying_deltas();
            let rect = context
                .memory(|memory| memory.area_rect(egui::Id::new("script_workspace")))
                .unwrap();
            let width = *initial.get_or_insert(rect.width());
            assert!(
                rect.width() <= width + 0.1 && rect.right() <= 420.1 && rect.bottom() <= 460.1,
                "{rect:?}"
            );
        }
    }
    tool.resume_debug(ScriptDebugCommand::Continue).unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert_eq!(tool.variables["n"], 1);
}

#[test]
fn script_library_loader_handles_nested_imports_and_reload_preserves_editor_source() {
    let source = source_files::load(&fixture(), None, &AtomicBool::new(false)).unwrap();
    assert_eq!(source.modules.len(), 2);
    assert!(source.modules.contains_key("lib/types.fobscript"));
    let edited = "import \"lib/types.fobscript\"\nlet state $RecordState.Error";
    let reloaded =
        source_files::load(&fixture(), Some(edited.into()), &AtomicBool::new(false)).unwrap();
    assert_eq!(reloaded.source, edited);
    assert_eq!(reloaded.modules.len(), 1);
}

#[test]
fn loader_checks_cancellation_utf8_sizes_and_relative_path_escape() {
    assert!(source_files::load(&fixture(), None, &AtomicBool::new(true)).is_err());
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("main.fobscript");
    for source in [
        b"\xFF".as_slice(),
        "#".repeat(65537).as_bytes(),
        b"import \"../other.fobscript\"",
    ] {
        std::fs::write(&root, source).unwrap();
        assert!(source_files::load(&root, None, &AtomicBool::new(false)).is_err());
    }
    std::fs::write(&root, "import \"bad.fobscript\"").unwrap();
    std::fs::write(directory.path().join("bad.fobscript"), "write 0 FF").unwrap();
    assert!(
        source_files::load(&root, None, &AtomicBool::new(false))
            .unwrap_err()
            .contains("only declare")
    );
}

#[test]
fn source_load_job_is_read_only_and_stale_editor_changes_reject_it() {
    let (mut tool, mut jobs, document, owner) = setup();
    tool.load_source(&mut jobs, owner, Some(fixture())).unwrap();
    tool.handle_event(finish(&mut jobs), None).unwrap();
    assert_eq!(tool.modules.len(), 2);
    assert!(tool.source_path.is_some());
    assert!(tool.reveal_source);
    assert_eq!(document.read(0, 1).unwrap(), [0]);
    assert!(!document.can_undo());
    tool.load_source(&mut jobs, owner, None).unwrap();
    let event = finish(&mut jobs);
    tool.source.push_str("\nmessage newer");
    tool.source_changed();
    assert!(tool.handle_event(event, None).is_err());
    assert!(tool.source.ends_with("message newer"));
    assert!(tool.job.is_none());
}

#[test]
fn preview_rejects_changed_libraries_and_direct_run_rejects_changed_source() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "import \"edit.fobscript\"\ncall n edit".into();
    tool.modules.insert(
        "edit.fobscript".into(),
        "function edit\nwrite 0 FF\nendfunction".into(),
    );
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    tool.modules.insert(
        "edit.fobscript".into(),
        "function edit\nwrite 0 EE\nendfunction".into(),
    );
    assert!(tool.preview_owner().is_none());
    assert!(tool.apply_preview(Some(&mut document)).is_err());
    assert!(!document.can_undo());
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.source.push_str("\nmessage changed");
    assert!(tool.handle_event(event, Some(&mut document)).is_err());
    assert_eq!(document.read(0, 1).unwrap(), [0]);
}

#[test]
fn module_breakpoints_drive_real_desktop_worker_and_readonly_source_context() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "import \"lib/helper.fobscript\"\ncall n increment 4".into();
    tool.modules.insert(
        "lib/helper.fobscript".into(),
        "function increment x\nreturn $x+1\nendfunction".into(),
    );
    tool.set_debug_configuration("lib/helper.fobscript:2", false);
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        tool.poll_debug(&jobs, Some(&document));
        if tool.debug_paused() {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let state = tool.debug.as_ref().unwrap().state.as_ref().unwrap();
    assert_eq!(state.source.as_deref(), Some("lib/helper.fobscript"));
    assert_eq!(state.line, 2);
    assert_eq!(state.reason, ScriptDebugReason::Breakpoint);
    assert_eq!(state.frames[0].line, 2);
    tool.resume_debug(ScriptDebugCommand::Continue).unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert_eq!(tool.variables["n"], 5);
    assert_eq!(
        tool.preview.as_ref().unwrap().execution.modules,
        ["lib/helper.fobscript"]
    );
    assert!(!document.can_undo());
}

#[test]
fn desktop_breakpoint_parser_distinguishes_root_and_library_locations() {
    let options = debugger::parse_breakpoints("5, lib/helper.fobscript:2, 8").unwrap();
    assert_eq!(options.breakpoints, [5, 8]);
    assert_eq!(options.module_breakpoints["lib/helper.fobscript"], [2]);
    for invalid in [
        "lib/helper.fobscript:0",
        "../helper.fobscript:2",
        "C:/helper.fobscript:2",
        "helper:2",
    ] {
        assert!(debugger::parse_breakpoints(invalid).is_err());
    }
}

#[test]
fn growing_library_paths_and_scrolling_keep_compact_window_width_fixed() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    for language in [Language::English, Language::SimplifiedChinese] {
        let context = egui::Context::default();
        let mut tool = ScriptTool {
            visible: true,
            ..Default::default()
        };
        let viewport = egui::vec2(420.0, 460.0);
        let mut initial_width = None;
        for frame in 0..10 {
            tool.source_path = Some(std::path::PathBuf::from(format!(
                "D:/{}main.fobscript",
                "很长目录名称/".repeat(frame + 1)
            )));
            tool.modules.insert(
                format!("{}{}.fobscript", "library_".repeat(24), frame),
                "function helper\nreturn 1\nendfunction".into(),
            );
            tool.reveal_source = true;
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
                    tool.show(&context, language, false);
                })
                .drop_without_applying_deltas();
            let rect = context
                .memory(|memory| memory.area_rect(egui::Id::new("script_workspace")))
                .unwrap();
            let width = *initial_width.get_or_insert(rect.width());
            assert!(rect.width() <= width + 0.1, "{rect:?}");
            assert!(rect.right() <= viewport.x + 0.1 && rect.bottom() <= viewport.y + 0.1);
        }
    }
}
