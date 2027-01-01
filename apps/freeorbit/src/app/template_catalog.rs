use crate::ui::panels::structure::{self, TemplateLibraryEntry, TemplateLibraryScan};
use std::path::PathBuf;

/// Owns the configured paths and the scan derived from exactly those paths.
pub(in crate::app) struct TemplateCatalog {
    directories: Vec<PathBuf>,
    library: TemplateLibraryScan,
}

impl Default for TemplateCatalog {
    fn default() -> Self {
        Self::from_directories(Vec::new())
    }
}

impl TemplateCatalog {
    pub(in crate::app) fn from_directories(directories: Vec<PathBuf>) -> Self {
        let library = structure::scan_template_directories(&directories);
        Self {
            directories,
            library,
        }
    }

    pub(in crate::app) fn directories(&self) -> &[PathBuf] {
        &self.directories
    }

    pub(in crate::app) fn library(&self) -> &TemplateLibraryScan {
        &self.library
    }

    pub(in crate::app) fn entries(&self) -> &[TemplateLibraryEntry] {
        &self.library.entries
    }

    pub(in crate::app) fn add_directory(&mut self, path: PathBuf) -> bool {
        let path = path.canonicalize().unwrap_or(path);
        if self.directories.contains(&path) {
            return false;
        }
        self.directories.push(path);
        self.directories.sort();
        self.library = structure::scan_template_directories(&self.directories);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_a_directory_rescans_once_and_rejects_duplicates() {
        let mut catalog = TemplateCatalog::default();
        let path = PathBuf::from("freeorbit-nonexistent-template-directory");
        assert!(catalog.add_directory(path.clone()));
        assert!(!catalog.add_directory(path.clone()));
        assert_eq!(catalog.directories(), &[path]);
        assert_eq!(catalog.library().diagnostics.len(), 1);
    }
}
