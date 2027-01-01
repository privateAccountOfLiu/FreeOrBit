use freeorbit_core::{ExtractedString, StringKind};

use super::strings::string_result_matches;
use super::*;

#[test]
fn extracted_string_filter_matches_unicode_encoding_and_display_address() {
    let item = ExtractedString {
        offset: 0x20,
        byte_length: 12,
        character_count: 4,
        encoding: freeorbit_core::StringEncoding::Utf8,
        value: "中文测试".to_owned(),
        region: None,
        kind: StringKind::Generic,
    };
    assert!(string_result_matches(&item, Some(0x1000), "中文"));
    assert!(string_result_matches(&item, Some(0x1000), "utf-8"));
    assert!(string_result_matches(&item, Some(0x1000), "1020"));
    assert!(!string_result_matches(&item, Some(0x1000), "missing"));
}

#[test]
fn all_pages_keep_long_content_inside_narrow_panel() {
    use freeorbit_core::{Document, MemorySource, StringExtractionOptions, analyze_static};
    use std::sync::Arc;

    let data = format!("https://example.test/{}\0", "long-path/".repeat(80));
    let document = Document::new(Arc::new(MemorySource::new(data.into_bytes())));
    let report = analyze_static(&document, StringExtractionOptions::default(), None).unwrap();
    let name = "long-file-name-without-spaces".repeat(20);
    for language in [Language::English, Language::SimplifiedChinese] {
        for page in [
            StaticAnalysisPage::Overview,
            StaticAnalysisPage::PeStructure,
            StaticAnalysisPage::Imports,
            StaticAnalysisPage::Exports,
            StaticAnalysisPage::Strings,
        ] {
            let mut state = StaticAnalysisState {
                page,
                ..Default::default()
            };
            state.cache.accept_report(report.clone(), 0, 0);
            let view = StaticAnalysisView {
                session_id: SessionId::new(),
                name: &name,
                path: None,
                revision: 0,
                source_generation: 0,
                address_base: None,
                cursor: 0,
                language,
                source_label: "binary",
            };
            let context = egui::Context::default();
            let output = context.run_ui(Default::default(), |ui| {
                let panel = ui.scope_builder(
                    egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                        ui.cursor().min,
                        egui::vec2(260.0, 600.0),
                    )),
                    |ui| {
                        assert_eq!(state.ui(ui, &view), StaticAnalysisActions::default());
                    },
                );
                assert!(
                    panel.response.rect.width() <= 260.1,
                    "{language:?} {page:?}: {:?}",
                    panel.response.rect
                );
            });
            output.drop_without_applying_deltas();
        }
    }
}
