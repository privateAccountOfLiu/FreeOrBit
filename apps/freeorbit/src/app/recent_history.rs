use std::path::{Path, PathBuf};

/// Bounded, newest-first file history shared by Explorer, menus and settings.
#[derive(Default)]
pub(in crate::app) struct RecentHistory {
    files: Vec<PathBuf>,
}

impl RecentHistory {
    pub(in crate::app) fn from_files(files: Vec<PathBuf>) -> Self {
        let mut unique = Vec::new();
        for path in files {
            if !unique.contains(&path) {
                unique.push(path);
                if unique.len() == 12 {
                    break;
                }
            }
        }
        Self { files: unique }
    }

    pub(in crate::app) fn files(&self) -> &[PathBuf] {
        &self.files
    }

    pub(in crate::app) fn touch(&mut self, path: &Path) {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        self.files.retain(|item| item != &path);
        self.files.insert(0, path);
        self.files.truncate(12);
    }

    pub(in crate::app) fn remove(&mut self, path: &Path) -> bool {
        let previous_len = self.files.len();
        self.files.retain(|item| item != path);
        self.files.len() != previous_len
    }

    pub(in crate::app) fn clear(&mut self) {
        self.files.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_files_are_unique_newest_first_and_bounded() {
        let mut recent = RecentHistory::from_files(
            (0..12)
                .map(|index| PathBuf::from(format!("{index}.bin")))
                .collect(),
        );
        recent.touch(Path::new("6.bin"));
        assert_eq!(recent.files()[0], PathBuf::from("6.bin"));
        assert_eq!(recent.files().len(), 12);
        recent.touch(Path::new("new.bin"));
        assert_eq!(recent.files()[0], PathBuf::from("new.bin"));
        assert_eq!(recent.files().len(), 12);
    }

    #[test]
    fn saved_history_is_deduplicated_and_bounded_without_reordering() {
        let files = std::iter::once(PathBuf::from("first.bin"))
            .chain(std::iter::once(PathBuf::from("first.bin")))
            .chain((0..20).map(|index| PathBuf::from(format!("{index}.bin"))))
            .collect();
        let recent = RecentHistory::from_files(files);
        assert_eq!(recent.files().len(), 12);
        assert_eq!(recent.files()[0], PathBuf::from("first.bin"));
        assert_eq!(recent.files()[1], PathBuf::from("0.bin"));
    }
}
