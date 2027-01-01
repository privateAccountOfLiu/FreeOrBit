use super::{ScriptAction, ScriptTool, stack_view};
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
};
use eframe::egui::{self, RichText};
use freeorbit_core::{ScriptDebugReason, ScriptResultRange};

impl ScriptTool {
    pub(super) fn show_debug_configuration(&mut self, ui: &mut egui::Ui, language: Language) {
        egui::CollapsingHeader::new(localized(language, "Debugger settings", "调试设置"))
            .id_salt("script_debug_settings")
            .show(ui, |ui| {
                widgets::form_label(ui, localized(language, "Breakpoint lines", "断点行号"));
                let width = ui.available_width();
                ui.add_enabled(self.job.is_none(), widgets::text_input(&mut self.breakpoint_source)
                    .desired_width(width).hint_text("5, lib/record.fobscript:12"));
                ui.add_enabled_ui(self.job.is_none(), |ui| {
                    widgets::checkbox(ui, &mut self.debug_pause_on_entry, localized(language,
                        "Pause before the first statement", "在首条语句前暂停"));
                });
                ui.add(egui::Label::new(localized(language,
                    "Up to 64 comma-separated lines or library.fobscript:line locations. Blank/comment/declaration lines cannot hold breakpoints; Into, Over and Out still honor breakpoints.",
                    "最多 64 个断点，用逗号分隔；脚本库使用 文件.fobscript:行号。空行、注释及声明不能设置断点；进入、跨过和跳出仍会停在断点处。"
                )).wrap());
            });
    }

    pub(super) fn show_debug_pause(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
    ) -> Option<ScriptAction> {
        let debug = self.debug.as_ref()?;
        let state = debug.state.as_ref()?;
        let mut action = None;
        let reason = match state.reason {
            ScriptDebugReason::Entry => localized(language, "Entry", "开始"),
            ScriptDebugReason::Step => localized(language, "Step", "单步"),
            ScriptDebugReason::Breakpoint => localized(language, "Breakpoint", "断点"),
            ScriptDebugReason::Pause => localized(language, "Pause", "暂停"),
        };
        let response = widgets::card(ui, |ui| {
            widgets::section_header(
                ui,
                &format!(
                    "{} · {}:{} · {reason}",
                    localized(language, "Debugger paused", "调试已暂停"),
                    state.source.as_deref().unwrap_or("<main>"),
                    state.line
                ),
            );
            let colors = crate::ui::theme::colors(ui.ctx());
            let namespace = self
                .watch_frame
                .and_then(|index| state.frames.get(index))
                .map_or(state.namespace.as_str(), |frame| frame.namespace.as_str());
            if !namespace.is_empty() || !state.namespace.is_empty() {
                ui.add(
                    egui::Label::new(format!(
                        "{}: {}",
                        localized(language, "Watch namespace", "观察命名空间"),
                        if namespace.is_empty() {
                            localized(language, "<root>", "<根>")
                        } else {
                            namespace
                        }
                    ))
                    .wrap(),
                );
            }
            ui.add(
                egui::Label::new(
                    RichText::new(format!("→ {:>4}: {}", state.line, state.statement))
                        .monospace()
                        .color(colors.accent),
                )
                .wrap(),
            );
            let selected_source = self
                .watch_frame
                .and_then(|index| state.frames.get(index))
                .map_or(state.source.as_deref(), |frame| frame.source.as_deref());
            if selected_source.is_some() {
                super::source_view::show_debug_source(ui, state, self.watch_frame, language);
            } else {
                egui::CollapsingHeader::new(localized(language, "Source context", "源码上下文"))
                    .id_salt("script_debug_source_context")
                    .show(ui, |ui| {
                        let selected_line = self
                            .watch_frame
                            .and_then(|index| state.frames.get(index))
                            .map_or(state.line, |frame| frame.line);
                        for (index, line) in self
                            .source
                            .lines()
                            .enumerate()
                            .skip(selected_line.saturating_sub(3))
                            .take(5)
                        {
                            let current = index + 1 == selected_line;
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} {:>4}: {line}",
                                        if current { "→" } else { " " },
                                        index + 1
                                    ))
                                    .monospace()
                                    .color(if current {
                                        colors.accent
                                    } else {
                                        colors.text_secondary
                                    }),
                                )
                                .wrap(),
                            );
                        }
                    });
            }
            ui.add(
                egui::Label::new(format!(
                    "{}: 0x{:X} · {}: {} · {}: {} · {}: {}",
                    localized(language, "Cursor", "光标"),
                    state.cursor,
                    localized(language, "Visited statements", "已遍历语句"),
                    state.statements,
                    localized(language, "Accessed bytes", "已访问字节"),
                    state.bytes_accessed,
                    localized(language, "Planned bytes", "计划字节"),
                    state.bytes_planned,
                ))
                .wrap(),
            );
            if !state.branch_active {
                ui.add(
                    egui::Label::new(localized(
                        language,
                        "Inactive branch: ordinary commands on this path are skipped.",
                        "当前分支未激活：此路径上的普通命令会跳过。",
                    ))
                    .wrap(),
                );
            }
            if ui
                .small_button(localized(language, "Go to debug cursor", "转到调试光标"))
                .clicked()
            {
                action = Some(ScriptAction::Navigate {
                    owner: debug.owner,
                    range: ScriptResultRange {
                        offset: state.cursor,
                        size: 0,
                    },
                });
            }
            stack_view::show(ui, state, &mut self.watch_frame, language);
            egui::CollapsingHeader::new(localized(language, "Watch expression", "表达式观察"))
                .id_salt("script_debug_watch")
                .default_open(!self.watch_expression.is_empty())
                .show(ui, |ui| {
                    let width = ui.available_width();
                    ui.add(
                        widgets::text_input(&mut self.watch_expression)
                            .desired_width(width)
                            .char_limit(1024)
                            .hint_text("$count * 4"),
                    );
                    if !self.watch_expression.trim().is_empty() {
                        let value = match self.watch_frame {
                            Some(frame) => {
                                state.evaluate_frame_value_watch(frame, &self.watch_expression)
                            }
                            None => state.evaluate_value_watch(&self.watch_expression),
                        };
                        match value {
                            Ok(value) => {
                                ui.add(egui::Label::new(RichText::new(format!("= {} ({})", value.preview(120), value.type_name())).monospace()).wrap());
                            }
                            Err(error) => {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(error.to_string()).color(colors.error),
                                    )
                                    .wrap(),
                                );
                            }
                        }
                    }
                    ui.add(
                        egui::Label::new(localized(
                            language,
                            "Read-only typed expressions over locals and enum constants; no document reads or writes.",
                            "只读观察表达式：计算所选栈帧的局部变量与枚举常量，不读取或修改文档。",
                        ))
                        .wrap(),
                    );
                });
        });
        if self.reveal_debug {
            response.response.scroll_to_me(Some(egui::Align::Min));
            self.reveal_debug = false;
        }
        action
    }

    /// This is called within the shared right-to-left footer layout.
    pub(super) fn show_debug_actions(
        &self,
        ui: &mut egui::Ui,
        language: Language,
    ) -> Option<ScriptAction> {
        let debug = self.debug.as_ref()?;
        let mut action = None;
        if ui
            .add(widgets::secondary_action_button(
                ui,
                localized(language, "Stop", "停止"),
            ))
            .clicked()
        {
            action = Some(ScriptAction::Cancel);
        }
        if debug.state.is_some() {
            if ui
                .add(widgets::primary_action_button(
                    ui,
                    localized(language, "Continue", "继续"),
                ))
                .clicked()
            {
                action = Some(ScriptAction::Continue);
            }
            if ui
                .add(widgets::secondary_action_button(
                    ui,
                    localized(language, "Out", "跳出"),
                ))
                .on_hover_text(localized(
                    language,
                    "Run until the current function returns (breakpoints still apply).",
                    "运行到当前函数返回，仍响应断点。",
                ))
                .clicked()
            {
                action = Some(ScriptAction::StepOut);
            }
            if ui
                .add(widgets::secondary_action_button(
                    ui,
                    localized(language, "Over", "跨过"),
                ))
                .on_hover_text(localized(
                    language,
                    "Step without entering a called function (breakpoints still apply).",
                    "跨过函数调用，仍响应断点。",
                ))
                .clicked()
            {
                action = Some(ScriptAction::StepOver);
            }
            if ui
                .add(widgets::secondary_action_button(
                    ui,
                    localized(language, "Into", "进入"),
                ))
                .clicked()
            {
                action = Some(ScriptAction::Step);
            }
        } else if ui
            .add_enabled(
                !debug.pause_requested(),
                widgets::secondary_action_button(ui, localized(language, "Pause", "暂停")),
            )
            .clicked()
        {
            action = Some(ScriptAction::Pause);
        }
        action
    }
}
