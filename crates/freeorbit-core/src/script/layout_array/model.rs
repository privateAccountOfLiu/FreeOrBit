use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_LAYOUT_ARRAY_CHECKPOINTS: usize = 256;
pub const MAX_LAYOUT_ARRAY_BATCH_RECORDS: usize = 256;
pub const MAX_LAYOUT_ARRAY_PAGE_ITEMS: usize = 128;
pub const MAX_LAYOUT_ARRAY_PAGE_NODES: usize = 256;
pub const MAX_LAYOUT_ARRAY_PAGE_BYTES: usize = 64 * 1024;
pub const MAX_LAYOUT_ARRAY_DEFINITION_JSON_BYTES: usize = 512 * 1024;
pub const MAX_LAYOUT_ARRAY_STATE_BYTES: usize = 8 * 1024;
pub const MAX_LAYOUT_ARRAY_CHECKPOINT_STATE_BYTES: usize = 128 * 1024;

/// Opt-in transition. The value-only reducer receives (state, item, index).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayCarry {
    pub initial: ScriptValue,
    pub reducer: String,
}

/// Reusable declaration-only code; the host supplies the byte offset/count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayProgram {
    pub source: String,
    #[serde(default)]
    pub modules: BTreeMap<String, String>,
    pub layout: String,
    #[serde(default)]
    pub arguments: Vec<ScriptValue>,
    #[serde(default)]
    pub index_argument: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carry: Option<LayoutArrayCarry>,
}

impl LayoutArrayProgram {
    pub fn definition(&self, offset: u64, count: u64) -> LayoutArrayDefinition {
        LayoutArrayDefinition {
            source: self.source.clone(),
            modules: self.modules.clone(),
            layout: self.layout.clone(),
            arguments: self.arguments.clone(),
            index_argument: self.index_argument,
            carry: self.carry.clone(),
            offset,
            count,
            byte_len: None,
        }
    }

    /// Checks code/arguments without reading a document or running a record.
    pub fn validate(&self) -> Result<(), LayoutArrayError> {
        super::execution::prepare(&self.definition(0, 0)).map(|_| ())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayDefinition {
    /// Declaration-only root plus host-provided declaration-only libraries.
    pub source: String,
    #[serde(default)]
    pub modules: BTreeMap<String, String>,
    pub layout: String,
    #[serde(default)]
    pub arguments: Vec<ScriptValue>,
    /// Pass the original u64 item index as the first layout parameter.
    #[serde(default)]
    pub index_argument: bool,
    /// Pass carried state after the optional index and before fixed arguments.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carry: Option<LayoutArrayCarry>,
    pub offset: u64,
    pub count: u64,
    /// Optional reserved storage, including any unread padding. Record IO is
    /// restricted to this window; actual decoded extent may be shorter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub byte_len: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayBudget {
    pub records: usize,
    pub statements: usize,
    pub bytes_read: usize,
}
impl Default for LayoutArrayBudget {
    fn default() -> Self {
        Self {
            records: 64,
            statements: 1_000,
            bytes_read: 1024 * 1024,
        }
    }
}
impl LayoutArrayBudget {
    pub(super) fn bounded(self) -> Result<Self, LayoutArrayError> {
        if self.records == 0 || self.statements == 0 {
            return invalid("records and statements budgets must be nonzero");
        }
        Ok(Self {
            records: self.records.min(MAX_LAYOUT_ARRAY_BATCH_RECORDS),
            statements: self.statements.min(ScriptLimits::default().statements),
            bytes_read: self.bytes_read.min(ScriptLimits::default().bytes_accessed),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayReadRequest {
    /// Process-local index lifetime, not an authorization token.
    pub index_id: u64,
    pub binding: AnalysisDocumentBinding,
    pub start: u64,
    pub page_size: usize,
    #[serde(default)]
    pub budget: LayoutArrayBudget,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayDescriptor {
    pub index_id: u64,
    pub binding: AnalysisDocumentBinding,
    pub layout: String,
    pub offset: u64,
    pub count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub byte_len: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayPosition {
    pub index: u64,
    pub offset: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutArrayReadState {
    /// No page items yet; repeat the same request with a fresh work budget.
    /// The target boundary may have been reached on the last allowed record.
    Seeking,
    PageFull,
    ArrayEnd,
    /// A bounded partial page; next_start resumes after its returned items.
    BudgetExhausted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayItem {
    pub index: u64,
    pub offset: u64,
    pub size: u64,
    pub value: ScriptValue,
    /// Read-only tree, rooted at items[INDEX], with absolute byte ranges.
    pub field: crate::StructureField,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayRead {
    pub array: LayoutArrayDescriptor,
    pub requested_start: u64,
    pub state: LayoutArrayReadState,
    pub position: LayoutArrayPosition,
    pub items: Vec<LayoutArrayItem>,
    pub next_start: Option<u64>,
    pub records_scanned: usize,
    pub statements: usize,
    /// Actual returned source bytes, including a budget-interrupted attempt.
    pub bytes_read: usize,
}

#[derive(Debug, thiserror::Error)]
pub enum LayoutArrayError {
    #[error("invalid layout array request: {0}")]
    InvalidRequest(String),
    #[error("layout array source changed; open a new index")]
    Stale,
    #[error("layout array index changed; use a new descriptor/request")]
    TargetChanged,
    #[error("layout array read cancelled")]
    Cancelled,
    #[error("layout arrays require the host's read capability")]
    ReadDenied,
    #[error("layout item {index} failed: {error}")]
    Item {
        index: u64,
        #[source]
        error: ScriptError,
    },
    #[error(transparent)]
    Script(#[from] ScriptError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub(super) fn invalid<T>(message: impl Into<String>) -> Result<T, LayoutArrayError> {
    Err(LayoutArrayError::InvalidRequest(message.into()))
}
