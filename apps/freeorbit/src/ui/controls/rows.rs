use eframe::egui::{self, Stroke};

use super::palette::palette;

/// Adds button-like keyboard/accessibility semantics and a consistent visible
/// state to a custom-painted table row without changing its column layout.
pub fn selectable_table_row(
    ui: &egui::Ui,
    response: egui::Response,
    selected: bool,
    accessible_label: impl ToString,
) -> egui::Response {
    let accessible_label = accessible_label.to_string();
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::SelectableLabel,
            ui.is_enabled(),
            selected,
            &accessible_label,
        )
    });
    let palette = palette(ui);
    let stroke = if response.has_focus() {
        Some(Stroke::new(2.0_f32, palette.accent))
    } else if selected {
        Some(Stroke::new(1.0_f32, palette.accent))
    } else if response.hovered() {
        Some(Stroke::new(1.0_f32, palette.border))
    } else {
        None
    };
    if let Some(stroke) = stroke {
        ui.painter()
            .rect_stroke(response.rect, 1.0, stroke, egui::StrokeKind::Inside);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectable_row_does_not_change_the_allocated_table_width() {
        egui::__run_test_ui(|ui| {
            let row = ui.allocate_ui_with_layout(
                egui::vec2(320.0, 28.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| ui.label("row"),
            );
            let rect = row.response.rect;
            let response = row.response.interact(egui::Sense::click());
            let response = selectable_table_row(ui, response, true, "Selected row");
            assert_eq!(response.rect, rect);
        });
    }
}
