//! Per-view bounded page/index state, separate for installed and draft trees.
use super::*;
pub(in crate::ui::panels::structure) struct CachedPage {
    pub start: u64,
    pub len: usize,
    pub next: Option<u64>,
    pub page_size: usize,
    pub history: Vec<u64>,
    pub diagnostics: Vec<freeorbit_core::Diagnostic>,
    pub(super) ticket: u64,
}

pub(in crate::ui::panels::structure) struct PageState {
    pub selected: Option<String>,
    pub index: String,
    pub page_size: usize,
    pub error: Option<String>,
    pub pending: Option<PageTarget>,
    pub loaded: BTreeMap<String, CachedPage>,
    pub indices: BTreeMap<String, LayoutIndex>,
    pub extents: freeorbit_core::TemplateExtents,
    pub seeking: Option<SeekingPage>,
    pub paused: bool,
}

pub(in crate::ui::panels::structure) struct SeekingPage {
    pub path: String,
    pub start: u64,
    pub page_size: usize,
    pub position: Option<freeorbit_core::LayoutArrayPosition>,
}

impl Default for PageState {
    fn default() -> Self {
        Self {
            selected: None,
            index: "0".into(),
            page_size: 16,
            error: None,
            pending: None,
            loaded: BTreeMap::new(),
            indices: BTreeMap::new(),
            extents: Default::default(),
            seeking: None,
            paused: false,
        }
    }
}
