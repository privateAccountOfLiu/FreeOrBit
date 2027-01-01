//! Versioned request/response values. No view, permission or resume authority.
use crate::{
    AddressSpace, AnalysisDocumentBinding, LayoutArrayBudget, LayoutArrayRead,
    PackedArrayFieldPage, ScriptPlan, ScriptRequest, SessionKind, StructureAnalysis,
    TemplateParseRequest,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisHostRequest {
    pub version: u32,
    pub operation: AnalysisHostOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "request",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum AnalysisHostOperation {
    Describe,
    ParseTemplate(TemplateParseRequest),
    OpenTemplateArray(Box<TemplateArrayOpenRequest>),
    RunScript(ScriptRequest),
    ReadArrayPage(AnalysisPageQuery),
    GetAnalysis(AnalysisReference),
    CloseAnalysis(AnalysisReference),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateArrayOpenRequest {
    pub definition: crate::TemplateArrayDefinition,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisReference {
    pub analysis_id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisPageQuery {
    pub analysis_id: u64,
    pub path: String,
    pub start: u64,
    pub page_size: usize,
    /// Executable layout batches only. Fixed arrays need no scan budget.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<LayoutArrayBudget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "result", rename_all = "snake_case")]
pub enum AnalysisHostResult {
    TemplateArray {
        analysis_id: u64,
        array: crate::TemplateArrayDescriptor,
    },
    Source {
        binding: AnalysisDocumentBinding,
        kind: SessionKind,
        address_space: AddressSpace,
    },
    Analysis {
        analysis_id: u64,
        analysis: Box<StructureAnalysis>,
    },
    Script(Box<ScriptPlan>),
    ArrayPage {
        analysis_id: u64,
        path: String,
        /// If true, GetAnalysis returns newly located fields/arrays.
        analysis_changed: bool,
        page: Box<AnalysisPageResult>,
    },
    Closed {
        analysis_id: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "result", rename_all = "snake_case")]
pub enum AnalysisPageResult {
    Template(Box<crate::TemplateArrayRead>),
    Packed(PackedArrayFieldPage),
    Layout(LayoutArrayRead),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnalysisErrorCode {
    InvalidJson,
    UnsupportedVersion,
    InvalidRequest,
    ReadDenied,
    PermissionDenied,
    StaleSource,
    UnknownAnalysis,
    UnknownArray,
    Cancelled,
    LimitExceeded,
    TemplateError,
    ScriptError,
    ReadFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct AnalysisFault {
    pub code: AnalysisErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diagnostic: Option<crate::ScriptDiagnostic>,
}

impl AnalysisFault {
    pub fn new(code: AnalysisErrorCode, message: impl std::fmt::Display) -> Self {
        Self {
            code,
            message: crate::bounded_text::display(message, 1024),
            diagnostic: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalysisHostResponse {
    pub version: u32,
    #[serde(flatten)]
    pub outcome: AnalysisOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "payload", rename_all = "snake_case")]
pub enum AnalysisOutcome {
    Ok(AnalysisHostResult),
    Error(AnalysisFault),
}

impl From<Result<AnalysisHostResult, AnalysisFault>> for AnalysisHostResponse {
    fn from(result: Result<AnalysisHostResult, AnalysisFault>) -> Self {
        Self {
            version: crate::STRUCTURED_ANALYSIS_VERSION,
            outcome: match result {
                Ok(result) => AnalysisOutcome::Ok(result),
                Err(error) => AnalysisOutcome::Error(error),
            },
        }
    }
}
