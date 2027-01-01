use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{ByteView, DocumentError, ScalarType};

/// Maximum serialized request size accepted by the transport-safe JSON loader.
/// This permits a 64 KiB source even when every byte uses a JSON escape.
pub const MAX_SCRIPT_REQUEST_JSON_BYTES: usize = 512 * 1024;
pub const MAX_SCRIPT_RESULTS: usize = 256;
pub const MAX_SCRIPT_RESULT_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptLimits {
    pub source_bytes: usize,
    pub statements: usize,
    pub bytes_accessed: usize,
    pub output_bytes: usize,
}

impl ScriptLimits {
    /// Caps integration supplied limits at the same safe defaults used by the
    /// desktop application. Callers may still request smaller limits.
    pub fn bounded(self) -> Self {
        let defaults = Self::default();
        Self {
            source_bytes: self.source_bytes.min(defaults.source_bytes),
            statements: self.statements.min(defaults.statements),
            bytes_accessed: self.bytes_accessed.min(defaults.bytes_accessed),
            output_bytes: self.output_bytes.min(defaults.output_bytes),
        }
    }
}

/// Transport-neutral request shape for future MCP or other structured clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptRequest {
    pub source: String,
    /// Host-provided, relative-path library sources. Never filesystem authority.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modules: BTreeMap<String, String>,
    #[serde(default)]
    pub initial_cursor: u64,
    #[serde(default)]
    pub limits: ScriptLimits,
}

impl ScriptRequest {
    pub fn validate(&self) -> Result<(), ScriptError> {
        super::modules::validate_sources(
            &self.source,
            &self.modules,
            self.limits.bounded().source_bytes,
        )
    }
    /// Resolve the dependency graph without byte access or executing commands.
    pub fn validate_imports(
        &self,
        cancellation: Option<&std::sync::atomic::AtomicBool>,
    ) -> Result<Vec<String>, ScriptError> {
        Ok(super::modules::link(
            &self.source,
            &self.modules,
            self.limits.bounded().source_bytes,
            cancellation,
        )?
        .modules)
    }
}

/// Parse an untrusted JSON request without allocating an unbounded source.
/// Hosts must still provide their own `ScriptEnvironment` and authorization.
pub fn load_script_request_json(json: &str) -> Result<ScriptRequest, ScriptError> {
    if json.len() > MAX_SCRIPT_REQUEST_JSON_BYTES {
        return Err(ScriptError::RequestLimit {
            limit: MAX_SCRIPT_REQUEST_JSON_BYTES,
        });
    }
    let request: ScriptRequest = serde_json::from_str(json)?;
    request.validate()?;
    Ok(request)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptEdit {
    pub offset: u64,
    pub bytes: Vec<u8>,
}

/// Explicit, ordered values published by a script for structured clients.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptResult {
    pub name: String,
    pub value: ScriptResultValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<ScriptResultRange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScriptResultRange {
    pub offset: u64,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScriptResultValue {
    Unsigned {
        value: u64,
    },
    Scalar {
        dtype: ScalarType,
        value: String,
    },
    NamedScalar {
        type_name: String,
        dtype: ScalarType,
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        member: Option<String>,
    },
    Text {
        value: String,
    },
    Bytes {
        hex: String,
    },
    Value {
        value: super::ScriptValue,
    },
}

/// Backward-compatible script name for the shared analysis fingerprint.
pub type ScriptDocumentBinding = crate::AnalysisDocumentBinding;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptPlan {
    #[serde(flatten)]
    pub binding: ScriptDocumentBinding,
    pub edits: Vec<ScriptEdit>,
    pub output: String,
    pub cursor: u64,
    pub statements: usize,
    pub bytes_changed: usize,
    pub variables: BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modules: Vec<String>,
    /// Complete typed locals; legacy variables retains unsigned values only.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, super::ScriptValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub types: BTreeMap<String, crate::ScalarTypeDefinition>,
    /// Named, ordered values intentionally published by the script.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<ScriptResult>,
    /// Read-only fields emitted by programmable declarations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub structure: Vec<crate::StructureField>,
}

impl Default for ScriptLimits {
    fn default() -> Self {
        Self {
            source_bytes: 64 * 1024,
            statements: 1_000,
            bytes_accessed: 1024 * 1024,
            output_bytes: 64 * 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptExecution {
    pub(super) binding: ScriptDocumentBinding,
    pub(super) edits: Vec<(u64, Vec<u8>)>,
    pub output: String,
    pub cursor: u64,
    pub statements: usize,
    pub bytes_changed: usize,
    /// Final local unsigned integer values, without parsing display output.
    pub variables: BTreeMap<String, u64>,
    pub modules: Vec<String>,
    pub values: BTreeMap<String, super::ScriptValue>,
    pub types: BTreeMap<String, crate::ScalarTypeDefinition>,
    pub results: Vec<ScriptResult>,
    pub structure: Vec<crate::StructureField>,
}

impl ScriptExecution {
    /// Revision of the immutable snapshot used during planning.
    pub fn revision(&self) -> u64 {
        self.binding.revision
    }

    /// Document identity and snapshot version used during planning.
    pub fn binding(&self) -> ScriptDocumentBinding {
        self.binding
    }

    /// Check whether a retained execution still describes this exact byte view.
    /// This is a freshness check; applying edits still requires host authority.
    pub fn is_current(&self, view: &impl ByteView) -> bool {
        self.binding.matches(view)
    }

    /// Planned overwrite ranges, exposed as a read-only view for structured
    /// integrations such as a future MCP tool.
    pub fn planned_edits(&self) -> &[(u64, Vec<u8>)] {
        &self.edits
    }

    /// Converts an execution into a transport-safe plan with named edit
    /// fields, suitable for JSON or a future MCP response.
    pub fn plan(&self) -> ScriptPlan {
        ScriptPlan {
            binding: self.binding,
            edits: self
                .edits
                .iter()
                .map(|(offset, bytes)| ScriptEdit {
                    offset: *offset,
                    bytes: bytes.clone(),
                })
                .collect(),
            output: self.output.clone(),
            cursor: self.cursor,
            statements: self.statements,
            bytes_changed: self.bytes_changed,
            variables: self.variables.clone(),
            modules: self.modules.clone(),
            values: self.values.clone(),
            types: self.types.clone(),
            results: self.results.clone(),
            structure: self.structure.clone(),
        }
    }
}

#[derive(Debug, Error)]
pub enum ScriptError {
    #[error("{module}: {error}")]
    Module {
        module: String,
        line: usize,
        error: Box<ScriptError>,
    },
    #[error("invalid script request JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("script request JSON exceeds the {limit}-byte limit")]
    RequestLimit { limit: usize },
    #[error("script source exceeds the {limit}-byte limit")]
    SourceLimit { limit: usize },
    #[error("script exceeds the {limit}-statement limit")]
    StatementLimit { limit: usize },
    #[error("line {line}: script call depth exceeds {limit}")]
    CallDepthLimit { line: usize, limit: usize },
    #[error("line {line}: script structure depth exceeds {limit}")]
    StructureDepthLimit { line: usize, limit: usize },
    #[error("script byte access exceeds the {limit}-byte limit")]
    AccessLimit { limit: usize },
    #[error("script output exceeds the {limit}-byte limit")]
    OutputLimit { limit: usize },
    #[error("script emits more than {limit} published results or structure nodes")]
    ResultCountLimit { limit: usize },
    #[error("script structured output exceeds the {limit}-byte limit")]
    ResultBytesLimit { limit: usize },
    #[error("script retained local values exceed the {limit}-byte limit")]
    ValueBytesLimit { limit: usize },
    #[error("script retains more than {limit} local variables across call scopes")]
    VariableCountLimit { limit: usize },
    #[error("line {line}: script permission denied for {capability}")]
    PermissionDenied {
        line: usize,
        capability: &'static str,
    },
    #[error("script was cancelled")]
    Cancelled,
    #[error("line {line}: unknown command {command:?}")]
    UnknownCommand { line: usize, command: String },
    #[error("line {line}: {message}")]
    Syntax { line: usize, message: String },
    #[error("line {line}: byte range is outside the document")]
    OutOfBounds { line: usize },
    #[error(
        "line {line}: incomplete read at 0x{offset:X}: expected {expected} bytes, got {actual}"
    )]
    IncompleteRead {
        line: usize,
        offset: u64,
        expected: usize,
        actual: usize,
    },
    #[error("line {line}: string at 0x{offset:X} has no NUL terminator within {limit} bytes")]
    UnterminatedString {
        line: usize,
        offset: u64,
        limit: usize,
    },
    #[error(
        "line {line}: assertion failed at 0x{offset:X}: expected {expected:02X}, got {actual:02X}"
    )]
    AssertionFailed {
        line: usize,
        offset: u64,
        expected: u8,
        actual: u8,
    },
    #[error("line {line}: condition assertion failed")]
    ConditionFailed { line: usize },
    #[error("line {line}: search pattern was not found")]
    SearchNotFound { line: usize },
    #[error("document changed after the script was planned")]
    StaleDocument,
    #[error(transparent)]
    Document(#[from] DocumentError),
}
