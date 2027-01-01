//! Presentation-only call-stack selection. Selecting a frame never resumes the
//! worker or reads document bytes; it only selects an observed local scope.
use crate::ui::i18n::{Language, localized};
use eframe::egui::{self, RichText};
use freeorbit_core::ScriptDebugState;

pub(super) fn show(
    ui: &mut egui::Ui,
    state: &ScriptDebugState,
    selected: &mut Option<usize>,
    language: Language,
) {
    let active = state.frames.len().checked_sub(1);
    if selected.is_some_and(|index| index >= state.frames.len()) {
        *selected = None;
    }
    egui::CollapsingHeader::new(format!(
        "{} ({})",
        localized(language, "Call stack", "调用栈"),
        state.frames.len()
    ))
    .id_salt("script_debug_stack")
    .default_open(true)
    .show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("script_stack_rows")
            .max_height(120.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (index, frame) in state.frames.iter().enumerate().rev() {
                    let label = format!(
                        "{} {} · {}:{}",
                        if Some(index) == active { "→" } else { " " },
                        frame.name,
                        frame.source.as_deref().unwrap_or("<main>"),
                        frame.line
                    );
                    if ui
                        .add(
                            egui::Button::selectable(
                                selected.or(active) == Some(index),
                                RichText::new(label).monospace(),
                            )
                            .wrap(),
                        )
                        .clicked()
                    {
                        *selected = if Some(index) == active {
                            None
                        } else {
                            Some(index)
                        };
                    }
                }
            });
        let frame = selected
            .or(active)
            .and_then(|index| state.frames.get(index));
        let locals = frame.map_or(&state.variables, |frame| &frame.variables);
        let values = frame.map_or(&state.values, |frame| &frame.values);
        let name = frame.map_or("<main>", |frame| frame.name.as_str());
        ui.add(
            egui::Label::new(format!(
                "{} · {name} ({})",
                localized(language, "Locals", "局部变量"),
                super::value_view::count(values, locals)
            ))
            .wrap(),
        );
        super::value_view::show(ui, values, locals, "script_frame_locals", 100.0);
    });
}
