use crate::app::FreeOrBitApp;
use crate::command_registry::AppCommand;
use eframe::egui;

impl FreeOrBitApp {
    pub(in crate::app) fn open_command_palette(&mut self) {
        self.command_palette.open();
    }

    pub(in crate::app) fn command_palette_window(&mut self, context: &egui::Context) {
        let capabilities = self.command_availability();
        let availability =
            AppCommand::ALL.map(|command| (command, capabilities.disabled_reason(command)));
        if let Some(command) =
            self.command_palette
                .show(context, self.preferences.language, &availability)
        {
            self.execute_command(context, command);
        }
    }
}
