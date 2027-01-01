use crate::app::FreeOrBitApp;
use eframe::egui;

impl FreeOrBitApp {
    pub(in crate::app) fn prepare_process_write(&mut self) {
        let tab = &self.sessions.tabs[self.sessions.active_tab];
        self.error = self.source_tools.write_back.prepare_process(tab).err();
    }

    fn submit_process_write(&mut self) {
        self.error = match self
            .source_tools
            .write_back
            .submit_process(&self.sessions.tabs, &mut self.jobs)
        {
            Ok(message) => Some(message.to_owned()),
            Err(error) => Some(error),
        };
    }

    pub(in crate::app) fn prepare_device_write(&mut self) {
        let tab = &self.sessions.tabs[self.sessions.active_tab];
        self.error = self
            .source_tools
            .write_back
            .prepare_device(tab, self.is_administrator)
            .err();
    }

    fn submit_device_write(&mut self) {
        self.error = match self.source_tools.write_back.submit_device(
            &self.sessions.tabs,
            &mut self.jobs,
            self.is_administrator,
        ) {
            Ok(message) => Some(message.to_owned()),
            Err(error) => Some(error),
        };
    }

    pub(in crate::app) fn process_write_window(&mut self, context: &egui::Context) {
        if self.source_tools.write_back.show_process(
            context,
            self.preferences.language,
            &self.sessions.tabs,
        ) {
            self.submit_process_write();
        }
    }

    pub(in crate::app) fn device_write_window(&mut self, context: &egui::Context) {
        if self.source_tools.write_back.show_device(
            context,
            self.preferences.language,
            &self.sessions.tabs,
            self.is_administrator,
        ) {
            self.submit_device_write();
        }
    }
}
