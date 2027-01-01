use super::*;
use crate::tools::{structure_pages::PageDestination, template_workspace::TemplatePreview};
use freeorbit_core::{Document, MemorySource};
use std::sync::Arc;

const SOURCE: &str = include_str!("../../../../../../../../templates/paged-word-array.json");

fn setup() -> (StructurePanelState, Document, PageDestination) {
    let document = Document::new(Arc::new(MemorySource::new(vec![0; 8192])));
    let template = load_template_json(SOURCE).unwrap();
    let analysis = preview_template(&document, &template);
    let mut state = StructurePanelState::default();
    state.begin_template_draft(SOURCE.into());
    state.accept_template_preview(
        SOURCE,
        &document,
        Ok(TemplatePreview { template, analysis }),
    );
    let destination = state
        .template_editor
        .as_ref()
        .unwrap()
        .preview
        .as_ref()
        .unwrap()
        .page_destination;
    (state, document, destination)
}

#[test]
fn editing_draft_source_discards_the_page_view_even_before_the_next_editor_frame() {
    let (mut state, document, destination) = setup();
    state.template_editor.as_mut().unwrap().source.push(' ');
    assert!(state.page_panel_mut(destination, &document).is_none());
    assert!(state.template_editor.as_ref().unwrap().preview.is_none());
    assert!(state.template.is_none());
}

#[test]
fn draft_pager_emits_a_draft_target_and_narrow_read_only_trees_stay_bounded() {
    for language in [i18n::Language::English, i18n::Language::SimplifiedChinese] {
        for width in [180.0, 240.0, 520.0] {
            let (mut state, document, destination) = setup();
            let preview = state.page_panel_mut(destination, &document).unwrap();
            let context = egui::Context::default();
            theme::configure(&context);
            let mut action = None;
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 600.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    i18n::set_language(ui.ctx(), language);
                    show(
                        ui,
                        language,
                        preview,
                        Some(PreviewDocumentVersion::capture(&document)),
                        &mut action,
                    );
                    assert!(ui.min_rect().width() <= width + 0.1);
                },
            );
            assert!(
                matches!(action,Some(Action::LoadArrayPage { destination: actual, start: 0, page_size:16,.. }) if actual == destination)
            );
            assert!(!document.can_undo());
            output.drop_without_applying_deltas();
        }
    }
}

#[test]
fn fields_beyond_twenty_are_scrollable_and_clicks_only_navigate() {
    let document = Document::new(Arc::new(MemorySource::new(vec![0; 64])));
    let mut definition: freeorbit_core::TemplateDocument = serde_json::from_str(SOURCE).unwrap();
    let first = definition.fields[0].clone();
    definition.fields = (0..32)
        .map(|index| {
            let mut field = first.clone();
            field.id = format!("field{index}");
            field.name = format!("Field{index}");
            field.at = index;
            field.kind = freeorbit_core::TemplateFieldKind::Scalar {
                dtype: freeorbit_core::ScalarType::U8,
            };
            field
        })
        .collect();
    let template = load_template_json(&serde_json::to_string(&definition).unwrap()).unwrap();
    let analysis = preview_template(&document, &template);
    let mut state = preview_state(TemplatePreview { template, analysis }, &document);
    let context = egui::Context::default();
    theme::configure(&context);
    let version = PreviewDocumentVersion::capture(&document);
    let mut elapsed = 0.0;
    let mut frame = |events| {
        elapsed += 0.1;
        let mut action = None;
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(520.0, 600.0),
                )),
                events,
                time: Some(elapsed),
                ..Default::default()
            },
            |ui| {
                show(
                    ui,
                    i18n::Language::English,
                    &mut state,
                    Some(version),
                    &mut action,
                )
            },
        );
        (action, output)
    };
    let mut target = None;
    let mut geometry = None;
    let mut painted = Vec::new();
    for _ in 0..16 {
        let (_, output) = frame(vec![
            egui::Event::PointerMoved(egui::pos2(260.0, 200.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -400.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            },
        ]);
        target = output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::epaint::Shape::Text(text) if text.galley.text().starts_with("Field31 ·") => {
                let rect = egui::Rect::from_min_size(text.pos, text.galley.size());
                geometry = Some((rect, shape.clip_rect));
                shape.clip_rect.contains_rect(rect).then_some(rect.center())
            }
            _ => None,
        });
        painted = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::epaint::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        output.drop_without_applying_deltas();
    }
    let position = target.unwrap_or_else(|| {
        panic!("the final field should be visible after scrolling: {geometry:?}, {painted:?}")
    });
    let mut result = None;
    for pressed in [true, false] {
        let (action, output) = frame(vec![
            egui::Event::PointerMoved(position),
            egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]);
        if !pressed {
            result = action;
        }
        output.drop_without_applying_deltas();
    }
    assert_eq!(
        result,
        Some(Action::NavigatePreviewRange {
            offset: 31,
            size: 1,
            version
        })
    );
    assert!(!document.can_undo());
}
