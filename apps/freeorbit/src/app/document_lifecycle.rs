use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use freeorbit_core::{Document, FileSource, SessionId};

use crate::{document_tab::DocumentTab, ui::panels::structure::TemplateLibraryEntry};

/// File-backed document operations with no dependency on egui or application state.
/// This is also the boundary future script/MCP commands can call directly.
pub(crate) fn load_file(
    path: &Path,
    templates: &[TemplateLibraryEntry],
) -> Result<DocumentTab, String> {
    let source = FileSource::open(path).map_err(|error| error.to_string())?;
    let document = Document::with_path(Arc::new(source), path.to_path_buf());
    let mut tab = DocumentTab::from_file(document, path);
    tab.structure.auto_load_matching(templates, &tab.document);
    Ok(tab)
}

pub(crate) fn reload_file(tab: &mut DocumentTab) -> Result<SessionId, String> {
    let path = tab
        .document
        .path()
        .ok_or_else(|| "This document has no file to reload".to_owned())?
        .to_path_buf();
    let source = FileSource::open(&path).map_err(|error| error.to_string())?;
    let previous_session = tab.session_id;
    tab.reload_file_document(Document::with_path(Arc::new(source), path));
    Ok(previous_session)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RefreshResult {
    NotLive,
    Refreshed(&'static str),
}

pub(crate) fn refresh_live(tab: &mut DocumentTab) -> Result<RefreshResult, String> {
    if let Some(source) = tab.process_source.clone() {
        source.refresh().map_err(|error| error.to_string())?;
        tab.structure.document_reloaded();
        tab.clear_search_results();
        return Ok(RefreshResult::Refreshed(
            "Live process cache and memory map refreshed",
        ));
    }
    if let Some(source) = tab.raw_device_source.clone() {
        source.refresh();
        tab.structure.document_reloaded();
        tab.clear_search_results();
        return Ok(RefreshResult::Refreshed("Raw device cache refreshed"));
    }
    Ok(RefreshResult::NotLive)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SaveResult {
    pub(crate) export_only: bool,
    pub(crate) path: PathBuf,
}

pub(crate) fn save_to(tab: &mut DocumentTab, path: &Path) -> Result<SaveResult, String> {
    let export_only = tab.export_only();
    if export_only {
        tab.document.export_copy(path)
    } else {
        tab.document.save_as(path)
    }
    .map_err(|error| error.to_string())?;
    if !export_only {
        tab.name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("binary")
            .to_owned();
    }
    Ok(SaveResult {
        export_only,
        path: path.to_path_buf(),
    })
}

pub(crate) fn session_index(tabs: &[DocumentTab], session: SessionId) -> Option<usize> {
    tabs.iter().position(|tab| tab.session_id == session)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_lookup_survives_reordering() {
        let first = DocumentTab::untitled(1);
        let first_id = first.session_id;
        let second = DocumentTab::untitled(2);
        let tabs = vec![second, first];
        assert_eq!(session_index(&tabs, first_id), Some(1));
    }

    #[test]
    fn file_lifecycle_loads_saves_and_starts_a_new_reload_session() {
        let path = std::env::temp_dir().join(format!(
            "freeorbit-document-lifecycle-{}-{}.bin",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::write(&path, [1, 2, 3]).unwrap();

        let mut tab = load_file(&path, &[]).unwrap();
        let first_session = tab.session_id;
        tab.document.overwrite(1, &[9]).unwrap();
        save_to(&mut tab, &path).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), [1, 9, 3]);

        std::fs::write(&path, [7, 8]).unwrap();
        assert_eq!(reload_file(&mut tab).unwrap(), first_session);
        assert_ne!(tab.session_id, first_session);
        assert_eq!(tab.document.read(0, 2).unwrap(), [7, 8]);
        std::fs::remove_file(path).unwrap();
    }
}
