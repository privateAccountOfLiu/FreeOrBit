use crate::app::FreeOrBitApp;
use crate::persistence::WorkspaceLayout;
use crate::ui::{app_menu::MenuAction, theme};
use eframe::egui;

impl FreeOrBitApp {
    pub(in crate::app) fn execute_menu_action(
        &mut self,
        context: &egui::Context,
        action: MenuAction,
    ) {
        match action {
            MenuAction::Command(command) => self.execute_command(context, command),
            MenuAction::OpenRecent(path) => self.open_recent(&path),
            MenuAction::ClearRecent => {
                self.recents.clear();
                self.persistence_coordinator.mark_settings();
            }
            MenuAction::Cut => self.cut_selection(context),
            MenuAction::CopyHex => self.copy_selection(context),
            MenuAction::CopyAscii => self.copy_selection_ascii(context),
            MenuAction::Fill(value) => self.fill_selection(value),
            MenuAction::LocateStructure => self.locate_structure_field(),
            MenuAction::CompareSnapshotToLive => self.compare_snapshot_to_live(),
            MenuAction::ReviewProcessWrite => self.prepare_process_write(),
            MenuAction::ReviewDeviceWrite => self.prepare_device_write(),
            MenuAction::ImportHex => self.import_hex_text(),
            MenuAction::ExportSelection => self.export_selection(),
            MenuAction::ConvertSelection => self.open_conversion(),
            MenuAction::ToggleOpenWith => {
                self.error = Some(
                    self.windows_integration
                        .toggle_open_with(self.preferences.language)
                        .unwrap_or_else(|error| format!("Windows integration: {error}")),
                );
            }
            MenuAction::FileAssociations => self.windows_integration.open_associations(),
            MenuAction::RestartAsAdministrator => self.restart_as_admin(context),
            MenuAction::EnableDebugPrivilege => {
                self.windows_integration.request_debug_privilege();
            }
            MenuAction::OpenCommandPalette => self.open_command_palette(),
            MenuAction::SetTheme(preference) => {
                self.preferences.theme = preference;
                theme::set_preference(context, preference);
                self.persistence_coordinator.mark_settings();
            }
            MenuAction::SetScale(percent) => {
                self.preferences.scale_percent = percent;
                theme::queue_scale(context, percent);
            }
            MenuAction::SetDensity(density) => {
                self.preferences.density = density;
                theme::set_density(context, density);
                self.persistence_coordinator.mark_settings();
            }
            MenuAction::SetRowWidth(policy) => {
                self.preferences.row_width = policy;
                self.row_width_override = None;
                self.persistence_coordinator.mark_settings();
            }
            MenuAction::SetByteOrder(order) => {
                self.preferences.byte_order = order;
                self.persistence_coordinator.mark_settings();
            }
            MenuAction::SetWorkspace(layout) => self.apply_workspace_layout(layout),
            MenuAction::SetPanel(tab, visible) => self.set_panel_visible(tab, visible),
            MenuAction::RestorePanels => {
                self.apply_workspace_layout(WorkspaceLayout::Binary);
            }
            MenuAction::ShowMemoryMap => self.source_tools.memory_map.show_memory_map = true,
            MenuAction::SetLanguage(language) => {
                self.preferences.language = language;
                crate::ui::i18n::set_language(context, language);
                self.persistence_coordinator.mark_settings();
            }
        }
    }
}
