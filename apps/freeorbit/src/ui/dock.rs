//! egui_dock docking layout: tab identity, workspace presets, serde glue.

use egui_dock::{DockState, NodeIndex};
use serde::{Deserialize, Serialize};

use crate::persistence::WorkspaceLayout;
use crate::ui::i18n::Language;
use crate::ui::i18n::localized;

/// Session-only override. Workspace persistence always stores the original tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum LayoutMode {
    #[default]
    Auto,
    Split,
    Focus,
}

/// Every dockable area. `Documents` is the central hex-editor tab and can
/// never be closed; the rest are tool panels the View menu can toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DockTab {
    Documents,
    Explorer,
    Bookmarks,
    SearchResults,
    Structure,
    StaticAnalysis,
    Inspector,
    Checksum,
    Compare,
    Disassembly,
}

impl DockTab {
    /// Toggleable tool panels (everything except the central Documents tab),
    /// in View-menu order.
    pub const ALL: &'static [DockTab] = &[
        DockTab::Explorer,
        DockTab::Bookmarks,
        DockTab::SearchResults,
        DockTab::Structure,
        DockTab::StaticAnalysis,
        DockTab::Inspector,
        DockTab::Checksum,
        DockTab::Compare,
        DockTab::Disassembly,
    ];

    pub fn title(self, language: Language) -> &'static str {
        match self {
            DockTab::Documents => localized(language, "Documents", "文档"),
            DockTab::Explorer => localized(language, "Explorer", "资源管理器"),
            DockTab::Bookmarks => localized(language, "Bookmarks", "书签"),
            DockTab::SearchResults => localized(language, "Search Results", "搜索结果"),
            DockTab::Structure => localized(language, "Structure", "结构"),
            DockTab::StaticAnalysis => localized(language, "Static Analysis", "静态分析"),
            DockTab::Inspector => localized(language, "Inspector", "检查器"),
            DockTab::Checksum => localized(language, "Checksum & Hash", "校验和与哈希"),
            DockTab::Compare => localized(language, "Compare", "比较"),
            DockTab::Disassembly => localized(language, "Disassembly", "反汇编"),
        }
    }
}

/// Binary preset: Explorer group left, Inspector group right, documents center.
///
/// The first split divides the portion left over after the right group.
pub fn binary_preset() -> DockState<DockTab> {
    let mut state = DockState::new(vec![DockTab::Documents]);
    let tree = state.main_surface_mut();
    tree.split_left(
        NodeIndex::root(),
        0.25,
        vec![
            DockTab::Explorer,
            DockTab::Bookmarks,
            DockTab::SearchResults,
            DockTab::Structure,
        ],
    );
    tree.split_right(
        NodeIndex::root(),
        0.76,
        vec![DockTab::Inspector, DockTab::Checksum],
    );
    state
}

/// Memory preset: documents + inspector only.
pub fn memory_preset() -> DockState<DockTab> {
    let mut state = DockState::new(vec![DockTab::Documents]);
    state
        .main_surface_mut()
        .split_right(NodeIndex::root(), 0.72, vec![DockTab::Inspector]);
    state
}

/// Compare preset: comparison and document share the full height beside Disassembly.
pub fn compare_preset() -> DockState<DockTab> {
    let mut state = DockState::new(vec![DockTab::Compare, DockTab::Documents]);
    let tree = state.main_surface_mut();
    tree.split_right(NodeIndex::root(), 0.70, vec![DockTab::Disassembly]);
    state
}

/// Maps a legacy layout preference to a dock tree. `Custom` has no preset.
pub fn preset_for(layout: WorkspaceLayout) -> Option<DockState<DockTab>> {
    match layout {
        WorkspaceLayout::Binary => Some(binary_preset()),
        WorkspaceLayout::Memory => Some(memory_preset()),
        WorkspaceLayout::Compare => Some(compare_preset()),
        WorkspaceLayout::Custom => None,
    }
}

/// Dock chrome matched to the active FreeOrBit theme.
pub fn dock_style(ui: &egui::Ui) -> egui_dock::Style {
    let colors = crate::ui::theme::colors(ui.ctx());
    let mut style = egui_dock::Style::from_egui(ui.style().as_ref());
    style.dock_area_padding = Some(egui::Margin::ZERO);
    style.main_surface_border_stroke = egui::Stroke::NONE;
    style.main_surface_border_rounding = egui::CornerRadius::ZERO;
    style.separator.width = 2.0;
    style.separator.color_idle = colors.border;
    style.separator.color_hovered = colors.border_strong;
    style.separator.color_dragged = colors.accent;
    style.tab_bar.height = 30.0;
    style.tab_bar.bg_fill = colors.layer;
    style.tab_bar.hline_color = colors.border;
    style.tab_bar.corner_radius = egui::CornerRadius::ZERO;
    style.tab.spacing = 0.0;
    style.tab.tab_body.bg_fill = colors.surface;
    style.tab.tab_body.stroke = egui::Stroke::NONE;
    style.tab.tab_body.corner_radius = egui::CornerRadius::ZERO;
    style.tab.tab_body.inner_margin = egui::Margin::same(4);
    for (interaction, fill, text) in [
        (&mut style.tab.active, colors.surface, colors.text),
        (&mut style.tab.focused, colors.surface, colors.accent),
        (&mut style.tab.inactive, colors.layer, colors.text_secondary),
        (&mut style.tab.hovered, colors.hover, colors.text),
        (
            &mut style.tab.inactive_with_kb_focus,
            colors.hover,
            colors.accent,
        ),
        (
            &mut style.tab.active_with_kb_focus,
            colors.surface,
            colors.accent,
        ),
        (
            &mut style.tab.focused_with_kb_focus,
            colors.surface,
            colors.accent,
        ),
    ] {
        interaction.bg_fill = fill;
        interaction.text_color = text;
        interaction.outline_color = egui::Color32::TRANSPARENT;
        interaction.corner_radius = egui::CornerRadius::ZERO;
    }
    style.tab.active.text_color = colors.accent;
    style.buttons.close_tab_color = colors.text_secondary;
    style.buttons.close_tab_active_color = colors.text;
    style.buttons.close_tab_bg_fill = colors.hover;
    style.buttons.collapse_tabs_color = colors.text_secondary;
    style.buttons.collapse_tabs_active_color = colors.accent;
    style.buttons.collapse_tabs_bg_fill = colors.layer;
    style.buttons.collapse_tabs_border_color = egui::Color32::TRANSPARENT;
    style.buttons.minimize_window_color = colors.text_secondary;
    style.buttons.minimize_window_active_color = colors.accent;
    style.buttons.minimize_window_bg_fill = colors.layer;
    style.buttons.minimize_window_border_color = egui::Color32::TRANSPARENT;
    style.buttons.show_tab_bar_color = colors.text_secondary;
    style.buttons.show_tab_bar_active_color = colors.accent;
    style.overlay.selection_color = colors.accent_soft;
    style
}

/// Replaces non-finite leaf geometry with inert defaults so the state
/// round-trips through JSON. Fresh (never laid out) leaves carry
/// `Rect::NAN`, which `serde_json` serializes as `null` and then refuses to
/// read back into `f32`. Rects are recomputed on the next layout pass, so
/// zeroing them is lossless.
pub fn sanitize_for_serde(state: &mut DockState<DockTab>) {
    for (_, node) in state.iter_all_nodes_mut() {
        match node {
            egui_dock::Node::Leaf(leaf) => {
                if !leaf.rect.is_finite() {
                    leaf.rect = egui::Rect::ZERO;
                }
                if !leaf.viewport.is_finite() {
                    leaf.viewport = egui::Rect::ZERO;
                }
                if !leaf.scroll.is_finite() {
                    leaf.scroll = 0.0;
                }
            }
            egui_dock::Node::Vertical(split) | egui_dock::Node::Horizontal(split) => {
                if !split.rect.is_finite() {
                    split.rect = egui::Rect::ZERO;
                }
                if !split.fraction.is_finite() {
                    split.fraction = 0.5;
                }
            }
            egui_dock::Node::Empty => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_preset_has_documents_center_and_panel_leaves() {
        let state = binary_preset();
        let tabs: Vec<DockTab> = state.iter_all_tabs().map(|(_, tab)| *tab).collect();
        for expected in [
            DockTab::Documents,
            DockTab::Explorer,
            DockTab::Bookmarks,
            DockTab::SearchResults,
            DockTab::Structure,
            DockTab::Inspector,
            DockTab::Checksum,
        ] {
            assert!(
                tabs.contains(&expected),
                "binary preset missing {expected:?}"
            );
        }
        assert!(!tabs.contains(&DockTab::Compare));
    }

    #[test]
    fn memory_preset_drops_explorer_keeps_inspector() {
        let state = memory_preset();
        let tabs: Vec<DockTab> = state.iter_all_tabs().map(|(_, tab)| *tab).collect();
        assert!(tabs.contains(&DockTab::Documents));
        assert!(tabs.contains(&DockTab::Inspector));
        assert!(!tabs.contains(&DockTab::Explorer));
        assert!(!tabs.contains(&DockTab::Compare));
    }

    #[test]
    fn compare_preset_adds_compare_and_disassembly() {
        let state = compare_preset();
        let tabs: Vec<DockTab> = state.iter_all_tabs().map(|(_, tab)| *tab).collect();
        assert!(tabs.contains(&DockTab::Documents));
        assert!(tabs.contains(&DockTab::Compare));
        assert_eq!(
            state.find_tab(&DockTab::Documents).unwrap().node_path(),
            state.find_tab(&DockTab::Compare).unwrap().node_path()
        );
        assert!(tabs.contains(&DockTab::Disassembly));
        assert!(!tabs.contains(&DockTab::Explorer));
        assert!(!tabs.contains(&DockTab::Inspector));
    }

    #[test]
    fn dock_state_serde_round_trip_preserves_tabs() {
        let mut state = binary_preset();
        sanitize_for_serde(&mut state);
        let json = serde_json::to_string(&state).expect("serialize");
        let restored: DockState<DockTab> = serde_json::from_str(&json)
            .unwrap_or_else(|error| panic!("{error}; json head: {}", &json[..120.min(json.len())]));
        let before: Vec<DockTab> = state.iter_all_tabs().map(|(_, tab)| *tab).collect();
        let after: Vec<DockTab> = restored.iter_all_tabs().map(|(_, tab)| *tab).collect();
        assert_eq!(before, after);
    }

    #[test]
    fn unsanitized_fresh_state_uses_non_finite_rects() {
        // Guards the sanitize helper's premise: if egui_dock ever ships
        // finite default rects, sanitize becomes a no-op and this test tells
        // us the workaround can be removed.
        let state = binary_preset();
        let has_non_finite = state
            .iter_all_nodes()
            .any(|(_, node)| matches!(node, egui_dock::Node::Leaf(leaf) if !leaf.rect.is_finite()));
        assert!(has_non_finite);
    }

    #[test]
    fn every_panel_tab_has_both_language_titles() {
        for tab in DockTab::ALL {
            assert!(!tab.title(Language::English).is_empty());
            assert!(!tab.title(Language::SimplifiedChinese).is_empty());
        }
    }
}
