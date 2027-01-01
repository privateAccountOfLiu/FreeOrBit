use crate::app::{FreeOrBitApp, editor_input, input_router};
use eframe::egui;

impl FreeOrBitApp {
    pub(in crate::app) fn replace_window(&mut self, context: &egui::Context) {
        let action = crate::ui::replace_dialog::show(
            context,
            self.preferences.language,
            &mut self.navigation,
        );
        match action {
            Some(crate::ui::replace_dialog::ReplaceAction::FindNext) => self.search(),
            Some(crate::ui::replace_dialog::ReplaceAction::ReplaceCurrent) => {
                self.replace_current_match();
            }
            Some(crate::ui::replace_dialog::ReplaceAction::ReplaceAll) => {
                self.replace_all_matches();
            }
            None => {}
        }
    }
    pub(crate) fn hex_view_contents(&mut self, ui: &mut egui::Ui) {
        let tab = &mut self.sessions.tabs[self.sessions.active_tab];
        if let Err(error) = tab.structure.ensure_analysis(&tab.document) {
            self.error = Some(error);
        }
        let action = crate::ui::hex_editor::show(
            ui,
            tab,
            self.preferences.language,
            self.preferences.row_width,
            &mut self.row_width_override,
            self.recents.files(),
        );
        match action {
            Some(crate::ui::hex_editor::HexAction::Context(action)) => {
                self.apply_hex_context_action(action, ui.ctx())
            }
            Some(crate::ui::hex_editor::HexAction::Open(action)) => match action {
                crate::ui::empty_workspace::OpenAction::File => self.open(),
                crate::ui::empty_workspace::OpenAction::Process => self.open_process_picker(),
                crate::ui::empty_workspace::OpenAction::Disk => self.open_raw_device_dialog(),
                crate::ui::empty_workspace::OpenAction::Recent(path) => self.open_recent(&path),
            },
            None => {}
        }
    }

    pub(in crate::app) fn handle_input(&mut self, context: &egui::Context) {
        // A confirmation owns keyboard input, including Escape. Prevent
        // paste/delete and tab shortcuts from changing the pending document.
        if self.session_dialogs.is_pending() {
            return;
        }
        let route = input_router::route(context, self.command_palette.is_open());
        let editor_visible = self.panels.visible(crate::ui::dock::DockTab::Documents);
        if !editor_visible && route.action.is_some_and(input_router::editor_shortcut) {
            return;
        }
        match route.action {
            Some(input_router::InputAction::Command(command)) => {
                self.execute_command(context, command);
            }
            Some(input_router::InputAction::ToggleCommandPalette) => {
                self.command_palette.toggle();
            }
            Some(input_router::InputAction::LocateStructure) => self.locate_structure_field(),
            Some(input_router::InputAction::Copy) => self.copy_selection(context),
            Some(input_router::InputAction::Cut) => self.cut_selection(context),
            Some(input_router::InputAction::SelectAll) => {
                let len = self.current().document.len();
                if len > 0 {
                    self.current_mut().view.selection_anchor = Some(0);
                    self.current_mut().view.cursor = len - 1;
                }
            }
            None => {}
        }
        if route.block_editor_input || !editor_visible {
            return;
        }
        for input in editor_input::collect(context) {
            self.execute_editor_input(input);
        }
    }
}
