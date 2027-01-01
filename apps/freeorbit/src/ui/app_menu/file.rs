use super::{
    MenuAction, MenuCapabilities,
    helpers::{action_button, command_button},
};
use crate::{
    command_registry::AppCommand,
    ui::i18n::{Language, Text as UiText, localized, tr},
};
use eframe::egui;
use std::path::PathBuf;

pub(super) fn file_menu(
    ui: &mut egui::Ui,
    language: Language,
    recent_files: &[PathBuf],
    capabilities: &MenuCapabilities,
    actions: &mut Vec<MenuAction>,
) {
    ui.menu_button(tr(language, UiText::File), |ui| {
        command_button(
            ui,
            tr(language, UiText::New),
            AppCommand::NewDocument,
            actions,
        );
        command_button(
            ui,
            tr(language, UiText::Open),
            AppCommand::OpenFile,
            actions,
        );
        ui.menu_button(tr(language, UiText::OpenRecent), |ui| {
            ui.set_max_width(360.0);
            if recent_files.is_empty() {
                ui.add_enabled(
                    false,
                    egui::Button::new(tr(language, UiText::NoRecentFiles)),
                );
            }
            for path in recent_files {
                let label = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map_or_else(|| path.display().to_string(), str::to_owned);
                if ui
                    .add_sized(
                        [ui.available_width().max(220.0), 26.0],
                        egui::Button::new(label).wrap(),
                    )
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    actions.push(MenuAction::OpenRecent(path.clone()));
                    ui.close();
                }
            }
            if !recent_files.is_empty() {
                ui.separator();
                action_button(
                    ui,
                    tr(language, UiText::ClearRecentFiles),
                    MenuAction::ClearRecent,
                    actions,
                );
            }
        });
        command_button(
            ui,
            tr(language, UiText::OpenProcess),
            AppCommand::OpenProcess,
            actions,
        );
        command_button(
            ui,
            tr(language, UiText::OpenRawDevice),
            AppCommand::OpenRawDevice,
            actions,
        );
        let save_label = if capabilities.export_only {
            localized(language, "Export source copy…", "导出源副本…")
        } else {
            tr(language, UiText::Save)
        };
        command_button(ui, save_label, AppCommand::Save, actions);
        let save_as_label = if capabilities.export_only {
            localized(language, "Export source copy as…", "导出源副本为…")
        } else {
            tr(language, UiText::SaveAs)
        };
        command_button(ui, save_as_label, AppCommand::SaveAs, actions);
        let reload_label = if capabilities.is_process {
            localized(language, "Refresh live memory", "刷新实时内存")
        } else if capabilities.is_raw_device {
            localized(language, "Refresh device slice", "刷新设备切片")
        } else {
            tr(language, UiText::Reload)
        };
        command_button(ui, reload_label, AppCommand::Reload, actions);
        ui.separator();
        command_button(
            ui,
            localized(language, "Close Tab", "关闭标签页"),
            AppCommand::CloseTab,
            actions,
        );
    });
}
