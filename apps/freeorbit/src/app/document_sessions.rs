use crate::document_tab::DocumentTab;
use freeorbit_core::SessionId;

/// Owns tab order, active index and untitled numbering as one invariant.
pub(in crate::app) struct DocumentSessions {
    pub(in crate::app) tabs: Vec<DocumentTab>,
    pub(in crate::app) active_tab: usize,
    untitled_counter: usize,
}

impl Default for DocumentSessions {
    fn default() -> Self {
        Self {
            tabs: vec![DocumentTab::untitled(1)],
            active_tab: 0,
            untitled_counter: 1,
        }
    }
}

impl DocumentSessions {
    pub(in crate::app) fn current(&self) -> &DocumentTab {
        &self.tabs[self.active_tab]
    }

    pub(in crate::app) fn current_mut(&mut self) -> &mut DocumentTab {
        &mut self.tabs[self.active_tab]
    }

    pub(in crate::app) fn activate(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() || index == self.active_tab {
            return false;
        }
        self.active_tab = index;
        true
    }

    pub(in crate::app) fn cycle(&mut self, reverse: bool) -> bool {
        if self.tabs.len() < 2 {
            return false;
        }
        let next = if reverse {
            self.active_tab
                .checked_sub(1)
                .unwrap_or(self.tabs.len() - 1)
        } else {
            (self.active_tab + 1) % self.tabs.len()
        };
        self.activate(next)
    }

    pub(in crate::app) fn new_untitled(&mut self) {
        self.untitled_counter += 1;
        self.push(DocumentTab::untitled(self.untitled_counter));
    }

    pub(in crate::app) fn open_file(&mut self, tab: DocumentTab, reuse_blank: bool) {
        if reuse_blank && self.tabs.len() == 1 && self.tabs[0].is_reusable_blank() {
            self.tabs[0] = tab;
            self.active_tab = 0;
        } else {
            self.push(tab);
        }
    }

    pub(in crate::app) fn push(&mut self, tab: DocumentTab) {
        self.tabs.push(tab);
        self.active_tab = self.tabs.len() - 1;
    }

    pub(in crate::app) fn remove(&mut self, index: usize) -> Option<SessionId> {
        if index >= self.tabs.len() {
            return None;
        }
        let removed = self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.untitled_counter += 1;
            self.tabs.push(DocumentTab::untitled(self.untitled_counter));
        }
        self.active_tab = if index < self.active_tab {
            self.active_tab - 1
        } else {
            self.active_tab.min(self.tabs.len() - 1)
        };
        Some(removed.session_id)
    }

    pub(in crate::app) fn restore(&mut self, tabs: Vec<DocumentTab>, active_tab: usize) {
        if tabs.is_empty() {
            return;
        }
        self.untitled_counter = tabs
            .iter()
            .filter_map(|tab| tab.name.strip_prefix("Untitled ")?.parse::<usize>().ok())
            .max()
            .unwrap_or(0)
            .max(tabs.len());
        self.active_tab = active_tab.min(tabs.len() - 1);
        self.tabs = tabs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_an_earlier_tab_preserves_active_session() {
        let mut sessions = DocumentSessions::default();
        sessions.new_untitled();
        sessions.new_untitled();
        assert!(sessions.activate(1));
        let active = sessions.current().session_id;
        sessions.remove(0);
        assert_eq!(sessions.current().session_id, active);
        assert_eq!(sessions.active_tab, 0);
    }

    #[test]
    fn removing_last_tab_keeps_a_fresh_session() {
        let mut sessions = DocumentSessions::default();
        let original = sessions.current().session_id;
        assert_eq!(sessions.remove(0), Some(original));
        assert_eq!(sessions.tabs.len(), 1);
        assert_ne!(sessions.current().session_id, original);
        assert_eq!(sessions.current().name, "Untitled 2");
    }

    #[test]
    fn blank_reuse_and_restore_clamp_active_index() {
        let mut sessions = DocumentSessions::default();
        let tab = DocumentTab::untitled(99);
        let id = tab.session_id;
        sessions.open_file(tab, true);
        assert_eq!(sessions.tabs.len(), 1);
        assert_eq!(sessions.current().session_id, id);
        sessions.restore(vec![DocumentTab::untitled(7)], usize::MAX);
        assert_eq!(sessions.active_tab, 0);
    }

    #[test]
    fn restore_uses_next_unused_untitled_number() {
        let mut sessions = DocumentSessions::default();
        sessions.restore(vec![DocumentTab::untitled(25)], 0);
        sessions.new_untitled();
        assert_eq!(sessions.current().name, "Untitled 26");
    }
}
