use crate::app::FreeOrBitApp;
use crate::ui::{i18n::Language, theme};
use eframe::egui::{self, RichText, Stroke};
use std::path::PathBuf;

impl eframe::App for FreeOrBitApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = ui.ctx().clone();
        let context = &context;
        crate::ui::i18n::set_language(context, self.preferences.language);
        crate::ui::brand::sync_window_icon(context);
        self.update_ui_screenshot(context);
        let dropped: Vec<PathBuf> = ui.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() && !self.session_dialogs.is_pending() {
            self.open_paths(dropped);
        }
        if let Some(frames) = &mut self.smoke_test_frames {
            *frames = frames.saturating_add(1);
            if *frames >= 3 {
                context.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            context.request_repaint();
        }
        self.poll_jobs(context);
        let close_requested = context.input(|input| input.viewport().close_requested());
        if close_requested
            && !self.allow_exit
            && self.sessions.tabs.iter().any(|tab| tab.document.is_dirty())
        {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.session_dialogs.request_exit();
        } else if close_requested {
            self.persist_workspace(true);
        }
        self.panels.adapt(ui.available_width());
        self.handle_input(context);
        self.refresh_disassembly_if_due(context);
        self.replace_window(context);
        self.orf_window(context);
        self.analysis_tools
            .conversion
            .ui(context, self.preferences.language);
        self.numeric_search_window(context);
        self.process_picker(context);
        self.windows_integration_windows(context);
        self.memory_map_window(context);
        self.raw_device_dialog(context);
        self.script_window(context);
        self.adb_window(context);
        self.about_dialog.show(context, self.preferences.language);
        self.process_write_window(context);
        self.device_write_window(context);
        self.command_palette_window(context);
        self.top_bar(ui);
        self.status_bar(ui);
        self.notification_bar(ui);
        self.workspace_area(ui);
        self.template_workspace_window(context);
        self.close_confirmation(context);
        if !self.session_dialogs.has_close_request() {
            self.reload_confirmation(context);
        }
        self.bookmark_dialogs(context);
        if theme::apply_pending_scale(context) {
            self.persistence_coordinator.mark_settings();
        }
        self.persist_settings_if_needed();
        self.persistence_coordinator.mark_workspace();
        self.persist_workspace(false);
        let hovering = ui.input(|input| input.raw.hovered_files.len());
        if hovering > 0 && !self.session_dialogs.is_pending() {
            let colors = theme::colors(context);
            egui::Area::new(egui::Id::new("file_drop_overlay"))
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .order(egui::Order::Foreground)
                .show(context, |ui| {
                    egui::Frame::new()
                        .fill(colors.accent_soft)
                        .stroke(Stroke::new(2.0_f32, colors.accent))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(24, 16))
                        .show(ui, |ui| {
                            let text = match self.preferences.language {
                                Language::English => {
                                    format!("Release to open {hovering} file(s)")
                                }
                                Language::SimplifiedChinese => {
                                    format!("释放以打开 {hovering} 个文件")
                                }
                            };
                            ui.label(RichText::new(text).size(18.0).strong().color(colors.accent));
                        });
                });
        }
    }
}
