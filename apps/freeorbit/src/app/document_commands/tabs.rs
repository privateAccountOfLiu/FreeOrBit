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

    pub(in crate::app) fn close_other_tabs(&mut self, keep: SessionId) {
        let Some(keep_index) = document_lifecycle::session_index(&self.sessions.tabs, keep) else {
            return;
        };
        self.activate_tab(keep_index);
        for index in (0..self.sessions.tabs.len()).rev() {
            if self.sessions.tabs[index].session_id == keep {
                continue;
            }
            self.close_tab(index);
            if self.session_dialogs.has_close_request() {
                self.session_dialogs.continue_closing_others(keep);
                break;
            }
        }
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
    fn close_others_continues_after_confirmation_and_stops_on_cancel() {
        let mut app = FreeOrBitApp::default();
        let keep = app.current().session_id;
        for _ in 0..2 {
            app.new_document();
            app.current_mut().document.insert(0, &[1]).unwrap();
        }
        let ctx = eframe::egui::Context::default();
        app.close_other_tabs(keep);
        let first = app.session_dialogs.close_target().unwrap();
        app.finish_close(&ctx, first, true);
        assert_eq!(app.sessions.tabs.len(), 2);
        assert!(app.session_dialogs.has_close_request());
        app.session_dialogs.dismiss_close();
        assert!(app.session_dialogs.closing_others().is_none());
        app.close_other_tabs(keep);
        let last = app.session_dialogs.close_target().unwrap();
        app.finish_close(&ctx, last, true);
        assert_eq!(app.sessions.tabs.len(), 1);
        assert_eq!(app.current().session_id, keep);
    }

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
