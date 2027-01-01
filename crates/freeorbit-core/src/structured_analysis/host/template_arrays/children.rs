//! A page-owned registry, not a synthetic normal template analysis. Frozen
//! spans need no template replay when a nested executable index advances.
use super::*;
use crate::{
    LayoutArrayDeclaration, LayoutArrayReadRequest, LayoutArrayView, NamedTypeDefinition,
    PackedArrayDescriptor, PackedArrayLayout, PackedArrayPageRequest, TemplateArrayRead,
    execute_layout_array_read, read_packed_array_field_page,
};
use std::collections::{BTreeMap, BTreeSet};

pub(in crate::structured_analysis::host) struct Children {
    types: BTreeMap<String, NamedTypeDefinition>,
    packed: BTreeMap<String, PackedArrayDescriptor>,
    layouts: BTreeMap<String, LayoutArrayDeclaration>,
    records: BTreeMap<String, crate::TemplateArrayDeclaration>,
    indices: VecDeque<(String, LayoutArrayView)>,
    pages: VecDeque<(String, BTreeSet<String>)>,
}

impl Children {
    pub(in crate::structured_analysis::host) fn new(
        types: BTreeMap<String, NamedTypeDefinition>,
    ) -> Self {
        Self {
            types,
            packed: BTreeMap::new(),
            layouts: BTreeMap::new(),
            records: BTreeMap::new(),
            indices: VecDeque::new(),
            pages: VecDeque::new(),
        }
    }
    pub(in crate::structured_analysis::host) fn publish(
        &mut self,
        root: &str,
        page: &TemplateArrayRead,
    ) {
        let keys = page
            .paged_arrays
            .keys()
            .chain(page.layout_arrays.keys())
            .chain(page.record_arrays.keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        self.packed.extend(page.paged_arrays.clone());
        self.layouts.extend(page.layout_arrays.clone());
        self.records.extend(page.record_arrays.clone());
        self.pages
            .retain(|(owner, old)| owner != root || old != &keys);
        self.pages.push_back((root.into(), keys));
        while self.pages.len() > MAX_ANALYSIS_HOST_LAYOUT_INDICES {
            if let Some((_, evicted)) = self.pages.pop_front() {
                for path in evicted {
                    if !self.pages.iter().any(|(_, keys)| keys.contains(&path)) {
                        self.retire(&path);
                    }
                }
            }
        }
    }
    fn retire(&mut self, root: &str) {
        let within = |path: &str| {
            path.strip_prefix(root).is_some_and(|suffix| {
                suffix.is_empty() || suffix.starts_with('.') || suffix.starts_with('[')
            })
        };
        self.packed.retain(|path, _| !within(path));
        self.layouts.retain(|path, _| !within(path));
        self.records.retain(|path, _| !within(path));
        self.indices.retain(|(path, _)| !within(path));
        self.pages.retain(|(owner, _)| !within(owner));
    }
    pub(in crate::structured_analysis::host) fn read(
        &mut self,
        view: &impl ByteView,
        session: &SessionMetadata,
        binding: AnalysisDocumentBinding,
        query: &AnalysisPageQuery,
        cancel: Option<&AtomicBool>,
    ) -> Result<AnalysisPageResult, AnalysisFault> {
        if query.path.is_empty() || query.path.len() > 8192 || !(1..=128).contains(&query.page_size)
        {
            return Err(fault(
                AnalysisErrorCode::InvalidRequest,
                "invalid nested array path or page size",
            ));
        }
        let result = if let Some(array) = self.records.get(&query.path) {
            if query.budget.is_some() {
                return Err(fault(
                    AnalysisErrorCode::InvalidRequest,
                    "scan budget applies only to executable layouts",
                ));
            }
            let page = array
                .read(
                    view,
                    &crate::TemplateArrayReadRequest {
                        binding,
                        start: query.start,
                        page_size: query.page_size,
                    },
                    &query.path,
                    cancel,
                )
                .map_err(faults::template_array)?;
            check(view, binding, cancel)?;
            self.publish(&query.path, &page);
            AnalysisPageResult::Template(Box::new(page))
        } else if let Some(array) = self.packed.get(&query.path) {
            if query.budget.is_some() {
                return Err(fault(
                    AnalysisErrorCode::InvalidRequest,
                    "scan budget applies only to executable layouts",
                ));
            }
            let page = read_packed_array_field_page(
                view,
                &PackedArrayPageRequest {
                    binding,
                    layout: PackedArrayLayout {
                        types: self.types.clone(),
                        element: array.element.clone(),
                        offset: array.offset,
                        count: array.count,
                    },
                    start: query.start,
                    page_size: query.page_size,
                },
                &query.path,
                cancel,
            )
            .map_err(faults::packed)?;
            AnalysisPageResult::Packed(page)
        } else if let Some(declaration) = self.layouts.get(&query.path) {
            if declaration.deferred {
                return Err(fault(
                    AnalysisErrorCode::InvalidRequest,
                    "unreserved nested extents cannot be published by a uniform record",
                ));
            }
            let mut index = if let Some(position) = self
                .indices
                .iter()
                .position(|(path, _)| path == &query.path)
            {
                self.indices.remove(position).expect("found index").1
            } else {
                LayoutArrayView::open_declaration(view, declaration).map_err(faults::layout)?
            };
            let request = LayoutArrayReadRequest {
                index_id: index.descriptor().index_id,
                binding,
                start: query.start,
                page_size: query.page_size,
                budget: query.budget.unwrap_or_default(),
            };
            let page = execute_layout_array_read(view, session, &mut index, &request, cancel)
                .map_err(faults::layout)?;
            if self.indices.len() >= MAX_ANALYSIS_HOST_LAYOUT_INDICES {
                self.indices.pop_front();
            }
            self.indices.push_back((query.path.clone(), index));
            AnalysisPageResult::Layout(page)
        } else {
            return Err(fault(
                AnalysisErrorCode::UnknownArray,
                "field is not published by a retained outer array page",
            ));
        };
        check(view, binding, cancel)?;
        Ok(result)
    }
}
