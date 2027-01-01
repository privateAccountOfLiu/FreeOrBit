//! Stable fault codes, independent of internal error display strings.
use super::{AnalysisErrorCode as Code, AnalysisFault, fault};
use crate::{
    LayoutArrayError, PackedArrayError, ScriptError, StructuredAnalysisError, TemplateError,
};

pub(super) fn json(error: serde_json::Error) -> AnalysisFault {
    let code = if error.is_data() {
        Code::InvalidRequest
    } else {
        Code::InvalidJson
    };
    fault(code, error)
}

pub(super) fn structured(error: StructuredAnalysisError) -> AnalysisFault {
    match error {
        StructuredAnalysisError::RequestLimit { .. } => fault(Code::LimitExceeded, error),
        StructuredAnalysisError::Version(_) => fault(Code::UnsupportedVersion, error),
        StructuredAnalysisError::ReadDenied => fault(Code::ReadDenied, error),
        StructuredAnalysisError::Json(error) => json(error),
        StructuredAnalysisError::Script(error) => {
            let mut result = fault(script_code(&error), &error);
            result.diagnostic = Some(error.diagnostic());
            result
        }
        StructuredAnalysisError::Template(error) => template(error),
        StructuredAnalysisError::PackedArray(error) => packed(error),
    }
}

fn script_code(error: &ScriptError) -> Code {
    match error {
        ScriptError::Module { error, .. } => script_code(error),
        ScriptError::Cancelled => Code::Cancelled,
        ScriptError::StaleDocument => Code::StaleSource,
        ScriptError::RequestLimit { .. }
        | ScriptError::SourceLimit { .. }
        | ScriptError::StatementLimit { .. }
        | ScriptError::AccessLimit { .. }
        | ScriptError::OutputLimit { .. }
        | ScriptError::ResultCountLimit { .. }
        | ScriptError::ResultBytesLimit { .. }
        | ScriptError::CallDepthLimit { .. }
        | ScriptError::StructureDepthLimit { .. }
        | ScriptError::ValueBytesLimit { .. }
        | ScriptError::VariableCountLimit { .. } => Code::LimitExceeded,
        ScriptError::PermissionDenied { .. } => Code::PermissionDenied,
        ScriptError::Document(_) | ScriptError::IncompleteRead { .. } => Code::ReadFailed,
        _ => Code::ScriptError,
    }
}

pub(super) fn template(error: TemplateError) -> AnalysisFault {
    let code = match error {
        TemplateError::Cancelled => Code::Cancelled,
        TemplateError::StaleDocument => Code::StaleSource,
        TemplateError::DefinitionLimit { .. }
        | TemplateError::RequestLimit { .. }
        | TemplateError::ResultLimit { .. }
        | TemplateError::ExpansionLimit { .. } => Code::LimitExceeded,
        _ => Code::TemplateError,
    };
    fault(code, error)
}

pub(super) fn packed(error: PackedArrayError) -> AnalysisFault {
    let code = match error {
        PackedArrayError::ReadDenied => Code::ReadDenied,
        PackedArrayError::Stale => Code::StaleSource,
        PackedArrayError::Cancelled => Code::Cancelled,
        PackedArrayError::InvalidRequest(_) => Code::InvalidRequest,
        _ => Code::ReadFailed,
    };
    fault(code, error)
}

pub(super) fn layout(error: LayoutArrayError) -> AnalysisFault {
    let diagnostic = match &error {
        LayoutArrayError::Item { error, .. } | LayoutArrayError::Script(error) => {
            Some(error.diagnostic())
        }
        _ => None,
    };
    let code = match &error {
        LayoutArrayError::ReadDenied => Code::ReadDenied,
        LayoutArrayError::Stale => Code::StaleSource,
        LayoutArrayError::Cancelled => Code::Cancelled,
        LayoutArrayError::Item { error, .. } | LayoutArrayError::Script(error) => {
            script_code(error)
        }
        LayoutArrayError::InvalidRequest(_) | LayoutArrayError::TargetChanged => {
            Code::InvalidRequest
        }
        LayoutArrayError::Json(_) => Code::ReadFailed,
    };
    let mut result = fault(code, error);
    result.diagnostic = diagnostic;
    result
}

pub(super) fn template_array(error: crate::TemplateArrayError) -> AnalysisFault {
    use crate::TemplateArrayError as E;
    let code = match &error {
        E::Cancelled => Code::Cancelled,
        E::Stale => Code::StaleSource,
        E::ReadDenied => Code::ReadDenied,
        E::InvalidRequest(_) => Code::InvalidRequest,
        E::InvalidDefinition(_) | E::Json(_) => Code::TemplateError,
        E::Item { .. } => Code::ReadFailed,
        E::Template(_) => Code::TemplateError,
    };
    fault(code, error)
}
