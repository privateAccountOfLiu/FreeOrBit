use eframe::egui::{self, RichText, Sense, Stroke, Vec2};

use super::{
    metrics::{BODY_TEXT_SIZE, DIALOG_ACTION_HEIGHT},
    palette::palette,
    text::elide_to_width,
};

pub struct TabAction {
    pub activate: bool,
    pub close: bool,
    pub response: egui::Response,
}

/// Related, mutually exclusive pages share one quiet control surface.
pub fn segmented<T: Clone + PartialEq>(
    ui: &mut egui::Ui,
    current: &mut T,
    items: &[(T, &str)],
) -> bool {
    let colors = crate::ui::theme::colors(ui.ctx());
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(0., 1.);
        for (value, label) in items {
            let selected = current == value;
            let color = if selected { colors.accent } else { colors.text };
            let response = ui.add(
                egui::Button::selectable(
                    selected,
                    RichText::new(*label)
                        .size(13.)
                        .variation(b"wght", if selected { 550. } else { 400. })
                        .color(color),
                )
                .frame(false)
                .min_size(egui::vec2(48., 28.))
                .corner_radius(0),
            );
            let line = if selected {
                Stroke::new(2., colors.accent)
            } else {
                Stroke::new(1., colors.border)
            };
            ui.painter()
                .hline(response.rect.x_range(), response.rect.bottom() - 1., line);
            if response.clicked() && !selected {
                *current = value.clone();
                changed = true;
            }
        }
    });
    changed
}

pub fn document_tab(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    selected: bool,
    dirty: bool,
) -> TabAction {
    let palette = palette(ui);
    let full_label = if dirty {
        format!("{label}  •")
    } else {
        label.to_owned()
    };
    let text_width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                full_label.clone(),
                egui::FontId::proportional(BODY_TEXT_SIZE),
                palette.text,
            )
            .size()
            .x
    });
    let width = (text_width + 68.0).clamp(126.0, 220.0);
    let (rect, response) = ui
        .push_id(id, |ui| {
            ui.allocate_exact_size(Vec2::new(width, DIALOG_ACTION_HEIGHT), Sense::click())
        })
        .inner;
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, full_label.clone())
    });
    let close_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 18.0, rect.center().y),
        Vec2::splat(24.0),
    );
    let pointer_on_close = response
        .interact_pointer_pos()
        .is_some_and(|pointer| close_rect.contains(pointer));
    let fill = if selected {
        crate::ui::theme::colors(ui.ctx()).surface
    } else if response.hovered() {
        palette.hover
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect(
        rect,
        0.0,
        fill,
        Stroke::new(
            1.0_f32,
            if selected {
                crate::ui::theme::colors(ui.ctx()).border
            } else {
                egui::Color32::TRANSPARENT
            },
        ),
        egui::StrokeKind::Inside,
    );
    if selected {
        ui.painter().rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.left(), rect.top()),
                egui::pos2(rect.right(), rect.top() + 2.0),
            ),
            1.0,
            palette.accent,
        );
    }
    let visible_label = elide_to_width(
        ui,
        &full_label,
        (width - 64.0).max(24.0),
        egui::FontId::proportional(BODY_TEXT_SIZE),
        palette.text,
    );
    super::icons::paint_icon(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(rect.left() + 15., rect.center().y),
            Vec2::splat(15.),
        ),
        super::Icon::Document,
        if selected {
            palette.accent
        } else {
            ui.visuals().weak_text_color()
        },
    );
    ui.painter().text(
        egui::pos2(rect.left() + 29.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        visible_label,
        egui::FontId::proportional(BODY_TEXT_SIZE),
        palette.text,
    );
    if pointer_on_close {
        ui.painter()
            .rect_filled(close_rect.shrink(2.0), 3.0, palette.pressed);
    }
    let close_stroke = Stroke::new(1.4_f32, palette.text);
    let close_center = close_rect.center();
    ui.painter().line_segment(
        [
            close_center - Vec2::splat(3.5),
            close_center + Vec2::splat(3.5),
        ],
        close_stroke,
    );
    ui.painter().line_segment(
        [
            close_center + egui::vec2(-3.5, 3.5),
            close_center + egui::vec2(3.5, -3.5),
        ],
        close_stroke,
    );
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(2.0),
            3.0,
            Stroke::new(1.0_f32, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    let chinese =
        crate::ui::i18n::language(ui.ctx()) == crate::ui::i18n::Language::SimplifiedChinese;
    let response = response.on_hover_text(if pointer_on_close {
        if chinese { format!("关闭 {full_label}") } else { format!("Close {full_label}") }
    } else if chinese {
        format!("{full_label}\nCtrl+W 关闭当前标签页 · 中键关闭此标签页\n右键查看更多操作")
    } else {
        format!(
            "{full_label}\nCtrl+W closes the active tab · Middle-click closes this tab\nRight-click for more actions"
        )
    });
    TabAction {
        activate: response.clicked() && !pointer_on_close,
        close: response.middle_clicked() || response.clicked() && pointer_on_close,
        response,
    }
}

pub fn empty_tab_hint(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .small()
            .color(ui.visuals().weak_text_color()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segmented_pages_wrap_without_expanding_a_narrow_container() {
        let context = egui::Context::default();
        let output = context.run_ui(Default::default(), |ui| {
            let mut selected = 0;
            let response = ui.scope_builder(
                egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(140.0, 200.0),
                )),
                |ui| {
                    segmented(
                        ui,
                        &mut selected,
                        &[(0, "Overview"), (1, "Imports"), (2, "Strings")],
                    )
                },
            );
            assert!(!response.inner);
            assert_eq!(selected, 0);
            assert!(response.response.rect.width() <= 140.1);
            assert!(response.response.rect.height() >= 56.0);
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn tab_reserves_a_reliable_pointer_target() {
        egui::__run_test_ui(|ui| {
            document_tab(ui, "tab", "document.bin", true, false);
            assert!(ui.min_rect().width() >= 126.0);
            assert!(ui.min_rect().height() >= 34.0);
        });
    }

    #[test]
    fn long_tab_labels_are_elided_to_the_content_width() {
        egui::__run_test_ui(|ui| {
            let label = elide_to_width(
                ui,
                "89EB5398F616625434CB7B50F7621C43.jpg",
                -1.0,
                egui::FontId::proportional(14.0),
                palette(ui).text,
            );
            assert!(label.ends_with('…'));
            assert_ne!(label, "89EB5398F616625434CB7B50F7621C43.jpg");
        });
    }
}
