use super::*;

fn temporary_file(name: &str, data: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "freeorbit-{name}-{}-{}.bin",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::write(&path, data).unwrap();
    path
}

fn tab(data: &[u8]) -> DocumentTab {
    let document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
    DocumentTab::from_file(document, Path::new("test.bin"))
}

#[test]
fn published_script_range_navigates_original_session_and_rejects_stale_results() {
    let mut app = FreeOrBitApp::default();
    app.sessions.tabs[0] = tab(&[1, 2, 3, 4]);
    let owner = app.sessions.tabs[0].job_owner();
    app.sessions.tabs.push(tab(&[9, 9]));
    app.sessions.activate(1);
    app.navigate_script_result(
        owner,
        freeorbit_core::ScriptResultRange { offset: 1, size: 2 },
    )
    .unwrap();
    assert_eq!(app.current().session_id, owner.session_id);
    assert_eq!(app.current().view.cursor, 2);
    assert_eq!(app.current().selection(), Some((1, 3)));

    assert!(
        app.navigate_script_result(
            owner,
            freeorbit_core::ScriptResultRange {
                offset: u64::MAX,
                size: 2
            }
        )
        .is_err()
    );
    app.current_mut().document.overwrite(0, &[0xFF]).unwrap();
    assert!(
        app.navigate_script_result(
            owner,
            freeorbit_core::ScriptResultRange { offset: 1, size: 2 }
        )
        .is_err()
    );
}

#[test]
fn draft_preview_navigation_keeps_the_active_template_and_rejects_stale_documents() {
    let mut app = FreeOrBitApp::default();
    app.sessions.tabs[0] = tab(&[1, 2, 3, 4]);
    let active = r#"{"schema_version":1,"id":"active.template","name":"Active","fields":[{"id":"value","name":"Value","at":0,"kind":{"type":"scalar","dtype":"u8"}}]}"#;
    let current = app.current_mut();
    current
        .structure
        .load_json_text(active, &current.document)
        .unwrap();
    current
        .structure
        .ensure_analysis(&current.document)
        .unwrap();
    current.structure.selected_path = Some("value".into());
    let version =
        crate::ui::panels::structure::PreviewDocumentVersion::capture(&app.current().document);

    app.handle_structure_action(StructureAction::NavigatePreviewRange {
        offset: 1,
        size: 2,
        version,
    });
    assert_eq!(app.current().view.cursor, 2);
    assert_eq!(app.current().selection(), Some((1, 3)));
    assert_eq!(
        app.current().structure.selected_path.as_deref(),
        Some("value")
    );
    assert_eq!(
        app.current()
            .structure
            .analysis()
            .unwrap()
            .template
            .as_ref()
            .unwrap()
            .id,
        "active.template"
    );

    app.handle_structure_action(StructureAction::NavigatePreviewRange {
        offset: 4,
        size: 1,
        version,
    });
    assert_eq!(app.current().view.cursor, 2);
    assert!(app.error.as_deref().unwrap().contains("no available bytes"));

    app.current_mut().document.overwrite(0, &[9]).unwrap();
    app.handle_structure_action(StructureAction::NavigatePreviewRange {
        offset: 0,
        size: 1,
        version,
    });
    assert_eq!(app.current().view.cursor, 2);
    assert!(app.error.as_deref().unwrap().contains("stale"));

    app.sessions.tabs.push(tab(&[8, 8, 8, 8]));
    app.sessions.activate(1);
    app.handle_structure_action(StructureAction::NavigatePreviewRange {
        offset: 3,
        size: 1,
        version,
    });
    assert_eq!(app.current().view.cursor, 0);
    assert!(app.error.as_deref().unwrap().contains("stale"));
}

#[test]
fn goto_parser_supports_explicit_address_modes() {
    assert_eq!(
        parse_goto_address("rva:0x1234"),
        Ok((GoToAddressMode::RelativeVirtualAddress, 0x1234))
    );
    assert_eq!(
        parse_goto_address("PA: 512"),
        Ok((GoToAddressMode::PhysicalAddress, 512))
    );
    assert_eq!(
        parse_goto_address("0x40"),
        Ok((GoToAddressMode::Auto, 0x40))
    );
    assert!(parse_goto_address("va:nope").is_err());
    assert_eq!(
        parse_module_goto("module:kernel32.dll+0x123"),
        Some(("kernel32.dll", 0x123))
    );
    assert_eq!(parse_module_goto("module:+1"), None);
}

#[test]
fn static_analysis_is_available_for_supported_binary_and_memory_sources() {
    assert_eq!(
        string_source_kind(&tab(b"MZ\0\0\0\0\0\0")),
        Some(StringSourceKind::Pe)
    );
    assert_eq!(
        string_source_kind(&tab(b"\x7FELF\x02\x01\x01\0")),
        Some(StringSourceKind::Elf)
    );
    assert_eq!(
        string_source_kind(&tab(&[0xCF, 0xFA, 0xED, 0xFE, 0, 0, 0, 0])),
        Some(StringSourceKind::MachO)
    );
    assert_eq!(string_source_kind(&tab(b"plain data")), None);

    let mut memory = tab(b"opened memory");
    memory.address_base = Some(0x7FF6_0000_0000);
    assert_eq!(string_source_kind(&memory), Some(StringSourceKind::Memory));
}

#[test]
fn command_palette_matches_titles_keywords_and_localized_labels() {
    assert_eq!(
        command_matches("static analysis", Language::English),
        vec![AppCommand::StaticAnalysis]
    );
    assert_eq!(
        command_matches("静态分析", Language::SimplifiedChinese),
        vec![AppCommand::StaticAnalysis]
    );
    assert_eq!(
        command_matches("live process", Language::English),
        vec![AppCommand::OpenProcess]
    );
    assert_eq!(
        command_matches("比较 工作区", Language::SimplifiedChinese),
        vec![AppCommand::CompareWorkspace]
    );
    assert_eq!(
        command_matches("ctrl+w", Language::English),
        vec![AppCommand::CloseTab]
    );
    assert!(command_matches("definitely absent", Language::English).is_empty());
    assert_eq!(
        command_matches("", Language::English).len(),
        AppCommand::ALL.len()
    );
}

#[test]
fn static_analysis_header_stays_inside_narrow_panels() {
    for language in [Language::English, Language::SimplifiedChinese] {
        for scanning in [false, true] {
            let mut app = FreeOrBitApp {
                preferences: preferences::AppPreferences {
                    language,
                    ..Default::default()
                },
                ..Default::default()
            };
            app.current_mut().name = "a-long-document-name-for-static-analysis.bin".repeat(3);
            if scanning {
                app.current_mut().static_analysis.cache.begin_scan();
            }
            let context = egui::Context::default();
            let output = context.run_ui(Default::default(), |ui| {
                let panel = ui.scope_builder(
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        ui.cursor().min,
                        egui::vec2(260.0, 600.0),
                    )),
                    |ui| app.static_analysis_tab_ui(ui),
                );
                assert!(
                    panel.response.rect.width() <= 260.1,
                    "{:?}",
                    panel.response.rect
                );
            });
            output.drop_without_applying_deltas();
        }
    }
}

fn finish_analysis_jobs(app: &mut FreeOrBitApp) {
    let context = egui::Context::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    loop {
        app.poll_jobs(&context);
        if app.jobs.active_count() == 0 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "analysis job timed out"
        );
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[test]
fn static_analysis_result_follows_session_when_tabs_reorder() {
    let mut app = FreeOrBitApp::default();
    app.sessions.tabs[0] = tab(b"target-analysis-text\0");
    let session = app.sessions.tabs[0].session_id;
    app.sessions.tabs.push(tab(b"different-session\0"));
    app.start_static_analysis();
    assert!(app.error.is_none());
    app.sessions.tabs.swap(0, 1);
    finish_analysis_jobs(&mut app);
    assert!(
        app.sessions.tabs[0]
            .static_analysis
            .cache
            .report()
            .is_none()
    );
    assert_eq!(app.sessions.tabs[1].session_id, session);
    assert!(
        app.sessions.tabs[1]
            .static_analysis
            .cache
            .report()
            .is_some()
    );
}

#[test]
fn orf_remains_bound_to_original_session_when_active_tab_changes() {
    let mut app = FreeOrBitApp::default();
    app.sessions.tabs[0] = tab(&[1, 2, 3, 4]);
    let original = JobOwner {
        session_id: app.sessions.tabs[0].session_id,
        revision: 0,
        source_generation: 0,
    };
    app.sessions.tabs.push(tab(&[9, 9]));
    app.open_orf();
    app.sessions.tabs.swap(0, 1);
    app.start_orf_scan();
    finish_analysis_jobs(&mut app);
    assert_eq!(
        app.analysis_tools.orf.bound_session(),
        Some(original.session_id)
    );
    assert!(app.analysis_tools.orf.result_is_current(original));
    assert_eq!(app.analysis_tools.orf.result_count(), 4);
}

#[test]
fn orf_result_after_edit_is_discarded() {
    let mut app = FreeOrBitApp::default();
    app.sessions.tabs[0] = tab(&[1, 2, 3, 4]);
    app.open_orf();
    app.start_orf_scan();
    app.sessions.tabs[0].document.overwrite(0, &[9]).unwrap();
    finish_analysis_jobs(&mut app);
    assert_eq!(app.analysis_tools.orf.result_count(), 0);
    assert!(app.error.as_deref().unwrap().contains("document changed"));
}

#[test]
fn static_analysis_discards_result_after_document_edit() {
    let mut app = FreeOrBitApp::default();
    app.sessions.tabs[0] = tab(b"original-analysis-text\0");
    app.start_static_analysis();
    app.sessions.tabs[0].document.overwrite(0, b"x").unwrap();
    finish_analysis_jobs(&mut app);
    assert!(
        app.sessions.tabs[0]
            .static_analysis
            .cache
            .report()
            .is_none()
    );
    assert!(app.error.as_deref().unwrap().contains("document changed"));
}

#[test]
fn reloading_file_invalidates_old_analysis_job_and_report() {
    let path = temporary_file("analysis-reload", b"old-analysis-text\0");
    let mut app = FreeOrBitApp::with_files(vec![path.clone()]);
    let session = app.sessions.tabs[0].session_id;
    app.start_static_analysis();
    assert!(app.reload_tab(0));
    assert_ne!(app.sessions.tabs[0].session_id, session);
    finish_analysis_jobs(&mut app);
    assert!(
        app.sessions.tabs[0]
            .static_analysis
            .cache
            .report()
            .is_none()
    );
    assert!(app.error.as_deref().unwrap().contains("document changed"));
    app.start_static_analysis();
    finish_analysis_jobs(&mut app);
    assert!(app.sessions.tabs[0].static_analysis.cache.is_current(0, 0));
    assert!(app.reload_tab(0));
    assert!(
        app.sessions.tabs[0]
            .static_analysis
            .cache
            .report()
            .is_none()
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn static_analysis_is_opened_beside_documents() {
    let mut app = FreeOrBitApp::default();
    let mut tree = dock::binary_preset();
    let inspector = tree.find_tab(&DockTab::Inspector).unwrap();
    tree.set_focused_node_and_surface(inspector.node_path());
    tree.push_to_focused_leaf(DockTab::StaticAnalysis);
    assert_ne!(
        tree.find_tab(&DockTab::StaticAnalysis).unwrap().node_path(),
        tree.find_tab(&DockTab::Documents).unwrap().node_path()
    );
    app.panels.reset(tree);
    app.open_static_analysis();

    let analysis = app
        .panels
        .tree()
        .find_tab(&DockTab::StaticAnalysis)
        .expect("analysis tab");
    let documents = app
        .panels
        .tree()
        .find_tab(&DockTab::Documents)
        .expect("documents tab");
    assert_eq!(analysis.node_path(), documents.node_path());
}

#[test]
fn inspector_table_rows_keep_long_values_inside_the_panel() {
    egui::Context::default()
        .run_ui(Default::default(), |ui| {
            let panel = ui.allocate_ui_with_layout(
                egui::vec2(220.0, 80.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    let response = inspector_table_row(
                        ui,
                        &[76.0, 136.0],
                        0,
                        "f64",
                        "1.7976931348623157e+308 with a very long diagnostic suffix",
                        true,
                    );
                    assert_eq!(response.rect.width(), 220.0);
                    assert!(response.rect.height() > widgets::tree_grid::ROW_HEIGHT);
                    assert!(ui.min_rect().width() <= 220.0);
                },
            );
            assert!(panel.response.rect.width() >= 220.0);
        })
        .drop_without_applying_deltas();
}

#[test]
fn compare_panel_renders_when_its_dock_leaf_is_almost_collapsed() {
    let left = Document::new(Arc::new(MemorySource::new(vec![0x41; 4096])));
    let mut right_bytes = vec![0x41; 4096];
    right_bytes[2048] = 0x42;
    let right = Document::new(Arc::new(MemorySource::new(right_bytes)));
    let mut app = FreeOrBitApp::default();
    app.analysis_tools
        .compare
        .preview("left.bin", "right.bin", left.snapshot(), right.snapshot())
        .unwrap();

    egui::__run_test_ui(|ui| {
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                ui.cursor().min,
                egui::vec2(360.0, 120.0),
            )),
            |ui| app.compare_tab_ui(ui),
        );
    });
}

#[test]
fn command_shortcuts_have_no_conflicts() {
    let mut seen = std::collections::HashSet::new();
    for command in AppCommand::ALL {
        let shortcut = command.shortcut();
        if shortcut.is_empty() {
            continue;
        }
        assert!(
            seen.insert(shortcut),
            "duplicate shortcut {shortcut} on {command:?}"
        );
    }
}

#[test]
fn tab_cycling_wraps_in_both_directions() {
    let mut app = FreeOrBitApp::default();
    app.new_document();
    app.new_document();
    assert_eq!(app.sessions.active_tab, 2);

    app.cycle_tab(false);
    assert_eq!(app.sessions.active_tab, 0);
    app.cycle_tab(true);
    assert_eq!(app.sessions.active_tab, 2);

    app.activate_tab(1);
    assert_eq!(app.sessions.active_tab, 1);
    app.activate_tab(usize::MAX);
    assert_eq!(app.sessions.active_tab, 1);
}

#[test]
fn structure_scalar_write_is_one_undoable_edit() {
    let mut app = FreeOrBitApp::default();
    app.sessions.restore(vec![tab(&[0x34, 0x12])], 0);
    let source = r#"{"schema_version":1,"id":"test.scalar_write","name":"Scalar write","matchers":[],"fields":[{"id":"root","name":"Root","at":0,"kind":{"type":"struct","size":2,"fields":[{"id":"value","name":"Value","at":0,"kind":{"type":"scalar","dtype":"u16le"}}]}}]}"#;
    let tab = app.current_mut();
    tab.structure.load_json_text(source, &tab.document).unwrap();
    app.handle_structure_action(StructureAction::WriteScalar {
        path: "root.value".to_owned(),
        offset: 0,
        dtype: freeorbit_core::ScalarType::U16le,
        value: "4661".to_owned(),
    });
    assert_eq!(app.current().document.read(0, 2).unwrap(), [0x35, 0x12]);
    assert!(app.current().document.can_undo());
    assert!(app.current_mut().document.undo().unwrap());
    assert_eq!(app.current().document.read(0, 2).unwrap(), [0x34, 0x12]);
    assert!(!app.current().document.can_undo());
}

#[test]
fn structure_bit_slice_write_preserves_neighbors_and_is_one_undoable_edit() {
    let mut app = FreeOrBitApp::default();
    app.sessions.restore(vec![tab(&[0x0B, 0x0A])], 0);
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/bitfield-header.json"
    ));
    let tab = app.current_mut();
    tab.structure.load_json_text(source, &tab.document).unwrap();
    let range = freeorbit_core::BitSliceRange {
        storage: freeorbit_core::ScalarType::U16le,
        lsb: 1,
        width: 3,
    };
    let action = |value: &str| StructureAction::WriteBitSlice {
        path: "flags.mode".to_owned(),
        offset: 0,
        range,
        value: value.to_owned(),
    };

    app.handle_structure_action(action("2"));
    assert_eq!(app.current().document.read(0, 2).unwrap(), [0x05, 0x0A]);
    assert_eq!(
        app.current().structure.selected_path.as_deref(),
        Some("flags.mode")
    );
    assert!(app.current_mut().document.undo().unwrap());
    assert_eq!(app.current().document.read(0, 2).unwrap(), [0x0B, 0x0A]);
    assert!(!app.current().document.can_undo());

    app.handle_structure_action(action("8"));
    assert_eq!(app.current().document.read(0, 2).unwrap(), [0x0B, 0x0A]);
    assert!(
        app.error
            .as_deref()
            .is_some_and(|error| error.contains("3 bits"))
    );

    app.current_mut().structure.clear();
    app.handle_structure_action(action("2"));
    assert_eq!(app.current().document.read(0, 2).unwrap(), [0x0B, 0x0A]);
    assert!(
        app.error
            .as_deref()
            .is_some_and(|error| error.contains("changed"))
    );
}

#[test]
fn structure_bytes_write_is_fixed_length_and_undoable() {
    let mut app = FreeOrBitApp::default();
    app.sessions.restore(vec![tab(b"ABCD")], 0);
    let source = r#"{"schema_version":1,"id":"test.bytes_write","name":"Bytes write","matchers":[],"fields":[{"id":"root","name":"Root","at":0,"kind":{"type":"struct","size":4,"fields":[{"id":"signature","name":"Signature","at":0,"kind":{"type":"bytes","length":4,"display":"hex"}}]}}]}"#;
    let tab = app.current_mut();
    tab.structure.load_json_text(source, &tab.document).unwrap();
    app.handle_structure_action(StructureAction::WriteBytes {
        path: "root.signature".to_owned(),
        offset: 0,
        size: 4,
        display: freeorbit_core::BytesDisplay::Hex,
        value: "44 45 41 44".to_owned(),
    });
    assert_eq!(app.current().document.read(0, 4).unwrap(), b"DEAD");
    assert_eq!(app.current().document.len(), 4);
    assert!(app.current_mut().document.undo().unwrap());
    assert_eq!(app.current().document.read(0, 4).unwrap(), b"ABCD");

    app.handle_structure_action(StructureAction::WriteBytes {
        path: "root.signature".to_owned(),
        offset: 0,
        size: 4,
        display: freeorbit_core::BytesDisplay::Hex,
        value: "4E 4F".to_owned(),
    });
    assert_eq!(app.current().document.read(0, 4).unwrap(), b"ABCD");
    assert!(
        app.error
            .as_deref()
            .is_some_and(|error| error.contains("exactly 4 bytes"))
    );

    app.handle_structure_action(StructureAction::WriteBytes {
        path: "root.signature".to_owned(),
        offset: 0,
        size: 4,
        display: freeorbit_core::BytesDisplay::Ascii,
        value: "ABCD".to_owned(),
    });
    assert_eq!(app.current().document.read(0, 4).unwrap(), b"ABCD");
    assert!(
        app.error
            .as_deref()
            .is_some_and(|error| error.contains("changed"))
    );
}

#[test]
fn structure_utf_text_writes_reparse_and_remain_one_undo_step() {
    let mut bytes = b"TEXT".to_vec();
    bytes.extend_from_slice("你好".as_bytes());
    bytes.extend_from_slice(&[0x2B, 0x73, 0x21, 0x00]);
    let mut app = FreeOrBitApp::default();
    app.sessions.restore(vec![tab(&bytes)], 0);
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/text-header.json"
    ));
    let tab = app.current_mut();
    tab.structure.load_json_text(source, &tab.document).unwrap();

    app.handle_structure_action(StructureAction::WriteBytes {
        path: "utf8_title".to_owned(),
        offset: 4,
        size: 6,
        display: freeorbit_core::BytesDisplay::Utf8,
        value: "世界".to_owned(),
    });
    assert_eq!(
        app.current().document.read(4, 6).unwrap(),
        "世界".as_bytes()
    );
    let tab = app.current_mut();
    assert_eq!(
        tab.structure.ensure_analysis(&tab.document).unwrap().fields[1].value,
        "世界"
    );
    assert!(app.current_mut().document.undo().unwrap());
    assert_eq!(
        app.current().document.read(4, 6).unwrap(),
        "你好".as_bytes()
    );

    app.handle_structure_action(StructureAction::WriteBytes {
        path: "utf16_note".to_owned(),
        offset: 10,
        size: 4,
        display: freeorbit_core::BytesDisplay::Utf16le,
        value: "狗?".to_owned(),
    });
    assert_eq!(
        app.current().document.read(10, 4).unwrap(),
        [0xD7, 0x72, 0x3F, 0]
    );
    assert!(app.current_mut().document.undo().unwrap());
    assert_eq!(
        app.current().document.read(10, 4).unwrap(),
        [0x2B, 0x73, 0x21, 0]
    );

    app.current_mut().document.overwrite(4, &[0xFF]).unwrap();
    app.handle_structure_action(StructureAction::WriteBytes {
        path: "utf8_title".to_owned(),
        offset: 4,
        size: 6,
        display: freeorbit_core::BytesDisplay::Utf8,
        value: "世界".to_owned(),
    });
    assert_eq!(app.current().document.read(4, 1).unwrap(), [0xFF]);
    assert!(
        app.error
            .as_deref()
            .is_some_and(|error| error.contains("changed"))
    );
}

#[test]
fn opening_files_reuses_only_the_initial_blank_tab() {
    let first = temporary_file("open-first", b"first");
    let second = temporary_file("open-second", b"second");
    let app = FreeOrBitApp::with_files(vec![first.clone(), second.clone()]);
    assert_eq!(app.sessions.tabs.len(), 2);
    assert_eq!(app.sessions.tabs[0].document.read(0, 5).unwrap(), b"first");
    assert_eq!(app.sessions.tabs[1].document.read(0, 6).unwrap(), b"second");
    assert_eq!(app.sessions.active_tab, 1);
    std::fs::remove_file(first).unwrap();
    std::fs::remove_file(second).unwrap();
}

#[test]
fn successful_opens_build_a_deduplicated_recent_file_list() {
    let first = temporary_file("recent-first", b"first");
    let second = temporary_file("recent-second", b"second");
    let mut app = FreeOrBitApp::default();
    app.open_path(&first, true).unwrap();
    app.open_path(&second, false).unwrap();
    app.sessions.tabs[0].document.overwrite(0, b"F").unwrap();
    app.sessions.tabs[0].view.cursor = 2;
    app.open_path(&first.canonicalize().unwrap(), false)
        .unwrap();
    assert_eq!(app.sessions.tabs.len(), 2);
    assert_eq!(app.sessions.active_tab, 0);
    assert_eq!(app.current().view.cursor, 2);
    assert_eq!(app.current().document.read(0, 5).unwrap(), b"First");
    assert_eq!(app.recents.files().len(), 2);
    assert_eq!(app.recents.files()[0], first.canonicalize().unwrap());
    assert_eq!(app.recents.files()[1], second.canonicalize().unwrap());
    assert!(app.persistence_coordinator.settings_dirty());
    std::fs::remove_file(first).unwrap();
    std::fs::remove_file(second).unwrap();
}

#[test]
fn workspace_restores_file_edits_view_state_and_bookmarks() {
    let path = temporary_file("workspace-restore", b"abcdef");
    let mut source = FreeOrBitApp::with_files(vec![path.clone()]);
    source.current_mut().document.replace(1, 2, b"XYZ").unwrap();
    source.current_mut().view.cursor = 4;
    source.current_mut().view.selection_anchor = Some(1);
    source.current_mut().bookmarks.push(Bookmark {
        name: "mark".to_owned(),
        offset: 3,
    });
    let workspace = session_persistence::build_workspace(
        &source.sessions.tabs,
        source.sessions.active_tab,
        source.panels.tree(),
    )
    .unwrap();

    let mut restored = FreeOrBitApp::default();
    assert!(restored.restore_workspace(workspace).is_empty());
    assert_eq!(restored.sessions.tabs.len(), 1);
    assert_eq!(restored.current().document.read(0, 16).unwrap(), b"aXYZdef");
    assert_eq!(restored.current().view.cursor, 4);
    assert_eq!(restored.current().view.selection_anchor, Some(1));
    assert_eq!(restored.current().bookmarks[0].name, "mark");
    assert!(restored.current().document.is_dirty());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn workspace_rejects_autosave_when_file_metadata_changed() {
    let path = temporary_file("workspace-changed", b"abcdef");
    let mut source = FreeOrBitApp::with_files(vec![path.clone()]);
    source.current_mut().document.overwrite(0, b"X").unwrap();
    let workspace = session_persistence::build_workspace(
        &source.sessions.tabs,
        source.sessions.active_tab,
        source.panels.tree(),
    )
    .unwrap();
    std::fs::write(&path, b"different-length").unwrap();

    let mut restored = FreeOrBitApp::default();
    let warnings = restored.restore_workspace(workspace);
    assert_eq!(restored.sessions.tabs.len(), 1);
    assert!(restored.current().document.path().is_none());
    assert!(
        warnings
            .iter()
            .any(|warning| warning.contains("changed file"))
    );
    std::fs::remove_file(path).unwrap();
}

#[test]
fn reload_replaces_edits_with_current_disk_content() {
    let path = temporary_file("reload", b"original");
    let mut app = FreeOrBitApp::with_files(vec![path.clone()]);
    app.sessions.tabs[0].document.overwrite(0, b"X").unwrap();
    app.sessions.tabs[0].view.cursor = 7;
    app.sessions.tabs[0].search_results = vec![1, 2];
    let previous_session = app.sessions.tabs[0].session_id;
    let previous_view = app.sessions.tabs[0].view.id;
    std::fs::write(&path, b"new").unwrap();

    assert!(app.reload_tab(0));
    assert_eq!(app.sessions.tabs[0].document.read(0, 3).unwrap(), b"new");
    assert!(!app.sessions.tabs[0].document.is_dirty());
    assert_eq!(app.sessions.tabs[0].view.cursor, 3);
    assert_ne!(app.sessions.tabs[0].session_id, previous_session);
    assert_ne!(app.sessions.tabs[0].view.id, previous_view);
    assert_eq!(
        app.sessions.tabs[0].view.session_id,
        app.sessions.tabs[0].session_id
    );
    assert!(app.sessions.tabs[0].search_results.is_empty());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn hex_text_parser_accepts_prefixes_and_whitespace() {
    assert_eq!(
        parse_hex_text("0xDE 0xad\nBE\tEF").unwrap(),
        [0xDE, 0xAD, 0xBE, 0xEF]
    );
    assert!(parse_hex_text("ABC").is_err());
    assert!(parse_hex_text("00-GG").is_err());
}

#[test]
fn clipboard_renderers_match_original_formats() {
    assert_eq!(hex_text(&[0x00, 0xAF, 0x10]), "00AF10");
    assert_eq!(ascii_text(b"A\0\x7fZ"), "A..Z");
}

#[test]
fn confirmation_blocks_edits_and_escape_cancels_without_changing_selection() {
    let mut app = FreeOrBitApp::default();
    app.current_mut().document.insert(0, b"abc").unwrap();
    app.current_mut().view.selection_anchor = Some(1);
    app.close_tab(0);
    let context = egui::Context::default();
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::Text("0F".into()));
    input.events.push(egui::Event::Key {
        key: egui::Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    context
        .run_ui(input, |ui| {
            app.handle_input(ui.ctx());
            app.close_confirmation(ui.ctx());
        })
        .drop_without_applying_deltas();
    assert!(!app.session_dialogs.is_pending());
    assert_eq!(app.current().view.selection_anchor, Some(1));
    assert_eq!(app.current().document.read(0, 3).unwrap(), b"abc");
}

#[test]
fn opening_multiple_files_skips_missing_entries_and_reuses_the_startup_tab() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("example.bin");
    std::fs::write(&path, b"abc").unwrap();
    let mut app =
        FreeOrBitApp::with_files(vec![dir.path().join("missing"), path.clone(), path.clone()]);
    assert_eq!(app.sessions.tabs.len(), 1);
    assert!(app.error.is_some());
    app.open_paths(vec![path]);
    assert!(app.error.is_none());
    app.enable_smoke_test();
    assert!(!app.persistence_coordinator.settings_dirty());
}
