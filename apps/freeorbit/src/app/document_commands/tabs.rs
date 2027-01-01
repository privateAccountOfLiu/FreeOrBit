use crate::app::{FreeOrBitApp, document_lifecycle};
use freeorbit_core::SessionId;

impl FreeOrBitApp {
    pub(in crate::app) fn activate_tab(&mut self, index: usize) {
        if index < self.sessions.tabs.len() {
            self.reveal_editor();
        }
        if !self.sessions.activate(index) {
            return;
        }
        self.analysis_tools.bookmarks.clear_selection();
        self.persistence_coordinator.mark_workspace();
    }

    pub(in crate::app) fn cycle_tab(&mut self, reverse: bool) {
        if !self.sessions.cycle(reverse) {
            return;
        }
        self.reveal_editor();
        self.analysis_tools.bookmarks.clear_selection();
        self.persistence_coordinator.mark_workspace();
    }

    pub(in crate::app) fn close_tab(&mut self, index: usize) {
        if index >= self.sessions.tabs.len() {
            return;
        }
        if self.sessions.tabs[index].document.is_dirty() {
            self.session_dialogs
                .request_close(self.sessions.tabs[index].session_id);
            return;
        }
        self.remove_tab(index);
    }

    pub(in crate::app) fn close_session(&mut self, session: SessionId) {
        if let Some(index) = document_lifecycle::session_index(&self.sessions.tabs, session) {
            self.close_tab(index);
        }
    }

    pub(in crate::app) fn remove_tab(&mut self, index: usize) {
        let Some(removed) = self.sessions.remove(index) else {
            return;
        };
        self.analysis_tools
            .numeric_search
            .session_removed(removed, &self.jobs);
        self.analysis_tools.bookmarks.clear_selection();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_an_earlier_tab_keeps_the_same_session_active() {
        let mut app = FreeOrBitApp::default();
        app.new_document();
        app.new_document();
        app.activate_tab(1);
        let active_session = app.current().session_id;
        let earlier_session = app.sessions.tabs[0].session_id;
        app.close_session(earlier_session);
        assert_eq!(app.current().session_id, active_session);
        assert_eq!(app.sessions.active_tab, 0);

        app.remove_tab(usize::MAX);
        assert_eq!(app.current().session_id, active_session);
    }

    #[test]
    fn closing_active_tab_chooses_a_neighbour_and_keeps_a_document_open() {
        let mut app = FreeOrBitApp::default();
        app.new_document();
        let first_session = app.sessions.tabs[0].session_id;
        app.close_tab(1);
        assert_eq!(app.current().session_id, first_session);
        app.close_tab(0);
        assert_eq!(app.sessions.tabs.len(), 1);
        assert_ne!(app.current().session_id, first_session);
    }
}
