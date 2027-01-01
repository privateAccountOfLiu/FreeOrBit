use std::fmt;
use std::num::NonZeroU64;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_VIEW_ID: AtomicU64 = AtomicU64::new(1);

macro_rules! stable_id {
    ($name:ident, $counter:ident) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(NonZeroU64);

        impl $name {
            pub fn new() -> Self {
                let value = $counter.fetch_add(1, Ordering::Relaxed).max(1);
                Self(NonZeroU64::new(value).expect("stable IDs are non-zero"))
            }

            pub const fn get(self) -> u64 {
                self.0.get()
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter
                    .debug_tuple(stringify!($name))
                    .field(&self.get())
                    .finish()
            }
        }
    };
}

stable_id!(SessionId, NEXT_SESSION_ID);
stable_id!(ViewId, NEXT_VIEW_ID);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionKind {
    Untitled,
    File,
    Process,
    Snapshot,
    Disk,
    Volume,
    Android,
    Remote,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AddressSpace {
    FileOffset,
    VirtualAddress,
    RelativeVirtualAddress,
    PhysicalAddress,
    DeviceOffset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionCapabilities(u32);

impl SessionCapabilities {
    pub const READ: Self = Self(1 << 0);
    pub const EDIT_OVERLAY: Self = Self(1 << 1);
    pub const RESIZE: Self = Self(1 << 2);
    pub const REFRESH: Self = Self(1 << 3);
    pub const SAVE_FILE: Self = Self(1 << 4);
    pub const EXPORT_COPY: Self = Self(1 << 5);
    pub const WRITE_BACK: Self = Self(1 << 6);
    pub const SNAPSHOT: Self = Self(1 << 7);

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn contains(self, capability: Self) -> bool {
        self.0 & capability.0 == capability.0
    }

    pub const fn union(self, capability: Self) -> Self {
        Self(self.0 | capability.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMetadata {
    pub id: SessionId,
    pub kind: SessionKind,
    pub address_space: AddressSpace,
    pub capabilities: SessionCapabilities,
    pub display_name: String,
    pub source_generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentViewState {
    pub id: ViewId,
    pub session_id: SessionId,
    pub cursor: u64,
    pub selection_anchor: Option<u64>,
    pub first_row: u64,
    pub bytes_per_row: u64,
    pub insert_mode: bool,
}

impl DocumentViewState {
    pub fn new(session_id: SessionId, bytes_per_row: u64) -> Self {
        Self {
            id: ViewId::new(),
            session_id,
            cursor: 0,
            selection_anchor: None,
            first_row: 0,
            bytes_per_row: bytes_per_row.max(1),
            insert_mode: false,
        }
    }

    /// A replacement document starts a new view epoch even when its revision
    /// and source generation happen to restart at the same values.
    pub fn rebind_session(&mut self, session_id: SessionId, document_len: u64) {
        self.id = ViewId::new();
        self.session_id = session_id;
        self.cursor = self.cursor.min(document_len);
        self.selection_anchor = None;
        self.first_row = self.cursor / self.bytes_per_row;
    }

    pub fn selection(&self) -> Option<(u64, u64)> {
        let anchor = self.selection_anchor?;
        (anchor != self.cursor).then_some((
            anchor.min(self.cursor),
            anchor.max(self.cursor).saturating_add(1),
        ))
    }

    pub fn clear_selection(&mut self) {
        self.selection_anchor = None;
    }

    pub fn select_to(&mut self, offset: u64, document_len: u64) {
        if document_len == 0 {
            return;
        }
        let last = document_len - 1;
        self.selection_anchor.get_or_insert(self.cursor.min(last));
        self.cursor = offset.min(last);
    }

    pub fn move_cursor(&mut self, offset: u64, document_len: u64, extend: bool) {
        if extend {
            self.select_to(offset, document_len);
        } else {
            self.cursor = offset.min(document_len);
            self.clear_selection();
        }
    }

    pub fn show_offset(&mut self, offset: u64) {
        self.first_row = offset / self.bytes_per_row;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_ids_are_non_zero_and_unique() {
        let first = SessionId::new();
        let second = SessionId::new();
        assert_ne!(first, second);
        assert_ne!(first.get(), 0);
    }

    #[test]
    fn view_rebinding_keeps_position_but_refreshes_identity_and_selection() {
        let first_session = SessionId::new();
        let mut view = DocumentViewState::new(first_session, 16);
        let first_view = view.id;
        view.move_cursor(12, 64, false);
        view.select_to(20, 64);
        assert_eq!(view.selection(), Some((12, 21)));

        let next_session = SessionId::new();
        view.rebind_session(next_session, 10);
        assert_ne!(view.id, first_view);
        assert_eq!(view.session_id, next_session);
        assert_eq!(view.cursor, 10);
        assert_eq!(view.first_row, 0);
        assert_eq!(view.selection(), None);
    }

    #[test]
    fn capabilities_are_explicit_and_composable() {
        let capabilities = SessionCapabilities::READ.union(SessionCapabilities::EXPORT_COPY);
        assert!(capabilities.contains(SessionCapabilities::READ));
        assert!(capabilities.contains(SessionCapabilities::EXPORT_COPY));
        assert!(!capabilities.contains(SessionCapabilities::WRITE_BACK));
    }
}
