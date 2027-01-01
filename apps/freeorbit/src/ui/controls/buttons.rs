use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};

use super::{
    icons::{Icon, paint_icon},
    metrics::{
        BODY_TEXT_SIZE, COMPACT_CONTROL_HEIGHT, COMPACT_RADIUS, CONTROL_HEIGHT, CONTROL_RADIUS,
        DIALOG_ACTION_HEIGHT,
    },
    palette::palette,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionRole {
    Primary,
    Secondary,
    Destructive,
}

pub fn primary_action_button<'a>(ui: &egui::Ui, text: &'a str) -> egui::Button<'a> {
    action_button(ui, text, ActionRole::Primary)
}

pub fn secondary_action_button<'a>(ui: &egui::Ui, text: &'a str) -> egui::Button<'a> {
    action_button(ui, text, ActionRole::Secondary)
}

pub fn destructive_action_button<'a>(ui: &egui::Ui, text: &'a str) -> egui::Button<'a> {
    action_button(ui, text, ActionRole::Destructive)
}

fn action_button<'a>(ui: &egui::Ui, text: &'a str, role: ActionRole) -> egui::Button<'a> {
    let palette = palette(ui);
    let label = match role {
        ActionRole::Primary => RichText::new(text)
            .variation(b"wght", 550.)
            .size(BODY_TEXT_SIZE)
            .color(palette.accent_text),
        ActionRole::Destructive => RichText::new(text)
            .size(BODY_TEXT_SIZE)
            .color(crate::ui::theme::colors(ui.ctx()).error),
        ActionRole::Secondary => RichText::new(text).size(BODY_TEXT_SIZE),
    };
    let button = egui::Button::new(label)
        .corner_radius(CONTROL_RADIUS)
        .min_size(Vec2::new(80.0, DIALOG_ACTION_HEIGHT));
    match role {
        ActionRole::Primary => button
            .fill(crate::ui::theme::colors(ui.ctx()).action_fill())
            .stroke(Stroke::new(1.0_f32, palette.accent)),
        ActionRole::Destructive => button.stroke(Stroke::new(
            1.0_f32,
            crate::ui::theme::colors(ui.ctx()).error,
        )),
        ActionRole::Secondary => button,
    }
}

pub fn dialog_action_button_width(ui: &egui::Ui, text: &str) -> f32 {
    let text_width = ui.fonts_mut(|fonts| {
        fonts
            .layout_no_wrap(
                text.to_owned(),
                egui::FontId::proportional(BODY_TEXT_SIZE),
                Color32::WHITE,
            )
            .size()
            .x
    });
    (text_width + ui.spacing().button_padding.x * 2.0).max(80.0)
}

pub fn button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).size(BODY_TEXT_SIZE))
        .corner_radius(CONTROL_RADIUS)
        .min_size(Vec2::new(52.0, CONTROL_HEIGHT))
}

pub fn compact_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).size(12.0))
        .corner_radius(COMPACT_RADIUS)
        .min_size(Vec2::new(32.0, COMPACT_CONTROL_HEIGHT))
}

pub fn icon_button(ui: &mut egui::Ui, icon: Icon, text: &str, tooltip: &str) -> egui::Response {
    let palette = palette(ui);
    let text_width = if text.is_empty() {
        0.0
    } else {
        ui.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(
                    text.to_owned(),
                    egui::FontId::proportional(BODY_TEXT_SIZE),
                    palette.text,
                )
                .size()
                .x
        })
    };
    let width = 34.0
        + if text.is_empty() {
            0.0
        } else {
            text_width + 12.0
        };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, CONTROL_HEIGHT), Sense::click());
    let accessible_label = if text.trim().is_empty() {
        tooltip
    } else {
        text
    };
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), accessible_label)
    });
    let fill = if response.is_pointer_button_down_on() {
        palette.pressed
    } else if response.hovered() {
        palette.hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(
        rect,
        f32::from(COMPACT_RADIUS),
        fill,
        Stroke::new(
            1.0_f32,
            if response.has_focus() {
                palette.accent
            } else {
                Color32::TRANSPARENT
            },
        ),
        egui::StrokeKind::Inside,
    );
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 17.0, rect.center().y),
        Vec2::splat(16.0),
    );
    paint_icon(
        ui.painter(),
        icon_rect,
        icon,
        if response.hovered() {
            palette.accent
        } else {
            palette.text
        },
    );
    if !text.is_empty() {
        ui.painter().text(
            egui::pos2(rect.left() + 30.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            text,
            egui::FontId::proportional(BODY_TEXT_SIZE),
            palette.text,
        );
    }
    response.on_hover_text(tooltip)
}

/// Workbench commands are unique across the three rows. Stable identity keeps
/// keyboard focus on the action when a neighbouring group collapses.
pub(crate) fn tool_button(
    ui: &mut egui::Ui,
    icon: Icon,
    label: &str,
    selected: bool,
) -> egui::Response {
    let colors = crate::ui::theme::colors(ui.ctx());
    let (_, rect) = ui.allocate_space(Vec2::new(31.0, 28.0));
    let response = ui.interact(rect, icon.tool_id(), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, label)
    });
    let fill = if response.is_pointer_button_down_on() || selected {
        colors.accent_soft
    } else if response.hovered() {
        colors.hover
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if response.has_focus() {
        Stroke::new(1.0, colors.accent)
    } else {
        Stroke::NONE
    };
    ui.painter()
        .rect(rect, 2.0, fill, stroke, egui::StrokeKind::Inside);
    let color = if response.hovered() || selected {
        colors.accent
    } else {
        colors.text
    };
    paint_icon(
        ui.painter(),
        egui::Rect::from_center_size(rect.center(), Vec2::splat(17.0)),
        icon,
        color,
    );
    if selected {
        ui.painter().hline(
            (rect.left() + 5.0)..=(rect.right() - 5.0),
            rect.bottom() - 1.0,
            Stroke::new(1.5, colors.accent),
        );
    }
    response.on_hover_text(label).on_disabled_hover_text(label)
}

impl Icon {
    pub(crate) fn tool_id(self) -> egui::Id {
        egui::Id::new(("workbench_command", self))
    }
}
