//! Uniform array lifetime and bounded publication of nested page declarations.
//! Only arrays returned by a successful outer page can be queried by a client.
use super::*;
use crate::{
    TemplateArrayDefinition, TemplateArrayReadRequest, TemplateArrayView,
    execute_template_array_read,
};
mod children;
pub(super) use children::Children;

pub(super) struct ActiveTemplateArray {
    id: u64,
    array: TemplateArrayView,
    children: Children,
}

impl ActiveTemplateArray {
    pub(super) fn new(
        id: u64,
        definition: TemplateArrayDefinition,
        array: TemplateArrayView,
    ) -> Result<Self, AnalysisFault> {
        Ok(Self {
            id,
            array,
            children: Children::new(definition.prefix.types),
        })
    }
    pub(super) fn id(&self) -> u64 {
        self.id
    }
    pub(super) fn result(&self) -> AnalysisHostResult {
        AnalysisHostResult::TemplateArray {
            analysis_id: self.id(),
            array: self.array.descriptor().clone(),
        }
    }
    pub(super) fn read_page(
        &mut self,
        view: &impl ByteView,
        session: &SessionMetadata,
        binding: AnalysisDocumentBinding,
        query: AnalysisPageQuery,
        cancel: Option<&AtomicBool>,
    ) -> Result<AnalysisHostResult, AnalysisFault> {
        if query.path != "items" {
            let page = self.children.read(view, session, binding, &query, cancel)?;
            return Ok(AnalysisHostResult::ArrayPage {
                analysis_id: self.id,
                path: query.path,
                analysis_changed: false,
                page: Box::new(page),
            });
        }
        if query.budget.is_some() {
            return Err(fault(
                AnalysisErrorCode::InvalidRequest,
                "uniform template arrays use direct addressing, not a scan budget",
            ));
        }
        let page = execute_template_array_read(
            view,
            session,
            &self.array,
            &TemplateArrayReadRequest {
                binding,
                start: query.start,
                page_size: query.page_size,
            },
            "items",
            cancel,
        )
        .map_err(faults::template_array)?;
        self.children.publish("items", &page);
        Ok(AnalysisHostResult::ArrayPage {
            analysis_id: self.id(),
            path: query.path,
            analysis_changed: false,
            page: Box::new(AnalysisPageResult::Template(Box::new(page))),
        })
    }
}
