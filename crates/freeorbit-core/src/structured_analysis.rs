//! Read-only, transport-neutral analysis boundary for future integrations.
//!
//! A host selects the byte view and session. Untrusted callers can choose only
//! a bounded template, script or packed-array page; they cannot grant edit permissions or
//! submit an execution for commit through this API.

use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod host;

use crate::{
    ByteView, MAX_TEMPLATE_PARSE_REQUEST_JSON_BYTES, PackedArrayError, PackedArrayPage,
    PackedArrayPageRequest, ScriptEnvironment, ScriptError, ScriptPermissions, ScriptPlan,
    ScriptRequest, SessionCapabilities, SessionMetadata, StructureAnalysis, TemplateError,
    TemplateParseRequest, execute_script_request_in_environment,
    parse_document_with_template_request_cancellable, read_packed_array_page,
};

pub const STRUCTURED_ANALYSIS_VERSION: u32 = 1;
pub const MAX_STRUCTURED_ANALYSIS_REQUEST_JSON_BYTES: usize =
    MAX_TEMPLATE_PARSE_REQUEST_JSON_BYTES + 4 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StructuredAnalysisRequest {
    pub version: u32,
    pub operation: StructuredAnalysisOperation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "request", rename_all = "snake_case")]
pub enum StructuredAnalysisOperation {
    ParseTemplate(TemplateParseRequest),
    RunScript(ScriptRequest),
    ReadPackedArrayPage(PackedArrayPageRequest),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "result", rename_all = "snake_case")]
pub enum StructuredAnalysisResult {
    Template(StructureAnalysis),
    Script(ScriptPlan),
    PackedArrayPage(PackedArrayPage),
}

#[derive(Debug, Error)]
pub enum StructuredAnalysisError {
    #[error("structured analysis request exceeds {limit} bytes")]
    RequestLimit { limit: usize },
    #[error("unsupported structured analysis version {0}; expected 1")]
    Version(u32),
    #[error("structured analysis requires the host's read capability")]
    ReadDenied,
    #[error("invalid structured analysis JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error(transparent)]
    Script(#[from] ScriptError),
    #[error(transparent)]
    Template(#[from] TemplateError),
    #[error(transparent)]
    PackedArray(#[from] PackedArrayError),
}

/// Parse an untrusted versioned request with a cap before JSON allocation.
/// Both this loader and `execute_structured_analysis` validate direct callers.
pub fn load_structured_analysis_request_json(
    json: &str,
) -> Result<StructuredAnalysisRequest, StructuredAnalysisError> {
    if json.len() > MAX_STRUCTURED_ANALYSIS_REQUEST_JSON_BYTES {
        return Err(StructuredAnalysisError::RequestLimit {
            limit: MAX_STRUCTURED_ANALYSIS_REQUEST_JSON_BYTES,
        });
    }
    let request: StructuredAnalysisRequest = serde_json::from_str(json)?;
    validate_request(&request)?;
    Ok(request)
}

/// Execute against a host-owned immutable byte view. Script writes are denied
/// even when a direct caller constructs a request without using the JSON loader.
/// The returned plan is informational and cannot authorize a commit. The
/// cancellation flag applies to scripts, templates and pages; parsing uses bounded
/// depth, node, read and result limits.
pub fn execute_structured_analysis(
    view: &impl ByteView,
    session: SessionMetadata,
    request: &StructuredAnalysisRequest,
    cancellation: Option<&AtomicBool>,
) -> Result<StructuredAnalysisResult, StructuredAnalysisError> {
    validate_request(request)?;
    if !session.capabilities.contains(SessionCapabilities::READ) {
        return Err(match request.operation {
            StructuredAnalysisOperation::ReadPackedArrayPage(_) => {
                PackedArrayError::ReadDenied.into()
            }
            _ => StructuredAnalysisError::ReadDenied,
        });
    }
    match &request.operation {
        StructuredAnalysisOperation::ParseTemplate(template) => {
            Ok(StructuredAnalysisResult::Template(
                parse_document_with_template_request_cancellable(view, template, cancellation)?,
            ))
        }
        StructuredAnalysisOperation::RunScript(script) => {
            let environment =
                ScriptEnvironment::capture(view, session, ScriptPermissions::READ_ONLY);
            let execution =
                execute_script_request_in_environment(view, script, &environment, cancellation)?;
            Ok(StructuredAnalysisResult::Script(execution.plan()))
        }
        StructuredAnalysisOperation::ReadPackedArrayPage(request) => {
            Ok(StructuredAnalysisResult::PackedArrayPage(
                read_packed_array_page(view, request, cancellation)?,
            ))
        }
    }
}

fn validate_request(request: &StructuredAnalysisRequest) -> Result<(), StructuredAnalysisError> {
    if request.version != STRUCTURED_ANALYSIS_VERSION {
        return Err(StructuredAnalysisError::Version(request.version));
    }
    match &request.operation {
        StructuredAnalysisOperation::ParseTemplate(template) => {
            let json = serde_json::to_string(template)?;
            crate::load_template_parse_request_json(&json)?;
        }
        StructuredAnalysisOperation::RunScript(script) => {
            script.validate()?;
            let json = serde_json::to_string(script)?;
            crate::load_script_request_json(&json)?;
        }
        StructuredAnalysisOperation::ReadPackedArrayPage(request) => request.validate()?,
    }
    Ok(())
}
