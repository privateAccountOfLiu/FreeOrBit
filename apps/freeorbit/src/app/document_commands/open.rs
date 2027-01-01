use crate::app::{FreeOrBitApp, document_lifecycle};
use std::path::{Path, PathBuf};

impl FreeOrBitApp {
    pub(in crate::app) fn open(&mut self) {
        let Some(path) = rfd::FileDialog::new().pick_file() else {
            return;
        };
        match self.open_path(&path, false) {
            Ok(()) => self.error = None,
            Err(error) => self.error = Some(error),
        }
    }

    pub(in crate::app) fn new_document(&mut self) {
        self.sessions.new_untitled();
        self.reveal_editor();
        self.analysis_tools.bookmarks.clear_selection();
        self.error = None;
    }

    pub(in crate::app) fn open_path(
        &mut self,
        path: &Path,
        reuse_blank: bool,
    ) -> Result<(), String> {
        let tab = document_lifecycle::load_file(path, self.templates.entries())?;
        self.sessions.open_file(tab, reuse_blank);
        self.reveal_editor();
        self.analysis_tools.bookmarks.clear_selection();
        self.recents.touch(path);
        self.persistence_coordinator.mark_settings();
        Ok(())
    }

    pub(in crate::app) fn open_paths(&mut self, paths: Vec<PathBuf>) {
        let mut errors = Vec::new();
        for path in paths {
            if let Err(error) = self.open_path(&path, true) {
                errors.push(format!("{}: {error}", path.display()));
            }
        }
        if !errors.is_empty() {
            self.error = Some(errors.join(" | "));
        }
    }

    pub(in crate::app) fn open_recent(&mut self, path: &Path) {
        if !path.is_file() {
            self.recents.remove(path);
            self.persistence_coordinator.mark_settings();
            self.error = Some(format!("Recent file no longer exists: {}", path.display()));
            return;
        }
        match self.open_path(path, false) {
            Ok(()) => self.error = None,
            Err(error) => self.error = Some(error),
        }
    }
}
