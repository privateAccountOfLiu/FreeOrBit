//! Structured original-source errors, independent of UI text or transports.
use super::ScriptError;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptDiagnosticKind {
    Syntax,
    Assertion,
    Permission,
    Limit,
    Read,
    Cancelled,
    Stale,
    Runtime,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptDiagnostic {
    pub kind: ScriptDiagnosticKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub message: String,
}
impl ScriptError {
    pub fn diagnostic(&self) -> ScriptDiagnostic {
        let mut error = self;
        let mut source = None;
        let mut module_line = None;
        while let Self::Module {
            module,
            line,
            error: inner,
        } = error
        {
            source = Some(crate::bounded_text::display(module, 512));
            module_line = Some(*line);
            error = inner;
        }
        use ScriptDiagnosticKind as K;
        let kind = match error {
            Self::Syntax { .. } | Self::UnknownCommand { .. } | Self::Json(_) => K::Syntax,
            Self::AssertionFailed { .. }
            | Self::ConditionFailed { .. }
            | Self::SearchNotFound { .. } => K::Assertion,
            Self::PermissionDenied { .. } => K::Permission,
            Self::RequestLimit { .. }
            | Self::SourceLimit { .. }
            | Self::StatementLimit { .. }
            | Self::CallDepthLimit { .. }
            | Self::StructureDepthLimit { .. }
            | Self::AccessLimit { .. }
            | Self::OutputLimit { .. }
            | Self::ResultCountLimit { .. }
            | Self::ResultBytesLimit { .. }
            | Self::ValueBytesLimit { .. }
            | Self::VariableCountLimit { .. } => K::Limit,
            Self::Document(_)
            | Self::IncompleteRead { .. }
            | Self::UnterminatedString { .. }
            | Self::OutOfBounds { .. } => K::Read,
            Self::Cancelled => K::Cancelled,
            Self::StaleDocument => K::Stale,
            _ => K::Runtime,
        };
        let line = module_line
            .or(match error {
                Self::Syntax { line, .. }
                | Self::UnknownCommand { line, .. }
                | Self::AssertionFailed { line, .. }
                | Self::ConditionFailed { line }
                | Self::SearchNotFound { line }
                | Self::PermissionDenied { line, .. }
                | Self::CallDepthLimit { line, .. }
                | Self::StructureDepthLimit { line, .. }
                | Self::IncompleteRead { line, .. }
                | Self::UnterminatedString { line, .. }
                | Self::OutOfBounds { line } => Some(*line),
                _ => None,
            })
            .filter(|line| *line > 0);
        ScriptDiagnostic {
            kind,
            source,
            line,
            message: crate::bounded_text::display(self, 1024),
        }
    }
}
