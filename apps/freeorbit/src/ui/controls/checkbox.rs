use eframe::egui::{self, Sense, Stroke, Vec2};

use super::{
    metrics::{COMPACT_CONTROL_HEIGHT, LABEL_TEXT_SIZE},
    palette::palette,
};

pub fn checkbox(ui: &mut egui::Ui, checked: &mut bool, text: &str) -> egui::Response {
    let text = crate::ui::i18n::text(ui.ctx(), text);
    let palette = palette(ui);
    let font_id = egui::FontId::proportional(LABEL_TEXT_SIZE);
    let label_width = (ui.available_width() - 25.0).max(1.0);
    let galley =
        ui.fonts_mut(|fonts| fonts.layout(text.to_owned(), font_id, palette.text, label_width));
    let desired_width = if text.is_empty() {
        16.0
    } else {
        25.0 + galley.size().x
    }
    .min(ui.available_width());
    let desired_height = COMPACT_CONTROL_HEIGHT.max(galley.size().y);
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(desired_width, desired_height), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *checked, text)
    });
    let box_rect = egui::Rect::from_min_size(
        egui::pos2(
            if text.is_empty() {
                rect.center().x - 8.0
            } else {
                rect.left()
            },
            rect.center().y - 8.0,
        ),
        Vec2::splat(16.0),
    );
    paint_checkbox(ui, box_rect, *checked, &response);
    ui.painter().galley(
        egui::pos2(
            box_rect.right() + 8.0,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        palette.text,
    );
    response
}

pub(crate) fn paint_checkbox(
    ui: &egui::Ui,
    box_rect: egui::Rect,
    checked: bool,
    response: &egui::Response,
) {
    let palette = palette(ui);
    ui.painter().rect(
        box_rect,
        4,
        if checked {
            palette.accent
        } else {
            palette.surface
        },
        Stroke::new(
            1.0_f32,
            if response.hovered() || response.has_focus() {
                palette.accent
            } else {
                palette.border
            },
        ),
        egui::StrokeKind::Inside,
    );
    if checked {
        ui.painter().line(
            vec![
                egui::pos2(box_rect.left() + 3.5, box_rect.center().y),
                egui::pos2(box_rect.left() + 6.5, box_rect.bottom() - 3.5),
                egui::pos2(box_rect.right() - 2.5, box_rect.top() + 3.0),
            ],
            Stroke::new(1.8_f32, palette.accent_text),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkbox_meets_the_default_macos_control_height() {
        egui::__run_test_ui(|ui| {
            let mut checked = false;
            let response = checkbox(ui, &mut checked, "Readable");
            assert_eq!(response.rect.height(), COMPACT_CONTROL_HEIGHT);
            assert!(response.rect.width() >= 25.0);
        });
    }

    #[test]
    fn long_checkbox_labels_cannot_expand_the_available_width() {
        egui::__run_test_ui(|ui| {
            let result = ui.allocate_ui_with_layout(
                egui::vec2(180.0, 120.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_max_width(180.0);
                    let mut checked = false;
                    checkbox(ui, &mut checked, &"Long checkbox label ".repeat(12))
                },
            );
            let response = result.inner;
            assert!(response.rect.width() <= 180.0);
        });
    }
}
