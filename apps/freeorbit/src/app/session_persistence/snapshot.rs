use crate::{
    document_tab::DocumentTab,
    persistence::{Workspace, WorkspaceBookmark, WorkspaceEdit, WorkspaceTab},
    ui::dock::DockTab,
};
use std::{path::Path, time::UNIX_EPOCH};

pub(in crate::app) fn build_workspace(
    source_tabs: &[DocumentTab],
    source_active_tab: usize,
    dock_state: &egui_dock::DockState<DockTab>,
) -> Result<Workspace, String> {
    snapshot(source_tabs, source_active_tab, dock_state, false)
}

pub(in crate::app) fn after_discard(
    source_tabs: &[DocumentTab],
    source_active_tab: usize,
    dock_state: &egui_dock::DockState<DockTab>,
) -> Result<Workspace, String> {
    snapshot(source_tabs, source_active_tab, dock_state, true)
}

fn snapshot(
    source_tabs: &[DocumentTab],
    source_active_tab: usize,
    dock_state: &egui_dock::DockState<DockTab>,
    discard: bool,
) -> Result<Workspace, String> {
    let mut tabs = Vec::new();
    let mut active_tab = 0;
    for (source_index, tab) in source_tabs.iter().enumerate() {
        if tab.process_source.is_some()
            || tab.raw_device_source.is_some()
            || tab.snapshot_origin.is_some()
            || (discard && tab.document.is_dirty() && tab.document.path().is_none())
        {
            continue;
        }
        if source_index <= source_active_tab {
            active_tab = tabs.len();
        }
        let recovery = if discard {
            Vec::new()
        } else {
            tab.document
                .recovery_edits(4096, 16 * 1024 * 1024)
                .map_err(|error| format!("{}: {error}", tab.name))?
                .into_iter()
                .map(|edit| WorkspaceEdit {
                    offset: edit.offset,
                    expected: edit.expected,
                    replacement: edit.replacement,
                })
                .collect()
        };
        let (file_length, modified_unix_nanos) = tab
            .document
            .path()
            .and_then(|path| std::fs::metadata(path).ok())
            .map_or((None, None), |metadata| {
                (Some(metadata.len()), file_modified_unix_nanos(&metadata))
            });
        tabs.push(WorkspaceTab {
            path: tab.document.path().map(Path::to_path_buf),
            file_length,
            file_modified_unix_nanos: modified_unix_nanos,
            name: tab.name.clone(),
            cursor: tab.view.cursor,
            selection_anchor: tab.view.selection_anchor,
            first_row: tab.view.first_row,
            bookmarks: tab
                .bookmarks
                .iter()
                .map(|bookmark| WorkspaceBookmark {
                    name: bookmark.name.clone(),
                    offset: bookmark.offset,
                })
                .collect(),
            recovery,
        });
    }
    Ok(Workspace {
        active_tab: active_tab.min(tabs.len().saturating_sub(1)),
        tabs,
        dock: Some(dock_state.clone()),
        ..Workspace::default()
    })
}

pub(super) fn file_modified_unix_nanos(metadata: &std::fs::Metadata) -> Option<u128> {
    metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::dock;

    #[test]
    fn discard_restores_disk_contents_and_drops_unsaved_scratch_buffers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("example.bin");
        std::fs::write(&path, b"original").unwrap();
        let mut file = crate::app::document_lifecycle::load_file(&path, &[]).unwrap();
        file.document.overwrite(0, b"X").unwrap();
        let mut scratch = DocumentTab::untitled(1);
        scratch.document.insert(0, b"scratch").unwrap();
        let tabs = [scratch, file];
        let state = after_discard(&tabs, 1, &dock::binary_preset()).unwrap();
        assert_eq!(state.tabs.len(), 1);
        assert!(state.tabs[0].recovery.is_empty());
        let restored = super::super::restore_workspace(state, &[]);
        assert_eq!(restored.tabs[0].document.read(0, 8).unwrap(), b"original");
        assert!(tabs[1].document.is_dirty());
    }

    #[test]
    fn snapshot_preserves_active_tab_and_each_tab_identity() {
        let tabs = (1..=3).map(DocumentTab::untitled).collect::<Vec<_>>();
        let workspace = build_workspace(&tabs, 1, &dock::binary_preset()).unwrap();
        assert_eq!(workspace.active_tab, 1);
        assert_eq!(workspace.tabs.len(), 3);
        assert_eq!(workspace.tabs[1].name, tabs[1].name);
    }
}
