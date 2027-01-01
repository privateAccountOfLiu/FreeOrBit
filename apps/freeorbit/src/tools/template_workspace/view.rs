use super::*;
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
};
use eframe::egui::{self, RichText, Vec2};
use freeorbit_core::TemplateDebugReason;

impl TemplateWorkspace {
    pub(crate) fn show(
        &mut self,
        context: &egui::Context,
        language: Language,
        current: bool,
    ) -> Option<TemplateWorkspaceAction> {
        if !self.visible {
            return None;
        }
        let mut open = true;
        let mut action = None;
        let response = widgets::fixed_footer_dialog_window(
            context, localized(language, "Template debugger", "模板调试器"),
            &mut open, Vec2::new(660.0, 580.0),
        )
        .id(egui::Id::new("template_debugger"))
        .show(context, |ui| {
            widgets::dialog_body_scroll(ui, "template_debug_body", 100.0, |ui| {
                widgets::dialog_header(
                    ui, localized(language, "Inspect a draft safely", "安全检查模板草稿"),
                    localized(language, "Read-only field stepping. Results return to the JSON editor; Apply remains a separate action.",
                        "按字段进行只读调试，结果返回 JSON 编辑器；应用仍是独立操作。"),
                );
                if !current {
                    ui.add(egui::Label::new(localized(language,
                        "Draft or document changed. Reopen Debug from the JSON editor.",
                        "草稿或文档已变化，请从 JSON 编辑器重新打开调试。")).wrap());
                }
                self.show_configuration(ui, language);
                if let Some(notice) = &self.message
                    && (!matches!(notice, WorkspaceNotice::Running) || self.state.is_none()) {
                    let message = match notice {
                        WorkspaceNotice::Running => localized(language, "Parsing draft in the background…", "正在后台解析草稿…"),
                        WorkspaceNotice::Finished => localized(language,
                            "Finished. Results are in the JSON editor; the active template is unchanged.",
                            "解析完成，结果已返回 JSON 编辑器；当前模板未变更。"),
                        WorkspaceNotice::Stopped => localized(language,
                            "Template execution stopped; no changes applied.", "模板解析已停止，未应用任何修改。"),
                        WorkspaceNotice::Error(error) => error,
                    };
                    ui.add(egui::Label::new(message).wrap());
                }
                action = self.show_pause(ui, language, current);
            });
            if let Some(footer_action) = self.show_actions(ui, language, current) { action = Some(footer_action); }
        });
        if self.reveal
            && let Some(response) = response
        {
            context.move_to_top(response.response.layer_id);
            self.reveal = false;
        }
        if !open {
            self.visible = false;
            if self.running() {
                action = Some(TemplateWorkspaceAction::Stop);
            }
        }
        action
    }

    fn show_configuration(&mut self, ui: &mut egui::Ui, language: Language) {
        let running = self.running();
        egui::CollapsingHeader::new(localized(language, "Breakpoints", "断点设置"))
            .default_open(self.state.is_none()).show(ui, |ui| {
                let width = ui.available_width();
                ui.add_enabled(!running, widgets::text_area(&mut self.breakpoints)
                    .desired_rows(2).desired_width(width).hint_text("records[*].code, header.version"));
                ui.add_enabled_ui(!running, |ui| {
                    widgets::checkbox(ui, &mut self.pause_on_entry, localized(language, "Pause at entry", "开始时暂停"));
                });
                ui.add(egui::Label::new(localized(language,
                    "Up to 64 exact paths or [*] repeat indices. Skipped branches do not stop. Preview cap: 256 fields / 256 KiB.",
                    "最多 64 个精确字段路径，可用 [*] 匹配重复索引。未激活分支不会暂停。草稿上限：256 个字段 / 256 KiB。")).wrap());
            });
    }

    fn show_pause(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        current: bool,
    ) -> Option<TemplateWorkspaceAction> {
        let state = self.state.as_ref()?;
        let mut action = None;
        let reason = match state.reason {
            TemplateDebugReason::Entry => localized(language, "Entry", "开始"),
            TemplateDebugReason::Step => localized(language, "Step", "单步"),
            TemplateDebugReason::Breakpoint => localized(language, "Breakpoint", "断点"),
            TemplateDebugReason::Pause => localized(language, "Pause", "暂停"),
        };
        widgets::card(ui, |ui| {
            widgets::section_header(
                ui,
                &format!(
                    "{} · {reason}",
                    localized(language, "Paused before field", "在字段前暂停")
                ),
            );
            ui.add(
                egui::Label::new(
                    RichText::new(format!("→ {} · {}", state.path, state.kind)).monospace(),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(format!(
                    "{} · 0x{:X} · {} {} · {} {} · {} B {}",
                    state.name,
                    state.offset,
                    localized(language, "depth", "深度"),
                    state.depth,
                    localized(language, "nodes", "节点"),
                    state.visited_nodes,
                    state.bytes_read,
                    localized(language, "read", "已读取")
                ))
                .wrap(),
            );
            if ui
                .add_enabled(
                    current,
                    widgets::button(localized(language, "Go to field", "定位字段")),
                )
                .clicked()
            {
                action = Some(TemplateWorkspaceAction::Navigate {
                    offset: state.offset,
                    size: 0,
                });
            }
        });
        widgets::form_label(ui, localized(language, "Watch expression", "观察表达式"));
        ui.add(
            widgets::text_input(&mut self.watch)
                .desired_width(ui.available_width())
                .hint_text("$offset + $value"),
        );
        ui.add(egui::Label::new("$offset · $base · $depth · $nodes · $read · $value").wrap());
        if !self.watch.trim().is_empty() {
            let value = match state.evaluate_watch(self.watch.trim()) {
                Ok(value) => format!("{value} / 0x{value:X}"),
                Err(error) => error.to_string(),
            };
            ui.add(egui::Label::new(value).wrap());
        }
        egui::CollapsingHeader::new(localized(
            language,
            "Recent completed fields",
            "最近完成的字段",
        ))
        .default_open(true)
        .show(ui, |ui| {
            for field in state.observed.iter().rev() {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{} = {}{}",
                            field.path,
                            field.value,
                            if field.value_truncated { "…" } else { "" }
                        ))
                        .monospace(),
                    )
                    .wrap(),
                );
                if ui
                    .add_enabled(
                        current && field.size > 0,
                        widgets::button(&format!("0x{:X} · {} B", field.offset, field.size)),
                    )
                    .clicked()
                {
                    action = Some(TemplateWorkspaceAction::Navigate {
                        offset: field.offset,
                        size: field.size,
                    });
                }
            }
        });
        for diagnostic in &state.diagnostics {
            ui.add(egui::Label::new(format!("{}: {}", diagnostic.path, diagnostic.message)).wrap());
        }
        action
    }

    fn show_actions(
        &self,
        ui: &mut egui::Ui,
        language: Language,
        current: bool,
    ) -> Option<TemplateWorkspaceAction> {
        let mut action = None;
        widgets::action_bar(ui, |ui| {
            if !self.running() {
                if ui
                    .add_enabled(
                        current,
                        widgets::primary_action_button(
                            ui,
                            localized(language, "Start debug", "开始调试"),
                        ),
                    )
                    .clicked()
                {
                    action = Some(TemplateWorkspaceAction::Start);
                }
            } else if self.debug_paused() {
                for (command, en, zh) in [
                    (TemplateDebugCommand::StepInto, "Into", "进入"),
                    (TemplateDebugCommand::StepOver, "Over", "跨过"),
                    (TemplateDebugCommand::StepOut, "Out", "跳出"),
                    (TemplateDebugCommand::Continue, "Continue", "继续"),
                ] {
                    if ui
                        .add(widgets::button(localized(language, en, zh)))
                        .clicked()
                    {
                        action = Some(TemplateWorkspaceAction::Resume(command));
                    }
                }
            } else {
                let requested = self
                    .run
                    .as_ref()
                    .and_then(|run| run.transport.as_ref())
                    .is_some_and(|client| client.pause_requested());
                if ui
                    .add_enabled(
                        !requested,
                        widgets::button(localized(language, "Pause", "暂停")),
                    )
                    .clicked()
                {
                    action = Some(TemplateWorkspaceAction::Pause);
                }
            }
            if self.running()
                && ui
                    .add(widgets::button(localized(language, "Stop", "停止")))
                    .clicked()
            {
                action = Some(TemplateWorkspaceAction::Stop);
            }
        });
        action
    }
}
