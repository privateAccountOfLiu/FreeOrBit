use crate::app::{FreeOrBitApp, document_lifecycle};

impl FreeOrBitApp {
    pub(in crate::app) fn request_reload(&mut self) {
        match document_lifecycle::refresh_live(self.current_mut()) {
            Ok(document_lifecycle::RefreshResult::Refreshed(message)) => {
                self.error = Some(message.to_owned());
                return;
            }
            Ok(document_lifecycle::RefreshResult::NotLive) => {}
            Err(error) => {
                self.error = Some(format!("Refresh source: {error}"));
                return;
            }
        }
        let Some(path) = self.current().document.path() else {
            self.error = Some("This document has no file to reload".to_owned());
            return;
        };
        if !path.is_file() {
            self.error = Some(format!("File no longer exists: {}", path.display()));
            return;
        }
        if self.current().document.is_dirty() {
            let session = self.current().session_id;
            self.session_dialogs.request_reload(session);
        } else {
            self.reload_tab(self.sessions.active_tab);
        }
    }

    pub(in crate::app) fn reload_tab(&mut self, index: usize) -> bool {
        match document_lifecycle::reload_file(&mut self.sessions.tabs[index]) {
            Ok(previous_session) => {
                self.analysis_tools
                    .numeric_search
                    .session_removed(previous_session, &self.jobs);
                self.error = None;
                true
            }
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }
}
