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
    ReadBytes(ByteRangeQuery),
    ValidateTemplate(TemplateCheck),
    AnalyzeStatic(StaticQuery),
    SearchStrings(StringQuery),
    ParseTemplate(TemplateParseRequest),
    OpenTemplateArray(Box<TemplateArrayOpenRequest>),
    RunScript(ScriptRequest),
    ReadArrayPage(AnalysisPageQuery),
    GetAnalysis(AnalysisReference),
    CloseAnalysis(AnalysisReference),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateCheck {
    pub template: crate::TemplateDocument,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ByteRangeQuery {
    pub offset: u64,
    pub length: usize,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticQuery {
    #[serde(default)]
    pub minimum_characters: Option<usize>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StringQuery {
    #[serde(default)]
    pub minimum_characters: Option<usize>,
    #[serde(default)]
    pub contains: String,
    #[serde(default)]
    pub region: String,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub kind: Option<crate::StringKind>,
    #[serde(default)]
    pub encoding: Option<crate::StringEncoding>,
    #[serde(default)]
    pub start: usize,
    #[serde(default)]
    pub page_size: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaticSummary {
    pub format: String,
    pub architecture: String,
    pub byte_order: String,
    pub bitness: Option<u8>,
    pub file_size: u64,
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub minimum_characters: usize,
    pub string_count: usize,
    pub scanned_bytes: u64,
    pub scanned_regions: usize,
    pub truncated: bool,
    pub sections: usize,
    pub import_libraries: usize,
    pub exports: usize,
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
    Bytes {
        offset: u64,
        length: usize,
        hex: String,
        ascii: String,
    },
    TemplateValid {
        id: String,
        name: String,
        declared_span: u64,
        fields: usize,
        definitions: usize,
        types: usize,
    },
    Static(Box<StaticSummary>),
    Strings {
        items: Vec<crate::ExtractedString>,
        start: usize,
        next_start: Option<usize>,
        total: usize,
        truncated: bool,
        minimum_characters: usize,
    },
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
