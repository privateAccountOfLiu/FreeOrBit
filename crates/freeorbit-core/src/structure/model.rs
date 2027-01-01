use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ComparisonOp;

/// Maximum source bytes formatted into one structure-table byte value.
/// Larger fields remain addressable by their full offset and size.
pub const TEMPLATE_VALUE_PREVIEW_BYTES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum StructureFormat {
    Pe,
    Png,
    Jpeg,
    Gif,
    WebP,
    Zip,
    Pdf,
    Mp4,
    Mp3,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldStatus {
    Complete,
    /// Parsing is waiting for a verified executable-array boundary.
    Deferred,
    Truncated,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub path: String,
    pub offset: u64,
    pub message: String,
    #[serde(default, skip_serializing_if = "DiagnosticSeverity::is_error")]
    pub severity: DiagnosticSeverity,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    #[default]
    Error,
    Warning,
}

impl DiagnosticSeverity {
    fn is_error(&self) -> bool {
        *self == Self::Error
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateIdentity {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureField {
    pub name: String,
    pub r#type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub value: String,
    /// Optional read-only display text. `value` remains the original scalar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_value: Option<String>,
    pub offset: u64,
    pub size: u64,
    pub children: Vec<StructureField>,
    pub path: String,
    pub status: FieldStatus,
    pub dtype: Option<ScalarType>,
    pub display: Option<BytesDisplay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_slice: Option<BitSliceRange>,
}

impl StructureField {
    pub fn display_text(&self) -> &str {
        self.display_value.as_deref().unwrap_or(&self.value)
    }
}

/// A named range within an unsigned scalar storage field. Bit 0 is the
/// least-significant bit of the decoded scalar, independent of byte order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BitSliceRange {
    pub storage: ScalarType,
    pub lsb: u8,
    pub width: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureAnalysis {
    pub format: StructureFormat,
    pub fields: Vec<StructureField>,
    pub template: Option<TemplateIdentity>,
    pub status: FieldStatus,
    pub diagnostics: Vec<Diagnostic>,
    /// Metadata-only packed arrays, keyed by their structure field path.
    /// The original template owns the shared type catalog, not each descriptor.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub paged_arrays: BTreeMap<String, crate::PackedArrayDescriptor>,
    /// Independent executable records. Extent is unknown until indexed, not zero.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layout_arrays: BTreeMap<String, LayoutArrayDeclaration>,
    /// Uniform template records with host-private, source-bound readers.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub record_arrays: BTreeMap<String, super::parser::TemplateArrayDeclaration>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutArrayDeclaration {
    pub binding: crate::AnalysisDocumentBinding,
    pub definition: crate::LayoutArrayDefinition,
    /// End of the enclosing storage, not a declared or decoded extent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_end: Option<u64>,
    /// A verified end is needed to finish parsing this part of the template.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deferred: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ParseLimits {
    pub max_depth: u32,
    pub max_nodes: u64,
    pub max_field_bytes: u64,
    pub max_total_read: u64,
    pub max_repeat: u64,
}

/// Transport-neutral template parse request for integrations such as MCP.
/// The document bytes remain owned by the caller; this request contains only
/// bounded declarative template data and resource limits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateParseRequest {
    pub template: TemplateDocument,
    #[serde(default)]
    pub limits: ParseLimits,
}

impl Default for ParseLimits {
    fn default() -> Self {
        Self {
            max_depth: 32,
            max_nodes: 20_000,
            max_field_bytes: 16 * 1024 * 1024,
            max_total_read: 64 * 1024 * 1024,
            max_repeat: 10_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateDocument {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub matchers: Vec<TemplateMatcher>,
    /// Reusable field layouts, expanded and cycle-checked during compilation.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub definitions: BTreeMap<String, Vec<TemplateField>>,
    /// Shared packed record/array types, aliases and integer enums.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub types: BTreeMap<String, crate::ScalarTypeDefinition>,
    pub fields: Vec<TemplateField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TemplateMatcher {
    Extension { extension: String },
    Magic { offset: u64, hex: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateField {
    pub id: String,
    pub name: String,
    pub at: u64,
    /// Optional pointer value read relative to the containing base. `at` is
    /// added to the resolved pointer target as a static displacement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_from: Option<TemplateOffsetSource>,
    /// Optional author-provided explanation shown by structure viewers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Read-only text derived from decoded members or an immutable scalar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presentation: Option<TemplatePresentation>,
    /// Optional numeric labels shown beside scalar values in the structure view.
    #[serde(default, rename = "enum")]
    pub enum_values: BTreeMap<String, String>,
    /// Include this field only when an unsigned source (optionally transformed
    /// by an expression and bit mask) matches the expected value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<TemplateCondition>,
    pub kind: TemplateFieldKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplatePresentation {
    /// Scalar recipes see an immutable virtual `raw` member, not byte children.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scalar: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub value: Vec<TemplateTextPart>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comment: Vec<TemplateTextPart>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TemplateTextPart {
    Literal {
        text: String,
    },
    SignedDecimal {
        field: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        members: Vec<String>,
    },
    UnsignedDecimal {
        field: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        members: Vec<String>,
    },
    Number {
        field: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        members: Vec<String>,
        /// Checked integer expression over this decoded member as `$raw`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expr: Option<String>,
        options: crate::NumberTextSpec,
    },
    Ascii {
        field: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        members: Vec<String>,
    },
    Choice {
        cases: Vec<TemplateTextCase>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fallback: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateTextCase {
    pub field: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    pub equals: i64,
    #[serde(default, skip_serializing_if = "ComparisonOp::is_eq")]
    pub op: ComparisonOp,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateCondition {
    pub at: u64,
    pub dtype: ScalarType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, TemplateScalarSource>,
    pub equals: u64,
    /// Compare the (optionally masked) source against `equals`. Omitted for
    /// existing templates, preserving equality semantics.
    #[serde(default, skip_serializing_if = "ComparisonOp::is_eq")]
    pub op: ComparisonOp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateOffsetSource {
    pub at: u64,
    pub dtype: ScalarType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, TemplateScalarSource>,
    #[serde(default)]
    pub base: TemplateOffsetBase,
    /// `raw * scale + add` is resolved with checked arithmetic.
    #[serde(default = "default_scalar_scale", skip_serializing_if = "is_one")]
    pub scale: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub add: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateOffsetBase {
    #[default]
    Parent,
    Document,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TemplateFieldKind {
    /// Typed non-storage integer, retained in the current lexical scope only.
    Local {
        dtype: ScalarType,
        value: TemplateValueSource,
    },
    /// Require a predicate at the current cursor without consuming storage.
    Assert {
        condition: TemplateValueSource,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message: Option<String>,
    },
    /// Update the nearest lexical integer local, never a mapped file field.
    Assign {
        target: String,
        value: TemplateValueSource,
    },
    /// Ordered pre-test execution; item and optional step have separate scopes.
    Loop {
        condition: TemplateValueSource,
        max_iterations: u64,
        item: Box<TemplateField>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        step: Option<Box<TemplateField>>,
        #[serde(default, skip_serializing_if = "is_false")]
        post_test: bool,
    },
    /// Exit or continue the nearest ordered loop; never mapped storage.
    Break,
    Continue,
    /// Signed checked predicate with exactly one scoped branch execution.
    #[serde(rename = "if")]
    Conditional {
        condition: TemplateValueSource,
        then: Box<TemplateField>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        otherwise: Option<Box<TemplateField>>,
    },
    /// Change a sequence's logical position without reading or editing bytes.
    Seek {
        value: TemplateValueSource,
        #[serde(default)]
        relative: bool,
    },
    Scalar {
        dtype: ScalarType,
    },
    NamedScalar {
        name: String,
        /// Compiler-only cache; never accepted from or emitted to JSON.
        #[serde(skip)]
        resolved: Option<ScalarType>,
        /// Compiler-only presentation mode; recalculated from the type registry.
        #[serde(skip)]
        flags: bool,
    },
    /// A shared packed record/array type, resolved only by the compiler.
    Named {
        name: String,
        #[serde(skip)]
        resolved: Option<Box<TemplateFieldKind>>,
    },
    /// Fixed-layout array whose elements are read only by explicit page requests.
    PagedArray {
        element: String,
        count: u64,
        /// Like byte lengths, the source is relative to the containing parent.
        #[serde(default)]
        count_from: Option<TemplateValueSource>,
        /// Recomputed from the shared type catalog on every compilation.
        #[serde(skip)]
        stride: u64,
    },
    /// Template records whose extent is proven without reading item bytes.
    RecordArray {
        item: Box<TemplateField>,
        count: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count_from: Option<TemplateValueSource>,
    },
    /// On-demand records. Unreserved nested instances defer dependent fields.
    LayoutArray {
        program: Box<crate::LayoutArrayProgram>,
        count: u64,
        #[serde(default)]
        count_from: Option<TemplateValueSource>,
        /// Reserved byte length, or the hard maximum for span_from.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        span_from: Option<TemplateValueSource>,
    },
    /// Require exact bytes at this field's offset. Unlike a file-level magic
    /// matcher, this can validate markers inside nested or repeated records.
    AssertBytes {
        hex: String,
    },
    /// Validate an unsigned scalar in place and consume its byte width.
    AssertScalar {
        dtype: ScalarType,
        equals: u64,
        #[serde(default, skip_serializing_if = "ComparisonOp::is_eq")]
        op: ComparisonOp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mask: Option<u64>,
    },
    /// Explicit slices of one unsigned storage scalar. Bit positions are
    /// numbered from the least-significant bit of the decoded integer.
    Bitfield {
        dtype: ScalarType,
        slices: Vec<TemplateBitSlice>,
    },
    Bytes {
        /// Hard upper bound for the byte field, used when `length_from` is absent.
        length: u64,
        display: BytesDisplay,
        /// Optional unsigned scalar relative to the containing base that
        /// supplies the runtime length. `length` remains the maximum.
        #[serde(default)]
        length_from: Option<TemplateValueSource>,
    },
    /// UTF-8 text preceded by a .NET BinaryReader 7-bit encoded byte length.
    DotnetString {
        /// Hard upper bound for the encoded UTF-8 payload, excluding the prefix.
        max_bytes: u64,
    },
    /// ASCII/UTF-8 bytes terminated by one NUL byte, or UTF-16LE code units
    /// terminated by one zero code unit. The terminator is included in the
    /// parsed extent but not in the displayed value. max_bytes bounds the
    /// payload; for UTF-16LE it must be even.
    #[serde(rename = "cstring")]
    CString {
        max_bytes: u64,
        display: BytesDisplay,
    },
    /// Skip forward to an absolute power-of-two byte boundary. Most useful
    /// as a child of `sequence`, where following fields use the new cursor.
    Align {
        boundary: u64,
    },
    Struct {
        #[serde(default)]
        size: Option<u64>,
        fields: Vec<TemplateField>,
    },
    /// Instantiate a named reusable layout at this field's offset.
    Use {
        definition: String,
        #[serde(default, skip_serializing_if = "is_struct_layout")]
        layout: TemplateUseLayout,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size: Option<u64>,
    },
    /// Children are laid out in order. Each child's `at` is relative to the
    /// cursor after the preceding child's actual parsed extent.
    Sequence {
        fields: Vec<TemplateField>,
    },
    /// Selects one bounded child layout from an unsigned tag at the switch base.
    Switch {
        selector: TemplateValueSource,
        cases: Vec<TemplateSwitchCase>,
        #[serde(default)]
        default: Vec<TemplateField>,
        /// Reject an unlisted selector instead of treating it as an empty branch.
        #[serde(default)]
        strict: bool,
        #[serde(default)]
        size: Option<u64>,
    },
    Repeat {
        count: u64,
        item: Box<TemplateField>,
        #[serde(default)]
        stride: Option<u64>,
        /// Optional scalar field, relative to the repeat base, that supplies the
        /// runtime item count. `count` remains the hard upper bound.
        #[serde(default)]
        count_from: Option<TemplateValueSource>,
    },
    /// Consecutive variable-sized items terminated by exact marker bytes.
    RepeatUntil {
        max_count: u64,
        sentinel_hex: String,
        item: Box<TemplateField>,
    },
    /// Consecutive records, using an exact count or ending at the storage boundary.
    RepeatRecords {
        max_count: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count_from: Option<TemplateValueSource>,
        item: Box<TemplateField>,
    },
    /// A nonnegative integer prefix followed by consecutive variable-sized items.
    CountedRepeat {
        max_count: u64,
        count_dtype: ScalarType,
        item: Box<TemplateField>,
    },
    /// Consecutive items for the set bits in an unsigned mask prefix.
    BitmaskRepeat {
        mask_dtype: ScalarType,
        mask: u64,
        item: Box<TemplateField>,
    },
}

impl TemplateFieldKind {
    pub(crate) fn layout(&self) -> &Self {
        match self {
            Self::Named {
                resolved: Some(layout),
                ..
            } => layout,
            _ => self,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemplateUseLayout {
    #[default]
    Struct,
    Sequence,
}

fn is_struct_layout(layout: &TemplateUseLayout) -> bool {
    *layout == TemplateUseLayout::Struct
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateBitSlice {
    pub id: String,
    pub name: String,
    pub lsb: u8,
    pub width: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, rename = "enum")]
    pub enum_values: BTreeMap<String, String>,
}

impl TemplateBitSlice {
    pub(crate) fn extract(&self, raw: u64) -> u64 {
        (raw >> self.lsb) & (u64::MAX >> (64 - self.width))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateSwitchCase {
    pub value: u64,
    pub fields: Vec<TemplateField>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateValueSource {
    pub at: u64,
    pub dtype: ScalarType,
    /// Reuse a previously parsed integer by its exact lexical field ID.
    /// With this source, `at` must be zero and `base` must be `parent`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// Exact child IDs below `field`, traversed in order. IDs containing
    /// periods are not split and cannot be confused with child paths.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// Use the logical document length as `$raw` without reading bytes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub view_length: bool,
    /// Base for the primary `$raw` read; named sources keep their own bases.
    #[serde(default, skip_serializing_if = "is_parent_base")]
    pub base: TemplateOffsetBase,
    /// Optional checked expression over `$raw` and named unsigned sources.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, TemplateScalarSource>,
    /// The raw or expression result is transformed as `value * scale + add`
    /// with checked arithmetic.
    #[serde(default = "default_scalar_scale", skip_serializing_if = "is_one")]
    pub scale: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub add: u64,
}

/// Compatibility name for value sources used by earlier repeat templates.
pub type RepeatCountSource = TemplateValueSource;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateScalarSource {
    pub at: u64,
    pub dtype: ScalarType,
    /// Reuse an exact lexical observation instead of reading its bytes again.
    /// Signed integer declarations are accepted only when nonnegative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// A read-free logical document length, mutually exclusive with field.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub view_length: bool,
    /// Current logical layout position; mutually exclusive with field/length.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cursor: bool,
    /// Named expression reads are relative to the containing parent by
    /// default, or to document offset zero when explicitly requested.
    #[serde(default, skip_serializing_if = "is_parent_base")]
    pub base: TemplateOffsetBase,
}

impl TemplateScalarSource {
    pub(crate) fn read_size(&self) -> u64 {
        if self.field.is_some() || self.view_length || self.cursor {
            0
        } else {
            self.dtype.size()
        }
    }

    pub(crate) fn parent_span(&self) -> u64 {
        if self.read_size() != 0 && self.base == TemplateOffsetBase::Parent {
            self.at.saturating_add(self.dtype.size())
        } else {
            0
        }
    }
}

fn is_parent_base(base: &TemplateOffsetBase) -> bool {
    *base == TemplateOffsetBase::Parent
}

const fn default_scalar_scale() -> u64 {
    1
}

fn is_false(value: &bool) -> bool {
    !value
}
fn is_one(value: &u64) -> bool {
    *value == 1
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BytesDisplay {
    Hex,
    Ascii,
    Utf8,
    Utf16le,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScalarType {
    U8,
    I8,
    U16le,
    U16be,
    I16le,
    I16be,
    U32le,
    U32be,
    I32le,
    I32be,
    U64le,
    U64be,
    I64le,
    I64be,
    F32le,
    F32be,
    F64le,
    F64be,
}

impl ScalarType {
    pub(crate) fn raw_integer_type(self) -> Option<Self> {
        use ScalarType::*;
        Some(match self {
            I8 => U8,
            I16le => U16le,
            I16be => U16be,
            I32le => U32le,
            I32be => U32be,
            I64le => U64le,
            I64be => U64be,
            F32le | F32be | F64le | F64be => return None,
            _ => self,
        })
    }

    pub fn size(self) -> u64 {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16le | Self::U16be | Self::I16le | Self::I16be => 2,
            Self::U32le | Self::U32be | Self::I32le | Self::I32be | Self::F32le | Self::F32be => 4,
            Self::U64le | Self::U64be | Self::I64le | Self::I64be | Self::F64le | Self::F64be => 8,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::I8 => "i8",
            Self::U16le => "u16le",
            Self::U16be => "u16be",
            Self::I16le => "i16le",
            Self::I16be => "i16be",
            Self::U32le => "u32le",
            Self::U32be => "u32be",
            Self::I32le => "i32le",
            Self::I32be => "i32be",
            Self::U64le => "u64le",
            Self::U64be => "u64be",
            Self::I64le => "i64le",
            Self::I64be => "i64be",
            Self::F32le => "f32le",
            Self::F32be => "f32be",
            Self::F64le => "f64le",
            Self::F64be => "f64be",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledTemplate {
    pub(crate) document: TemplateDocument,
    pub(crate) fields: Vec<TemplateField>,
    pub(crate) matchers: Vec<CompiledMatcher>,
    pub(crate) span: u64,
}

impl CompiledTemplate {
    pub fn document(&self) -> &TemplateDocument {
        &self.document
    }
    /// Static declared span, including scalar pointer sources but not the
    /// runtime extent of targets reached through `at_from`.
    pub fn span(&self) -> u64 {
        self.span
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CompiledMatcher {
    Extension(String),
    Magic { offset: u64, bytes: Vec<u8> },
}
