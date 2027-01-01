use crate::app::FreeOrBitApp;
use crate::tools::disassembly::Action as DisassemblyAction;
use eframe::egui;

impl FreeOrBitApp {
    pub(crate) fn disassembly_tab_ui(&mut self, ui: &mut egui::Ui) {
        match self.analysis_tools.disassembly.show_inside(ui) {
            Some(DisassemblyAction::Refresh) => self.refresh_disassembly(),
            Some(DisassemblyAction::Navigate(offset)) => {
                let owner = self.analysis_tools.disassembly.navigation_owner();
                if let Some(index) = self
                    .sessions
                    .tabs
                    .iter()
                    .position(|tab| Some(tab.job_owner()) == owner)
                {
                    self.activate_tab(index);
                    let tab = &mut self.sessions.tabs[index];
                    tab.move_cursor(offset, false);
                    tab.view.first_row = offset / tab.view.bytes_per_row;
                } else {
                    self.error =
                        Some("Disassembly result is stale; refresh before navigating".into());
                }
            }
            Some(DisassemblyAction::Export) => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Assembly text", &["asm", "txt"])
                    .set_file_name("disassembly.asm")
                    .save_file()
                {
                    self.error = self
                        .analysis_tools
                        .disassembly
                        .export(&mut self.jobs, path)
                        .err();
                }
            }
            None => {}
        }
    }

    pub(in crate::app) fn refresh_disassembly(&mut self) {
        let tab = &self.sessions.tabs[self.sessions.active_tab];
        self.error = self
            .analysis_tools
            .disassembly
            .refresh(
                &mut self.jobs,
                tab.document.snapshot(),
                tab.job_owner(),
                tab.view.cursor,
                tab.selection(),
            )
            .err();
    }

    pub(in crate::app) fn refresh_disassembly_if_due(&mut self, context: &egui::Context) {
        let tab = self.current();
        let due = self.analysis_tools.disassembly.auto_refresh_due(
            tab.job_owner(),
            tab.view.cursor,
            tab.selection(),
            context,
            &self.jobs,
        );
        if due {
            self.refresh_disassembly();
        }
    }
}
