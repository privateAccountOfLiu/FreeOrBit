//! Per-document page cache and version fences. IO is owned by StructurePages.
use super::model::{Action, StructurePanelState, find_by_path};
use crate::tools::structure_pages::{
    LayoutContinuation, LayoutIndex, PageArray, PageCompletion, PageDestination, PageRequest,
    PageTarget, StructurePageRequest,
};
use freeorbit_core::{
    AnalysisDocumentBinding, Document, MAX_PACKED_ARRAY_PAGE_ITEMS, MAX_PACKED_ARRAY_PAGE_NODES,
    NamedTypeRegistry, PackedArrayLayout, PackedArrayPageRequest, StructureAnalysis,
    StructureField,
};
use std::collections::BTreeMap;
mod children;
mod continuation;
mod request;
mod state;
mod view;
pub(super) use state::{CachedPage, PageState, SeekingPage};
pub(super) use view::controls;
#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod record_tests;
#[cfg(test)]
mod statement_tests;
#[cfg(test)]
mod tests;

const MAX_CACHED_PAGES: usize = 8;

impl StructurePanelState {
    pub(crate) fn array_page_failed(&mut self, error: String) {
        self.pages.error = Some(error);
        self.pages.paused = true;
    }
    pub(super) fn reset_array_pages(&mut self, analysis: &StructureAnalysis) {
        for path in array_paths(analysis) {
            if self
                .analysis
                .as_ref()
                .and_then(|old| array(old, path))
                .is_none()
            {
                self.collapsed.insert(path.clone());
            }
        }
        self.pages.pending = None;
        self.pages.loaded.clear();
        self.pages.indices.clear();
        self.pages.extents = Default::default();
        self.pages.seeking = None;
        self.pages.paused = false;
        self.pages.error = None;
        if self
            .pages
            .selected
            .as_ref()
            .is_some_and(|path| array(analysis, path).is_none())
        {
            self.pages.selected = None;
        }
    }

    pub(super) fn select_array(&mut self, path: &str) {
        let root = self.analysis().and_then(|analysis| {
            array_paths(analysis)
                .filter(|root| is_within(path, root))
                .max_by_key(|root| root.len())
                .cloned()
        });
        if let Some(root) = root
            && self.pages.selected.as_ref() != Some(&root)
        {
            self.pages.selected = Some(root.clone());
            self.pages.index = self
                .pages
                .loaded
                .get(&root)
                .map_or(0, |page| page.start)
                .to_string();
            self.pages.error = None;
        }
    }

    pub(crate) fn array_action(&self, path: &str, start: u64, page_size: usize) -> Option<Action> {
        let array = array(self.analysis()?, path)?;
        Some(Action::LoadArrayPage {
            destination: self.page_destination,
            path: path.into(),
            generation: self.template_generation,
            binding: array.binding(),
            start,
            page_size,
        })
    }

    pub(crate) fn array_page_started(&mut self, target: PageTarget) {
        self.collapsed.remove(&target.path);
        self.pages.selected = Some(target.path.clone());
        self.pages.index = target.start.to_string();
        self.pages.page_size = target.page_size;
        self.pages.error = None;
        self.pages.paused = false;
        if matches!(target.array, PageArray::Layout(_)) {
            if !self
                .pages
                .seeking
                .as_ref()
                .is_some_and(|seek| seek.path == target.path && seek.start == target.start)
            {
                self.pages.seeking = Some(SeekingPage {
                    path: target.path.clone(),
                    start: target.start,
                    page_size: target.page_size,
                    position: None,
                });
            }
            if let Some(seek) = &mut self.pages.seeking {
                seek.page_size = target.page_size;
            }
        } else {
            self.pages.seeking = None;
        }
        self.pages.pending = Some(target);
        self.inline_edit = None;
    }

    pub(crate) fn array_page_replaced(&mut self, target: &PageTarget) {
        if self.pages.pending.as_ref().is_some_and(|pending| {
            pending.ticket == target.ticket
                && pending.generation == target.generation
                && pending.path == target.path
        }) {
            self.pages.pending = None;
            self.pages.paused = true;
            self.pages.error = Some("Array page request replaced; load again to resume".into());
        }
    }

    pub(crate) fn complete_array_page(&mut self, completion: PageCompletion, document: &Document) {
        let target = completion.target;
        if !self.pages.pending.as_ref().is_some_and(|pending| {
            pending.ticket == target.ticket
                && pending.path == target.path
                && pending.generation == target.generation
        }) {
            return;
        }
        self.pages.pending = None;
        if target.generation != self.template_generation
            || target.destination != self.page_destination
            || !target.array.binding().is_current(document)
            || self.show_script_results
            || !self.analysis.as_ref().is_some_and(|analysis| {
                array(analysis, &target.path).as_ref() == Some(&target.array)
            })
        {
            return;
        }
        let mut page = match completion.result {
            Ok(page) if page.array == target.array && page.start == target.start => page,
            Ok(_) => {
                self.pages.error = Some("Array page does not match its request".into());
                self.pages.paused = true;
                return;
            }
            Err(error) => {
                self.pages.error = Some(error);
                self.pages.paused = true;
                return;
            }
        };
        if !self.pages.loaded.contains_key(&target.path)
            && self.pages.loaded.len() >= MAX_CACHED_PAGES
            && self
                .pages
                .loaded
                .keys()
                .all(|root| is_within(&target.path, root))
        {
            self.pages.error =
                Some("Nested page limit reached; return to an outer page first".into());
            self.pages.paused = true;
            return;
        }
        if let Some((analysis, extents)) = page.continuation.take() {
            self.merge_template_continuation(analysis, extents);
        }
        if let Some(position) = page.seeking {
            self.pages.seeking = Some(SeekingPage {
                path: target.path,
                start: target.start,
                page_size: target.page_size,
                position: Some(position),
            });
            return;
        }
        self.pages.seeking = None;
        // An explicit end-only seek resolves dependent fields without replacing
        // the last visible record page with an empty range.
        if target.start == target.array.count()
            && matches!(&target.array, PageArray::Layout(array) if array.deferred)
            && self.pages.loaded.contains_key(&target.path)
        {
            return;
        }
        let Some(analysis) = &mut self.analysis else {
            return;
        };
        if let Some(previous) = self.pages.loaded.get(&target.path) {
            analysis
                .diagnostics
                .retain(|entry| !previous.diagnostics.contains(entry));
        }
        children::retire(analysis, &mut self.pages, &mut self.collapsed, &target.path);
        for path in page
            .children
            .packed
            .keys()
            .chain(page.children.layouts.keys())
            .chain(page.children.records.keys())
        {
            self.collapsed.insert(path.clone());
        }
        analysis.paged_arrays.extend(page.children.packed);
        analysis.layout_arrays.extend(page.children.layouts);
        analysis.record_arrays.extend(page.children.records);
        if let Some(field) = find_mut(&mut analysis.fields, &target.path) {
            field.children = page.fields;
            if let PageArray::Layout(array) = &target.array {
                let count = array.definition.count;
                let reserved = array.definition.byte_len;
                field.value = match (reserved, page.indexed_byte_len) {
                    (Some(span), Some(size)) => {
                        format!("{count} items · {size}/{span} bytes indexed")
                    }
                    (Some(span), None) => format!("{count} items · {span} bytes reserved"),
                    (None, Some(size)) => format!("{count} items · {size} bytes (indexed)"),
                    (None, None) if field.status == freeorbit_core::FieldStatus::Deferred => {
                        format!("{count} items · index to end to resolve extent")
                    }
                    (None, None) if array.deferred => field.value.clone(),
                    (None, None) => format!("{count} items (on demand; extent unknown)"),
                };
                field.size = reserved.or(page.indexed_byte_len).unwrap_or(field.size);
            }
            if self.pages.selected.as_ref() == Some(&target.path)
                && !self.collapsed.contains(&target.path)
            {
                self.scroll_to_path = Some(
                    self.selected_path
                        .as_ref()
                        .filter(|path| find_by_path(&field.children, path).is_some())
                        .cloned()
                        .unwrap_or_else(|| format!("{}[{}]", target.path, target.start)),
                );
                self.reveal_frames = 3;
            }
            let mut history = Vec::new();
            if let Some(previous) = self.pages.loaded.get(&target.path) {
                history = previous.history.clone();
                if history.last() == Some(&target.start) {
                    history.pop();
                } else if previous.next == Some(target.start) && previous.start != target.start {
                    history.push(previous.start);
                    if history.len() > 64 {
                        history.remove(0);
                    }
                } else if previous.start != target.start {
                    history.clear();
                }
            }
            self.pages.loaded.insert(
                target.path.clone(),
                CachedPage {
                    start: target.start,
                    len: page.len,
                    next: page.next,
                    page_size: target.page_size,
                    history,
                    diagnostics: page.diagnostics.clone(),
                    ticket: target.ticket,
                },
            );
            analysis.diagnostics.extend(page.diagnostics);
            while self.pages.loaded.len() > MAX_CACHED_PAGES {
                let oldest = self
                    .pages
                    .loaded
                    .iter()
                    .filter(|(path, _)| !is_within(&target.path, path))
                    .min_by_key(|(_, page)| page.ticket)
                    .map(|(path, _)| path.clone())
                    .unwrap();
                if let Some(page) = self.pages.loaded.remove(&oldest) {
                    analysis
                        .diagnostics
                        .retain(|entry| !page.diagnostics.contains(entry));
                }
                children::retire(analysis, &mut self.pages, &mut self.collapsed, &oldest);
                if let Some(field) = find_mut(&mut analysis.fields, &oldest) {
                    field.children.clear();
                }
                self.collapsed.insert(oldest);
            }
        }
    }
}

pub(super) fn array_paths(analysis: &StructureAnalysis) -> impl Iterator<Item = &String> {
    analysis
        .paged_arrays
        .keys()
        .chain(analysis.layout_arrays.keys())
        .chain(analysis.record_arrays.keys())
}

pub(super) fn array(analysis: &StructureAnalysis, path: &str) -> Option<PageArray> {
    analysis
        .paged_arrays
        .get(path)
        .cloned()
        .map(PageArray::Packed)
        .or_else(|| {
            analysis
                .layout_arrays
                .get(path)
                .cloned()
                .map(PageArray::Layout)
        })
        .or_else(|| {
            analysis
                .record_arrays
                .get(path)
                .cloned()
                .map(PageArray::Record)
        })
}

impl StructurePanelState {
    pub(crate) fn pause_array_page(&mut self, generation: u64) -> Option<PageTarget> {
        if generation != self.template_generation {
            return None;
        }
        self.pages.paused = true;
        self.pages.pending.take()
    }
}

impl StructurePanelState {
    #[cfg(test)]
    pub(crate) fn preview_array_action(
        &self,
        path: &str,
        start: u64,
        size: usize,
    ) -> Option<Action> {
        self.template_editor
            .as_ref()?
            .preview
            .as_ref()?
            .array_action(path, start, size)
    }

    /// Resolve the live view before every action/completion. No draft page can
    /// fall back to the installed tree when its editor closes or changes.
    pub(crate) fn page_panel_mut(
        &mut self,
        destination: PageDestination,
        document: &Document,
    ) -> Option<&mut Self> {
        if destination == PageDestination::Installed {
            return Some(self);
        }
        let editor = self.template_editor.as_mut()?;
        if editor.invalidate_stale_preview(document)
            || editor.preview_source.as_deref() != Some(editor.source.as_str())
        {
            return None;
        }
        editor
            .preview
            .as_deref_mut()
            .filter(|preview| preview.page_destination == destination)
    }
}

fn find_mut<'a>(fields: &'a mut [StructureField], path: &str) -> Option<&'a mut StructureField> {
    fields.iter_mut().find_map(|field| {
        if field.path == path {
            Some(field)
        } else {
            find_mut(&mut field.children, path)
        }
    })
}

fn is_within(path: &str, root: &str) -> bool {
    path.strip_prefix(root).is_some_and(|suffix| {
        suffix.is_empty() || suffix.starts_with('.') || suffix.starts_with('[')
    })
}
