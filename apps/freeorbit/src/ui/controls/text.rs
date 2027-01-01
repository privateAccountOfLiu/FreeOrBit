use eframe::egui::{self, Color32, FontId};

/// Shared single-line input styling for forms, toolbars, and floating panels.
/// Match the 32 px controls beside the input while preserving the caller's
/// width, font, input handling and native text-edit accessibility.
pub fn text_input<'a>(text: &'a mut String) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(text)
        .margin(egui::Margin::symmetric(10, 8))
        .vertical_align(egui::Align::Center)
}

/// Keep the magnifier and hint inside the same focusable text field.
pub fn search_input(
    ui: &mut egui::Ui,
    text: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    let field = ui.add(
        text_input(text)
            .hint_text(hint)
            .margin(egui::Margin {
                left: 30,
                right: 7,
                top: 8,
                bottom: 8,
            })
            .desired_width(width),
    );
    super::paint_icon(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(field.rect.left() + 15., field.rect.center().y),
            egui::Vec2::splat(16.),
        ),
        super::Icon::Search,
        crate::ui::theme::colors(ui.ctx()).text_secondary,
    );
    field
}

pub fn text_area<'a>(text: &'a mut String) -> egui::TextEdit<'a> {
    egui::TextEdit::multiline(text).margin(egui::Margin::symmetric(10, 10))
}

pub fn elide_to_width(
    ui: &egui::Ui,
    text: &str,
    maximum_width: f32,
    font: FontId,
    color: Color32,
) -> String {
    let fits = |candidate: &str| {
        ui.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(candidate.to_owned(), font.clone(), color)
                .size()
                .x
                <= maximum_width
        })
    };
    if fits(text) {
        return text.to_owned();
    }
    let characters = text.chars().collect::<Vec<_>>();
    let mut low = 0;
    let mut high = characters.len();
    while low < high {
        let middle = (low + high).div_ceil(2);
        let candidate = format!("{}…", characters[..middle].iter().collect::<String>());
        if fits(&candidate) {
            low = middle;
        } else {
            high = middle - 1;
        }
    }
    format!("{}…", characters[..low].iter().collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_elided_without_exceeding_the_requested_width() {
        egui::__run_test_ui(|ui| {
            let font = egui::FontId::proportional(14.0);
            let text = elide_to_width(
                ui,
                "89EB5398F616625434CB7B50F7621C43.jpg",
                -1.0,
                font.clone(),
                Color32::WHITE,
            );
            assert!(text.ends_with('…'));
            assert_ne!(text, "89EB5398F616625434CB7B50F7621C43.jpg");
        });
    }
}
