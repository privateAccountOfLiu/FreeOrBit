use crate::app::{FreeOrBitApp, document_lifecycle};
use std::path::Path;

impl FreeOrBitApp {
    pub(in crate::app) fn save_as(&mut self) {
        self.save_tab_as(self.sessions.active_tab);
    }

    pub(in crate::app) fn save_current(&mut self) {
        self.save_tab(self.sessions.active_tab);
    }

    pub(in crate::app) fn save_tab_as(&mut self, index: usize) -> bool {
        let name = self.sessions.tabs[index].suggested_export_name();
        let Some(path) = rfd::FileDialog::new().set_file_name(&name).save_file() else {
            return false;
        };
        match document_lifecycle::save_to(&mut self.sessions.tabs[index], &path) {
            Ok(result) => {
                if result.export_only {
                    self.error = Some(format!(
                        "Exported a read-only copy to {}. The LIVE session remains attached.",
                        result.path.display()
                    ));
                } else {
                    self.recents.touch(&result.path);
                    self.persistence_coordinator.mark_settings();
                    self.error = None;
                }
                true
            }
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }

    pub(in crate::app) fn save_tab(&mut self, index: usize) -> bool {
        if self.sessions.tabs[index].export_only() {
            return self.save_tab_as(index);
        }
        let Some(path) = self.sessions.tabs[index]
            .document
            .path()
            .map(Path::to_path_buf)
        else {
            return self.save_tab_as(index);
        };
        match document_lifecycle::save_to(&mut self.sessions.tabs[index], &path) {
            Ok(_) => {
                self.error = None;
                true
            }
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }

    pub(in crate::app) fn save_all_dirty_tabs(&mut self) -> bool {
        let dirty: Vec<usize> = self
            .sessions
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(index, tab)| tab.document.is_dirty().then_some(index))
            .collect();
        dirty.into_iter().all(|index| self.save_tab(index))
    }
}
