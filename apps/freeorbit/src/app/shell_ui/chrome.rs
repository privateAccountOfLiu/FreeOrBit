use crate::app::FreeOrBitApp;
use crate::ui::{
    dock,
    navigation::{ToolbarAction, ToolbarCapabilities},
    theme,
};
use eframe::egui::{self, Stroke};

impl FreeOrBitApp {
    pub(in crate::app) fn top_bar(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        let context = &context;
        let colors = theme::colors(context);
        let language = self.preferences.language;
        egui::Panel::top("command_bar")
            .frame(
                egui::Frame::new()
                    .fill(colors.layer)
                    .inner_margin(egui::Margin::symmetric(9, 2))
                    .stroke(Stroke::new(1.0_f32, colors.border)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                ui.spacing_mut().interact_size.y = 28.0;
                let menu_capabilities = {
                    let current = self.current();
                    crate::ui::app_menu::MenuCapabilities {
                        export_only: current.export_only(),
                        can_undo: current.document.can_undo(),
                        can_redo: current.document.can_redo(),
                        has_bytes: current.selection_or_cursor().is_some(),
                        can_resize: current.can_resize(),
                        document_empty: current.document.is_empty(),
                        has_snapshot_origin: current.snapshot_origin.is_some(),
                        can_review_process_write: current.process_source.is_some()
                            && current.document.is_dirty()
                            && !self.source_tools.write_back.process_busy(),
                        can_review_device_write: self.is_administrator
                            && current.raw_device_source.is_some()
                            && current.document.is_dirty()
                            && !self.source_tools.write_back.device_busy(),
                        open_with_registered: self.windows_integration.open_with_registered(),
                        is_administrator: self.is_administrator,
                        debug_privilege_enabled: self.debug_privilege_enabled,
                        is_process: current.process_source.is_some(),
                        is_raw_device: current.raw_device_source.is_some(),
                        visible_panels: dock::DockTab::ALL
                            .iter()
                            .copied()
                            .filter(|tab| self.panels.contains(*tab))
                            .collect(),
                    }
                };
                let menu_preferences = crate::ui::app_menu::MenuPreferences {
                    theme: self.preferences.theme,
                    scale_percent: self.preferences.scale_percent,
                    density: self.preferences.density,
                    row_width: self.preferences.row_width,
                    byte_order: self.preferences.byte_order,
                    workspace: self.preferences.workspace_layout,
                    language: self.preferences.language,
                };
                let menu_actions = crate::ui::app_menu::show(
                    ui,
                    language,
                    self.recents.files(),
                    &menu_capabilities,
                    menu_preferences,
                );
                for action in menu_actions {
                    self.execute_menu_action(context, action);
                }
                rail_divider(ui, colors.border);
                let toolbar_capabilities = ToolbarCapabilities {
                    export_only: self.current().export_only(),
                    can_undo: self.current().document.can_undo(),
                    can_redo: self.current().document.can_redo(),
                    has_search_results: !self.current().search_results.is_empty(),
                    search_result_count: self.current().search_results.len(),
                    active_search_result: self.current().active_result,
                };
                if let Some(action) = crate::ui::navigation::toolbar(
                    ui,
                    language,
                    &mut self.navigation,
                    toolbar_capabilities,
                ) {
                    match action {
                        ToolbarAction::Command(command) => {
                            self.execute_command(context, command);
                        }
                        ToolbarAction::GoTo => self.goto(),
                        ToolbarAction::Search => self.search(),
                        ToolbarAction::OpenCommandPalette => self.open_command_palette(),
                    }
                }
                rail_divider(ui, colors.border);
                self.workspace_bar(ui);
            });
    }

    pub(in crate::app) fn status_bar(&mut self, ui: &mut egui::Ui) {
        let action = crate::ui::status_bar::show(
            ui,
            self.current(),
            crate::ui::status_bar::StatusOptions {
                language: self.preferences.language,
                byte_order: self.preferences.byte_order,
                administrator: self.is_administrator,
                debug_privilege_enabled: self.debug_privilege_enabled,
            },
        );
        if action.toggle_insert {
            let tab = self.current_mut();
            if tab.can_resize() {
                tab.view.insert_mode = !tab.view.insert_mode;
            }
        }
        if action.focus_goto {
            self.navigation.request_goto_focus();
        }
        if action.toggle_byte_order {
            self.preferences.byte_order = match self.preferences.byte_order {
                crate::persistence::ByteOrderPreference::Little => {
                    crate::persistence::ByteOrderPreference::Big
                }
                crate::persistence::ByteOrderPreference::Big => {
                    crate::persistence::ByteOrderPreference::Little
                }
            };
            self.persistence_coordinator.mark_settings();
        }
        if action.open_convert {
            self.open_conversion();
        }
    }

    pub(in crate::app) fn notification_bar(&mut self, ui: &mut egui::Ui) {
        let language = self.preferences.language;
        let preview = self
            .preview_activity
            .filter(|_| self.jobs.active_count() == 0 && self.ui_screenshot.is_some());
        let mut activity = crate::ui::notifications::TaskActivity::new(
            self.jobs.active_count() + usize::from(preview.is_some()),
            usize::from(self.analysis_tools.script.debug_paused())
                + usize::from(self.analysis_tools.template_workspace.debug_paused()),
        );
        if let Some(job) = self.jobs.single_activity().or(preview) {
            activity = activity.with_job(job_label(language, job.kind), job.progress);
        }
        let action = crate::ui::notifications::show(ui, language, self.error.as_deref(), activity);
        if action.dismiss_error {
            self.error = None;
        }
        if action.cancel_all_jobs {
            self.jobs.cancel_all();
        }
    }
}

fn job_label(language: crate::ui::i18n::Language, kind: freeorbit_core::JobKind) -> &'static str {
    use freeorbit_core::JobKind;
    let (en, zh) = match kind {
        JobKind::Search => ("Search", "搜索"),
        JobKind::Digest => ("Checksum", "校验计算"),
        JobKind::Strings => ("Extract strings", "提取字符串"),
        JobKind::StaticAnalysis => ("Static analysis", "静态分析"),
        JobKind::Orf => ("ORF scan", "ORF 扫描"),
        JobKind::Compare => ("Compare files", "文件比较"),
        JobKind::Structure => ("Parse structure", "解析结构"),
        JobKind::Disassembly => ("Disassembly", "反汇编"),
        JobKind::Script => ("Script", "脚本"),
        JobKind::Save => ("Save", "保存"),
        JobKind::Export => ("Export", "导出"),
        JobKind::Other => ("Background task", "后台任务"),
    };
    crate::ui::i18n::localized(language, en, zh)
}

fn rail_divider(ui: &egui::Ui, color: egui::Color32) {
    ui.painter().hline(
        ui.clip_rect().x_range(),
        ui.cursor().top() - 1.,
        Stroke::new(1., color),
    );
}
