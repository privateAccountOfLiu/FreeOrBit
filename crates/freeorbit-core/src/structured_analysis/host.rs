//! Stateful, transport-neutral host for one already selected read-only view.
//! Adapters own source selection and scheduling; request JSON cannot acquire
//! file access, use another session, or restore any checkpoint state.
use crate::{
    AnalysisDocumentBinding, ByteView, CompiledTemplate, ParseLimits, SessionCapabilities,
    SessionMetadata, StructureAnalysis, TemplateExtents, compile_template,
    continue_document_template,
};
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

mod faults;
mod inspection;
mod model;
mod pages;
mod template_arrays;
use super::{
    MAX_STRUCTURED_ANALYSIS_REQUEST_JSON_BYTES, STRUCTURED_ANALYSIS_VERSION,
    StructuredAnalysisOperation, StructuredAnalysisRequest, StructuredAnalysisResult,
    execute_structured_analysis,
};
pub use model::*;
use template_arrays::{ActiveTemplateArray, Children};

pub const MAX_ANALYSIS_HOST_LINE_BYTES: usize = MAX_STRUCTURED_ANALYSIS_REQUEST_JSON_BYTES;
pub const MAX_ANALYSIS_HOST_LAYOUT_INDICES: usize = 8;
static NEXT_ANALYSIS: AtomicU64 = AtomicU64::new(1);

struct ActiveTemplate {
    id: u64,
    template: CompiledTemplate,
    limits: ParseLimits,
    analysis: StructureAnalysis,
    extents: TemplateExtents,
    indices: VecDeque<(String, crate::LayoutArrayView)>,
    children: Children,
}

enum ActiveAnalysis {
    Template(Box<ActiveTemplate>),
    Array(Box<ActiveTemplateArray>),
}
impl ActiveAnalysis {
    fn id(&self) -> u64 {
        match self {
            Self::Template(t) => t.id,
            Self::Array(a) => a.id(),
        }
    }
    fn result(&self) -> AnalysisHostResult {
        match self {
            Self::Template(t) => AnalysisHostResult::Analysis {
                analysis_id: t.id,
                analysis: Box::new(t.analysis.clone()),
            },
            Self::Array(a) => a.result(),
        }
    }
    fn read_page(
        &mut self,
        view: &impl ByteView,
        session: &SessionMetadata,
        binding: AnalysisDocumentBinding,
        query: AnalysisPageQuery,
        cancel: Option<&AtomicBool>,
    ) -> Result<AnalysisHostResult, AnalysisFault> {
        match self {
            Self::Template(t) => t.read_page(view, session, binding, query, cancel),
            Self::Array(a) => a.read_page(view, session, binding, query, cancel),
        }
    }
}

/// Owns one immutable view and at most one active template or uniform array. To replace a
/// source, drop this host and bind a new one. A mutable borrow serializes its
/// operations; adapters can run different hosts on independent workers.
pub struct AnalysisHost<V> {
    view: V,
    session: SessionMetadata,
    binding: AnalysisDocumentBinding,
    active: Option<ActiveAnalysis>,
    inspection: Option<inspection::Inspection>,
}

impl<V: ByteView> AnalysisHost<V> {
    pub fn new(view: V, session: SessionMetadata) -> Result<Self, AnalysisFault> {
        if !session.capabilities.contains(SessionCapabilities::READ) {
            return Err(fault(
                AnalysisErrorCode::ReadDenied,
                "host has not granted read access",
            ));
        }
        let binding = AnalysisDocumentBinding::capture(&view);
        check(&view, binding, None)?;
        if session.source_generation != binding.source_generation {
            return Err(fault(
                AnalysisErrorCode::StaleSource,
                "session and source generation differ",
            ));
        }
        Ok(Self {
            view,
            session,
            binding,
            active: None,
            inspection: None,
        })
    }

    /// Applies the wire size cap before deserialization. Each call yields one
    /// versioned reply, including syntax and application errors.
    pub fn handle_json(
        &mut self,
        json: &[u8],
        cancel: Option<&AtomicBool>,
    ) -> AnalysisHostResponse {
        let result = if json.len() > MAX_ANALYSIS_HOST_LINE_BYTES {
            Err(fault(
                AnalysisErrorCode::LimitExceeded,
                "analysis request exceeds byte limit",
            ))
        } else {
            serde_json::from_slice(json)
                .map_err(faults::json)
                .and_then(|request| self.execute(request, cancel))
        };
        result.into()
    }

    pub fn execute(
        &mut self,
        request: AnalysisHostRequest,
        cancel: Option<&AtomicBool>,
    ) -> Result<AnalysisHostResult, AnalysisFault> {
        if request.version != STRUCTURED_ANALYSIS_VERSION {
            return Err(fault(
                AnalysisErrorCode::UnsupportedVersion,
                format_args!(
                    "unsupported analysis version {}; expected {STRUCTURED_ANALYSIS_VERSION}",
                    request.version
                ),
            ));
        }
        if let Err(error) = check(&self.view, self.binding, cancel) {
            if error.code == AnalysisErrorCode::StaleSource {
                self.active = None;
                self.inspection = None;
            }
            return Err(error);
        }
        match request.operation {
            AnalysisHostOperation::Describe => Ok(AnalysisHostResult::Source {
                binding: self.binding,
                kind: self.session.kind,
                address_space: self.session.address_space,
            }),
            AnalysisHostOperation::ReadBytes(query) => self.read_bytes(query, cancel),
            AnalysisHostOperation::ValidateTemplate(request) => {
                let template = compile_template(request.template).map_err(faults::template)?;
                check(&self.view, self.binding, cancel)?;
                let doc = template.document();
                Ok(AnalysisHostResult::TemplateValid {
                    id: doc.id.clone(),
                    name: doc.name.clone(),
                    declared_span: template.span(),
                    fields: doc.fields.len(),
                    definitions: doc.definitions.len(),
                    types: doc.types.len(),
                })
            }
            AnalysisHostOperation::AnalyzeStatic(query) => self.static_summary(query, cancel),
            AnalysisHostOperation::SearchStrings(query) => self.search_strings(query, cancel),
            AnalysisHostOperation::RunScript(script) => {
                let result = execute_structured_analysis(
                    &self.view,
                    self.session.clone(),
                    &StructuredAnalysisRequest {
                        version: request.version,
                        operation: StructuredAnalysisOperation::RunScript(script),
                    },
                    cancel,
                )
                .map_err(faults::structured)?;
                let StructuredAnalysisResult::Script(plan) = result else {
                    unreachable!("script request")
                };
                check(&self.view, self.binding, cancel)?;
                Ok(AnalysisHostResult::Script(Box::new(plan)))
            }
            AnalysisHostOperation::ParseTemplate(request) => {
                let template = compile_template(request.template).map_err(faults::template)?;
                let extents = TemplateExtents::default();
                let analysis = continue_document_template(
                    &self.view,
                    &template,
                    request.limits,
                    &extents,
                    cancel,
                )
                .map_err(faults::template)?;
                let id = next_id()?;
                let result = AnalysisHostResult::Analysis {
                    analysis_id: id,
                    analysis: Box::new(analysis.clone()),
                };
                check(&self.view, self.binding, cancel)?;
                self.active = Some(ActiveAnalysis::Template(Box::new(ActiveTemplate {
                    id,
                    children: Children::new(template.document().types.clone()),
                    template,
                    limits: request.limits,
                    analysis,
                    extents,
                    indices: VecDeque::new(),
                })));
                Ok(result)
            }
            AnalysisHostOperation::OpenTemplateArray(request) => {
                let array = crate::TemplateArrayView::open(&self.view, &request.definition, cancel)
                    .map_err(faults::template_array)?;
                let active = ActiveTemplateArray::new(next_id()?, request.definition, array)?;
                let result = active.result();
                check(&self.view, self.binding, cancel)?;
                self.active = Some(ActiveAnalysis::Array(Box::new(active)));
                Ok(result)
            }
            AnalysisHostOperation::GetAnalysis(reference) => {
                let active = active(&mut self.active, reference.analysis_id)?;
                let result = active.result();
                check(&self.view, self.binding, cancel)?;
                Ok(result)
            }
            AnalysisHostOperation::CloseAnalysis(reference) => {
                active(&mut self.active, reference.analysis_id)?;
                self.active = None;
                Ok(AnalysisHostResult::Closed {
                    analysis_id: reference.analysis_id,
                })
            }
            AnalysisHostOperation::ReadArrayPage(query) => {
                let active = active(&mut self.active, query.analysis_id)?;
                active.read_page(&self.view, &self.session, self.binding, query, cancel)
            }
        }
    }
}

fn active(
    slot: &mut Option<ActiveAnalysis>,
    id: u64,
) -> Result<&mut ActiveAnalysis, AnalysisFault> {
    slot.as_mut()
        .filter(|active| active.id() == id)
        .ok_or_else(|| {
            fault(
                AnalysisErrorCode::UnknownAnalysis,
                "analysis id is not active in this host",
            )
        })
}

fn next_id() -> Result<u64, AnalysisFault> {
    NEXT_ANALYSIS
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .map_err(|_| {
            fault(
                AnalysisErrorCode::LimitExceeded,
                "analysis id space exhausted",
            )
        })
}

fn check(
    view: &impl ByteView,
    binding: AnalysisDocumentBinding,
    cancel: Option<&AtomicBool>,
) -> Result<(), AnalysisFault> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
        Err(fault(
            AnalysisErrorCode::Cancelled,
            "analysis request cancelled",
        ))
    } else if !binding.is_current(view) {
        Err(fault(
            AnalysisErrorCode::StaleSource,
            "analysis source changed; bind a new host",
        ))
    } else {
        Ok(())
    }
}

fn fault(code: AnalysisErrorCode, message: impl std::fmt::Display) -> AnalysisFault {
    AnalysisFault::new(code, message)
}
