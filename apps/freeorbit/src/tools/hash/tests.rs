use super::*;
use crate::tools::task::tests::{owner, terminal};
use freeorbit_core::{Document, MemorySource};
use std::sync::Arc;

#[test]
fn report_keeps_requested_algorithm_range_and_snapshot() {
    let mut document = Document::new(Arc::new(MemorySource::new(b"xabcx".to_vec())));
    let mut jobs = JobManager::new(1, 4);
    let owner = owner();
    let mut tool = HashTool::default();
    tool.run(&mut jobs, document.snapshot(), owner, Some((1, 4)))
        .unwrap();
    tool.algorithm = DigestAlgorithm::Md5;
    document.overwrite(1, b"zzz").unwrap();
    let event = terminal(&mut jobs, |e| tool.accepts(e));
    tool.handle_event(event, true).unwrap();
    let (report_owner, range, result) = tool.report.as_ref().unwrap();
    assert_eq!(*report_owner, owner);
    assert_eq!(*range, 1..4);
    assert_eq!(result.algorithm, "SHA256");
    assert_eq!(
        result.hex,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn stale_hash_cannot_replace_previous_report() {
    let document = Document::new(Arc::new(MemorySource::new(vec![9; 128])));
    let mut jobs = JobManager::new(1, 4);
    let owner = owner();
    let mut tool = HashTool::default();
    let other = Document::new(Arc::new(MemorySource::new(b"abc".to_vec())));
    tool.enable_ui_preview(owner, other.snapshot());
    assert_eq!(tool.report.as_ref().unwrap().1, 0..3);
    let previous = tool.report.clone();
    tool.run(&mut jobs, document.snapshot(), owner, None)
        .unwrap();
    let event = terminal(&mut jobs, |e| tool.accepts(e));
    assert!(tool.handle_event(event, false).is_err());
    assert_eq!(tool.report, previous);
}

#[test]
fn sha512_result_fits_narrow_panel() {
    let context = eframe::egui::Context::default();
    let owner = owner();
    let mut tool = HashTool {
        report: Some((
            owner,
            0..128,
            DigestResult {
                algorithm: "SHA512",
                hex: "a".repeat(128),
            },
        )),
        ..Default::default()
    };
    context
        .run_ui(Default::default(), |ui| {
            let response = ui.scope_builder(
                eframe::egui::UiBuilder::new().max_rect(eframe::egui::Rect::from_min_size(
                    ui.cursor().min,
                    eframe::egui::vec2(320.0, 600.0),
                )),
                |ui| {
                    tool.ui(ui, crate::ui::i18n::Language::SimplifiedChinese, owner);
                },
            );
            assert!(response.response.rect.width() <= 320.1);
        })
        .drop_without_applying_deltas();
}
