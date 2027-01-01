//! Only declarations retained by a successful host parse can be paged.
use super::*;
use crate::{
    LayoutArrayReadRequest, LayoutArrayView, MAX_PACKED_ARRAY_PAGE_ITEMS, PackedArrayLayout,
    PackedArrayPageRequest, execute_layout_array_read, read_packed_array_field_page,
};

impl ActiveTemplate {
    pub(super) fn read_page(
        &mut self,
        view: &impl ByteView,
        session: &SessionMetadata,
        binding: AnalysisDocumentBinding,
        query: AnalysisPageQuery,
        cancel: Option<&AtomicBool>,
    ) -> Result<AnalysisHostResult, AnalysisFault> {
        if query.path.is_empty()
            || query.path.len() > 8192
            || !(1..=MAX_PACKED_ARRAY_PAGE_ITEMS).contains(&query.page_size)
        {
            return Err(fault(
                AnalysisErrorCode::InvalidRequest,
                "expected a field path of 1..8192 bytes and page size of 1..128",
            ));
        }
        let (page, changed) = if let Some(array) = self.analysis.record_arrays.get(&query.path) {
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
            self.children.publish(&query.path, &page);
            (AnalysisPageResult::Template(Box::new(page)), false)
        } else if let Some(array) = self.analysis.paged_arrays.get(&query.path) {
            if query.budget.is_some() {
                return Err(fault(
                    AnalysisErrorCode::InvalidRequest,
                    "scan budget applies only to executable layouts",
                ));
            }
            let request = PackedArrayPageRequest {
                binding,
                layout: PackedArrayLayout {
                    types: self.template.document().types.clone(),
                    element: array.element.clone(),
                    offset: array.offset,
                    count: array.count,
                },
                start: query.start,
                page_size: query.page_size,
            };
            let page = read_packed_array_field_page(view, &request, &query.path, cancel)
                .map_err(faults::packed)?;
            check(view, binding, cancel)?;
            (AnalysisPageResult::Packed(page), false)
        } else if let Some(declaration) = self.analysis.layout_arrays.get(&query.path) {
            if query.start > declaration.definition.count {
                return Err(fault(
                    AnalysisErrorCode::InvalidRequest,
                    "page start exceeds array count",
                ));
            }
            let cached = self
                .indices
                .iter()
                .position(|(path, _)| path == &query.path);
            let mut index = match cached {
                Some(position) => self.indices.remove(position).expect("found index").1,
                None => {
                    LayoutArrayView::open_declaration(view, declaration).map_err(faults::layout)?
                }
            };
            let result = self.read_layout(view, session, binding, &query, &mut index, cancel);
            match result {
                Ok((page, changed, cacheable)) => {
                    if cacheable {
                        if self.indices.len() >= MAX_ANALYSIS_HOST_LAYOUT_INDICES {
                            self.indices.pop_front();
                        }
                        self.indices.push_back((query.path.clone(), index));
                    }
                    (page, changed)
                }
                Err(error) => {
                    if let Some(position) = cached {
                        self.indices.insert(position, (query.path.clone(), index));
                    }
                    return Err(error);
                }
            }
        } else {
            (
                self.children.read(view, session, binding, &query, cancel)?,
                false,
            )
        };
        Ok(AnalysisHostResult::ArrayPage {
            analysis_id: self.id,
            path: query.path,
            analysis_changed: changed,
            page: Box::new(page),
        })
    }

    fn read_layout(
        &mut self,
        view: &impl ByteView,
        session: &SessionMetadata,
        binding: AnalysisDocumentBinding,
        query: &AnalysisPageQuery,
        index: &mut LayoutArrayView,
        cancel: Option<&AtomicBool>,
    ) -> Result<(AnalysisPageResult, bool, bool), AnalysisFault> {
        let request = LayoutArrayReadRequest {
            index_id: index.descriptor().index_id,
            binding,
            start: query.start,
            page_size: query.page_size,
            budget: query.budget.unwrap_or_default(),
        };
        let page = execute_layout_array_read(view, session, index, &request, cancel)
            .map_err(faults::layout)?;
        let mut extents = self.extents.clone();
        let changed = extents.record(index).map_err(faults::layout)?;
        let mut cacheable = true;
        if changed {
            let analysis =
                continue_document_template(view, &self.template, self.limits, &extents, cancel)
                    .map_err(faults::template)?;
            check(view, binding, cancel)?;
            // Only unchanged declarations retain their host-private index.
            cacheable = self.analysis.layout_arrays.get(&query.path)
                == analysis.layout_arrays.get(&query.path);
            self.indices.retain(|(path, _)| {
                self.analysis.layout_arrays.get(path) == analysis.layout_arrays.get(path)
            });
            self.analysis = analysis;
            self.children = Children::new(self.template.document().types.clone());
            self.extents = extents;
        } else {
            check(view, binding, cancel)?;
        }
        Ok((AnalysisPageResult::Layout(page), changed, cacheable))
    }
}
