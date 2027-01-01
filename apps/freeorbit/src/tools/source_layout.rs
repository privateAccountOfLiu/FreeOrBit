use eframe::egui::{self, FontId};
pub(super) fn padded_text_width(ui: &mut egui::Ui, text: &str, font: &FontId) -> f32 {
    ui.fonts_mut(|fonts| {
        fonts
            .layout(
                text.to_owned(),
                font.clone(),
                egui::Color32::BLACK,
                f32::INFINITY,
            )
            .size()
            .x
    }) + 24.0
}
