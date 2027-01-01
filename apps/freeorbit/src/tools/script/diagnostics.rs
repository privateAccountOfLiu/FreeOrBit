//! The desktop keeps typed failures and original-source navigation separately.
use super::ScriptTool;
use crate::ui::{
    i18n::{Language, localized},
    theme,
};
use eframe::egui;
use freeorbit_core::{ScriptDiagnostic, ScriptDocumentBinding, ScriptError, ScriptExecution};
pub(super) struct ScriptFailure {
    pub binding: ScriptDocumentBinding,
    pub diagnostic: ScriptDiagnostic,
}
pub(super) type TaskResult = Result<ScriptExecution, ScriptFailure>;
pub(super) fn task_result(
    binding: ScriptDocumentBinding,
    result: Result<ScriptExecution, ScriptError>,
) -> Result<TaskResult, String> {
    Ok(result.map_err(|error| ScriptFailure {
        binding,
        diagnostic: error.diagnostic(),
    }))
}
pub(super) fn line_range(source: &str, line: usize) -> Option<std::ops::Range<usize>> {
    let mut first = 0;
    for (index, text) in source.split_inclusive('\n').enumerate() {
        if index + 1 == line {
            return Some(first..first + text.trim_end_matches(['\r', '\n']).chars().count());
        }
        first += text.chars().count();
    }
    None
}
impl ScriptTool {
    pub(super) fn show_failure(&mut self, ui: &mut egui::Ui, language: Language) {
        let Some(failure) = &self.failure else {
            return;
        };
        let source = failure
            .source
            .as_deref()
            .and_then(|name| self.modules.get(name).map(String::as_str))
            .or_else(|| failure.source.is_none().then_some(self.source.as_str()));
        let response = egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.colored_label(
                theme::colors(ui.ctx()).error,
                localized(
                    language,
                    "Script failed — no changes applied",
                    "脚本失败，未应用任何修改",
                ),
            );
            ui.add(egui::Label::new(&failure.message).wrap());
            if ui
                .small_button(localized(language, "Copy error", "复制错误"))
                .clicked()
            {
                ui.ctx().copy_text(failure.message.clone());
            }
            if let Some(line) = failure.line {
                let owner = failure.source.as_deref().unwrap_or(localized(
                    language,
                    "Main script",
                    "主脚本",
                ));
                let location = format!("{owner}:{line}");
                ui.horizontal_wrapped(|ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&location).monospace()).wrap());
                    if ui
                        .small_button(localized(language, "Copy location", "复制位置"))
                        .clicked()
                    {
                        ui.ctx().copy_text(location);
                    }
                    if failure.source.is_none()
                        && ui
                            .small_button(localized(language, "Go to line", "定位行"))
                            .clicked()
                    {
                        self.source_jump = Some(line);
                        ui.ctx().request_repaint();
                    }
                });
                if let Some(source) = source {
                    egui::ScrollArea::vertical()
                        .id_salt("script_failure_context")
                        .max_height(160.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (i, text) in source
                                .lines()
                                .enumerate()
                                .skip(line.saturating_sub(4))
                                .take(7)
                            {
                                let number = i + 1;
                                let text = text.chars().take(240).collect::<String>();
                                let value = egui::RichText::new(format!(
                                    "{} {number:>4}  {text}",
                                    if number == line { "→" } else { " " }
                                ))
                                .monospace();
                                ui.add(
                                    egui::Label::new(if number == line {
                                        value.color(theme::colors(ui.ctx()).error).strong()
                                    } else {
                                        value
                                    })
                                    .wrap(),
                                );
                            }
                        });
                }
            }
        });
        if self.reveal_failure {
            response.response.scroll_to_me(Some(egui::Align::Min));
            self.reveal_failure = false;
        }
    }
    pub(super) fn jump_to_source(
        &mut self,
        ui: &egui::Ui,
        output: &mut egui::text_edit::TextEditOutput,
    ) {
        let Some(range) = self
            .source_jump
            .take()
            .and_then(|line| line_range(&self.source, line))
        else {
            return;
        };
        output
            .state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(range.start),
                egui::text::CCursor::new(range.end),
            )));
        output.state.clone().store(ui.ctx(), output.response.id);
        output.response.request_focus();
        output.response.scroll_to_me(Some(egui::Align::Min));
    }
}
