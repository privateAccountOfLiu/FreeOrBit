use super::*;
pub const MAX_TEMPLATE_ARRAY_DEFINITION_BYTES: usize = 512 * 1024;
pub const MAX_TEMPLATE_ARRAY_PREFIX_BYTES: usize = 1024 * 1024;
pub const MAX_TEMPLATE_ARRAY_PAGE_BYTES: usize = 64 * 1024;
pub const MAX_TEMPLATE_ARRAY_PAGE_ITEMS: usize = 128;
pub const MAX_TEMPLATE_ARRAY_PAGE_NODES: u64 = 256;
pub const MAX_TEMPLATE_ARRAY_READ_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateArrayDefinition {
    /// Schema-v1 fields before the array, sharing the item's types/definitions.
    pub prefix: TemplateDocument,
    /// Execute prefix declarations sequentially and use their final cursor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sequential_prefix: bool,
    pub item: TemplateField,
    pub count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count_from: Option<TemplateValueSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

impl TemplateArrayDefinition {
    pub fn validate(&self) -> Result<(), TemplateArrayError> {
        super::compile(self).map(|_| ())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateArrayDescriptor {
    pub binding: AnalysisDocumentBinding,
    pub offset: u64,
    pub count: u64,
    pub stride: u64,
    pub byte_len: u64,
    pub nodes_per_item: u64,
    pub prefix_bytes_read: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateArrayReadRequest {
    pub binding: AnalysisDocumentBinding,
    pub start: u64,
    pub page_size: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateArrayRead {
    pub array: TemplateArrayDescriptor,
    pub start: u64,
    pub next_start: Option<u64>,
    pub fields: Vec<StructureField>,
    pub diagnostics: Vec<Diagnostic>,
    pub paged_arrays: BTreeMap<String, crate::PackedArrayDescriptor>,
    pub layout_arrays: BTreeMap<String, crate::LayoutArrayDeclaration>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub record_arrays: BTreeMap<String, TemplateArrayDeclaration>,
    pub bytes_read: u64,
}

/// Serializable metadata plus an opaque local reader. Deserializing metadata
/// never restores read authority or captured runtime observations.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateArrayDeclaration {
    pub descriptor: TemplateArrayDescriptor,
    #[serde(skip)]
    pub(super) reader: Option<std::sync::Arc<TemplateArrayView>>,
}

impl PartialEq for TemplateArrayDeclaration {
    fn eq(&self, other: &Self) -> bool {
        // Work counters are not declaration identity: unrelated deferred
        // metadata replay may perform a different amount of prefix IO.
        let mut descriptor = self.descriptor.clone();
        descriptor.prefix_bytes_read = other.descriptor.prefix_bytes_read;
        descriptor == other.descriptor
    }
}
impl Eq for TemplateArrayDeclaration {}

impl TemplateArrayDeclaration {
    pub fn read(
        &self,
        view: &dyn ByteView,
        request: &TemplateArrayReadRequest,
        path: &str,
        cancel: Option<&AtomicBool>,
    ) -> Result<TemplateArrayRead, TemplateArrayError> {
        self.reader
            .as_ref()
            .ok_or_else(|| {
                TemplateArrayError::InvalidRequest(
                    "record-array metadata has no local reader; use its owning analysis host"
                        .into(),
                )
            })?
            .read(view, request, path, cancel)
    }
}

#[derive(Debug, Error)]
pub enum TemplateArrayError {
    #[error("invalid template array definition: {0}")]
    InvalidDefinition(String),
    #[error("invalid template array request: {0}")]
    InvalidRequest(String),
    #[error("template array source changed")]
    Stale,
    #[error("template array read cancelled")]
    Cancelled,
    #[error("template array requires read capability")]
    ReadDenied,
    #[error("template array item {index}: {message}")]
    Item { index: u64, message: String },
    #[error(transparent)]
    Template(TemplateError),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl From<TemplateError> for TemplateArrayError {
    fn from(error: TemplateError) -> Self {
        match error {
            TemplateError::Cancelled => Self::Cancelled,
            TemplateError::StaleDocument => Self::Stale,
            other => Self::Template(other),
        }
    }
}
