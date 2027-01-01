use std::sync::Arc;

use eframe::egui;
use freeorbit_core::{Document, MemorySource};

use super::super::{library::TemplateLibraryEntry, panel};
use super::*;

struct Frame {
    width: f32,
    texts: Vec<(String, egui::Rect, egui::Rect)>,
    action: Option<Action>,
}

fn gather(
    shape: &egui::epaint::Shape,
    clip: egui::Rect,
    texts: &mut Vec<(String, egui::Rect, egui::Rect)>,
) {
    match shape {
        egui::epaint::Shape::Vec(shapes) => {
            for shape in shapes {
                gather(shape, clip, texts)
            }
        }
        egui::epaint::Shape::Text(text) => texts.push((
            text.galley.text().to_owned(),
            egui::Rect::from_min_size(text.pos, text.galley.size()),
            clip,
        )),
        _ => {}
    }
}

fn frame(
    context: &egui::Context,
    state: &mut StructurePanelState,
    document: &Document,
    library: &TemplateLibraryScan,
    width: f32,
    events: Vec<egui::Event>,
) -> Frame {
    let mut result = Frame {
        width: 0.0,
        texts: Vec::new(),
        action: None,
    };
    let output = context.run_ui(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(520.0, 460.0),
            )),
            events,
            ..Default::default()
        },
        |ui| {
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(width, 400.0),
                )),
                |ui| {
                    ui.set_width(width);
                    // Also exercise the parent-scroll case, where available_height is infinite.
                    egui::ScrollArea::vertical()
                        .id_salt("parent_dock_scroll")
                        .max_height(400.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            result.action = panel(ui, state, document, 0, library);
                            result.width = ui.min_rect().width();
                        });
                },
            );
        },
    );
    for shape in &output.shapes {
        gather(&shape.shape, shape.clip_rect, &mut result.texts)
    }
    output.drop_without_applying_deltas();
    result
}

fn position(frame: &Frame, label: &str) -> egui::Pos2 {
    frame
        .texts
        .iter()
        .find(|(text, rect, clip)| text == label && rect.intersects(*clip))
        .unwrap_or_else(|| {
            panic!(
                "missing visible control {label}: {:?}",
                frame
                    .texts
                    .iter()
                    .map(|(text, _, _)| text)
                    .collect::<Vec<_>>()
            )
        })
        .1
        .center()
}

fn click(
    context: &egui::Context,
    state: &mut StructurePanelState,
    document: &Document,
    library: &TemplateLibraryScan,
    width: f32,
    label: &str,
) -> Frame {
    let before = frame(context, state, document, library, width, Vec::new());
    let pos = position(&before, label);
    click_at(context, state, document, library, width, pos)
}

fn click_at(
    context: &egui::Context,
    state: &mut StructurePanelState,
    document: &Document,
    library: &TemplateLibraryScan,
    width: f32,
    pos: egui::Pos2,
) -> Frame {
    frame(
        context,
        state,
        document,
        library,
        width,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    frame(
        context,
        state,
        document,
        library,
        width,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    )
}

fn test_context() -> egui::Context {
    let context = egui::Context::default();
    crate::ui::theme::configure(&context);
    context
}

fn fixture(long_name: bool) -> (StructurePanelState, Document, TemplateLibraryScan) {
    let document = Document::new(Arc::new(MemorySource::new(vec![1; 32])));
    let source = serde_json::json!({"schema_version":1,"id":"toolbar.test",
        "name": if long_name { "unbroken_template_name_".repeat(10) } else { "Toolbar test".into() },
        "fields": (0..32).map(|index| serde_json::json!({"id":format!("field{index}"),
            "name":format!("Visible field {index:02}"),"at":index,"kind":{"type":"scalar","dtype":"u8"}})).collect::<Vec<_>>()}).to_string();
    let mut state = StructurePanelState::default();
    state.load_json_text(&source, &document).unwrap();
    let library = TemplateLibraryScan {
        entries: vec![TemplateLibraryEntry {
            name: "Library entry".into(),
            path: "library.json".into(),
        }],
        diagnostics: vec!["long_library_diagnostic_".repeat(20)],
    };
    (state, document, library)
}

#[test]
fn compact_headers_leave_field_space_in_both_languages_with_growing_content() {
    for language in [i18n::Language::English, i18n::Language::SimplifiedChinese] {
        for width in [164.0, 240.0, 340.0] {
            let context = test_context();
            i18n::set_language(&context, language);
            let (mut state, document, library) = fixture(true);
            for growing in [false, true] {
                if growing {
                    let fields = state.ensure_analysis(&document).unwrap().fields.clone();
                    state.set_script_analysis(&[], &fields, &document);
                }
                state.filter = if growing {
                    "Visible field".into()
                } else {
                    String::new()
                };
                for _ in 0..3 {
                    let current =
                        frame(&context, &mut state, &document, &library, width, Vec::new());
                    assert!(
                        // Real font glyph metrics can round outwards by a subpixel.
                        current.width <= width + 1.0,
                        "{width}: grew to {}",
                        current.width
                    );
                    let (_, rect, clip) = current
                        .texts
                        .iter()
                        .find(|(name, _, _)| name == "Visible field 00")
                        .expect("tree rendered");
                    assert!(
                        rect.top() < 245.0 && rect.intersects(*clip),
                        "header hides fields: {rect:?}, {clip:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn narrow_icon_toolbar_remains_clickable_with_the_actual_theme() {
    let context = test_context();
    let (mut state, document, library) = fixture(false);
    frame(&context, &mut state, &document, &library, 164.0, Vec::new());
    // Four fixed 34 px icon hit targets with 4 px gaps, starting at the dock origin.
    assert_eq!(
        click_at(
            &context,
            &mut state,
            &document,
            &library,
            164.0,
            egui::pos2(17.0, 16.0)
        )
        .action,
        Some(Action::LoadTemplate)
    );
    assert_eq!(
        click_at(
            &context,
            &mut state,
            &document,
            &library,
            164.0,
            egui::pos2(93.0, 16.0)
        )
        .action,
        Some(Action::FocusField)
    );
    click_at(
        &context,
        &mut state,
        &document,
        &library,
        164.0,
        egui::pos2(55.0, 16.0),
    );
    assert!(state.template_editor.is_some());
    click_at(
        &context,
        &mut state,
        &document,
        &library,
        164.0,
        egui::pos2(131.0, 16.0),
    );
    let opened = frame(&context, &mut state, &document, &library, 164.0, Vec::new());
    position(&opened, "Template options");
    assert!(opened.width <= 164.1);
}

#[test]
fn primary_toolbar_actions_remain_available() {
    let context = test_context();
    let (mut state, document, library) = fixture(false);
    frame(&context, &mut state, &document, &library, 340.0, Vec::new());
    assert_eq!(
        click(
            &context,
            &mut state,
            &document,
            &library,
            340.0,
            "Load template…"
        )
        .action,
        Some(Action::LoadTemplate)
    );
    assert_eq!(
        click(&context, &mut state, &document, &library, 340.0, "Locate").action,
        Some(Action::FocusField)
    );
    click(
        &context,
        &mut state,
        &document,
        &library,
        340.0,
        "Edit JSON…",
    );
    assert!(state.template_editor.is_some());
}

#[test]
fn options_float_without_displacing_fields_and_keep_secondary_actions() {
    let context = test_context();
    let (mut state, document, library) = fixture(true);
    for _ in 0..3 {
        frame(&context, &mut state, &document, &library, 340.0, Vec::new());
    }
    let before = frame(&context, &mut state, &document, &library, 340.0, Vec::new());
    let first_y = position(&before, "Visible field 00").y;
    click(&context, &mut state, &document, &library, 340.0, "More…");
    let opened = frame(&context, &mut state, &document, &library, 340.0, Vec::new());
    assert!(opened.width <= 340.1);
    assert!((position(&opened, "Visible field 00").y - first_y).abs() < 0.1);
    position(&opened, "Template options");
    assert_eq!(
        click(
            &context,
            &mut state,
            &document,
            &library,
            340.0,
            "Add folder…"
        )
        .action,
        Some(Action::AddTemplateDirectory)
    );
    // Popup closes after choosing an action; reopen if necessary.
    let current = frame(&context, &mut state, &document, &library, 340.0, Vec::new());
    if !current
        .texts
        .iter()
        .any(|(text, _, _)| text == "Template options")
    {
        click(&context, &mut state, &document, &library, 340.0, "More…");
    }
    assert_eq!(
        click(&context, &mut state, &document, &library, 340.0, "Clear").action,
        Some(Action::Clear)
    );
}

#[test]
fn compact_sort_preserves_all_orders_and_filter_can_be_cleared() {
    let context = test_context();
    let (mut state, document, library) = fixture(false);
    frame(&context, &mut state, &document, &library, 340.0, Vec::new());
    for (label, column, ascending) in [
        ("Name ↑", COLUMN_NAME, true),
        ("Name ↓", COLUMN_NAME, false),
        ("Size ↑", COLUMN_SIZE, true),
        ("Size ↓", COLUMN_SIZE, false),
    ] {
        let selected = match state.sort {
            None => "Original order".into(),
            Some(sort) => format!(
                "{} {}",
                if sort.column == COLUMN_NAME {
                    "Name"
                } else {
                    "Size"
                },
                if sort.ascending { "↑" } else { "↓" }
            ),
        };
        click(&context, &mut state, &document, &library, 340.0, &selected);
        click(&context, &mut state, &document, &library, 340.0, label);
        assert_eq!(state.sort, Some(ColumnSort { column, ascending }));
    }
    click(&context, &mut state, &document, &library, 340.0, "Size ↓");
    click(
        &context,
        &mut state,
        &document,
        &library,
        340.0,
        "Original order",
    );
    assert_eq!(state.sort, None);
    state.filter = "Visible".repeat(100);
    let current = frame(&context, &mut state, &document, &library, 340.0, Vec::new());
    assert!(current.width <= 340.1);
    click(&context, &mut state, &document, &library, 340.0, "×");
    assert!(state.filter.is_empty());
}

#[test]
fn library_selection_still_emits_the_selected_external_path() {
    let context = test_context();
    let (mut state, document, library) = fixture(false);
    for _ in 0..3 {
        frame(&context, &mut state, &document, &library, 340.0, Vec::new());
    }
    click(&context, &mut state, &document, &library, 340.0, "More…");
    click(
        &context,
        &mut state,
        &document,
        &library,
        340.0,
        "Template library…",
    );
    assert_eq!(
        click(
            &context,
            &mut state,
            &document,
            &library,
            340.0,
            "Library entry"
        )
        .action,
        Some(Action::LoadLibraryTemplate("library.json".into()))
    );
}

#[test]
fn typing_the_first_filter_character_does_not_expand_the_toolbar() {
    let context = test_context();
    let (mut state, document, library) = fixture(false);
    let initial = frame(&context, &mut state, &document, &library, 180.0, Vec::new());
    let (_, rect, clip) = initial
        .texts
        .iter()
        .find(|(text, _, _)| text == "Filter fields, paths, types, or values…")
        .unwrap();
    let pos = rect.intersect(*clip).center();
    frame(
        &context,
        &mut state,
        &document,
        &library,
        180.0,
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    frame(
        &context,
        &mut state,
        &document,
        &library,
        180.0,
        vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    for text in ["a".into(), "very_long_filter".repeat(100)] {
        let typed = frame(
            &context,
            &mut state,
            &document,
            &library,
            180.0,
            vec![egui::Event::Text(text)],
        );
        assert!(
            typed.width <= 180.1,
            "typing expanded the toolbar to {}",
            typed.width
        );
    }
    assert!(!state.filter.is_empty());
}
