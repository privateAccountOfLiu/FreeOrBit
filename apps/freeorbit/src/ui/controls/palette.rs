use eframe::egui::{self, Color32};

#[derive(Debug, Clone, Copy)]
pub(super) struct Palette {
    pub border: Color32,
    pub text: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub surface: Color32,
    pub hover: Color32,
    pub pressed: Color32,
}

pub(super) fn palette(ui: &egui::Ui) -> Palette {
    let visuals = ui.visuals();
    Palette {
        border: visuals.widgets.inactive.bg_stroke.color,
        text: visuals.text_color(),
        accent: visuals.hyperlink_color,
        accent_text: if visuals.dark_mode {
            Color32::BLACK
        } else {
            Color32::WHITE
        },
        surface: visuals.widgets.inactive.bg_fill,
        hover: visuals.widgets.hovered.bg_fill,
        pressed: visuals.widgets.active.bg_fill,
    }
}
