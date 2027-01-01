use super::{
    MenuAction, MenuCapabilities,
    helpers::{
        action_button, command_button, enabled_action_button, enabled_action_button_with_hint,
        enabled_command_button,
    },
};
use crate::{
    command_registry::AppCommand,
    ui::i18n::{Language, Text as UiText, localized, tr},
};
use eframe::egui;

pub(super) fn tools_menu(
    ui: &mut egui::Ui,
    language: Language,
    capabilities: &MenuCapabilities,
    actions: &mut Vec<MenuAction>,
) {
    ui.menu_button(tr(language, UiText::Tools), |ui| {
        ui.menu_button(localized(language, "Analysis", "分析"), |ui| {
            enabled_command_button(
                ui,
                !capabilities.document_empty,
                localized(language, "Static Analysis", "静态分析"),
                AppCommand::StaticAnalysis,
                actions,
            );
            ui.separator();
            command_button(
                ui,
                tr(language, UiText::Checksum),
                AppCommand::Checksum,
                actions,
            );
            command_button(
                ui,
                tr(language, UiText::Compare),
                AppCommand::CompareFiles,
                actions,
            );
            enabled_action_button(
                ui,
                capabilities.has_snapshot_origin,
                localized(language, "Compare snapshot to LIVE", "将快照与实时内存比较"),
                MenuAction::CompareSnapshotToLive,
                actions,
            );
            command_button(
                ui,
                tr(language, UiText::Disassembly),
                AppCommand::Disassembly,
                actions,
            );
            command_button(
                ui,
                crate::ui::i18n::text(ui.ctx(), "ORF / Sliding-window parser…"),
                AppCommand::Orf,
                actions,
            );
            command_button(
                ui,
                tr(language, UiText::NumericSearch),
                AppCommand::NumericSearch,
                actions,
            );
        });
        ui.menu_button(localized(language, "Automation", "自动化"), |ui| {
            command_button(
                ui,
                tr(language, UiText::Script),
                AppCommand::Script,
                actions,
            );
            command_button(
                ui,
                tr(language, UiText::AndroidWorkbench),
                AppCommand::AndroidWorkbench,
                actions,
            );
        });
        ui.menu_button(
            localized(language, "Controlled Writes", "受控写入"),
            |ui| {
                enabled_action_button_with_hint(
                    ui,
                    capabilities.can_review_process_write,
                    "Review controlled process write…",
                    "Requires a modified LIVE process tab and no active write job",
                    MenuAction::ReviewProcessWrite,
                    actions,
                );
                enabled_action_button_with_hint(
                    ui,
                    capabilities.can_review_device_write,
                    "Review controlled disk write…",
                    "Requires Administrator and a modified raw-device tab",
                    MenuAction::ReviewDeviceWrite,
                    actions,
                );
            },
        );
        ui.menu_button(localized(language, "Data", "数据"), |ui| {
            action_button(
                ui,
                tr(language, UiText::ImportHex),
                MenuAction::ImportHex,
                actions,
            );
            enabled_action_button(
                ui,
                capabilities.has_bytes,
                tr(language, UiText::ExportSelection),
                MenuAction::ExportSelection,
                actions,
            );
            enabled_action_button(
                ui,
                capabilities.has_bytes,
                tr(language, UiText::ConvertSelection),
                MenuAction::ConvertSelection,
                actions,
            );
        });
        ui.menu_button(localized(language, "Windows", "Windows 集成"), |ui| {
            let integration_label = if capabilities.open_with_registered {
                localized(
                    language,
                    "Remove Explorer 'Open with FreeOrBit'",
                    "移除右键菜单中的“用 FreeOrBit 打开”",
                )
            } else {
                localized(
                    language,
                    "Add Explorer 'Open with FreeOrBit'",
                    "在右键菜单添加“用 FreeOrBit 打开”",
                )
            };
            action_button(ui, integration_label, MenuAction::ToggleOpenWith, actions);
            action_button(
                ui,
                localized(language, "File associations…", "文件关联…"),
                MenuAction::FileAssociations,
                actions,
            );
            enabled_action_button_with_hint(
                ui,
                !capabilities.is_administrator,
                "Restart as administrator…",
                "Already running as administrator",
                MenuAction::RestartAsAdministrator,
                actions,
            );
            enabled_action_button_with_hint(
                ui,
                capabilities.is_administrator && !capabilities.debug_privilege_enabled,
                "Enable SeDebugPrivilege for this run…",
                if capabilities.debug_privilege_enabled {
                    "SeDebugPrivilege is already enabled for this run"
                } else {
                    "Restart as administrator first"
                },
                MenuAction::EnableDebugPrivilege,
                actions,
            );
        });
    });
}
