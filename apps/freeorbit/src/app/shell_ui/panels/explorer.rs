use crate::app::{FreeOrBitApp, document_lifecycle};
use crate::ui::explorer::{DocumentKind, DocumentView, ExplorerAction};
use eframe::egui;

impl FreeOrBitApp {
    pub(crate) fn explorer_tab_ui(&mut self, ui: &mut egui::Ui) {
        let documents = self
            .sessions
            .tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| DocumentView {
                session_id: tab.session_id,
                name: crate::ui::i18n::document_name(
                    self.preferences.language,
                    &tab.name,
                    tab.document.path().is_none(),
                ),
                path: tab.document.path(),
                len: tab.document.len(),
                dirty: tab.document.is_dirty(),
                kind: if tab.process_source.is_some() {
                    DocumentKind::Process
                } else if tab.raw_device_source.is_some() {
                    DocumentKind::Device
                } else if tab.document.path().is_some() {
                    DocumentKind::File
                } else {
                    DocumentKind::Memory
                },
                active: index == self.sessions.active_tab,
            })
            .collect::<Vec<_>>();
        let action = crate::ui::explorer::show(
            ui,
            self.preferences.language,
            &documents,
            self.recents.files(),
        );
        drop(documents);
        match action {
            Some(ExplorerAction::Activate(session)) => {
                if let Some(index) = document_lifecycle::session_index(&self.sessions.tabs, session)
                {
                    self.activate_tab(index);
                }
            }
            Some(ExplorerAction::Close(session)) => self.close_session(session),
            Some(ExplorerAction::OpenRecent(path)) => self.open_recent(&path),
            Some(ExplorerAction::RemoveRecent(path)) => {
                if self.recents.remove(&path) {
                    self.persistence_coordinator.mark_settings();
                }
            }
            Some(ExplorerAction::Missing(path)) => {
                self.recents.remove(&path);
                self.persistence_coordinator.mark_settings();
                self.error = Some(format!("{} no longer exists.", path.display()));
            }
            None => {}
        }
    }
}
