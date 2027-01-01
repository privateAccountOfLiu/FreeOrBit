use super::*;
use crate::document_tab::DocumentTab;
use std::time::{Duration, Instant};

fn finish(app: &mut FreeOrBitApp) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let context = eframe::egui::Context::default();
    while app.jobs.active_count() > 0 {
        app.poll_jobs(&context);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn binary_template_branch_draft_exposes_only_the_active_array_and_exact_trailer() {
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("bt-branch-preview");
    finish(&mut app);
    let action = app
        .current()
        .structure
        .preview_array_action("layout.bt-if-0.then.words", 1, 1)
        .unwrap();
    let StructureAction::LoadArrayPage { destination, .. } = action.clone() else {
        panic!()
    };
    assert!(
        app.current()
            .structure
            .preview_array_action("layout.bt-if-0.default.legacy", 0, 1)
            .is_none()
    );
    app.handle_structure_action(action);
    finish(&mut app);
    let tab = app.current_mut();
    let draft = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    let analysis = draft.analysis().unwrap();
    let fields = &analysis.fields[0].children;
    assert_eq!(analysis.paged_arrays.len(), 1);
    let item = &fields[1].children[0].children[0].children[0];
    assert_eq!(
        (item.offset, item.size, item.value.as_str()),
        (3, 2, "17220")
    );
    assert_eq!((fields[3].offset, fields[3].value.as_str()), (6, "8511"));
    assert!(!tab.document.can_undo());
}

#[test]
fn binary_template_member_count_pages_the_draft_at_the_resolved_offset() {
    use freeorbit_core::{Document, MemorySource};
    use std::sync::Arc;
    let mut app = FreeOrBitApp::default();
    let bytes = [
        2, b'a', b'b', 0, 2, 0xff, 0xfe, 0x80, b'X', b'Y', 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    ];
    app.current_mut().document = Document::new(Arc::new(MemorySource::new(bytes.to_vec())));
    app.preview_bt_source(
        include_str!("../../../../../examples/bt-import/nested-members.bt"),
        "Nested members",
    )
    .unwrap();
    finish(&mut app);
    let action = app
        .current()
        .structure
        .preview_array_action("layout.body", 1, 1)
        .unwrap();
    let StructureAction::LoadArrayPage { destination, .. } = action.clone() else {
        panic!();
    };
    app.handle_structure_action(action);
    finish(&mut app);
    let tab = app.current_mut();
    let draft = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    let analysis = draft.analysis().unwrap();
    let fields = &analysis.fields[0].children;
    assert_eq!(analysis.paged_arrays["layout.body"].count, 2);
    let row = &fields[1].children[0];
    assert_eq!(
        (row.path.as_str(), row.offset, row.value.as_str()),
        ("layout.body[1]", 9, "89")
    );
    assert_eq!(fields[4].offset, 14);
    assert!(!tab.document.can_undo());
}

#[test]
fn binary_template_record_branches_preview_only_the_selected_payload() {
    use freeorbit_core::{Document, MemorySource};
    use std::sync::Arc;
    let mut app = FreeOrBitApp::default();
    let bytes = [
        3, 3, 128, 88, 89, 90, 18, 52, 86, 120, 7, 0, 1, 2, 3, 4, 154, 188, 222, 240,
    ];
    app.current_mut().document = Document::new(Arc::new(MemorySource::new(bytes.to_vec())));
    app.preview_bt_source(
        include_str!("../../../../../examples/bt-import/record-branches.bt"),
        "Record branches",
    )
    .unwrap();
    finish(&mut app);
    let path = "layout.packets[0].bt-if-0.then.body";
    let action = app
        .current()
        .structure
        .preview_array_action(path, 2, 1)
        .unwrap();
    let StructureAction::LoadArrayPage { destination, .. } = action.clone() else {
        panic!()
    };
    app.handle_structure_action(action);
    finish(&mut app);
    let tab = app.current_mut();
    let draft = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    let analysis = draft.analysis().unwrap();
    let fields = &analysis.fields[0].children;
    let rows = &fields[1].children;
    let item = &rows[0].children[2].children[0].children[0].children[0];
    assert_eq!((item.offset, item.value.as_str()), (5, "90"));
    assert_eq!(
        (rows[0].size, rows[1].offset, fields[2].offset),
        (9, 10, 18)
    );
    assert_eq!(analysis.paged_arrays.len(), 1);
    assert!(!tab.document.can_undo());
}

#[test]
fn binary_template_paged_text_replaces_only_its_own_warnings() {
    use freeorbit_core::{Document, MemorySource};
    use std::sync::Arc;
    let mut app = FreeOrBitApp::default();
    let mut bytes = Vec::new();
    for tag in 7..=9 {
        let x = if tag != 9 { f32::NAN } else { 1.25 };
        bytes.extend_from_slice(&x.to_be_bytes());
        bytes.extend_from_slice(&(-2.5_f32).to_be_bytes());
        bytes.push(tag);
    }
    app.current_mut().document = Document::new(Arc::new(MemorySource::new(bytes)));
    app.preview_bt_source(
        include_str!("../../../../../examples/bt-import/paged-display.bt"),
        "Paged display",
    )
    .unwrap();
    finish(&mut app);
    for (start, warnings, label) in [(0, 2, "row 8"), (1, 1, "row 9")] {
        let action = app
            .current()
            .structure
            .preview_array_action("layout.rows", start, 1)
            .unwrap();
        let StructureAction::LoadArrayPage { destination, .. } = action.clone() else {
            panic!()
        };
        app.handle_structure_action(action);
        finish(&mut app);
        let tab = app.current_mut();
        let panel = tab
            .structure
            .page_panel_mut(destination, &tab.document)
            .unwrap();
        let analysis = panel.analysis().unwrap();
        assert_eq!(analysis.diagnostics.len(), warnings);
        assert_eq!(analysis.fields[0].children[1].children[0].value, label);
        assert!(!tab.document.can_undo());
    }
}

#[test]
fn return_callback_missing_arm_is_a_replaceable_page_warning() {
    use freeorbit_core::{Document, MemorySource};
    use std::sync::Arc;
    let mut app = FreeOrBitApp::default();
    let bytes = [1, 255, 254, 0, 2, 0, 3, 1, 7, 0, 0, 0, 1, 255, 255, 0];
    app.current_mut().document = Document::new(Arc::new(MemorySource::new(bytes.to_vec())));
    app.preview_bt_source(
        include_str!("../../../../../examples/bt-import/display-returns.bt"),
        "Return callbacks",
    )
    .unwrap();
    finish(&mut app);
    for (start, warnings, label) in [(1, 1, ""), (0, 0, "known")] {
        let action = app
            .current()
            .structure
            .preview_array_action("layout.rows", start, 1)
            .unwrap();
        let StructureAction::LoadArrayPage { destination, .. } = action.clone() else {
            panic!()
        };
        app.handle_structure_action(action);
        finish(&mut app);
        let tab = app.current_mut();
        let panel = tab
            .structure
            .page_panel_mut(destination, &tab.document)
            .unwrap();
        let analysis = panel.analysis().unwrap();
        let row = &analysis.fields[0].children[1].children[0];
        assert_eq!(analysis.diagnostics.len(), warnings);
        assert_eq!(row.value, label);
        assert_eq!(row.size, 4);
        assert_eq!(
            row.children[1].dtype,
            Some(freeorbit_core::ScalarType::I16be)
        );
        assert!(!tab.document.can_undo());
    }
}

#[test]
fn binary_template_file_import_previews_without_replacing_installed_template() {
    use freeorbit_core::{Document, MemorySource};
    use std::sync::Arc;
    let mut app = FreeOrBitApp::default();
    let tab = app.current_mut();
    let data = include_bytes!("../../../../../examples/bt-import/data.txt");
    tab.document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
    tab.structure
        .load_json_text(
            include_str!("../../../../../templates/example-header.json"),
            &tab.document,
        )
        .unwrap();
    let installed = tab
        .structure
        .ensure_analysis(&tab.document)
        .unwrap()
        .clone();
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/bt-import/packet.bt");
    app.open_bt_draft(&path).unwrap();
    finish(&mut app);
    let original_draft = app
        .current()
        .structure
        .template_draft_source()
        .unwrap()
        .to_owned();
    assert!(
        app.preview_bt_source("uint first;\n#include \"never-open.bt\"", "invalid")
            .unwrap_err()
            .contains("line 2")
    );
    assert_eq!(
        app.current().structure.template_draft_source(),
        Some(original_draft.as_str())
    );
    let action = app
        .current()
        .structure
        .preview_array_action("layout.rows", 31, 1)
        .unwrap();
    let StructureAction::LoadArrayPage { destination, .. } = action.clone() else {
        panic!()
    };
    app.handle_structure_action(action);
    finish(&mut app);
    let tab = app.current_mut();
    let preview = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    let analysis = preview.analysis().unwrap();
    assert_eq!(analysis.template.as_ref().unwrap().id, "import.bt.packet");
    let fields = &analysis.fields[0].children;
    assert_eq!(
        (
            fields[2].offset,
            fields[2].size,
            fields[2].children[0].offset
        ),
        (4, 96, 97)
    );
    assert_eq!(fields[2].children[0].children[0].children[0].value, "17220");
    assert_eq!((fields[3].offset, fields[3].value.as_str()), (100, "8511"));
    assert_eq!(tab.structure.analysis(), Some(&installed));
    assert!(!tab.document.can_undo());
}

#[test]
fn deferred_template_reveals_trailer_and_keeps_the_existing_page_in_both_trees() {
    use freeorbit_core::FieldStatus;
    const PATH: &str = "frame.packet.records";
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("layout-deferred-array-pending");
    let packet =
        |analysis: &freeorbit_core::StructureAnalysis| analysis.fields[0].children[0].clone();
    let installed = |app: &FreeOrBitApp| packet(app.current().structure.analysis().unwrap());
    assert_eq!(installed(&app).status, FieldStatus::Deferred);
    assert_eq!(installed(&app).children.len(), 1);
    let first = app.current().structure.array_action(PATH, 0, 1).unwrap();
    app.handle_structure_action(first);
    finish(&mut app);
    assert_eq!(
        installed(&app).children[0].children[0].children[0].value,
        "A"
    );
    let end = app.current().structure.array_action(PATH, 2, 1).unwrap();
    app.handle_structure_action(end);
    finish(&mut app);
    let verified = installed(&app);
    assert_eq!(verified.status, FieldStatus::Complete);
    assert_eq!(
        (verified.children[0].size, verified.children[1].offset),
        (6, 6)
    );
    assert_eq!(verified.children[0].children[0].children[0].value, "A");
    assert_eq!(verified.children[1].value, "33");

    let source = include_str!("../../../../../templates/layout-deferred-array.json").to_owned();
    app.current_mut()
        .structure
        .begin_template_draft(source.clone());
    app.submit_template_preview(source, false);
    finish(&mut app);
    let first = app
        .current()
        .structure
        .preview_array_action(PATH, 1, 1)
        .unwrap();
    let StructureAction::LoadArrayPage { destination, .. } = first.clone() else {
        panic!()
    };
    {
        let tab = app.current_mut();
        let draft = tab
            .structure
            .page_panel_mut(destination, &tab.document)
            .unwrap();
        assert_eq!(
            packet(draft.analysis().unwrap()).status,
            FieldStatus::Deferred
        );
    }
    app.handle_structure_action(first);
    finish(&mut app);
    let tab = app.current_mut();
    let draft = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    let resolved = packet(draft.analysis().unwrap());
    assert_eq!(resolved.status, FieldStatus::Complete);
    assert_eq!(resolved.children[0].children[0].children[0].value, "BCD");
    assert_eq!(resolved.children[1].offset, 6);
    assert_eq!(packet(tab.structure.analysis().unwrap()), verified);
    assert!(!tab.document.can_undo());
}

#[test]
fn installed_and_draft_nested_pages_preserve_reserved_spans_and_following_fields() {
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("layout-nested-array");
    finish(&mut app);
    let verify = |analysis: &freeorbit_core::StructureAnalysis| {
        let frame = &analysis.fields[0];
        let packet = &frame.children[0];
        let array = &packet.children[0];
        assert_eq!((array.offset, array.size), (1, 7));
        assert!(array.value.contains("6/7 bytes indexed"));
        let row = &array.children[0];
        assert_eq!(row.path, "frame.packet.records[1]");
        assert_eq!((row.offset, row.size), (3, 4));
        assert_eq!(row.children[0].value, "BCD");
        assert_eq!(
            (packet.children[1].offset, packet.children[1].value.as_str()),
            (8, "33")
        );
        assert_eq!(
            (frame.children[1].offset, frame.children[1].value.as_str()),
            (9, "90")
        );
    };
    verify(app.current().structure.analysis().unwrap());
    let source = include_str!("../../../../../templates/layout-nested-array.json").to_owned();
    app.current_mut()
        .structure
        .begin_template_draft(source.clone());
    app.submit_template_preview(source, false);
    finish(&mut app);
    let action = app
        .current()
        .structure
        .preview_array_action("frame.packet.records", 1, 1)
        .unwrap();
    let StructureAction::LoadArrayPage { destination, .. } = action.clone() else {
        panic!()
    };
    app.handle_structure_action(action);
    finish(&mut app);
    let tab = app.current_mut();
    let preview = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    verify(preview.analysis().unwrap());
    verify(tab.structure.analysis().unwrap());
    assert!(!tab.document.can_undo());
}

#[test]
fn carried_state_survives_desktop_tail_and_backward_page_requests() {
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("layout-carry-array");
    finish(&mut app);
    let root = &app.current().structure.analysis().unwrap().fields[0];
    assert_eq!(root.size, 11);
    assert_eq!((root.children[0].offset, root.children[0].size), (9, 2));
    assert_eq!(root.children[0].children[0].value, "G");
    let action = app
        .current()
        .structure
        .array_action("records", 2, 1)
        .unwrap();
    app.handle_structure_action(action);
    finish(&mut app);
    let item = &app.current().structure.analysis().unwrap().fields[0].children[0];
    assert_eq!((item.offset, item.size), (6, 3));
    assert_eq!(item.children[0].value, "EF");
    assert!(item.children[0].dtype.is_none());
    assert!(!app.current().document.can_undo());
}

#[test]
fn desktop_pages_expose_executable_union_ranges_from_the_external_json_template() {
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("layout-union-array");
    finish(&mut app);
    let tab = app.current();
    let item = &tab.structure.analysis().unwrap().fields[0].children[0];
    assert_eq!(
        (item.path.as_str(), item.offset, item.size),
        ("records[1]", 5, 3)
    );
    let union = &item.children[1];
    assert_eq!((union.offset, union.size), (6, 1));
    assert_eq!(union.children.len(), 3);
    assert!(union.children.iter().all(|view| view.offset == 6));
    assert_eq!(union.children[1].children[0].value, "Z");
    assert!(union.children[1].children[0].dtype.is_none());
    assert!(!tab.document.can_undo());
}

#[test]
fn variable_layout_draft_pages_route_without_changing_installed_analysis() {
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("layout-array-tail");
    finish(&mut app);
    assert_eq!(
        app.current().structure.analysis().unwrap().fields[0].children[0].offset,
        16
    );
    let installed = serde_json::to_value(app.current().structure.analysis()).unwrap();
    let source = include_str!("../../../../../templates/layout-record-array.json").to_owned();
    app.current_mut()
        .structure
        .begin_template_draft(source.clone());
    app.submit_template_preview(source, false);
    finish(&mut app);
    let action = app
        .current()
        .structure
        .preview_array_action("records", 6, 2)
        .unwrap();
    let StructureAction::LoadArrayPage { destination, .. } = action.clone() else {
        panic!()
    };
    app.handle_structure_action(action);
    app.sessions.tabs.push(DocumentTab::untitled(500));
    app.sessions.activate(1);
    finish(&mut app);
    let tab = &mut app.sessions.tabs[0];
    let draft = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    assert_eq!(
        draft.analysis().unwrap().fields[0].children[1].path,
        "records[7]"
    );
    assert_eq!(draft.analysis().unwrap().fields[0].children[1].offset, 19);
    assert_eq!(
        serde_json::to_value(tab.structure.analysis()).unwrap(),
        installed
    );
    assert!(!tab.document.can_undo());
    assert!(app.current().structure.analysis().is_none());
}

#[test]
fn page_action_routes_real_worker_results_to_the_originating_document() {
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("paged-array-tail");
    finish(&mut app);
    let analysis = app.current().structure.analysis().unwrap();
    assert_eq!(analysis.fields[0].children.len(), 4);
    assert_eq!(analysis.fields[0].children[0].offset, 8184);
    assert_eq!(analysis.fields[0].children[0].children[0].value, "5092");
    let action = app.current().structure.array_action("words", 0, 8).unwrap();
    app.handle_structure_action(action);
    finish(&mut app);
    assert_eq!(
        app.current().structure.analysis().unwrap().fields[0]
            .children
            .len(),
        8
    );
    assert!(!app.current().document.can_undo());
}

#[test]
fn closing_the_originating_tab_does_not_install_a_page_in_its_replacement() {
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("paged-array");
    app.sessions.tabs.clear();
    app.sessions.tabs.push(DocumentTab::untitled(99));
    finish(&mut app);
    assert!(app.current().structure.analysis().is_none());
    assert!(!app.current().document.can_undo());
}

fn draft_app() -> (FreeOrBitApp, crate::tools::structure_pages::PageDestination) {
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("paged-array-preview");
    finish(&mut app);
    let tab = app.current_mut();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let StructureAction::LoadArrayPage { destination, .. } =
        tab.structure.preview_array_action("words", 0, 8).unwrap()
    else {
        panic!()
    };
    (app, destination)
}

#[test]
fn unapplied_draft_pages_use_the_real_router_without_replacing_the_installed_template() {
    let (mut app, destination) = draft_app();
    let installed = serde_json::to_value(app.current().structure.analysis()).unwrap();
    let action = app
        .current()
        .structure
        .preview_array_action("words", 4092, 16)
        .unwrap();
    app.handle_structure_action(action);
    // A switch to another active tab must not redirect the result.
    app.sessions.tabs.push(DocumentTab::untitled(500));
    app.sessions.activate(1);
    finish(&mut app);
    let tab = &mut app.sessions.tabs[0];
    let draft = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    let analysis = draft.analysis().unwrap();
    assert_eq!(analysis.fields[0].children.len(), 4);
    assert_eq!(analysis.fields[0].children[0].children[0].value, "5092");
    assert_eq!(analysis.fields[0].children[0].offset, 8184);
    assert_eq!(
        serde_json::to_value(tab.structure.analysis()).unwrap(),
        installed
    );
    assert!(!tab.document.can_undo());
    assert!(app.current().structure.analysis().is_none());
}

#[test]
fn draft_page_results_are_discarded_after_apply_document_edit_or_same_revision_replacement() {
    for change in 0..3 {
        let (mut app, destination) = draft_app();
        let action = app
            .current()
            .structure
            .preview_array_action("words", 0, 8)
            .unwrap();
        app.handle_structure_action(action);
        let tab = app.current_mut();
        match change {
            0 => tab
                .structure
                .load_json_text(
                    include_str!("../../../../../templates/example-header.json"),
                    &tab.document,
                )
                .unwrap(),
            1 => tab.document.overwrite(0, &[5]).unwrap(),
            _ => {
                tab.document = freeorbit_core::Document::new(std::sync::Arc::new(
                    freeorbit_core::MemorySource::new(vec![0; 8192]),
                ))
            }
        }
        finish(&mut app);
        let tab = app.current_mut();
        assert!(
            tab.structure
                .page_panel_mut(destination, &tab.document)
                .is_none()
        );
        tab.structure.ensure_analysis(&tab.document).unwrap();
        assert!(tab.structure.analysis().unwrap().paged_arrays.is_empty());
    }
}

#[test]
fn reopening_the_same_draft_has_a_new_identity_and_does_not_accept_old_pages_or_actions() {
    let (mut app, old_destination) = draft_app();
    let old = app
        .current()
        .structure
        .preview_array_action("words", 0, 8)
        .unwrap();
    app.handle_structure_action(old.clone());
    let source = app
        .current()
        .structure
        .template_draft_source()
        .unwrap()
        .to_owned();
    app.current_mut()
        .structure
        .begin_template_draft(source.clone());
    app.submit_template_preview(source, false);
    finish(&mut app);
    let tab = app.current_mut();
    assert!(
        tab.structure
            .page_panel_mut(old_destination, &tab.document)
            .is_none()
    );
    let StructureAction::LoadArrayPage { destination, .. } =
        tab.structure.preview_array_action("words", 0, 8).unwrap()
    else {
        panic!()
    };
    assert_ne!(destination, old_destination);
    app.handle_structure_action(old);
    assert_eq!(app.jobs.active_count(), 0);
    let tab = app.current_mut();
    let panel = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    assert!(panel.analysis().unwrap().fields[0].children.is_empty());
    assert!(!tab.document.can_undo());
}

#[test]
fn draft_supersession_clears_only_the_installed_request_and_preserves_its_loaded_page() {
    let mut app = FreeOrBitApp::default();
    app.enable_ui_scenario("paged-array");
    finish(&mut app);
    let source = include_str!("../../../../../templates/paged-word-array.json").to_owned();
    app.current_mut()
        .structure
        .begin_template_draft(source.clone());
    app.submit_template_preview(source, false);
    finish(&mut app);
    let installed = app
        .current()
        .structure
        .array_action("words", 100, 8)
        .unwrap();
    let draft = app
        .current()
        .structure
        .preview_array_action("words", 4092, 16)
        .unwrap();
    let StructureAction::LoadArrayPage { destination, .. } = draft.clone() else {
        panic!()
    };
    app.handle_structure_action(installed);
    app.handle_structure_action(draft);
    finish(&mut app);
    let tab = app.current_mut();
    let panel = tab
        .structure
        .page_panel_mut(destination, &tab.document)
        .unwrap();
    assert_eq!(
        panel.analysis().unwrap().fields[0].children[0].path,
        "words[4092]"
    );
    // The already published first page is retained, not replaced by either
    // the superseded installed request or the matching-path draft result.
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children[0].path,
        "words[0]"
    );
    assert!(!tab.document.can_undo());
}
