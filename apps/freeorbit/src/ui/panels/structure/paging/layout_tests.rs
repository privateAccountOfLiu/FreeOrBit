use super::super::model::Action;
use super::tests::{begin, click_pager_button, finish};
use crate::{document_tab::DocumentTab, tools::structure_pages::StructurePages};
use freeorbit_core::{Document, JobManager, MemorySource};
use std::sync::Arc;
const TEMPLATE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/layout-record-array.json"
));
const DATA: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/layout-array/data.txt"
));

#[test]
fn real_pause_and_resume_buttons_preserve_the_requested_integer_index() {
    let mut tab = tab(512);
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "records", 500, 16);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let context = eframe::egui::Context::default();
    crate::ui::theme::configure(&context);
    assert!(matches!(
        click_pager_button(&context, &mut tab.structure, "Pause"),
        Some(Action::PauseArrayPage { .. })
    ));
    tab.structure
        .pause_array_page(tab.structure.template_generation);
    assert!(matches!(
        click_pager_button(&context, &mut tab.structure, "Resume"),
        Some(Action::LoadArrayPage {
            start: 500,
            page_size: 16,
            ..
        })
    ));
}

#[test]
fn partial_variable_pages_advance_by_actual_results_not_requested_page_size() {
    let mut tab = tab(512);
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "records", 0, 128);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let page = &tab.structure.pages.loaded["records"];
    assert!(page.len > 0 && page.len < 128);
    assert_eq!(page.next, Some(page.len as u64));
    let next = page.next.unwrap();
    begin(&mut tab, &mut tool, &mut jobs, "records", next, 128);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(tab.structure.pages.loaded["records"].start, next);
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children[0].path,
        format!("records[{next}]")
    );
    let third = tab.structure.pages.loaded["records"].next.unwrap();
    begin(&mut tab, &mut tool, &mut jobs, "records", third, 128);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let context = eframe::egui::Context::default();
    crate::ui::theme::configure(&context);
    assert!(
        matches!(click_pager_button(&context,&mut tab.structure,"‹"), Some(Action::LoadArrayPage { start, .. }) if start == next)
    );
    begin(&mut tab, &mut tool, &mut jobs, "records", next, 128);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert!(matches!(
        click_pager_button(&context, &mut tab.structure, "‹"),
        Some(Action::LoadArrayPage { start: 0, .. })
    ));
}

fn tab(count: u64) -> DocumentTab {
    let mut tab = DocumentTab::untitled(1);
    let mut template: serde_json::Value = serde_json::from_str(TEMPLATE).unwrap();
    template["fields"][0]["kind"]["count"] = count.into();
    tab.document = Document::new(Arc::new(MemorySource::new(
        DATA[..24].repeat(count.div_ceil(8) as usize),
    )));
    tab.structure
        .load_json_text(&template.to_string(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    tab
}

#[test]
fn variable_pages_have_exact_readonly_ranges_and_reuse_private_checkpoints() {
    let mut tab = tab(8);
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "records", 6, 16);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let root = &tab.structure.analysis().unwrap().fields[0];
    assert_eq!(root.size, 24);
    assert_eq!(
        root.children
            .iter()
            .map(|f| (f.path.as_str(), f.offset, f.size))
            .collect::<Vec<_>>(),
        [("records[6]", 16, 3), ("records[7]", 19, 5)]
    );
    let name = &root.children[1].children[1];
    assert_eq!(name.path, "records[7].name[1]");
    assert!(name.value.contains("JKL"));
    assert!(!super::super::tree::can_edit_structure_field(name));
    let index = tab.structure.pages.indices["records"].clone();
    begin(&mut tab, &mut tool, &mut jobs, "records", 0, 2);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert!(Arc::ptr_eq(&index, &tab.structure.pages.indices["records"]));
    assert_eq!(tab.structure.pages.loaded["records"].next, Some(2));
    assert!(!tab.document.can_undo());
}

#[test]
fn cold_tail_seek_is_bounded_resumable_and_pausable_without_losing_index() {
    let mut tab = tab(512);
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "records", 500, 16);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let position = tab
        .structure
        .pages
        .seeking
        .as_ref()
        .unwrap()
        .position
        .unwrap();
    assert!(position.index > 0 && position.index <= 64);
    assert!(tab.structure.pages.loaded.is_empty());
    let index = tab.structure.pages.indices["records"].clone();
    tab.structure
        .pause_array_page(tab.structure.template_generation);
    assert!(tab.structure.pages.paused);
    for _ in 0..32 {
        begin(&mut tab, &mut tool, &mut jobs, "records", 500, 16);
        tab.structure
            .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
        if tab.structure.pages.seeking.is_none() {
            break;
        }
    }
    assert!(tab.structure.pages.seeking.is_none());
    assert!(Arc::ptr_eq(&index, &tab.structure.pages.indices["records"]));
    assert_eq!(tab.structure.pages.loaded["records"].len, 12);
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children[0].offset,
        1500
    );
}

#[test]
fn cancelled_page_cannot_publish_after_pause_and_resume() {
    let mut tab = tab(512);
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    let target = begin(&mut tab, &mut tool, &mut jobs, "records", 500, 16);
    let old = tab.structure.pause_array_page(target.generation).unwrap();
    tool.cancel(&jobs, &old);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert!(tab.structure.pages.paused && tab.structure.pages.pending.is_none());
    assert!(tab.structure.pages.loaded.is_empty() && tab.structure.pages.error.is_none());
    begin(&mut tab, &mut tool, &mut jobs, "records", 0, 2);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(tab.structure.pages.loaded["records"].start, 0);
}

#[test]
fn document_edit_or_identical_template_reload_replaces_index_identity() {
    for edit in [true, false] {
        let mut tab = tab(8);
        let mut tool = StructurePages::default();
        let mut jobs = JobManager::new(1, 8);
        begin(&mut tab, &mut tool, &mut jobs, "records", 0, 2);
        tab.structure
            .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
        let old = tab.structure.pages.indices["records"].clone();
        if edit {
            tab.document.overwrite(1, b"Z").unwrap();
        } else {
            tab.structure
                .load_json_text(TEMPLATE, &tab.document)
                .unwrap();
        }
        tab.structure.ensure_analysis(&tab.document).unwrap();
        assert!(tab.structure.pages.indices.is_empty());
        begin(&mut tab, &mut tool, &mut jobs, "records", 0, 2);
        assert!(!Arc::ptr_eq(&old, &tab.structure.pages.indices["records"]));
        tab.structure
            .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    }
}

#[test]
fn progress_and_resume_stay_inside_narrow_bilingual_panels() {
    use crate::ui::i18n::{self, Language};
    use eframe::egui;
    let mut tab = tab(512);
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "records", 500, 16);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    tab.structure
        .pause_array_page(tab.structure.template_generation);
    let context = egui::Context::default();
    crate::ui::theme::configure(&context);
    for lang in [Language::English, Language::SimplifiedChinese] {
        for width in [180.0, 240.0, 520.0] {
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(640.0, 600.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    i18n::set_language(ui.ctx(), lang);
                    ui.scope_builder(
                        egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                            ui.cursor().min,
                            egui::vec2(width, 240.0),
                        )),
                        |ui| {
                            ui.set_width(width);
                            assert!(super::controls(ui, &mut tab.structure).is_none());
                            assert!(ui.min_rect().width() <= width + 0.1, "{:?}", ui.min_rect());
                        },
                    );
                },
            );
            output.drop_without_applying_deltas();
        }
    }
}
