//! Descendant declarations live exactly as long as their visible parent page.
use super::*;
use std::collections::HashSet;

pub(super) fn retire(
    analysis: &mut StructureAnalysis,
    pages: &mut PageState,
    collapsed: &mut HashSet<String>,
    root: &str,
) {
    let descendant = |path: &str| path != root && is_within(path, root);
    analysis.paged_arrays.retain(|path, _| !descendant(path));
    analysis.layout_arrays.retain(|path, _| !descendant(path));
    analysis.record_arrays.retain(|path, _| !descendant(path));
    pages.indices.retain(|path, _| !descendant(path));
    pages.loaded.retain(|path, page| {
        if !descendant(path) {
            return true;
        }
        analysis
            .diagnostics
            .retain(|entry| !page.diagnostics.contains(entry));
        false
    });
    collapsed.retain(|path| !descendant(path));
    if pages.selected.as_ref().is_some_and(|path| descendant(path)) {
        pages.selected = Some(root.into());
    }
}
