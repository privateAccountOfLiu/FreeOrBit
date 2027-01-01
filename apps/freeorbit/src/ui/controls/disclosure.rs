//! Width-bounded disclosure headers for dynamic, potentially unbroken names.
use eframe::egui::{self, collapsing_header::CollapsingState};

/// Native CollapsingHeader explicitly uses Extend wrapping, even when its
/// parent requests Wrap. Keep that behavior out of narrow dialogs and panels.
pub fn wrapped_disclosure<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    title: impl Into<egui::WidgetText>,
    default_open: bool,
    add_body: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<R>> {
    let id = ui.make_persistent_id(id_salt);
    let state = CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    let mut clicked = false;
    let mut header = state.show_header(ui, |ui| {
        let response = ui.add(
            egui::Label::new(title)
                .wrap()
                .halign(egui::Align::Min)
                .sense(egui::Sense::click()),
        );
        clicked = response.clicked();
        response
    });
    if clicked {
        header.toggle();
    }
    header.body(add_body).2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disclosure_wraps_unbroken_titles_instead_of_widening_its_parent() {
        egui::__run_test_ui(|ui| {
            let panel = ui.allocate_ui_with_layout(
                egui::vec2(200.0, 120.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(200.0);
                    wrapped_disclosure(
                        ui,
                        "bounded_disclosure",
                        "unbroken_identifier_".repeat(20),
                        true,
                        |ui| {
                            ui.label("Body");
                        },
                    );
                },
            );
            assert!(
                panel.response.rect.width() <= 200.1,
                "{:?}",
                panel.response.rect
            );
        });
    }
}
