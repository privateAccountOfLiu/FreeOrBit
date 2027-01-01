//! Complete, paged read-only collection browsing; independent of execution.
use crate::ui::{
    controls as widgets,
    i18n::{language, localized},
};
use eframe::egui::{self, RichText};
use freeorbit_core::ScriptValue;

const PAGE_SIZE: usize = 32;

pub(super) fn show(ui: &mut egui::Ui, name: &str, value: &ScriptValue) {
    if let Err(error) = value.validate() {
        ui.add(egui::Label::new(format!("{name}: {error}")).wrap());
        return;
    }
    node(ui, name, value, 0);
}

fn node(ui: &mut egui::Ui, name: &str, value: &ScriptValue, depth: usize) {
    let count = match value {
        ScriptValue::Array { values } => values.len(),
        ScriptValue::Record { fields } => fields.len(),
        _ => 0,
    };
    if !matches!(
        value,
        ScriptValue::Array { .. } | ScriptValue::Record { .. }
    ) {
        ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "{name} : {} = {}",
                    value.type_name(),
                    value.preview(120)
                ))
                .monospace(),
            )
            .wrap(),
        );
        return;
    }
    if depth >= freeorbit_core::MAX_SCRIPT_VALUE_DEPTH {
        return;
    }
    widgets::wrapped_disclosure(
        ui,
        ("composite", name),
        format!("{name} : {} ({count})", value.type_name()),
        depth == 0,
        |ui| {
            if count == 0 {
                ui.label(localized(language(ui.ctx()), "Empty collection", "空集合"));
                return;
            }
            let page_id = ui.make_persistent_id(("composite_page", name));
            let rows = pagination(ui, page_id, count);
            match value {
                ScriptValue::Array { values } => {
                    for (index, value) in
                        values.iter().enumerate().skip(rows.start).take(rows.len())
                    {
                        ui.push_id(index, |ui| {
                            node(ui, &format!("[{index}]"), value, depth + 1)
                        });
                    }
                }
                ScriptValue::Record { fields } => {
                    for (key, value) in fields.iter().skip(rows.start).take(rows.len()) {
                        ui.push_id(key, |ui| node(ui, key, value, depth + 1));
                    }
                }
                _ => {}
            }
        },
    );
}

fn pagination(ui: &mut egui::Ui, page_id: egui::Id, count: usize) -> std::ops::Range<usize> {
    if count == 0 {
        return 0..0;
    }
    let mut page = ui
        .ctx()
        .data_mut(|data| data.get_temp::<usize>(page_id).unwrap_or(0))
        .min((count - 1) / PAGE_SIZE);
    let previous_page = page;
    if count > PAGE_SIZE {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    page > 0,
                    egui::Button::new(localized(language(ui.ctx()), "Previous", "上一页")).small(),
                )
                .clicked()
            {
                page -= 1;
            }
            ui.label(format!(
                "{}–{} / {count}",
                page * PAGE_SIZE + 1,
                ((page + 1) * PAGE_SIZE).min(count)
            ));
            if ui
                .add_enabled(
                    (page + 1) * PAGE_SIZE < count,
                    egui::Button::new(localized(language(ui.ctx()), "Next", "下一页")).small(),
                )
                .clicked()
            {
                page += 1;
            }
        });
    }
    ui.ctx().data_mut(|data| data.insert_temp(page_id, page));
    if page != previous_page {
        ui.ctx().request_repaint();
    }
    page * PAGE_SIZE..((page + 1) * PAGE_SIZE).min(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pagination_exposes_every_item_and_clamps_stale_page_offsets() {
        let context = egui::Context::default();
        let id = egui::Id::new("collection_page_test");
        let mut all = Vec::new();
        for page in 0_usize..4 {
            context.data_mut(|data| data.insert_temp(id, page));
            context
                .run_ui(egui::RawInput::default(), |ui| {
                    all.extend(pagination(ui, id, 100));
                })
                .drop_without_applying_deltas();
        }
        assert_eq!(all, (0..100).collect::<Vec<_>>());
        context
            .run_ui(egui::RawInput::default(), |ui| {
                assert_eq!(pagination(ui, id, 2), 0..2);
            })
            .drop_without_applying_deltas();
        assert_eq!(context.data_mut(|data| data.get_temp::<usize>(id)), Some(0));
    }

    #[test]
    fn next_and_previous_buttons_change_the_visible_page() {
        fn center(shapes: &[egui::epaint::ClippedShape], text: &str) -> egui::Pos2 {
            fn find(shape: &egui::epaint::Shape, text: &str) -> Option<egui::Pos2> {
                match shape {
                    egui::epaint::Shape::Text(shape) if shape.galley.job.text == text => {
                        Some(shape.pos + shape.galley.rect.center().to_vec2())
                    }
                    egui::epaint::Shape::Vec(shapes) => {
                        shapes.iter().find_map(|shape| find(shape, text))
                    }
                    _ => None,
                }
            }
            shapes
                .iter()
                .find_map(|shape| find(&shape.shape, text))
                .expect("painted page button")
        }
        let context = egui::Context::default();
        let id = egui::Id::new("clicked_collection_page");
        let mut rows = 0..0;
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            rows = pagination(ui, id, 96);
        });
        output.textures_delta.clear();
        assert_eq!(rows, 0..32);
        for (button, expected) in [("Next", 32..64), ("Previous", 0..32)] {
            let position = center(&output.shapes, button);
            output.drop_without_applying_deltas();
            let input = egui::RawInput {
                events: vec![
                    egui::Event::PointerMoved(position),
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                    egui::Event::PointerButton {
                        pos: position,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            };
            output = context.run_ui(input, |ui| {
                rows = pagination(ui, id, 96);
            });
            output.textures_delta.clear();
            assert_eq!(rows, expected);
            // The newly enabled previous/next button participates in hit testing
            // after the requested repaint, as it does in the real event loop.
            output.drop_without_applying_deltas();
            output = context.run_ui(egui::RawInput::default(), |ui| {
                rows = pagination(ui, id, 96);
            });
            output.textures_delta.clear();
        }
        output.drop_without_applying_deltas();
    }
}
