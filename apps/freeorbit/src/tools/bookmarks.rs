use freeorbit_core::SessionId;
use std::path::Path;
mod model;
#[cfg(test)]
mod tests;
mod view;
pub(crate) use model::Bookmark;
use model::{bookmark_matches, parse_bookmarks_json, parse_offset};

#[derive(Default)]
pub(crate) struct BookmarksTool {
    session: Option<SessionId>,
    name: String,
    filter: String,
    selected: Vec<u64>,
    editing: Option<Bookmark>,
    edit_name: String,
    edit_offset: String,
    pending: Option<Vec<Bookmark>>,
    column_widths: Vec<f32>,
    message: Option<String>,
}

pub(crate) enum BookmarkAction {
    Import,
    Export,
    Navigate(u64),
}

pub(crate) struct BookmarkView<'a> {
    pub(crate) session: SessionId,
    pub(crate) document_len: u64,
    pub(crate) cursor: u64,
    pub(crate) bookmarks: &'a mut Vec<Bookmark>,
}

impl BookmarksTool {
    fn bind(&mut self, session: SessionId) {
        if self.session != Some(session) {
            self.clear_selection();
            self.editing = None;
            self.pending = None;
            self.message = None;
            self.session = Some(session);
        }
    }
    pub(crate) fn clear_selection(&mut self) {
        self.selected.clear();
    }
    pub(crate) fn take_message(&mut self) -> Option<String> {
        self.message.take()
    }

    pub(crate) fn import(&mut self, path: &Path, view: BookmarkView<'_>) -> Result<(), String> {
        self.bind(view.session);
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        let bookmarks = parse_bookmarks_json(&data, view.document_len)?;
        if bookmarks.is_empty() {
            return Err("No valid in-range bookmarks were found".into());
        }
        self.pending = Some(bookmarks);
        Ok(())
    }
    pub(crate) fn export(&self, path: &Path, bookmarks: &[Bookmark]) -> Result<(), String> {
        if bookmarks.is_empty() {
            return Err("There are no bookmarks to export".into());
        }
        let bytes =
            serde_json::to_vec_pretty(&serde_json::json!({"version": 1, "bookmarks": bookmarks}))
                .map_err(|e| e.to_string())?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        use std::io::Write;
        temporary.write_all(&bytes).map_err(|e| e.to_string())?;
        temporary.as_file().sync_all().map_err(|e| e.to_string())?;
        temporary.persist(path).map_err(|e| e.to_string())?;
        Ok(())
    }
    fn add(&mut self, view: &mut BookmarkView<'_>, name: String) {
        if view.cursor >= view.document_len {
            self.message = Some("Cannot bookmark the end-of-file position".into());
        } else if view.bookmarks.iter().any(|b| b.offset == view.cursor) {
            self.message = Some("A bookmark already exists at this offset".into());
        } else {
            view.bookmarks.push(Bookmark {
                name,
                offset: view.cursor,
            });
            view.bookmarks.sort_by_key(|b| b.offset);
            self.clear_selection();
        }
    }
    pub(crate) fn add_at_cursor(&mut self, mut view: BookmarkView<'_>) {
        self.bind(view.session);
        let name = format!("Bookmark {:X}", view.cursor);
        self.add(&mut view, name);
    }
    fn apply_import(&mut self, view: &mut BookmarkView<'_>, merge: bool) {
        let Some(mut imported) = self.pending.take() else {
            return;
        };
        imported.retain(|b| b.offset < view.document_len);
        if merge {
            for bookmark in imported {
                if !view.bookmarks.iter().any(|b| b.offset == bookmark.offset) {
                    view.bookmarks.push(bookmark);
                }
            }
        } else {
            *view.bookmarks = imported;
        }
        view.bookmarks.sort_by_key(|b| b.offset);
        self.editing = None;
        self.clear_selection();
    }
    fn start_edit(&mut self, bookmarks: &[Bookmark], offset: u64) {
        if let Some(bookmark) = bookmarks.iter().find(|b| b.offset == offset) {
            self.edit_name = bookmark.name.clone();
            self.edit_offset = format!("0x{:X}", bookmark.offset);
            self.editing = Some(bookmark.clone());
        }
    }
    fn apply_edit(&mut self, view: &mut BookmarkView<'_>) -> Result<(), String> {
        let original = self.editing.as_ref().ok_or("No bookmark is being edited")?;
        let index = view
            .bookmarks
            .iter()
            .position(|b| b == original)
            .ok_or("The original bookmark changed or was removed")?;
        let offset = parse_offset(&self.edit_offset)
            .ok_or("Bookmark offset must be a decimal or 0x-prefixed value")?;
        if offset >= view.document_len {
            return Err("Bookmark offset is outside the document".into());
        }
        if view
            .bookmarks
            .iter()
            .enumerate()
            .any(|(candidate, b)| candidate != index && b.offset == offset)
        {
            return Err("Another bookmark already uses this offset".into());
        }
        let name = if self.edit_name.trim().is_empty() {
            format!("0x{offset:X}")
        } else {
            self.edit_name.trim().to_owned()
        };
        view.bookmarks[index] = Bookmark { name, offset };
        view.bookmarks.sort_by_key(|b| b.offset);
        self.editing = None;
        self.clear_selection();
        Ok(())
    }
    pub(crate) fn preview_edit(&mut self, session: SessionId, bookmark: Bookmark) {
        self.bind(session);
        self.edit_name = bookmark.name.clone();
        self.edit_offset = format!("0x{:X}", bookmark.offset);
        self.editing = Some(bookmark);
    }
    pub(crate) fn preview_import(&mut self, session: SessionId, bookmarks: Vec<Bookmark>) {
        self.bind(session);
        self.pending = Some(bookmarks);
    }
}
