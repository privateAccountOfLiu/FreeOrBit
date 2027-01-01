use std::{path::Path, sync::Arc};

pub(crate) use crate::tools::bookmarks::Bookmark;
use eframe::egui;
use freeorbit_core::{
    AddressSpace, ByteSource, Document, DocumentViewState, MemorySource, ProcessMemorySource,
    RawDeviceSource, SessionCapabilities, SessionId, SessionKind, SessionMetadata, SnapshotSource,
};

use crate::tools::static_analysis::StaticAnalysisState;
use crate::ui::panels::structure::StructurePanelState;

mod structure;

const DEFAULT_BYTES_PER_ROW: u64 = 16;

#[derive(Debug, Clone, Copy)]
pub(crate) struct MemorySnapshotOrigin {
    pub(crate) pid: u32,
    pub(crate) start: u64,
    pub(crate) live_session_id: SessionId,
}

pub(crate) struct DocumentTab {
    pub(crate) session_id: SessionId,
    pub(crate) document: Document,
    pub(crate) name: String,
    pub(crate) view: DocumentViewState,
    pub(crate) pending_nibble: Option<u8>,
    pub(crate) bookmarks: Vec<Bookmark>,
    pub(crate) search_results: Vec<u64>,
    pub(crate) active_result: Option<usize>,
    pub(crate) reveal_cursor: bool,
    pub(crate) dragging_selection: bool,
    pub(crate) visible_rows: u64,
    pub(crate) structure: StructurePanelState,
    pub(crate) process_source: Option<Arc<ProcessMemorySource>>,
    pub(crate) raw_device_source: Option<Arc<RawDeviceSource>>,
    pub(crate) address_base: Option<u64>,
    pub(crate) snapshot_origin: Option<MemorySnapshotOrigin>,
    pub(crate) static_analysis: StaticAnalysisState,
}

impl DocumentTab {
    pub(crate) fn session_metadata(&self) -> SessionMetadata {
        let (kind, address_space) = if self.process_source.is_some() {
            (SessionKind::Process, AddressSpace::VirtualAddress)
        } else if self.raw_device_source.is_some() {
            (SessionKind::Disk, AddressSpace::DeviceOffset)
        } else if self.snapshot_origin.is_some() {
            (SessionKind::Snapshot, AddressSpace::VirtualAddress)
        } else if self.document.path().is_some() {
            (SessionKind::File, AddressSpace::FileOffset)
        } else {
            (SessionKind::Untitled, AddressSpace::FileOffset)
        };
        let mut capabilities = SessionCapabilities::READ
            .union(SessionCapabilities::EDIT_OVERLAY)
            .union(SessionCapabilities::EXPORT_COPY)
            .union(SessionCapabilities::SNAPSHOT);
        if self.can_resize() {
            capabilities = capabilities.union(SessionCapabilities::RESIZE);
        }
        if self.document.path().is_some() {
            capabilities = capabilities.union(SessionCapabilities::SAVE_FILE);
        }
        if self.document.source_capabilities().refreshable {
            capabilities = capabilities.union(SessionCapabilities::REFRESH);
        }
        SessionMetadata {
            id: self.session_id,
            kind,
            address_space,
            capabilities,
            display_name: self.name.clone(),
            source_generation: self.document.source_generation(),
        }
    }

    pub(crate) fn job_owner(&self) -> freeorbit_core::JobOwner {
        freeorbit_core::JobOwner {
            session_id: self.session_id,
            revision: self.document.revision(),
            source_generation: self.document.source_generation(),
        }
    }

    pub(crate) fn set_search_results(&mut self, offsets: Vec<u64>) {
        self.search_results = offsets;
        self.active_result = (!self.search_results.is_empty()).then_some(0);
    }

    pub(crate) fn clear_search_results(&mut self) {
        self.search_results.clear();
        self.active_result = None;
    }

    pub(crate) fn select_search_result(&mut self, index: usize) -> Option<u64> {
        let offset = *self.search_results.get(index)?;
        self.active_result = Some(index);
        self.move_cursor(offset, false);
        self.view.show_offset(offset);
        Some(offset)
    }

    pub(crate) fn step_search_result(&mut self, backwards: bool) -> Option<u64> {
        if self.search_results.is_empty() {
            return None;
        }
        let current = self.active_result.unwrap_or(0);
        let next = if backwards {
            current
                .checked_sub(1)
                .unwrap_or(self.search_results.len() - 1)
        } else {
            (current + 1) % self.search_results.len()
        };
        self.select_search_result(next)
    }

    pub(crate) fn untitled(number: usize) -> Self {
        let session_id = SessionId::new();
        Self {
            session_id,
            document: Document::new(Arc::new(MemorySource::default())),
            name: if number == 1 {
                "Untitled".to_owned()
            } else {
                format!("Untitled {number}")
            },
            view: DocumentViewState::new(session_id, DEFAULT_BYTES_PER_ROW),
            pending_nibble: None,
            bookmarks: Vec::new(),
            search_results: Vec::new(),
            active_result: None,
            reveal_cursor: true,
            dragging_selection: false,
            visible_rows: 1,
            structure: StructurePanelState::default(),
            process_source: None,
            raw_device_source: None,
            address_base: None,
            snapshot_origin: None,
            static_analysis: StaticAnalysisState::default(),
        }
    }

    pub(crate) fn from_file(document: Document, path: &Path) -> Self {
        let mut tab = Self::untitled(1);
        tab.document = document;
        tab.name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("binary")
            .to_owned();
        tab
    }

    pub(crate) fn from_process(source: Arc<ProcessMemorySource>, name: String) -> Self {
        let document = Document::new(source.clone());
        let mut tab = Self::untitled(1);
        tab.document = document;
        tab.name = name;
        tab.address_base = Some(source.base_address());
        tab.process_source = Some(source);
        tab
    }

    /// Replacing the backing document starts a new session epoch: revisions and
    /// source generations of a fresh Document may both restart at zero.
    pub(crate) fn reload_file_document(&mut self, document: Document) {
        self.document = document;
        self.session_id = SessionId::new();
        self.view
            .rebind_session(self.session_id, self.document.len());
        self.pending_nibble = None;
        self.clear_search_results();
        self.reveal_cursor = true;
        self.structure.document_reloaded();
        self.static_analysis.cache.invalidate();
    }

    pub(crate) fn from_memory_snapshot(
        bytes: Vec<u8>,
        pid: u32,
        start: u64,
        live_session_id: SessionId,
    ) -> Self {
        let len = bytes.len();
        let mut tab = Self::untitled(1);
        tab.document = Document::new(Arc::new(SnapshotSource::new(bytes)));
        tab.name = format!("PID {pid} · 0x{start:016X} · {len} B SNAPSHOT");
        tab.address_base = Some(start);
        tab.snapshot_origin = Some(MemorySnapshotOrigin {
            pid,
            start,
            live_session_id,
        });
        tab
    }

    pub(crate) fn from_raw_device(source: Arc<RawDeviceSource>) -> Self {
        let path = source.path().to_owned();
        let base = source.base_offset();
        let length = source.len();
        let mut tab = Self::untitled(1);
        tab.document = Document::new(source.clone());
        tab.name = format!("{path} @ 0x{base:X} · {length} B · READ ONLY");
        tab.address_base = Some(base);
        tab.raw_device_source = Some(source);
        tab
    }

    pub(crate) fn is_reusable_blank(&self) -> bool {
        self.document.path().is_none() && self.document.is_empty() && !self.document.is_dirty()
    }

    pub(crate) fn can_resize(&self) -> bool {
        self.document.source_capabilities().resizable
    }

    pub(crate) fn export_only(&self) -> bool {
        self.process_source.is_some() || self.raw_device_source.is_some()
    }

    pub(crate) fn suggested_export_name(&self) -> String {
        if let Some(source) = &self.raw_device_source {
            return format!(
                "device-slice-{:X}-{}.bin",
                source.base_offset(),
                self.document.len()
            );
        }
        if let Some(origin) = self.snapshot_origin {
            return format!("pid-{}-{:X}-snapshot.bin", origin.pid, origin.start);
        }
        if let Some(source) = &self.process_source {
            return format!("pid-{}-memory.bin", source.pid());
        }
        self.name.clone()
    }

    pub(crate) fn display_address(&self, offset: u64) -> u64 {
        self.address_base
            .map_or(offset, |base| base.saturating_add(offset))
    }

    pub(crate) fn selection(&self) -> Option<(u64, u64)> {
        self.view.selection()
    }

    pub(crate) fn selection_len(&self) -> u64 {
        self.selection().map_or(0, |(start, end)| end - start)
    }

    pub(crate) fn selection_or_cursor(&self) -> Option<(u64, u64)> {
        self.selection().or_else(|| {
            (self.view.cursor < self.document.len())
                .then_some((self.view.cursor, self.view.cursor + 1))
        })
    }

    pub(crate) fn clear_selection(&mut self) {
        self.view.clear_selection();
    }

    pub(crate) fn select_to(&mut self, offset: u64) {
        self.view.select_to(offset, self.document.len());
    }

    pub(crate) fn move_cursor(&mut self, offset: u64, extend: bool) {
        self.view.move_cursor(offset, self.document.len(), extend);
        self.pending_nibble = None;
        self.reveal_cursor = true;
    }

    pub(crate) fn delete_selection(&mut self) -> Result<bool, String> {
        let Some((start, end)) = self.selection() else {
            return Ok(false);
        };
        self.document
            .delete(start, end - start)
            .map_err(|error| error.to_string())?;
        self.view.cursor = start;
        self.clear_selection();
        Ok(true)
    }

    pub(crate) fn replace_selection(&mut self, data: &[u8]) -> Result<(), String> {
        if let Some((start, end)) = self.selection() {
            self.document
                .replace(start, end - start, data)
                .map_err(|error| error.to_string())?;
            self.view.cursor = start + data.len() as u64;
            self.clear_selection();
        } else if self.view.insert_mode || self.view.cursor == self.document.len() {
            self.document
                .insert(self.view.cursor, data)
                .map_err(|error| error.to_string())?;
            self.view.cursor += data.len() as u64;
        } else {
            let overwrite = (self.document.len() - self.view.cursor).min(data.len() as u64);
            self.document
                .replace(self.view.cursor, overwrite, data)
                .map_err(|error| error.to_string())?;
            self.view.cursor += data.len() as u64;
        }
        self.pending_nibble = None;
        Ok(())
    }

    pub(crate) fn input_hex_nibble(&mut self, nibble: u8) -> Result<(), String> {
        if self.pending_nibble.is_some() {
            let current = self
                .document
                .read(self.view.cursor, 1)
                .map_err(|error| error.to_string())?
                .first()
                .copied()
                .unwrap_or(0);
            self.document
                .overwrite(self.view.cursor, &[(current & 0xF0) | nibble])
                .map_err(|error| error.to_string())?;
            self.pending_nibble = None;
            self.view.cursor = (self.view.cursor + 1).min(self.document.len());
            self.reveal_cursor = true;
            return Ok(());
        }

        let offset = self
            .selection()
            .map_or(self.view.cursor, |(start, _)| start);
        let low =
            if self.selection().is_some() || self.view.insert_mode || offset == self.document.len()
            {
                0
            } else {
                self.document
                    .read(offset, 1)
                    .map_err(|error| error.to_string())?
                    .first()
                    .copied()
                    .unwrap_or(0)
                    & 0x0F
            };
        let byte = (nibble << 4) | low;
        if let Some((start, end)) = self.selection() {
            self.document
                .replace(start, end - start, &[byte])
                .map_err(|error| error.to_string())?;
            self.view.cursor = start;
            self.clear_selection();
        } else if self.view.insert_mode || self.view.cursor == self.document.len() {
            self.document
                .insert(self.view.cursor, &[byte])
                .map_err(|error| error.to_string())?;
        } else {
            self.document
                .overwrite(self.view.cursor, &[byte])
                .map_err(|error| error.to_string())?;
        }
        self.pending_nibble = Some(nibble);
        self.reveal_cursor = true;
        Ok(())
    }

    pub(crate) fn is_selected(&self, offset: u64) -> bool {
        self.selection()
            .is_some_and(|(start, end)| start <= offset && offset < end)
    }

    pub(crate) fn reveal_cursor_if_requested(&mut self, visible_rows: u64) {
        if !self.reveal_cursor {
            return;
        }
        let row = self.view.cursor / self.view.bytes_per_row;
        if row < self.view.first_row {
            self.view.first_row = row;
        } else if row >= self.view.first_row + visible_rows {
            self.view.first_row = row.saturating_sub(visible_rows.saturating_sub(1));
        }
        self.reveal_cursor = false;
    }

    pub(crate) fn keyboard_target(&self, key: egui::Key, command: bool) -> Option<u64> {
        let len = self.document.len();
        if len == 0 {
            return Some(0);
        }
        let last = len - 1;
        let row_start = self.view.cursor / self.view.bytes_per_row * self.view.bytes_per_row;
        match key {
            egui::Key::Home => Some(if command { 0 } else { row_start }),
            egui::Key::End => Some(if command {
                last
            } else {
                row_start
                    .saturating_add(self.view.bytes_per_row.saturating_sub(1))
                    .min(last)
            }),
            egui::Key::PageUp => Some(
                self.view
                    .cursor
                    .saturating_sub(self.visible_rows.saturating_mul(self.view.bytes_per_row)),
            ),
            egui::Key::PageDown => Some(
                self.view
                    .cursor
                    .saturating_add(self.visible_rows.saturating_mul(self.view.bytes_per_row))
                    .min(last),
            ),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(data: &[u8]) -> DocumentTab {
        let mut tab = DocumentTab::untitled(1);
        tab.document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
        tab
    }

    #[test]
    fn script_metadata_tracks_session_kind_and_explicit_capabilities() {
        let untitled = tab(&[1, 2]);
        let metadata = untitled.session_metadata();
        assert_eq!(metadata.kind, SessionKind::Untitled);
        assert_eq!(metadata.address_space, AddressSpace::FileOffset);
        assert!(
            metadata
                .capabilities
                .contains(SessionCapabilities::EDIT_OVERLAY)
        );
        assert!(metadata.capabilities.contains(SessionCapabilities::RESIZE));
        assert!(
            !metadata
                .capabilities
                .contains(SessionCapabilities::SAVE_FILE)
        );

        let snapshot = DocumentTab::from_memory_snapshot(vec![1], 7, 0x1000, untitled.session_id);
        let metadata = snapshot.session_metadata();
        assert_eq!(metadata.kind, SessionKind::Snapshot);
        assert_eq!(metadata.address_space, AddressSpace::VirtualAddress);
        assert!(
            !metadata
                .capabilities
                .contains(SessionCapabilities::SAVE_FILE)
        );
    }

    #[test]
    fn first_nibble_updates_document_immediately() {
        let mut tab = tab(&[0x3C]);

        tab.input_hex_nibble(0xA).unwrap();

        assert_eq!(tab.document.read(0, 1).unwrap(), [0xAC]);
        assert_eq!(tab.pending_nibble, Some(0xA));
        assert_eq!(tab.view.cursor, 0);
    }

    #[test]
    fn second_nibble_completes_byte_and_advances_cursor() {
        let mut tab = tab(&[0x3C, 0x44]);

        tab.input_hex_nibble(0xA).unwrap();
        tab.input_hex_nibble(0x5).unwrap();

        assert_eq!(tab.document.read(0, 2).unwrap(), [0xA5, 0x44]);
        assert_eq!(tab.pending_nibble, None);
        assert_eq!(tab.view.cursor, 1);
    }

    #[test]
    fn first_nibble_at_eof_inserts_visible_byte() {
        let mut tab = tab(&[]);

        tab.input_hex_nibble(0xF).unwrap();

        assert_eq!(tab.document.read(0, 1).unwrap(), [0xF0]);
        assert_eq!(tab.pending_nibble, Some(0xF));
        assert_eq!(tab.view.cursor, 0);
    }

    #[test]
    fn selection_range_includes_anchor_and_active_byte() {
        let mut tab = tab(&[0; 16]);
        tab.view.cursor = 10;
        tab.select_to(14);
        assert_eq!(tab.selection(), Some((10, 15)));

        tab.view.cursor = 6;
        assert_eq!(tab.selection(), Some((6, 11)));
    }

    #[test]
    fn cursor_range_falls_back_to_one_byte() {
        let mut tab = tab(&[0x10, 0x20]);
        tab.view.cursor = 1;
        assert_eq!(tab.selection_or_cursor(), Some((1, 2)));
        tab.view.cursor = 2;
        assert_eq!(tab.selection_or_cursor(), None);
    }

    #[test]
    fn keyboard_navigation_uses_rows_pages_and_document_edges() {
        let mut tab = tab(&[0; 100]);
        tab.view.bytes_per_row = 16;
        tab.visible_rows = 3;
        tab.view.cursor = 37;
        assert_eq!(tab.keyboard_target(egui::Key::Home, false), Some(32));
        assert_eq!(tab.keyboard_target(egui::Key::End, false), Some(47));
        assert_eq!(tab.keyboard_target(egui::Key::Home, true), Some(0));
        assert_eq!(tab.keyboard_target(egui::Key::End, true), Some(99));
        assert_eq!(tab.keyboard_target(egui::Key::PageUp, false), Some(0));
        assert_eq!(tab.keyboard_target(egui::Key::PageDown, false), Some(85));
        tab.view.cursor = 90;
        assert_eq!(tab.keyboard_target(egui::Key::PageDown, false), Some(99));
    }

    #[test]
    fn search_navigation_keeps_result_cursor_and_viewport_in_sync() {
        let mut tab = tab(&[0; 64]);
        tab.set_search_results(vec![3, 22, 49]);
        assert_eq!(tab.active_result, Some(0));
        assert_eq!(tab.step_search_result(false), Some(22));
        assert_eq!(
            (tab.active_result, tab.view.cursor, tab.view.first_row),
            (Some(1), 22, 1)
        );
        assert_eq!(tab.step_search_result(false), Some(49));
        assert_eq!(tab.step_search_result(false), Some(3));
        assert_eq!(tab.step_search_result(true), Some(49));
        assert_eq!(tab.select_search_result(99), None);
        assert_eq!(tab.active_result, Some(2));
        tab.clear_search_results();
        assert_eq!(tab.step_search_result(false), None);
        assert_eq!(tab.active_result, None);
    }
}
