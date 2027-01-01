use std::hash::Hash;

use eframe::egui::{self, Color32, Sense, Stroke, Vec2};

use super::{
    metrics::{BODY_TEXT_SIZE, CONTROL_HEIGHT, CONTROL_RADIUS},
    palette::palette,
    text::elide_to_width,
};

pub fn combo<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    id: impl Hash + std::fmt::Debug,
    accessible_label: &str,
    current: &mut T,
    selected_text: &str,
    items: &[(T, &str)],
    width: f32,
) -> bool {
    let palette = palette(ui);
    let before = current.clone();
    ui.push_id(id, |ui| {
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(width, CONTROL_HEIGHT), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::ComboBox,
                ui.is_enabled(),
                format!("{accessible_label}: {selected_text}"),
            )
        });
        let fill = if response.is_pointer_button_down_on() {
            palette.pressed
        } else if response.hovered() {
            palette.hover
        } else {
            palette.surface
        };
        ui.painter().rect(
            rect,
            CONTROL_RADIUS,
            fill,
            Stroke::new(
                1.0_f32,
                if response.has_focus() {
                    palette.accent
                } else if response.hovered() {
                    ui.visuals().widgets.hovered.bg_stroke.color
                } else {
                    palette.border
                },
            ),
            egui::StrokeKind::Inside,
        );
        let font = egui::FontId::proportional(BODY_TEXT_SIZE);
        let selected_text = crate::ui::i18n::text(ui.ctx(), selected_text);
        let visible_selected_text = elide_to_width(
            ui,
            selected_text,
            (width - 32.0).max(1.0),
            font.clone(),
            palette.text,
        );
        ui.painter().text(
            egui::pos2(rect.left() + 10.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            visible_selected_text,
            font.clone(),
            palette.text,
        );
        response.clone().on_hover_text(selected_text);
        let center = egui::pos2(rect.right() - 14.0, rect.center().y);
        ui.painter().line(
            vec![
                center + egui::vec2(-3.0, -1.5),
                center + egui::vec2(0.0, 1.5),
                center + egui::vec2(3.0, -1.5),
            ],
            Stroke::new(1.5, ui.visuals().weak_text_color()),
        );

        egui::Popup::from_toggle_button_response(&response)
            .width(width)
            .gap(5.0)
            .frame(
                egui::Frame::new()
                    .fill(crate::ui::theme::colors(ui.ctx()).surface)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::same(4))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 3],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(45),
                    }),
            )
            .show(|ui| {
                ui.set_min_width(width - 8.0);
                for (value, label) in items {
                    let label = crate::ui::i18n::text(ui.ctx(), label);
                    let selected = current == value;
                    let (option_rect, option_response) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
                    option_response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            ui.is_enabled(),
                            selected,
                            label,
                        )
                    });
                    if selected || option_response.hovered() {
                        ui.painter().rect_filled(
                            option_rect,
                            5.0,
                            if selected {
                                palette.pressed
                            } else {
                                palette.hover
                            },
                        );
                    }
                    if selected {
                        let center = egui::pos2(option_rect.right() - 13.0, option_rect.center().y);
                        ui.painter().line(
                            vec![
                                center + egui::vec2(-4.0, 0.0),
                                center + egui::vec2(-1.0, 3.0),
                                center + egui::vec2(4.0, -3.0),
                            ],
                            Stroke::new(1.5, palette.accent),
                        );
                    }
                    let visible_label = elide_to_width(
                        ui,
                        label,
                        (option_rect.width() - 32.0).max(1.0),
                        font.clone(),
                        palette.text,
                    );
                    ui.painter().text(
                        egui::pos2(option_rect.left() + 10.0, option_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        visible_label,
                        font.clone(),
                        palette.text,
                    );
                    option_response.clone().on_hover_text(label);
                    if option_response.clicked() {
                        *current = value.clone();
                    }
                }
            });
    });
    before != *current
}
