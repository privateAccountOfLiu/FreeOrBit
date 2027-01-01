use super::{
    controls as widgets,
    dock::DockTab,
    i18n::{Language, localized},
    theme::{self, ThemePreference, UiDensity},
};
use crate::{
    command_registry::AppCommand,
    persistence::{ByteOrderPreference, RowWidthPolicy, WorkspaceLayout},
};
use eframe::egui::{self, RichText};
use std::path::PathBuf;

mod edit;
mod file;
mod help;
mod helpers;
mod search;
mod tools;
mod view;

#[derive(Debug, Clone)]
pub(crate) struct MenuCapabilities {
    pub(crate) export_only: bool,
    pub(crate) can_undo: bool,
    pub(crate) can_redo: bool,
    pub(crate) has_bytes: bool,
    pub(crate) can_resize: bool,
    pub(crate) document_empty: bool,
    pub(crate) has_snapshot_origin: bool,
    pub(crate) can_review_process_write: bool,
    pub(crate) can_review_device_write: bool,
    pub(crate) open_with_registered: bool,
    pub(crate) is_administrator: bool,
    pub(crate) debug_privilege_enabled: bool,
    pub(crate) is_process: bool,
    pub(crate) is_raw_device: bool,
    pub(crate) visible_panels: Vec<DockTab>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct MenuPreferences {
    pub(crate) theme: ThemePreference,
    pub(crate) scale_percent: u16,
    pub(crate) density: UiDensity,
    pub(crate) row_width: RowWidthPolicy,
    pub(crate) byte_order: ByteOrderPreference,
    pub(crate) workspace: WorkspaceLayout,
    pub(crate) language: Language,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum MenuAction {
    Command(AppCommand),
    OpenRecent(PathBuf),
    ClearRecent,
    Cut,
    CopyHex,
    CopyAscii,
    Fill(u8),
    LocateStructure,
    CompareSnapshotToLive,
    ReviewProcessWrite,
    ReviewDeviceWrite,
    ImportHex,
    ExportSelection,
    ConvertSelection,
    ToggleOpenWith,
    FileAssociations,
    RestartAsAdministrator,
    EnableDebugPrivilege,
    OpenCommandPalette,
    SetTheme(ThemePreference),
    SetScale(u16),
    SetDensity(UiDensity),
    SetRowWidth(RowWidthPolicy),
    SetByteOrder(ByteOrderPreference),
    SetWorkspace(WorkspaceLayout),
    SetPanel(DockTab, bool),
    RestorePanels,
    ShowMemoryMap,
    SetLanguage(Language),
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    language: Language,
    recent_files: &[PathBuf],
    capabilities: &MenuCapabilities,
    preferences: MenuPreferences,
) -> Vec<MenuAction> {
    let colors = theme::colors(ui.ctx());
    let mut actions = Vec::new();
    ui.scope(|ui| {
        let small = ui.available_width() < 620.0;
        ui.spacing_mut().button_padding = egui::vec2(if small { 4.0 } else { 8.0 }, 4.0);
        ui.spacing_mut().item_spacing.x = if small { 2.0 } else { 6.0 };
        ui.style_mut().visuals.widgets.inactive.bg_fill = egui::Color32::TRANSPARENT;
        ui.style_mut().visuals.widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
        ui.style_mut().visuals.widgets.inactive.bg_stroke = egui::Stroke::NONE;
        ui.style_mut().visuals.widgets.hovered.bg_stroke = egui::Stroke::NONE;
        ui.horizontal(|ui| {
            widgets::brand_icon(ui, 20.0);
            if !small {
                ui.label(
                    RichText::new("FreeOrBit")
                        .size(14.0)
                        .variation(b"wght", 600.)
                        .strong()
                        .color(colors.text),
                );
                ui.separator();
            }
            file::file_menu(ui, language, recent_files, capabilities, &mut actions);
            edit::edit_menu(ui, language, capabilities, &mut actions);
            search::search_menu(ui, language, &mut actions);
            tools::tools_menu(ui, language, capabilities, &mut actions);
            view::view_menu(ui, language, capabilities, preferences, &mut actions);
            help::help_menu(ui, language, capabilities, &mut actions);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                use widgets::{Icon, tool_button};
                ui.spacing_mut().item_spacing.x = 2.0;
                let hint = format!(
                    "{}  Ctrl+Shift+P",
                    localized(language, "Command Palette", "命令面板")
                );
                if tool_button(ui, Icon::Palette, &hint, false).clicked() {
                    actions.push(MenuAction::OpenCommandPalette);
                }
                if ui.available_width() > 50.0 {
                    ui.separator();
                }
                for (icon, cmd) in [
                    (Icon::Analysis, AppCommand::StaticAnalysis),
                    (Icon::Numeric, AppCommand::NumericSearch),
                    (Icon::Orf, AppCommand::Orf),
                    (Icon::Disassembly, AppCommand::Disassembly),
                ] {
                    if ui.available_width() < 34.0 {
                        break;
                    }
                    if ui
                        .add_enabled_ui(!capabilities.document_empty, |ui| {
                            tool_button(ui, icon, cmd.title(language), false)
                        })
                        .inner
                        .clicked()
                    {
                        actions.push(MenuAction::Command(cmd));
                    }
                }
            });
        });
    });
    actions
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_preferences_are_plain_copyable_view_state() {
        let preferences = MenuPreferences {
            theme: ThemePreference::Dark,
            scale_percent: 125,
            density: UiDensity::Compact,
            row_width: RowWidthPolicy::Bytes16,
            byte_order: ByteOrderPreference::Big,
            workspace: WorkspaceLayout::Memory,
            language: Language::SimplifiedChinese,
        };
        let copy = preferences;
        assert_eq!(copy.scale_percent, 125);
        assert_eq!(copy.workspace, WorkspaceLayout::Memory);
    }
}
