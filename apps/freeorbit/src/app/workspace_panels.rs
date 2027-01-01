//! One persistent dock tree. Focus mode renders one panel from it without
//! moving tabs, changing split fractions or saving a temporary layout.
use crate::ui::dock::{self, DockTab, LayoutMode};
use egui_dock::{DockState, NodeIndex};

type Tree = DockState<DockTab>;

#[derive(Clone, Copy, Debug)]
pub(super) enum PanelChange {
    Reveal(DockTab),
    Close(DockTab),
}

pub(super) struct WorkspacePanels {
    // egui_dock borrows the tree while its viewer handles panel input.
    tree: Option<Tree>,
    pending: Vec<PanelChange>,
    pub(super) mode: LayoutMode,
    compact: bool,
    selected: Option<DockTab>,
}

impl Default for WorkspacePanels {
    fn default() -> Self {
        dock::binary_preset().into()
    }
}

impl From<Tree> for WorkspacePanels {
    fn from(tree: Tree) -> Self {
        Self {
            tree: Some(tree),
            pending: Vec::new(),
            mode: LayoutMode::Auto,
            compact: false,
            selected: None,
        }
    }
}

impl WorkspacePanels {
    pub(super) fn tree(&self) -> &Tree {
        self.tree.as_ref().expect("dock tree outside the viewer")
    }

    pub(super) fn reset(&mut self, tree: Tree) {
        self.tree = Some(tree);
        self.selected = None;
    }

    pub(super) fn begin_render(&mut self) -> Tree {
        self.tree.take().expect("only one dock viewer per frame")
    }

    pub(super) fn end_render(&mut self, tree: Tree) -> bool {
        self.tree = Some(tree);
        let mut changed = false;
        for request in std::mem::take(&mut self.pending) {
            changed |= self.request(request);
        }
        changed
    }

    pub(super) fn contains(&self, tab: DockTab) -> bool {
        self.tree().find_tab(&tab).is_some()
    }

    pub(super) fn adapt(&mut self, width: f32) {
        self.compact = match self.mode {
            LayoutMode::Auto => width < 920.0,
            LayoutMode::Split => false,
            LayoutMode::Focus => true,
        };
        if !self.compact {
            self.selected = None;
        }
    }

    pub(super) fn single_panel(&self) -> Option<DockTab> {
        if !self.compact {
            return None;
        }
        let tree = self.tree();
        let center = tree
            .find_tab(&DockTab::Documents)
            .and_then(|path| tree.leaf(path.node_path()).ok())
            .and_then(|leaf| leaf.tabs.get(leaf.active.0))
            .copied();
        Some(
            self.selected
                .filter(|tab| self.contains(*tab))
                .or(center)
                .unwrap_or(DockTab::Documents),
        )
    }

    pub(super) fn visible(&self, tab: DockTab) -> bool {
        if let Some(active) = self.single_panel() {
            return tab == active;
        }
        let tree = self.tree();
        tree.find_tab(&tab).is_some_and(|path| {
            tree.leaf(path.node_path())
                .is_ok_and(|leaf| leaf.active == path.tab && !leaf.collapsed)
        })
    }

    /// Returns true only for a structural edit, never for a focus change.
    pub(super) fn request(&mut self, change: PanelChange) -> bool {
        let Some(tree) = self.tree.as_mut() else {
            self.pending.push(change);
            return false;
        };
        match change {
            PanelChange::Close(tab) => {
                if tab == DockTab::Documents {
                    return false;
                }
                if let Some(path) = tree.find_tab(&tab) {
                    tree.remove_tab(path);
                    if self.selected == Some(tab) {
                        self.selected = None;
                    }
                    return true;
                }
                false
            }
            PanelChange::Reveal(tab) => {
                let changed = reveal(tree, tab);
                self.selected = Some(tab);
                changed
            }
        }
    }
}

fn reveal(tree: &mut Tree, tab: DockTab) -> bool {
    use DockTab::*;
    // Static reports require the same working width as the document.
    if tab == StaticAnalysis
        && let (Some(report), Some(editor)) = (tree.find_tab(&tab), tree.find_tab(&Documents))
        && report.node_path() != editor.node_path()
    {
        tree.remove_tab(report);
    }
    let added = tree.find_tab(&tab).is_none();
    if added {
        let group: &[DockTab] = match tab {
            Inspector | Checksum => &[Inspector, Checksum],
            Explorer | Bookmarks | SearchResults | Structure => {
                &[Explorer, Bookmarks, SearchResults, Structure]
            }
            _ => &[Documents],
        };
        if let Some(leaf) = group
            .iter()
            .find_map(|anchor| tree.find_tab(anchor))
            .and_then(|path| tree.leaf_mut(path.node_path()).ok())
        {
            leaf.append_tab(tab);
        } else if tree.main_surface().is_empty() || group == [Documents] {
            tree.push_to_first_leaf(tab);
        } else if group[0] == Inspector {
            tree.main_surface_mut()
                .split_right(NodeIndex::root(), 0.74, vec![tab]);
        } else {
            tree.main_surface_mut()
                .split_left(NodeIndex::root(), 0.22, vec![tab]);
        }
    }
    if let Some(path) = tree.find_tab(&tab) {
        let _ = tree.set_active_tab(path);
        if let Ok(leaf) = tree.leaf_mut(path.node_path()) {
            leaf.collapsed = false;
        }
        tree.set_focused_node_and_surface(path.node_path());
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;
    use DockTab::*;
    use PanelChange::{Close, Reveal};

    #[test]
    fn same_group_switches_active_tab_without_editing_layout() {
        let mut panels = WorkspacePanels::default();
        assert!(panels.contains(Checksum) && !panels.visible(Checksum));
        assert!(!panels.request(Reveal(Checksum)));
        assert!(panels.visible(Checksum) && !panels.visible(Inspector));
        let path = panels.tree().find_tab(&Checksum).unwrap().node_path();
        assert_eq!(panels.tree().focused_leaf(), Some(path));
        assert!(panels.request(Close(Inspector)));
        assert!(panels.request(Reveal(Inspector)));
        assert_eq!(
            panels.tree().find_tab(&Inspector).unwrap().node_path(),
            path
        );
        assert!(!panels.request(Close(Documents)));
        assert!(panels.visible(Documents));
    }

    #[test]
    fn panel_navigation_during_render_replays_on_real_tree() {
        let mut panels = WorkspacePanels::default();
        let tree = panels.begin_render();
        panels.request(Reveal(SearchResults));
        panels.request(Reveal(Disassembly));
        assert!(panels.end_render(tree));
        assert!(panels.visible(Disassembly));
        assert!(panels.visible(SearchResults));
        assert!(panels.visible(Inspector));
        assert!(!panels.visible(Documents));
        assert_eq!(panels.tree().iter_all_tabs().count(), 8);
        let tree = panels.begin_render();
        panels.request(Reveal(Documents));
        assert!(!panels.end_render(tree));
        assert!(panels.visible(Documents));
    }

    #[test]
    fn resizing_preserves_custom_split_and_full_serialized_layout() {
        let mut tree = dock::binary_preset();
        let egui_dock::Node::Horizontal(split) = &mut tree.main_surface_mut()[NodeIndex::root()]
        else {
            panic!()
        };
        split.fraction = 0.635;
        dock::sanitize_for_serde(&mut tree);
        let before = serde_json::to_string(&tree).unwrap();
        let mut panels = WorkspacePanels::from(tree);
        panels.adapt(800.0);
        assert_eq!(panels.single_panel(), Some(Documents));
        assert_eq!(serde_json::to_string(panels.tree()).unwrap(), before);
        assert!(!panels.request(Reveal(Checksum)));
        assert!(panels.visible(Checksum) && !panels.visible(Documents));
        panels.adapt(1360.0);
        assert!(panels.visible(Documents) && panels.visible(Checksum));
        let restored: Tree =
            serde_json::from_str(&serde_json::to_string(panels.tree()).unwrap()).unwrap();
        assert_eq!(restored.iter_leaves().count(), 3);
        let egui_dock::Node::Horizontal(split) = &restored.main_surface()[NodeIndex::root()] else {
            panic!()
        };
        assert_eq!(split.fraction, 0.635);
    }

    #[test]
    fn focus_override_and_closed_tabs_have_a_way_back() {
        let mut panels = WorkspacePanels {
            mode: LayoutMode::Focus,
            ..Default::default()
        };
        panels.adapt(1600.0);
        panels.request(Reveal(Inspector));
        panels.request(Close(Inspector));
        assert_eq!(panels.single_panel(), Some(Documents));
        panels.mode = LayoutMode::Split;
        panels.adapt(720.0);
        assert_eq!(panels.single_panel(), None);
        panels.request(Close(Checksum));
        panels.request(Reveal(Checksum));
        panels.request(Reveal(Inspector));
        assert_eq!(panels.tree().iter_leaves().count(), 3);
        assert!(panels.visible(Inspector));
    }
}
