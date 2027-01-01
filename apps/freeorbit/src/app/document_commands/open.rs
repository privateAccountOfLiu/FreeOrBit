use crate::app::{FreeOrBitApp, document_lifecycle};
use std::path::{Path, PathBuf};

impl FreeOrBitApp {
    pub(in crate::app) fn open(&mut self) {
        let Some(paths) = rfd::FileDialog::new().pick_files() else {
            return;
        };
        self.open_paths(paths);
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
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        if let Some(index) = self.sessions.tabs.iter().position(|tab| {
            tab.document
                .path()
                .is_some_and(|open| open == canonical || open == path)
        }) {
            self.activate_tab(index);
        } else {
            let tab = document_lifecycle::load_file(&canonical, self.templates.entries())?;
            self.sessions.open_file(tab, reuse_blank);
            self.reveal_editor();
            self.analysis_tools.bookmarks.clear_selection();
        }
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
        self.error = (!errors.is_empty()).then(|| errors.join(" | "));
    }

    pub(in crate::app) fn remove_recent(&mut self, path: &Path) {
        if self.recents.remove(path) {
            self.persistence_coordinator.mark_settings();
        }
    }

    pub(in crate::app) fn open_recent(&mut self, path: &Path) {
        if !path.is_file() {
            self.remove_recent(path);
            self.error = Some(format!("Recent file no longer exists: {}", path.display()));
            return;
        }
        match self.open_path(path, true) {
            Ok(()) => self.error = None,
            Err(error) => self.error = Some(error),
        }
    }
}
