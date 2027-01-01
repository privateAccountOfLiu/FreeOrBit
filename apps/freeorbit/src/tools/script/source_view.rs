use super::{ScriptAction, ScriptTool};
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
};
use eframe::egui::{self, RichText};

impl ScriptTool {
    pub(super) fn show_sources(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
    ) -> Option<ScriptAction> {
        let mut action = None;
        let anchor = ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.job.is_none(),
                    egui::Button::new(localized(language, "Open script…", "打开脚本…")),
                )
                .clicked()
            {
                action = Some(ScriptAction::LoadScript);
            }
            if ui
                .add_enabled(
                    self.job.is_none() && self.source_path.is_some(),
                    egui::Button::new(localized(language, "Reload libraries", "重新加载脚本库")),
                )
                .clicked()
            {
                action = Some(ScriptAction::ReloadLibraries);
            }
        });
        if let Some(path) = &self.source_path {
            ui.add(egui::Label::new(path.display().to_string()).wrap());
        }
        if !self.modules.is_empty() {
            if self.reveal_source {
                let id = ui.make_persistent_id("script_library_sources");
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    id,
                    true,
                );
                state.set_open(true);
                state.store(ui.ctx());
            }
            widgets::wrapped_disclosure(
                ui,
                "script_library_sources",
                format!(
                    "{} ({})",
                    localized(language, "Library sources", "脚本库源码"),
                    self.modules.len()
                ),
                false,
                |ui| {
                    ui.add(egui::Label::new(localized(language, "Immutable UTF-8 snapshots. Reload after changing files; imports never run top-level operations.", "源码为不可变 UTF-8 快照。修改文件后请重新加载；导入不会执行顶层操作。")).wrap());
                    egui::ScrollArea::vertical()
                        .id_salt("script_library_source_rows")
                        .max_height(180.0)
                        .min_scrolled_height(180.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (path, source) in &self.modules {
                                widgets::wrapped_disclosure(
                                    ui,
                                    ("library_source", path),
                                    path,
                                    false,
                                    |ui| {
                                        let mut text = source.as_str();
                                        ui.add(
                                            egui::TextEdit::multiline(&mut text)
                                                .font(egui::TextStyle::Monospace)
                                                .desired_width(ui.available_width())
                                                .desired_rows(5)
                                                .interactive(false),
                                        );
                                    },
                                );
                            }
                        });
                },
            );
        }
        if self.reveal_source {
            anchor.response.scroll_to_me(Some(egui::Align::Min));
            self.reveal_source = false;
        }
        action
    }
}

pub(super) fn show_debug_source(
    ui: &mut egui::Ui,
    state: &freeorbit_core::ScriptDebugState,
    frame: Option<usize>,
    language: Language,
) {
    let (source, line) = frame
        .and_then(|index| state.frames.get(index))
        .map_or((state.source.as_deref(), state.line), |frame| {
            (frame.source.as_deref(), frame.line)
        });
    let Some(path) = source else {
        return;
    };
    let Some(text) = state.sources.get(path) else {
        return;
    };
    widgets::wrapped_disclosure(
        ui,
        "script_debug_library_source",
        format!(
            "{} · {path}:{line}",
            localized(language, "Library source", "库内源码")
        ),
        true,
        |ui| {
            // Show bounded context, with original line numbers even when text wraps.
            for (index, source_line) in text
                .lines()
                .enumerate()
                .skip(line.saturating_sub(4))
                .take(7)
            {
                let number = index + 1;
                let text = RichText::new(format!(
                    "{} {number:>4}  {source_line}",
                    if number == line { "→" } else { " " }
                ))
                .monospace();
                ui.add(egui::Label::new(if number == line { text.strong() } else { text }).wrap());
            }
        },
    );
}
