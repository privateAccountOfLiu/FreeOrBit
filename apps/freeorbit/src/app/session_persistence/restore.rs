use super::snapshot::file_modified_unix_nanos;
use crate::{
    app::document_lifecycle,
    document_tab::{Bookmark, DocumentTab},
    persistence::Workspace,
    ui::{dock::DockTab, panels::structure::TemplateLibraryEntry},
};
use freeorbit_core::RecoveryEdit;

pub(in crate::app) struct RestoredWorkspace {
    pub(in crate::app) tabs: Vec<DocumentTab>,
    pub(in crate::app) active_tab: usize,
    pub(in crate::app) dock: Option<egui_dock::DockState<DockTab>>,
    pub(in crate::app) warnings: Vec<String>,
}

pub(in crate::app) fn restore_workspace(
    workspace: Workspace,
    templates: &[TemplateLibraryEntry],
) -> RestoredWorkspace {
    let Workspace {
        active_tab,
        tabs: saved_tabs,
        dock,
        ..
    } = workspace;
    let mut tabs = Vec::new();
    let mut warnings = Vec::new();
    let mut restored_active = 0;
    for (index, saved) in saved_tabs.into_iter().enumerate() {
        let mut tab = if let Some(path) = &saved.path {
            let metadata = match std::fs::metadata(path) {
                Ok(metadata) if metadata.is_file() => metadata,
                Ok(_) => {
                    warnings.push(format!("Workspace skipped non-file {}", path.display()));
                    continue;
                }
                Err(error) => {
                    warnings.push(format!("Workspace skipped {}: {error}", path.display()));
                    continue;
                }
            };
            let current_modified = file_modified_unix_nanos(&metadata);
            if !saved.recovery.is_empty()
                && (saved.file_length != Some(metadata.len())
                    || saved.file_modified_unix_nanos != current_modified)
            {
                warnings.push(format!(
                    "Workspace skipped changed file {} (autosave patch was not applied)",
                    path.display()
                ));
                continue;
            }
            match document_lifecycle::load_file(path, templates) {
                Ok(tab) => tab,
                Err(error) => {
                    warnings.push(format!("Workspace skipped {}: {error}", path.display()));
                    continue;
                }
            }
        } else {
            DocumentTab::untitled(tabs.len() + 1)
        };
        let edits = saved
            .recovery
            .into_iter()
            .map(|edit| RecoveryEdit {
                offset: edit.offset,
                expected: edit.expected,
                replacement: edit.replacement,
            })
            .collect::<Vec<_>>();
        if let Err(error) = tab.document.apply_recovery_edits(&edits) {
            warnings.push(format!(
                "Workspace patch for {} was rejected: {error}",
                saved.name
            ));
            continue;
        }
        tab.name = saved.name;
        tab.view.cursor = saved.cursor.min(tab.document.len());
        tab.view.selection_anchor = saved
            .selection_anchor
            .filter(|offset| *offset < tab.document.len());
        tab.view.first_row = saved.first_row;
        tab.bookmarks = saved
            .bookmarks
            .into_iter()
            .filter(|bookmark| bookmark.offset < tab.document.len())
            .map(|bookmark| Bookmark {
                name: bookmark.name,
                offset: bookmark.offset,
            })
            .collect();
        // Skipped entries before the selection must not shift it to the right.
        // If the selected tab is missing, prefer its surviving left neighbor.
        if index <= active_tab {
            restored_active = tabs.len();
        }
        tabs.push(tab);
    }
    let active_tab = restored_active;
    let dock = dock.filter(|dock| dock.find_tab(&DockTab::Documents).is_some());
    RestoredWorkspace {
        tabs,
        active_tab,
        dock,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::{WorkspaceBookmark, WorkspaceTab};

    #[test]
    fn externally_updated_clean_document_reopens_at_a_valid_offset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("changed.bin");
        std::fs::write(&path, b"12345").unwrap();
        let mut tab = crate::app::document_lifecycle::load_file(&path, &[]).unwrap();
        tab.view.cursor = 4;
        let state =
            super::super::build_workspace(&[tab], 0, &crate::ui::dock::binary_preset()).unwrap();
        std::fs::write(&path, b"ab").unwrap();
        let restored = restore_workspace(state, &[]);
        assert_eq!(restored.tabs[0].document.read(0, 3).unwrap(), b"ab");
        assert!(restored.tabs[0].view.cursor <= 2);
    }

    #[test]
    fn skipped_tabs_do_not_change_the_selected_document() {
        let source: Vec<_> = (1..=4).map(DocumentTab::untitled).collect();
        let mut state =
            super::super::build_workspace(&source, 2, &crate::ui::dock::binary_preset()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        state.tabs[0].path = Some(dir.path().join("missing.bin"));
        let restored = restore_workspace(state.clone(), &[]);
        assert_eq!(restored.tabs[restored.active_tab].name, "Untitled 3");
        state.tabs[2].path = Some(dir.path().join("also-missing.bin"));
        let restored = restore_workspace(state, &[]);
        assert_eq!(restored.tabs[restored.active_tab].name, "Untitled 2");
    }

    #[test]
    fn restore_clamps_view_state_and_rejects_dock_without_documents() {
        let workspace = Workspace {
            active_tab: 99,
            tabs: vec![WorkspaceTab {
                path: None,
                file_length: None,
                file_modified_unix_nanos: None,
                name: "Recovered memory".to_owned(),
                cursor: 99,
                selection_anchor: Some(42),
                first_row: 7,
                bookmarks: vec![WorkspaceBookmark {
                    name: "outside".to_owned(),
                    offset: 42,
                }],
                recovery: Vec::new(),
            }],
            dock: Some(egui_dock::DockState::new(vec![DockTab::Inspector])),
            ..Workspace::default()
        };

        let restored = restore_workspace(workspace, &[]);
        assert_eq!(restored.tabs.len(), 1);
        assert_eq!(restored.active_tab, 0);
        assert_eq!(restored.tabs[0].name, "Recovered memory");
        assert_eq!(restored.tabs[0].view.cursor, 0);
        assert_eq!(restored.tabs[0].view.selection_anchor, None);
        assert!(restored.tabs[0].bookmarks.is_empty());
        assert!(restored.dock.is_none());
        assert!(restored.warnings.is_empty());
    }
}
