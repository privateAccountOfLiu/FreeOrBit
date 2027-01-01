use super::{ScriptAction, ScriptTool, reference};
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, RichText, Vec2};
use freeorbit_core::ScriptResultValue;

impl ScriptTool {
    pub(crate) fn show(
        &mut self,
        context: &egui::Context,
        language: Language,
        preview_is_current: bool,
    ) -> Option<ScriptAction> {
        self.sync_preview_owner(preview_is_current);
        if !self.visible {
            return None;
        }
        let mut visible = self.visible;
        let mut run = false;
        let mut preview = false;
        let mut apply = None;
        let mut cancel = false;
        let mut navigate = None;
        let mut debug_action = None;
        let mut source_action = None;
        let paused = self
            .debug
            .as_ref()
            .is_some_and(|debug| debug.state.is_some());
        let footer_height = if paused {
            128.0
        } else if self.progress.is_some() {
            120.0
        } else {
            96.0
        };
        widgets::fixed_footer_dialog_window(
            context,
            localized(language, "FreeOrBit Script", "FreeOrBit 脚本"),
            &mut visible,
            Vec2::new(660.0, 660.0),
        )
        .id(egui::Id::new("script_workspace"))
        .show(context, |ui| {
            widgets::dialog_body_scroll(ui, "script_workspace_body", footer_height, |ui| {
                widgets::dialog_header(
                    ui,
                    localized(language, "Script workspace", "脚本工作区"),
                    localized(
                        language,
                        "Plan bounded edits on an immutable document snapshot.",
                        "在不可变文档快照上规划有界编辑。",
                    ),
                );
                widgets::info_banner(
                    ui,
                    localized(language, "Preview your changes", "预览脚本修改"),
                    localized(
                        language,
                        "Preview shows planned changes without editing the document. Apply preview commits them as one Undo step. Run executes and applies immediately.",
                        "预览展示修改计划；应用预览会作为一个撤销步骤提交。运行会执行脚本并立即应用修改。",
                    ),
                );
                ui.add_space(8.0);
                egui::CollapsingHeader::new(localized(language, "Command reference", "命令参考"))
                    .id_salt("script_command_reference")
                    .default_open(false)
                    .show(ui, |ui| reference::show(ui, language));
                source_action = self.show_sources(ui, language);
                self.show_debug_configuration(ui, language);
                ui.add_space(10.0);
                widgets::form_label(ui, localized(language, "Script", "脚本"));
                let mut source_output = (
                    widgets::text_area(&mut self.source)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(ui.available_width())
                        .desired_rows(7)
                        .code_editor()
                ).show(ui);
                self.jump_to_source(ui,&mut source_output);
                if source_output.response.changed() {
                    self.source_changed();
                    cancel = self.job.is_some();
                }
                self.show_failure(ui,language);
                if self.failure.is_none() {
                ui.add_space(10.0);
                widgets::form_label(ui, localized(language, "Output", "输出"));
                ui.add(
                    widgets::text_area(&mut self.output)
                        .font(egui::TextStyle::Monospace)
                        .desired_width(ui.available_width())
                        .desired_rows(3)
                        .interactive(false),
                );
                }
                if paused {
                    ui.add_space(8.0);
                    navigate = self.show_debug_pause(ui, language);
                }
                if let Some(pending) = &self.preview {
                    ui.add_space(8.0);
                    let edits_header = egui::CollapsingHeader::new(format!(
                        "{} ({})",
                        localized(language, "Planned overwrite ranges", "计划修改范围"),
                        pending.execution.planned_edits().len()
                    ))
                    .id_salt("script_preview_edits")
                    .default_open(true)
                    .show(ui, |ui| {
                        let edits = pending.execution.planned_edits();
                        if edits.is_empty() {
                            ui.label(localized(language, "This preview does not change any bytes.", "此次预览没有字节修改。"));
                        }
                        let row_height = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Body));
                        let list_height = ((row_height + ui.spacing().item_spacing.y) * edits.len() as f32
                            - ui.spacing().item_spacing.y).clamp(0.0, 160.0);
                        egui::ScrollArea::vertical()
                            .id_salt("script_preview_edit_rows")
                            // Keep the nested list's viewport stable even when it starts
                            // below the outer scroll area's visible bottom edge.
                            .min_scrolled_height(list_height)
                            .max_height(160.0)
                            .auto_shrink([false, true])
                            .show_rows(ui, row_height, edits.len(), |ui, rows| {
                                for index in rows {
                                    let (offset, bytes) = &edits[index];
                                    let value = bytes.iter().take(8).map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ");
                                    ui.horizontal(|ui| {
                                        if ui.small_button(localized(language, "Go", "跳转")).clicked() {
                                            navigate = Some(ScriptAction::Navigate {
                                                owner: pending.owner,
                                                range: freeorbit_core::ScriptResultRange { offset: *offset, size: bytes.len() as u64 },
                                            });
                                        }
                                        ui.add(egui::Label::new(RichText::new(format!("0x{offset:X} · {} {} · {value}{}", bytes.len(), localized(language, "bytes", "字节"), if bytes.len() > 8 { " …" } else { "" })).monospace()).truncate());
                                    });
                                }
                        });
                    });
                    if self.reveal_preview {
                        edits_header.header_response.scroll_to_me(Some(egui::Align::Min));
                        self.reveal_preview = false;
                    }
                }
                if !paused && super::value_view::count(&self.values, &self.variables) > 0 {
                    ui.add_space(8.0);
                    let title = if self.debug.is_some() { localized(language, "Observed variables", "当前观察变量") } else { localized(language, "Final variables", "最终变量") };
                    egui::CollapsingHeader::new(format!("{} ({})", title, super::value_view::count(&self.values, &self.variables)))
                        .id_salt("script_final_variables")
                        .default_open(self.debug.is_some())
                        .show(ui, |ui| {
                            super::value_view::show(ui, &self.values, &self.variables, "script_variable_rows", 120.0);
                        });
                }
                super::type_view::show(ui, &self.types, language);
                if !self.published.is_empty() {
                    ui.add_space(8.0);
                    let header = egui::CollapsingHeader::new(format!(
                        "{} ({})",
                        localized(language, "Published results", "已发布结果"),
                        self.published.len()
                    ))
                    .id_salt("script_published_results")
                    .default_open(true)
                    .show(ui, |ui| {
                        for (index, result) in self.published.iter().enumerate() {
                            if let ScriptResultValue::Value { value } = &result.value && matches!(value, freeorbit_core::ScriptValue::Array { .. } | freeorbit_core::ScriptValue::Record { .. }) {
                                ui.push_id(("published_composite", index), |ui| super::composite_view::show(ui, &result.name, value));
                                continue;
                            }
                            let name = if result.name.len() > 40 {
                                format!("{}…", &result.name[..40])
                            } else {
                                result.name.clone()
                            };
                            ui.horizontal(|ui| {
                                if let (Some(owner), Some(range)) =
                                    (self.published_owner, result.range)
                                    && ui.small_button(localized(language, "Go", "跳转")).clicked()
                                {
                                    navigate = Some(ScriptAction::Navigate { owner, range });
                                }
                                ui.add(
                                    egui::Label::new(format!(
                                        "{}: {}",
                                        name,
                                        published_value_preview(&result.value)
                                    ))
                                    .wrap(),
                                )
                                .on_hover_text(&result.name);
                            });
                        }
                    });
                    if self.reveal_results {
                        header.header_response.scroll_to_me(Some(egui::Align::Min));
                        self.reveal_results = false;
                    }
                }
                if let Some(action) = self.show_structure(ui, language) {
                    navigate = Some(action);
                }
            });
            widgets::action_bar(ui, |ui| {
                if self.debug.is_some() {
                    debug_action = self.show_debug_actions(ui, language);
                    return;
                }
                let owner = self.preview_owner();
                if ui.add_enabled(
                    owner.is_some(),
                    widgets::primary_action_button(ui, localized(language, "Apply preview", "应用预览")),
                ).clicked() {
                    apply = owner;
                }
                if ui.add_enabled(
                    self.job.is_none(),
                    widgets::secondary_action_button(ui, localized(language, "Preview", "预览")),
                ).clicked() {
                    preview = true;
                }
                if ui.add_enabled(self.job.is_none(), widgets::secondary_action_button(ui, localized(language, "Debug", "调试"))).clicked() {
                    debug_action = Some(ScriptAction::Debug);
                }
                if ui.add_enabled(
                    self.job.is_none(),
                    widgets::secondary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Run")),
                ).on_hover_text(localized(language, "Execute and apply changes as one Undo step.", "执行并作为一个撤销步骤应用修改。")).clicked() {
                    run = true;
                }
                if ui.add_enabled(
                    self.job.is_some(),
                    widgets::secondary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Cancel")),
                ).clicked() {
                    cancel = true;
                }
            });
            if let Some((completed, total)) = self.progress && !paused {
                if self.loading {
                    ui.label(localized(language, "Loading script sources…", "正在加载脚本源码…"));
                }
                ui.horizontal(|ui| {
                    ui.spinner();
                    let fraction = if total == 0 { 0.0 } else { completed as f32 / total as f32 };
                    ui.add(egui::ProgressBar::new(fraction.clamp(0.0, 1.0))
                        .desired_width(ui.available_width().min(240.0))
                        .text(format!("{completed}/{total}")));
                });
            }
            ui.add(egui::Label::new(
                RichText::new(crate::ui::i18n::text(ui.ctx(),
                    "64 KiB source · 1,000 statements · 1 MiB access · 64 KiB output"))
                    .small().color(theme::colors(context).text_secondary),
            ).wrap());
        });
        self.visible = visible;
        if (!visible || cancel) && self.debug.is_some() {
            Some(ScriptAction::Cancel)
        } else if debug_action.is_some() {
            debug_action
        } else if let Some(owner) = apply {
            Some(ScriptAction::ApplyPreview { owner })
        } else if preview {
            Some(ScriptAction::Preview)
        } else if run {
            Some(ScriptAction::Run)
        } else if cancel {
            Some(ScriptAction::Cancel)
        } else if source_action.is_some() {
            source_action
        } else {
            navigate
        }
    }
}

pub(super) fn published_value_preview(value: &ScriptResultValue) -> String {
    match value {
        ScriptResultValue::Value { value } => {
            format!("{} ({})", value.preview(120), value.type_name())
        }
        ScriptResultValue::Unsigned { value } => value.to_string(),
        ScriptResultValue::Scalar { dtype, value } => format!("{value} ({})", dtype.name()),
        ScriptResultValue::NamedScalar {
            type_name,
            value,
            member,
            ..
        } => {
            let label = member.as_deref().unwrap_or(type_name);
            format!("{value} ({label})")
        }
        ScriptResultValue::Text { value } => {
            let escaped = serde_json::to_string(value).expect("serializable text result");
            let preview = escaped.chars().take(120).collect::<String>();
            if escaped.chars().count() > 120 {
                format!("{preview}…")
            } else {
                preview
            }
        }
        ScriptResultValue::Bytes { hex } => {
            let preview = &hex[..hex.len().min(64)];
            if hex.len() > 64 {
                format!("{preview}… ({} bytes)", hex.len() / 2)
            } else {
                preview.to_owned()
            }
        }
    }
}
