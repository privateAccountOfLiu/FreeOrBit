use crate::app::FreeOrBitApp;
use eframe::egui;

impl FreeOrBitApp {
    pub(in crate::app) fn open_raw_device_dialog(&mut self) {
        self.source_tools.raw_device_dialog.show_raw_device_dialog = true;
    }

    fn submit_raw_device(&mut self) {
        let request = match self.source_tools.raw_device_dialog.request() {
            Ok(request) => request,
            Err(error) => {
                self.error = Some(error.into());
                return;
            }
        };
        let owner = self.current().job_owner();
        match self
            .source_tools
            .jobs
            .open_device(&mut self.jobs, owner, request)
        {
            Ok(()) => self.error = Some("Opening read-only device slice…".into()),
            Err(error) => self.error = Some(format!("Open raw device: {error}")),
        }
    }

    pub(in crate::app) fn raw_device_dialog(&mut self, context: &egui::Context) {
        let was_open = self.source_tools.raw_device_dialog.show_raw_device_dialog;
        if self.source_tools.raw_device_dialog.show(
            context,
            self.preferences.language,
            self.source_tools.jobs.opening_device(),
        ) {
            self.submit_raw_device();
        }
        if was_open && !self.source_tools.raw_device_dialog.show_raw_device_dialog {
            self.source_tools.jobs.cancel_device(&self.jobs);
        }
    }
}
