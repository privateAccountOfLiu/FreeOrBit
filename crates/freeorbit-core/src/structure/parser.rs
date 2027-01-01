use crate::TemplateValueSource;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
mod bindings;
mod conditional;
mod continuation;
mod expressions;
mod geometry;
mod loops;
mod sequence;
mod statements;
mod template_arrays;
pub use template_arrays::*;
mod paging;
mod presentation;
mod records;
use bindings::{BoundScalar, FieldBinding, FieldBindings};
pub(crate) use continuation::extent_key;
pub use continuation::{TemplateExtents, continue_document_template};

use crate::{AnalysisDocumentBinding, ByteView, ComparisonOp};
use thiserror::Error;

use super::debugging::{TemplateDebugControl, TemplateDebugState, TemplateDebugger, kind_label};

use super::model::{
    BitSliceRange, BytesDisplay, CompiledTemplate, Diagnostic, DiagnosticSeverity, FieldStatus,
    ParseLimits, RepeatCountSource, ScalarType, StructureAnalysis, StructureField, StructureFormat,
    TEMPLATE_VALUE_PREVIEW_BYTES, TemplateCondition, TemplateField, TemplateFieldKind,
    TemplateIdentity, TemplateOffsetBase, TemplateOffsetSource, TemplateParseRequest,
    TemplateScalarSource,
};
use super::template::{
    MAX_TEMPLATE_RESULT_JSON_BYTES, TemplateError, check_result_size, compile_template_ref,
};

/// Compiles and parses a bounded JSON-compatible request against any read-only
/// byte view, without exposing UI state or native handles to an integration.
pub fn parse_document_with_template_request(
    view: &dyn ByteView,
    request: &TemplateParseRequest,
) -> Result<StructureAnalysis, TemplateError> {
    parse_document_with_template_request_cancellable(view, request, None)
}

/// Read-only request execution with cancellation and a source-version fence.
pub fn parse_document_with_template_request_cancellable(
    view: &dyn ByteView,
    request: &TemplateParseRequest,
    cancellation: Option<&AtomicBool>,
) -> Result<StructureAnalysis, TemplateError> {
    execute_template_request(view, request, cancellation, None)
}

/// Uses the ordinary parser and budgets; debugger snapshots are observations,
/// never partial analyses that can be installed or used as edit authority.
pub fn debug_document_with_template_request<'a>(
    view: &'a dyn ByteView,
    request: &TemplateParseRequest,
    cancellation: Option<&'a AtomicBool>,
    debugger: TemplateDebugControl<'a>,
) -> Result<StructureAnalysis, TemplateError> {
    execute_template_request(view, request, cancellation, Some(debugger))
}

fn execute_template_request<'a>(
    view: &'a dyn ByteView,
    request: &TemplateParseRequest,
    cancellation: Option<&'a AtomicBool>,
    debugger: Option<TemplateDebugControl<'a>>,
) -> Result<StructureAnalysis, TemplateError> {
    let control = ParseControl {
        binding: AnalysisDocumentBinding::capture(view),
        cancellation,
        debugger: debugger.map(TemplateDebugger::new).transpose()?,
    };
    control.check(view)?;
    let template = compile_template_ref(&request.template)?;
    parse_controlled(view, &template, request.limits, control, None)
}

fn parse_controlled<'a>(
    view: &'a dyn ByteView,
    template: &CompiledTemplate,
    limits: ParseLimits,
    control: ParseControl<'a>,
    extents: Option<&'a TemplateExtents>,
) -> Result<StructureAnalysis, TemplateError> {
    control.check(view)?;
    let end_control = ParseControl {
        binding: control.binding,
        cancellation: control.cancellation,
        debugger: None,
    };
    let (analysis, exhausted) = parse_document_with_template_inner(
        view,
        template,
        limits,
        Some(MAX_TEMPLATE_RESULT_JSON_BYTES),
        Some(control),
        extents,
    )?;
    if exhausted {
        return Err(TemplateError::ResultLimit {
            limit: MAX_TEMPLATE_RESULT_JSON_BYTES,
        });
    }
    check_result_size(&analysis)?;
    end_control.check(view)?;
    Ok(analysis)
}

pub fn parse_document_with_template(
    view: &dyn ByteView,
    template: &CompiledTemplate,
    limits: ParseLimits,
) -> StructureAnalysis {
    parse_document_with_template_inner(view, template, limits, None, None, None)
        .expect("uncontrolled parsing cannot produce a control error")
        .0
}

fn parse_document_with_template_inner<'a>(
    view: &'a dyn ByteView,
    template: &CompiledTemplate,
    limits: ParseLimits,
    result_budget: Option<usize>,
    control: Option<ParseControl<'a>>,
    extents: Option<&'a TemplateExtents>,
) -> Result<(StructureAnalysis, bool), TemplateError> {
    let mut parser = Parser::new(view, limits, result_budget, control, extents);
    let (fields, _) = parser.parse_fields(&template.fields, 0, "", 1);
    finish_analysis(parser, fields, template)
}

fn finish_analysis(
    mut parser: Parser<'_>,
    fields: Vec<StructureField>,
    template: &CompiledTemplate,
) -> Result<(StructureAnalysis, bool), TemplateError> {
    let ambiguous =
        paging::retain_published(&mut parser.paged_arrays, &fields, |array| array.offset)
            .into_iter()
            .chain(paging::retain_published(
                &mut parser.layout_arrays,
                &fields,
                |array| array.definition.offset,
            ))
            .chain(paging::retain_published(
                &mut parser.record_arrays,
                &fields,
                |array| array.descriptor.offset,
            ));
    for (path, offset) in ambiguous {
        parser.diagnostic(
            &path,
            offset,
            "Ambiguous array field path; use distinct non-overlapping field ids",
        );
    }
    parser.stopped();
    if let Some(error) = parser.fatal {
        return Err(error);
    }
    let status = match aggregate_status(&fields) {
        FieldStatus::Complete | FieldStatus::Deferred if parser.had_error => FieldStatus::Invalid,
        FieldStatus::Complete if parser.waiting_for_extent => FieldStatus::Deferred,
        status => status,
    };
    let exhausted = parser.result_exhausted;
    let analysis = StructureAnalysis {
        format: StructureFormat::Unknown,
        fields,
        template: Some(TemplateIdentity {
            schema_version: template.document.schema_version,
            id: template.document.id.clone(),
            name: template.document.name.clone(),
        }),
        status,
        diagnostics: parser.diagnostics,
        paged_arrays: parser.paged_arrays,
        layout_arrays: parser.layout_arrays,
        record_arrays: parser.record_arrays,
    };
    Ok((analysis, exhausted))
}

impl<'a> Parser<'a> {
    fn new(
        view: &'a dyn ByteView,
        limits: ParseLimits,
        result_budget: Option<usize>,
        control: Option<ParseControl<'a>>,
        extents: Option<&'a TemplateExtents>,
    ) -> Self {
        Self {
            initial_binding: AnalysisDocumentBinding::capture(view),
            view,
            limits: clamp_limits(limits),
            geometry: false,
            geometry_alignment: 1,
            nodes: 0,
            total_read: 0,
            result_budget,
            result_bytes: 0,
            result_exhausted: false,
            diagnostics: Vec::new(),
            had_error: false,
            control,
            fatal: None,
            paged_arrays: BTreeMap::new(),
            layout_arrays: BTreeMap::new(),
            record_arrays: BTreeMap::new(),
            record_array_bytes: 0,
            layout_array_bytes: 0,
            array_window: (0, view.len()),
            read_window: None,
            extents,
            waiting_for_extent: false,
            scalar_scopes: Vec::new(),
            expression_cursor: 0,
            completed_cursor: None,
            loop_depth: 0,
            loop_flow: None,
        }
    }
}

pub fn deepest_field_at(fields: &[StructureField], offset: u64) -> Option<(&StructureField, &str)> {
    for field in fields {
        // A byte hover cannot identify one bit slice among several children
        // occupying the same storage bytes; show the owning scalar instead.
        if !field.r#type.starts_with("bitfield<")
            && let Some(found) = deepest_field_at(&field.children, offset)
        {
            return Some(found);
        }
        if offset >= field.offset && offset < field.offset.saturating_add(field.size) {
            return Some((field, field.path.as_str()));
        }
    }
    None
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ScalarValueError {
    #[error("value is empty")]
    Empty,
    #[error("value is not valid for {0}")]
    Invalid(&'static str),
    #[error("floating-point value must be finite")]
    NonFinite,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum BitSliceValueError {
    #[error("bit slice storage must be an unsigned scalar with a valid bit range")]
    InvalidRange,
    #[error("bit slice requires {expected} storage bytes, but received {actual}")]
    WrongLength { expected: usize, actual: usize },
    #[error("value must fit in {0} bits")]
    OutOfRange(u8),
}

/// Re-encodes one slice of the current scalar bytes, leaving all other bits
/// unchanged. Callers should read the latest document bytes immediately before
/// writing the result as a single fixed-length edit.
pub fn encode_bit_slice_value(
    range: BitSliceRange,
    current: &[u8],
    text: &str,
) -> Result<Vec<u8>, BitSliceValueError> {
    let storage_bits = range.storage.size() * 8;
    if range.width == 0
        || u64::from(range.lsb) + u64::from(range.width) > storage_bits
        || !matches!(
            range.storage,
            ScalarType::U8
                | ScalarType::U16le
                | ScalarType::U16be
                | ScalarType::U32le
                | ScalarType::U32be
                | ScalarType::U64le
                | ScalarType::U64be
        )
    {
        return Err(BitSliceValueError::InvalidRange);
    }
    if current.len() != range.storage.size() as usize {
        return Err(BitSliceValueError::WrongLength {
            expected: range.storage.size() as usize,
            actual: current.len(),
        });
    }
    let value = parse_unsigned::<u64>(text.trim(), range.storage.name())
        .map_err(|_| BitSliceValueError::OutOfRange(range.width))?;
    let low_mask = if range.width == 64 {
        u64::MAX
    } else {
        (1_u64 << range.width) - 1
    };
    if value > low_mask {
        return Err(BitSliceValueError::OutOfRange(range.width));
    }
    let raw =
        unsigned_scalar_value(range.storage, current).expect("validated unsigned scalar storage");
    let mask = low_mask << range.lsb;
    let updated = (raw & !mask) | ((value << range.lsb) & mask);
    encode_scalar_value(range.storage, &updated.to_string())
        .map_err(|_| BitSliceValueError::InvalidRange)
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum BytesValueError {
    #[error("hex field contains invalid character {0:?}")]
    InvalidHex(char),
    #[error("hex field must contain complete byte pairs")]
    IncompleteHex,
    #[error("ASCII field contains a non-ASCII character at byte {0}")]
    NonAscii(usize),
    #[error("invalid text escape: {0}")]
    InvalidEscape(String),
    #[error("field requires exactly {expected} bytes, but input encodes {actual}")]
    LengthMismatch { expected: u64, actual: usize },
}

pub fn encode_bytes_value(
    display: BytesDisplay,
    text: &str,
    expected_size: u64,
) -> Result<Vec<u8>, BytesValueError> {
    let bytes = match display {
        BytesDisplay::Hex => {
            let mut compact = String::with_capacity(text.len());
            let mut characters = text.chars().peekable();
            while let Some(character) = characters.next() {
                if character.is_whitespace() {
                    continue;
                }
                if character == '0' && matches!(characters.peek(), Some('x' | 'X')) {
                    characters.next();
                    continue;
                }
                if !character.is_ascii_hexdigit() {
                    return Err(BytesValueError::InvalidHex(character));
                }
                compact.push(character);
            }
            if !compact.len().is_multiple_of(2) {
                return Err(BytesValueError::IncompleteHex);
            }
            (0..compact.len())
                .step_by(2)
                .map(|index| {
                    u8::from_str_radix(&compact[index..index + 2], 16)
                        .map_err(|_| BytesValueError::InvalidHex('?'))
                })
                .collect::<Result<Vec<_>, _>>()?
        }
        BytesDisplay::Ascii => {
            if let Some((index, _)) = text
                .char_indices()
                .find(|(_, character)| !character.is_ascii())
            {
                return Err(BytesValueError::NonAscii(index));
            }
            text.as_bytes().to_vec()
        }
        BytesDisplay::Utf8 => crate::text_codec::unescape_text(text)
            .map_err(BytesValueError::InvalidEscape)?
            .into_bytes(),
        BytesDisplay::Utf16le => crate::text_codec::unescape_text(text)
            .map_err(BytesValueError::InvalidEscape)?
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect(),
    };
    if bytes.len() as u64 != expected_size {
        return Err(BytesValueError::LengthMismatch {
            expected: expected_size,
            actual: bytes.len(),
        });
    }
    Ok(bytes)
}

pub fn encode_scalar_value(dtype: ScalarType, text: &str) -> Result<Vec<u8>, ScalarValueError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ScalarValueError::Empty);
    }
    macro_rules! unsigned {
        ($ty:ty, $endian:ident) => {{ parse_unsigned::<$ty>(text, dtype.name()).map(|value| value.$endian().to_vec()) }};
    }
    macro_rules! signed {
        ($ty:ty, $endian:ident) => {{ parse_signed::<$ty>(text, dtype.name()).map(|value| value.$endian().to_vec()) }};
    }
    macro_rules! float {
        ($ty:ty, $endian:ident) => {{
            let value = text
                .parse::<$ty>()
                .map_err(|_| ScalarValueError::Invalid(dtype.name()))?;
            if !value.is_finite() {
                return Err(ScalarValueError::NonFinite);
            }
            Ok(value.$endian().to_vec())
        }};
    }
    match dtype {
        ScalarType::U8 => unsigned!(u8, to_ne_bytes),
        ScalarType::I8 => signed!(i8, to_ne_bytes),
        ScalarType::U16le => unsigned!(u16, to_le_bytes),
        ScalarType::U16be => unsigned!(u16, to_be_bytes),
        ScalarType::I16le => signed!(i16, to_le_bytes),
        ScalarType::I16be => signed!(i16, to_be_bytes),
        ScalarType::U32le => unsigned!(u32, to_le_bytes),
        ScalarType::U32be => unsigned!(u32, to_be_bytes),
        ScalarType::I32le => signed!(i32, to_le_bytes),
        ScalarType::I32be => signed!(i32, to_be_bytes),
        ScalarType::U64le => unsigned!(u64, to_le_bytes),
        ScalarType::U64be => unsigned!(u64, to_be_bytes),
        ScalarType::I64le => signed!(i64, to_le_bytes),
        ScalarType::I64be => signed!(i64, to_be_bytes),
        ScalarType::F32le => float!(f32, to_le_bytes),
        ScalarType::F32be => float!(f32, to_be_bytes),
        ScalarType::F64le => float!(f64, to_le_bytes),
        ScalarType::F64be => float!(f64, to_be_bytes),
    }
}

fn parse_unsigned<T>(text: &str, name: &'static str) -> Result<T, ScalarValueError>
where
    T: TryFrom<u128>,
{
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u128::from_str_radix(hex, 16)
    } else {
        text.parse::<u128>()
    }
    .map_err(|_| ScalarValueError::Invalid(name))?;
    T::try_from(value).map_err(|_| ScalarValueError::Invalid(name))
}

fn parse_signed<T>(text: &str, name: &'static str) -> Result<T, ScalarValueError>
where
    T: TryFrom<i128>,
{
    let (negative, value) = text
        .strip_prefix('-')
        .map_or((false, text), |value| (true, value));
    let magnitude = if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        i128::from_str_radix(hex, 16)
    } else {
        value.parse::<i128>()
    }
    .map_err(|_| ScalarValueError::Invalid(name))?;
    let value = if negative {
        magnitude
            .checked_neg()
            .ok_or(ScalarValueError::Invalid(name))?
    } else {
        magnitude
    };
    T::try_from(value).map_err(|_| ScalarValueError::Invalid(name))
}

struct Parser<'a> {
    geometry: bool,
    geometry_alignment: u64,
    initial_binding: AnalysisDocumentBinding,
    paged_arrays: BTreeMap<String, crate::PackedArrayDescriptor>,
    layout_arrays: BTreeMap<String, crate::LayoutArrayDeclaration>,
    record_arrays: BTreeMap<String, TemplateArrayDeclaration>,
    record_array_bytes: usize,
    layout_array_bytes: usize,
    // Explicit enclosing struct/switch windows restrict deferred array IO.
    // Ordinary pointer fields retain their existing addressing semantics.
    array_window: (u64, u64),
    read_window: Option<(u64, u64)>,
    extents: Option<&'a TemplateExtents>,
    waiting_for_extent: bool,
    view: &'a dyn ByteView,
    limits: ParseLimits,
    nodes: u64,
    total_read: u64,
    result_budget: Option<usize>,
    result_bytes: usize,
    result_exhausted: bool,
    diagnostics: Vec<Diagnostic>,
    had_error: bool,
    control: Option<ParseControl<'a>>,
    fatal: Option<TemplateError>,
    // A skipped, failed or non-integer declaration shadows the same ID in
    // outer scopes, but cannot supply a raw value.
    scalar_scopes: Vec<FieldBindings>,
    expression_cursor: u64,
    completed_cursor: Option<u64>,
    loop_depth: u32,
    loop_flow: Option<loops::LoopFlow>,
}

struct ParseControl<'a> {
    binding: AnalysisDocumentBinding,
    cancellation: Option<&'a AtomicBool>,
    debugger: Option<TemplateDebugger<'a>>,
}

impl ParseControl<'_> {
    fn check(&self, view: &dyn ByteView) -> Result<(), TemplateError> {
        if self
            .cancellation
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            Err(TemplateError::Cancelled)
        } else if !self.binding.is_current(view) {
            Err(TemplateError::StaleDocument)
        } else {
            Ok(())
        }
    }
}

struct ExpressionRead<'a> {
    at: u64,
    dtype: ScalarType,
    field: Option<&'a str>,
    members: &'a [String],
    view_length: bool,
    raw_base: TemplateOffsetBase,
    expression: Option<&'a str>,
    sources: &'a BTreeMap<String, TemplateScalarSource>,
}

struct ScalarAssertion {
    dtype: ScalarType,
    expected: u64,
    op: ComparisonOp,
    mask: Option<u64>,
}

impl Parser<'_> {
    fn stopped(&mut self) -> bool {
        if self.fatal.is_none()
            && let Some(control) = &self.control
        {
            self.fatal = control.check(self.view).err();
        }
        self.fatal.is_some()
    }

    fn before_field(
        &mut self,
        field: &TemplateField,
        path: &str,
        base: u64,
        offset: u64,
        depth: u32,
    ) -> bool {
        if self.stopped() {
            return false;
        }
        if let Some(control) = &mut self.control
            && let Some(debugger) = &mut control.debugger
            && let Some(reason) = debugger.reason(path, depth)
        {
            let state = TemplateDebugState {
                binding: control.binding,
                reason,
                path: path.into(),
                name: field.name.clone(),
                kind: kind_label(&field.kind),
                base,
                offset,
                depth,
                visited_nodes: self.nodes,
                bytes_read: self.total_read,
                observed: debugger.observed(),
                diagnostics: self
                    .diagnostics
                    .iter()
                    .rev()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect(),
            };
            self.fatal = debugger.pause(state).err();
        }
        !self.stopped()
    }

    fn parse_fields(
        &mut self,
        fields: &[TemplateField],
        base: u64,
        parent: &str,
        depth: u32,
    ) -> (Vec<StructureField>, FieldBindings) {
        self.scalar_scopes.push(BTreeMap::new());
        let mut parsed = Vec::new();
        for field in fields {
            if self.result_exhausted || self.stopped() || self.loop_flow.is_some() {
                break;
            }
            if let Some(field) = self.parse_field(field, base, parent, depth) {
                parsed.push(field);
            }
        }
        let scope = self.scalar_scopes.pop().expect("field scope");
        (parsed, scope)
    }

    fn parse_field(
        &mut self,
        field: &TemplateField,
        base: u64,
        parent: &str,
        depth: u32,
    ) -> Option<StructureField> {
        let path = if parent.is_empty() {
            field.id.clone()
        } else {
            format!("{parent}.{}", field.id)
        };
        let mut observed = None;
        let parsed = self.parse_field_at_path(field, base, parent, depth, path, &mut observed);
        if !matches!(field.kind.layout(), TemplateFieldKind::Assign { .. })
            && let Some(scope) = self.scalar_scopes.last_mut()
        {
            if !matches!(&parsed, Some(node) if node.status == FieldStatus::Complete) {
                observed = None;
            }
            scope.insert(field.id.clone(), observed);
        }
        if matches!(
            field.kind.layout(),
            TemplateFieldKind::Assert { .. }
                | TemplateFieldKind::Local { .. }
                | TemplateFieldKind::Assign { .. }
                | TemplateFieldKind::Break
                | TemplateFieldKind::Continue
                | TemplateFieldKind::Seek { .. }
        ) && parsed
            .as_ref()
            .is_some_and(|node| node.status == FieldStatus::Complete)
        {
            None
        } else {
            parsed
        }
    }

    fn parse_field_at_path(
        &mut self,
        field: &TemplateField,
        base: u64,
        parent: &str,
        depth: u32,
        path: String,
        observed: &mut Option<FieldBinding>,
    ) -> Option<StructureField> {
        self.completed_cursor = None;
        if self.result_exhausted || self.stopped() {
            return None;
        }
        let outer_read = self.read_window;
        let outer_cursor = self.expression_cursor;
        self.expression_cursor = base.saturating_add(field.at);
        if (depth > 1 || !matches!(field.kind.layout(), TemplateFieldKind::LayoutArray { .. }))
            && super::template::needs_layout_extent(field)
        {
            self.read_window = Some(self.array_window);
        }
        let mut parsed = self.parse_field_inner(field, base, parent, depth, path, observed);
        self.expression_cursor = outer_cursor;
        if !matches!(
            field.kind.layout(),
            TemplateFieldKind::Sequence { .. }
                | TemplateFieldKind::Loop { .. }
                | TemplateFieldKind::Conditional { .. }
                | TemplateFieldKind::Break
                | TemplateFieldKind::Continue
                | TemplateFieldKind::Assert { .. }
                | TemplateFieldKind::Local { .. }
                | TemplateFieldKind::Assign { .. }
                | TemplateFieldKind::Switch { .. }
                | TemplateFieldKind::RepeatRecords { .. }
                | TemplateFieldKind::RepeatUntil { .. }
                | TemplateFieldKind::CountedRepeat { .. }
                | TemplateFieldKind::BitmaskRepeat { .. }
                | TemplateFieldKind::Repeat { .. }
                | TemplateFieldKind::Seek { .. }
        ) {
            self.completed_cursor = None;
        }
        if let Some(field) = &mut parsed
            && field.status == FieldStatus::Complete
            && !self.in_read_window(field.offset, field.size)
        {
            self.diagnostic(
                &field.path,
                field.offset,
                "field is outside the containing storage",
            );
            field.status = FieldStatus::Truncated;
        }
        if field.presentation.as_ref().is_some_and(|text| text.scalar)
            && let (Some(node), Some(raw)) = (&mut parsed, observed.as_ref())
        {
            self.apply_presentation(
                field,
                &BTreeMap::from([("raw".into(), Some(raw.clone()))]),
                node,
            );
        }
        self.read_window = outer_read;
        let parsed = parsed?;
        if self.stopped() || !self.charge_result_node(&parsed) {
            return None;
        }
        if let Some(control) = &mut self.control
            && let Some(debugger) = &mut control.debugger
        {
            debugger.observe(&parsed);
        }
        Some(parsed)
    }

    fn parse_field_inner(
        &mut self,
        field: &TemplateField,
        base: u64,
        parent: &str,
        depth: u32,
        path: String,
        observed: &mut Option<FieldBinding>,
    ) -> Option<StructureField> {
        if self.nodes >= self.limits.max_nodes {
            self.diagnostic(parent, base, "max_nodes exceeded");
            return None;
        }
        self.nodes += 1;
        let Some(static_offset) = base.checked_add(field.at) else {
            self.diagnostic(&path, base, "offset overflow");
            return Some(invalid_field(field, path, base));
        };
        if depth > self.limits.max_depth {
            self.diagnostic(&path, static_offset, "max_depth exceeded");
            return Some(invalid_field(field, path, static_offset));
        }
        if let Some(condition) = &field.when {
            match self.evaluate_condition(condition, base, &path) {
                Ok(false) => return None,
                Ok(true) => {}
                Err(status) => {
                    let mut failed = invalid_field(field, path, static_offset);
                    failed.status = status;
                    return Some(failed);
                }
            }
        }
        let offset = if let Some(source) = &field.at_from {
            match self.resolve_field_offset(source, base, field.at, &path) {
                Ok(offset) => offset,
                Err(status) => {
                    let mut failed = invalid_field(field, path, static_offset);
                    failed.status = status;
                    return Some(failed);
                }
            }
        } else {
            static_offset
        };
        if !self.before_field(field, &path, base, offset, depth) {
            return None;
        }
        self.expression_cursor = offset;
        if self.geometry && geometry::is_geometry_leaf(field.kind.layout()) {
            return self.parse_geometry_leaf(field, base, offset, path);
        }
        let mut parsed = match field.kind.layout() {
            TemplateFieldKind::Assert { condition, message } => {
                Some(self.parse_assertion(field, condition, message.as_deref(), base, offset, path))
            }
            TemplateFieldKind::Local { .. } => {
                Some(self.parse_local(field, base, offset, path, observed))
            }
            TemplateFieldKind::Assign { .. } => Some(self.parse_assign(field, base, offset, path)),
            TemplateFieldKind::Loop { .. } => Some(self.parse_loop(field, offset, path, depth)),
            TemplateFieldKind::Conditional { .. } => {
                Some(self.parse_conditional(field, base, offset, path, depth))
            }
            TemplateFieldKind::Break | TemplateFieldKind::Continue => {
                Some(self.parse_loop_control(field, offset, path))
            }
            TemplateFieldKind::Seek { value, relative } => {
                Some(self.parse_seek(field, value, *relative, base, offset, path))
            }
            TemplateFieldKind::RecordArray { .. } => {
                self.parse_record_array(field, base, offset, path)
            }
            TemplateFieldKind::LayoutArray { .. } => {
                self.parse_layout_array(field, base, offset, path, depth > 1)
            }
            TemplateFieldKind::PagedArray { .. } => {
                self.parse_paged_array(field, base, offset, path)
            }
            TemplateFieldKind::Scalar { dtype }
            | TemplateFieldKind::NamedScalar {
                resolved: Some(dtype),
                ..
            } => self.parse_scalar(field, *dtype, offset, path, observed),
            TemplateFieldKind::AssertBytes { hex } => {
                self.parse_assert_bytes(field, hex, offset, path)
            }
            TemplateFieldKind::AssertScalar {
                dtype,
                equals,
                op,
                mask,
            } => self.parse_assert_scalar(
                field,
                ScalarAssertion {
                    dtype: *dtype,
                    expected: *equals,
                    op: *op,
                    mask: *mask,
                },
                offset,
                path,
            ),
            TemplateFieldKind::Bitfield { dtype, slices } => {
                self.parse_bitfield(field, *dtype, slices, offset, path, observed)
            }
            TemplateFieldKind::Bytes { .. } => self.parse_bytes(field, base, offset, path),
            TemplateFieldKind::DotnetString { max_bytes } => {
                self.parse_dotnet_string(field, *max_bytes, offset, path)
            }
            TemplateFieldKind::CString { max_bytes, display } => {
                self.parse_c_string(field, *max_bytes, *display, offset, path)
            }
            TemplateFieldKind::Align { boundary } => {
                if self.geometry {
                    self.geometry_alignment = self.geometry_alignment.max(*boundary);
                }
                let Some(aligned) = crate::alignment::align_up(offset, *boundary) else {
                    self.diagnostic(&path, offset, "alignment offset overflow");
                    return Some(invalid_field(field, path, offset));
                };
                let padding = aligned - offset;
                let complete = aligned <= self.view.len() && self.in_read_window(offset, padding);
                if !complete {
                    self.diagnostic(&path, offset, "alignment extends beyond document");
                }
                Some(StructureField {
                    name: field.name.clone(),
                    r#type: "align".into(),
                    description: field.description.clone(),
                    value: format!("{padding} bytes to {boundary}-byte boundary"),
                    offset,
                    size: padding.min(self.read_end().saturating_sub(offset)),
                    children: Vec::new(),
                    path,
                    status: if complete {
                        FieldStatus::Complete
                    } else {
                        FieldStatus::Truncated
                    },
                    dtype: None,
                    display: None,
                    display_value: None,
                    bit_slice: None,
                })
            }
            TemplateFieldKind::Struct { size, fields } => {
                let (children, scope) =
                    self.parse_container_fields(fields, offset, *size, &path, depth + 1);
                let inferred = children
                    .iter()
                    .filter_map(|child| child.offset.checked_add(child.size))
                    .max()
                    .unwrap_or(offset)
                    .saturating_sub(offset);
                let status = container_status(&children, size.is_some());
                let size = size.unwrap_or(inferred);
                let mut record = StructureField {
                    name: field.name.clone(),
                    r#type: "struct".into(),
                    description: field.description.clone(),
                    value: String::new(),
                    offset,
                    size,
                    children,
                    path,
                    status,
                    dtype: None,
                    display: None,
                    display_value: None,
                    bit_slice: None,
                };
                self.apply_presentation(field, &scope, &mut record);
                *observed = Some(FieldBinding::Members(scope));
                Some(record)
            }
            TemplateFieldKind::Use { .. }
            | TemplateFieldKind::Named { .. }
            | TemplateFieldKind::NamedScalar { resolved: None, .. } => {
                unreachable!("named definitions are expanded when a template is compiled")
            }
            TemplateFieldKind::Sequence { fields } => {
                Some(self.parse_sequence(field, fields, offset, path, depth, observed))
            }
            TemplateFieldKind::Switch {
                selector,
                cases,
                default,
                strict,
                size,
            } => {
                let selected = match self.read_transformed_source(
                    offset,
                    selector,
                    &path,
                    "switch selector",
                ) {
                    Ok(value) => value,
                    Err(status) => {
                        let mut failed = invalid_field(field, path, offset);
                        failed.status = status;
                        return Some(failed);
                    }
                };
                let fields = match cases.iter().find(|case| case.value == selected) {
                    Some(case) => case.fields.as_slice(),
                    None if *strict => {
                        self.diagnostic(&path, offset, "unknown strict switch selector");
                        return Some(invalid_field(field, path, offset));
                    }
                    None => default.as_slice(),
                };
                let (children, _) =
                    self.parse_container_fields(fields, offset, *size, &path, depth + 1);
                if self.loop_flow.is_none()
                    && (size.is_some()
                        || !matches!(fields, [child] if matches!(child.kind.layout(),TemplateFieldKind::Sequence {..}|TemplateFieldKind::RepeatRecords {..}|TemplateFieldKind::Loop {..}|TemplateFieldKind::Conditional {..})))
                {
                    self.completed_cursor = None;
                }
                let low = if size.is_some() {
                    offset
                } else {
                    children
                        .iter()
                        .map(|c| c.offset)
                        .min()
                        .unwrap_or(offset)
                        .min(offset)
                };
                let inferred = children
                    .iter()
                    .filter_map(|child| child.offset.checked_add(child.size))
                    .max()
                    .unwrap_or(offset)
                    .saturating_sub(offset)
                    .max(value_source_span(selector));
                let status = container_status(&children, size.is_some());
                Some(StructureField {
                    name: field.name.clone(),
                    r#type: "switch".into(),
                    description: field.description.clone(),
                    value: format!("0x{selected:X}"),
                    offset: low,
                    size: size.unwrap_or(inferred.saturating_add(offset - low)),
                    children,
                    path,
                    status,
                    dtype: None,
                    display: None,
                    display_value: None,
                    bit_slice: None,
                })
            }
            TemplateFieldKind::Repeat {
                count,
                item,
                stride,
                count_from,
            } => {
                if *count > self.limits.max_repeat {
                    self.diagnostic(&path, offset, "max_repeat exceeded");
                    return Some(invalid_field(field, path, offset));
                }
                let (effective_count, count_status) = self.resolve_bounded_scalar(
                    *count,
                    count_from.as_ref(),
                    offset,
                    &path,
                    "repeat count",
                );
                let item_data_end = if item.at_from.is_some() {
                    0
                } else {
                    item.at.saturating_add(declared_span(item))
                };
                let item_extent = item_data_end.max(declared_source_span(item));
                let stride = stride.unwrap_or(item_extent);
                let deferred_items = super::template::needs_layout_extent(item);
                let mut restored_cursor = false;
                let mut stream_end = None;
                let mut children = Vec::new();
                for index in 0..effective_count {
                    let Some(item_base) = stride
                        .checked_mul(index)
                        .and_then(|relative| offset.checked_add(relative))
                    else {
                        self.diagnostic(&path, offset, "repeat offset overflow");
                        break;
                    };
                    let indexed = format!("{path}[{index}]");
                    let outer = self.array_window;
                    if deferred_items {
                        self.array_window = (
                            outer.0.max(item_base),
                            outer.1.min(item_base.saturating_add(stride)),
                        );
                    }
                    let child = self.parse_field_at_path(
                        item,
                        item_base,
                        &path,
                        depth + 1,
                        indexed,
                        &mut None,
                    );
                    let completed = self.completed_cursor.take();
                    self.array_window = outer;
                    if let Some(child) = child {
                        let end = child.offset.checked_add(child.size);
                        if let Some(completed) = completed {
                            restored_cursor |= Some(completed) != end;
                        }
                        stream_end = completed.or(end);
                        children.push(child);
                    } else if self.nodes >= self.limits.max_nodes
                        || self.result_exhausted
                        || self.stopped()
                    {
                        break;
                    }
                }
                let last_extent = if deferred_items {
                    children
                        .iter()
                        .filter_map(|child| child.offset.checked_add(child.size))
                        .max()
                        .unwrap_or(offset)
                        .saturating_sub(offset)
                } else {
                    effective_count
                        .checked_sub(1)
                        .and_then(|n| stride.checked_mul(n))
                        .and_then(|n| n.checked_add(item_extent))
                        .unwrap_or(0)
                };
                let size = last_extent.max(count_from.as_ref().map(value_source_span).unwrap_or(0));
                self.completed_cursor = if restored_cursor { stream_end } else { None };
                let status = if count_status == FieldStatus::Complete {
                    aggregate_status(&children)
                } else {
                    count_status
                };
                Some(StructureField {
                    name: field.name.clone(),
                    r#type: "repeat".into(),
                    description: field.description.clone(),
                    value: effective_count.to_string(),
                    offset,
                    size,
                    children,
                    path,
                    status,
                    dtype: None,
                    display: None,
                    display_value: None,
                    bit_slice: None,
                })
            }
            TemplateFieldKind::RepeatUntil { .. } => {
                Some(self.parse_repeat_until(field, offset, path, depth))
            }
            TemplateFieldKind::RepeatRecords { .. } => {
                Some(self.parse_records(field, base, offset, path, depth))
            }
            TemplateFieldKind::CountedRepeat { .. } => {
                Some(self.parse_counted_repeat(field, offset, path, depth))
            }
            TemplateFieldKind::BitmaskRepeat { .. } => {
                Some(self.parse_bitmask_repeat(field, offset, path, depth))
            }
        };
        if let Some(parsed) = &mut parsed
            && let TemplateFieldKind::Named { name, .. } = &field.kind
            && !matches!(field.kind.layout(), TemplateFieldKind::Bitfield { .. })
        {
            parsed.r#type = name.clone();
        }
        parsed
    }

    fn evaluate_condition(
        &mut self,
        condition: &TemplateCondition,
        base: u64,
        path: &str,
    ) -> Result<bool, FieldStatus> {
        let value = self.read_expression_source(
            base,
            ExpressionRead {
                at: condition.at,
                dtype: condition.dtype,
                field: None,
                members: &[],
                view_length: false,
                raw_base: TemplateOffsetBase::Parent,
                expression: condition.expr.as_deref(),
                sources: &condition.sources,
            },
            path,
            "condition",
        )?;
        Ok(condition
            .op
            .evaluate(value & condition.mask.unwrap_or(u64::MAX), condition.equals))
    }

    fn resolve_field_offset(
        &mut self,
        source: &TemplateOffsetSource,
        parent_base: u64,
        displacement: u64,
        path: &str,
    ) -> Result<u64, FieldStatus> {
        let pointer = self.read_expression_source(
            parent_base,
            ExpressionRead {
                at: source.at,
                dtype: source.dtype,
                field: None,
                members: &[],
                view_length: false,
                raw_base: TemplateOffsetBase::Parent,
                expression: source.expr.as_deref(),
                sources: &source.sources,
            },
            path,
            "at_from",
        )?;
        let pointer = self.transform_source_value(
            pointer,
            source.scale,
            source.add,
            parent_base.saturating_add(source.at),
            path,
            "at_from",
        )?;
        let target_base = match source.base {
            TemplateOffsetBase::Parent => parent_base,
            TemplateOffsetBase::Document => 0,
        };
        target_base
            .checked_add(pointer)
            .and_then(|offset| offset.checked_add(displacement))
            .ok_or_else(|| {
                self.diagnostic(path, parent_base, "at_from target offset overflow");
                FieldStatus::Invalid
            })
    }

    fn read_unsigned_source(
        &mut self,
        base: u64,
        relative: u64,
        dtype: ScalarType,
        path: &str,
        label: &str,
    ) -> Result<u64, FieldStatus> {
        let Some(offset) = base.checked_add(relative) else {
            self.diagnostic(path, base, &format!("{label} offset overflow"));
            return Err(FieldStatus::Invalid);
        };
        let (bytes, status) = self.read(offset, dtype.size(), path);
        if status != FieldStatus::Complete {
            return Err(status);
        }
        unsigned_scalar_value(dtype, &bytes).ok_or_else(|| {
            self.diagnostic(path, offset, &format!("{label} is not an unsigned scalar"));
            FieldStatus::Invalid
        })
    }

    fn read_transformed_source(
        &mut self,
        base: u64,
        source: &RepeatCountSource,
        path: &str,
        label: &str,
    ) -> Result<u64, FieldStatus> {
        let raw = self.read_expression_source(
            base,
            ExpressionRead {
                at: source.at,
                dtype: source.dtype,
                field: source.field.as_deref(),
                members: &source.members,
                view_length: source.view_length,
                raw_base: source.base,
                expression: source.expr.as_deref(),
                sources: &source.sources,
            },
            path,
            label,
        )?;
        self.transform_source_value(
            raw,
            source.scale,
            source.add,
            source_base(base, source.base).saturating_add(source.at),
            path,
            label,
        )
    }

    fn transform_source_value(
        &mut self,
        raw: u64,
        scale: u64,
        add: u64,
        offset: u64,
        path: &str,
        label: &str,
    ) -> Result<u64, FieldStatus> {
        raw.checked_mul(scale)
            .and_then(|value| value.checked_add(add))
            .ok_or_else(|| {
                self.diagnostic(path, offset, &format!("{label} transform overflow"));
                FieldStatus::Invalid
            })
    }

    fn resolve_bounded_scalar(
        &mut self,
        maximum: u64,
        source: Option<&RepeatCountSource>,
        base: u64,
        path: &str,
        label: &str,
    ) -> (u64, FieldStatus) {
        let Some(source) = source else {
            return (maximum, FieldStatus::Complete);
        };
        let value = match self.read_transformed_source(base, source, path, label) {
            Ok(value) => value,
            Err(status) => return (0, status),
        };
        if value > maximum {
            self.diagnostic(
                path,
                base.saturating_add(source.at),
                &format!("{label} exceeds the template maximum and was clamped"),
            );
            return (maximum, FieldStatus::Invalid);
        }
        (value, FieldStatus::Complete)
    }

    fn parse_assert_bytes(
        &mut self,
        field: &TemplateField,
        hex: &str,
        offset: u64,
        path: String,
    ) -> Option<StructureField> {
        let expected = super::template::decode_hex(hex)
            .expect("compiled assert_bytes field contains valid hex");
        let size = expected.len() as u64;
        if size > self.limits.max_field_bytes {
            self.diagnostic(&path, offset, "max_field_bytes exceeded");
            return Some(invalid_field(field, path, offset));
        }
        let (actual, mut status) = self.read(offset, size, &path);
        let value = if status == FieldStatus::Complete {
            if let Some(index) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
                self.diagnostic(
                    &path,
                    offset + index as u64,
                    &format!(
                        "assert_bytes mismatch: expected {:02X}, found {:02X}",
                        expected[index], actual[index]
                    ),
                );
                status = FieldStatus::Invalid;
                format!("mismatch at +{index}")
            } else {
                format!("matched {size} bytes")
            }
        } else {
            String::new()
        };
        Some(StructureField {
            name: field.name.clone(),
            r#type: "assert_bytes".into(),
            description: field.description.clone(),
            value,
            offset,
            size,
            children: Vec::new(),
            path,
            status,
            dtype: None,
            display: None,
            display_value: None,
            bit_slice: None,
        })
    }

    fn parse_assert_scalar(
        &mut self,
        field: &TemplateField,
        assertion: ScalarAssertion,
        offset: u64,
        path: String,
    ) -> Option<StructureField> {
        let size = assertion.dtype.size();
        let (bytes, mut status) = self.read(offset, size, &path);
        let value = if status == FieldStatus::Complete {
            let actual = unsigned_scalar_value(assertion.dtype, &bytes)
                .expect("compiled assert_scalar uses an unsigned dtype");
            let compared = actual & assertion.mask.unwrap_or(u64::MAX);
            if !assertion.op.evaluate(compared, assertion.expected) {
                let operator = match assertion.op {
                    ComparisonOp::Eq => "==",
                    ComparisonOp::Ne => "!=",
                    ComparisonOp::Lt => "<",
                    ComparisonOp::Le => "<=",
                    ComparisonOp::Gt => ">",
                    ComparisonOp::Ge => ">=",
                };
                self.diagnostic(
                    &path,
                    offset,
                    &format!(
                        "assert_scalar mismatch: {compared} {operator} {} is false (raw {actual})",
                        assertion.expected
                    ),
                );
                status = FieldStatus::Invalid;
            }
            actual.to_string()
        } else {
            String::new()
        };
        Some(StructureField {
            name: field.name.clone(),
            r#type: format!("assert_scalar ({})", assertion.dtype.name()),
            description: field.description.clone(),
            value,
            offset,
            size,
            children: Vec::new(),
            path,
            status,
            dtype: None,
            display: None,
            display_value: None,
            bit_slice: None,
        })
    }

    fn parse_scalar(
        &mut self,
        field: &TemplateField,
        dtype: ScalarType,
        offset: u64,
        path: String,
        observed: &mut Option<FieldBinding>,
    ) -> Option<StructureField> {
        let size = dtype.size();
        let (bytes, status) = self.read(offset, size, &path);
        let value = if status == FieldStatus::Complete {
            *observed = FieldBinding::from_scalar(dtype, &bytes);
            format_scalar(dtype, &bytes)
        } else {
            String::new()
        };
        let flag_label = if status == FieldStatus::Complete
            && matches!(
                field.kind,
                TemplateFieldKind::NamedScalar { flags: true, .. }
            ) {
            value.parse().ok().and_then(|number| {
                crate::named_types::interpret_flag_labels(number, &field.enum_values)
            })
        } else {
            None
        };
        let r#type = if status == FieldStatus::Complete {
            flag_label
                .as_ref()
                .or_else(|| field.enum_values.get(&value))
                .map_or_else(
                    || declared_scalar_name(field, dtype).to_owned(),
                    |label| format!("{} ({label})", declared_scalar_name(field, dtype)),
                )
        } else {
            declared_scalar_name(field, dtype).to_owned()
        };
        Some(StructureField {
            name: field.name.clone(),
            r#type,
            description: field.description.clone(),
            value,
            offset,
            size,
            children: Vec::new(),
            path,
            status,
            dtype: Some(dtype),
            display: None,
            display_value: None,
            bit_slice: None,
        })
    }

    fn parse_bitfield(
        &mut self,
        field: &TemplateField,
        dtype: ScalarType,
        slices: &[super::model::TemplateBitSlice],
        offset: u64,
        path: String,
        observed: &mut Option<FieldBinding>,
    ) -> Option<StructureField> {
        let size = dtype.size();
        let (bytes, mut status) = self.read(offset, size, &path);
        let mut children = Vec::new();
        let mut members = FieldBindings::new();
        let value = if status == FieldStatus::Complete {
            let raw = unsigned_scalar_value(dtype, &bytes)
                .expect("compiled bitfield storage is an unsigned scalar");
            for slice in slices {
                if self.nodes >= self.limits.max_nodes {
                    self.diagnostic(&path, offset, "max_nodes exceeded in bitfield");
                    status = FieldStatus::Invalid;
                    break;
                }
                self.nodes += 1;
                let child = super::bitfield::slice_node(dtype, slice, raw, offset, &path);
                if !self.charge_result_node(&child) {
                    status = FieldStatus::Invalid;
                    break;
                }
                members.insert(
                    slice.id.clone(),
                    Some(FieldBinding::Scalar(BoundScalar {
                        raw_type: dtype,
                        declared_type: dtype,
                        bits: slice.extract(raw),
                        local: false,
                    })),
                );
                children.push(child);
            }
            *observed = Some(FieldBinding::Members(members));
            format_scalar(dtype, &bytes)
        } else {
            String::new()
        };
        Some(StructureField {
            name: field.name.clone(),
            r#type: format!("bitfield<{}>", dtype.name()),
            description: field.description.clone(),
            value,
            offset,
            size,
            children,
            path,
            status,
            dtype: (status == FieldStatus::Complete).then_some(dtype),
            display: None,
            display_value: None,
            bit_slice: None,
        })
    }

    fn parse_bytes(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
    ) -> Option<StructureField> {
        let TemplateFieldKind::Bytes {
            length: maximum,
            display,
            length_from,
        } = &field.kind
        else {
            unreachable!("parse_bytes is called only for byte fields")
        };
        let maximum = *maximum;
        let display = *display;
        if maximum > self.limits.max_field_bytes {
            self.diagnostic(&path, offset, "max_field_bytes exceeded");
            return Some(invalid_field(field, path, offset));
        }
        let (length, length_status) =
            self.resolve_bounded_scalar(maximum, length_from.as_ref(), base, &path, "bytes length");
        if length_status != FieldStatus::Complete && length == 0 {
            let mut failed = invalid_field(field, path, offset);
            failed.status = length_status;
            return Some(failed);
        }
        let (bytes, read_status) = if length == 0 {
            (Vec::new(), FieldStatus::Complete)
        } else {
            self.read(offset, length, &path)
        };
        let mut status = if length_status == FieldStatus::Invalid {
            FieldStatus::Invalid
        } else {
            read_status
        };
        let (mut value, shown_bytes) = match Self::render_bytes_value(display, &bytes) {
            Ok(rendered) => rendered,
            Err(message) => {
                if status == FieldStatus::Complete {
                    self.diagnostic(&path, offset, message);
                    status = FieldStatus::Invalid;
                }
                Self::render_bytes_value(BytesDisplay::Hex, &bytes)
                    .expect("hex display is infallible")
            }
        };
        if bytes.len() > shown_bytes {
            value.push_str(&format!(" … (+{} bytes)", bytes.len() - shown_bytes));
        }
        Some(StructureField {
            name: field.name.clone(),
            r#type: match display {
                BytesDisplay::Hex => "bytes",
                BytesDisplay::Ascii => "ascii",
                BytesDisplay::Utf8 => "utf8",
                BytesDisplay::Utf16le => "utf16le",
            }
            .into(),
            description: field.description.clone(),
            value,
            offset,
            size: length,
            children: Vec::new(),
            path,
            status,
            dtype: None,
            display: Some(display),
            display_value: None,
            bit_slice: None,
        })
    }

    fn parse_dotnet_string(
        &mut self,
        field: &TemplateField,
        maximum: u64,
        offset: u64,
        path: String,
    ) -> Option<StructureField> {
        if maximum > self.limits.max_field_bytes {
            self.diagnostic(&path, offset, "max_field_bytes exceeded");
            return Some(invalid_field(field, path, offset));
        }
        let mut length = 0_u64;
        let mut prefix_size = 0_u64;
        for index in 0..5_u32 {
            let Some(byte_offset) = offset.checked_add(u64::from(index)) else {
                self.diagnostic(&path, offset, "string prefix offset overflow");
                return Some(invalid_field(field, path, offset));
            };
            let (byte, status) = self.read(byte_offset, 1, &path);
            if status != FieldStatus::Complete {
                let mut failed = invalid_field(field, path, offset);
                failed.status = status;
                return Some(failed);
            }
            let byte = byte[0];
            if index == 4 && byte > 0x07 {
                self.diagnostic(&path, byte_offset, "invalid .NET 7-bit string length");
                return Some(invalid_field(field, path, offset));
            }
            length |= u64::from(byte & 0x7f) << (index * 7);
            prefix_size += 1;
            if byte & 0x80 == 0 {
                break;
            }
        }
        if length > maximum {
            self.diagnostic(&path, offset, "string length exceeds template maximum");
            return Some(invalid_field(field, path, offset));
        }
        let Some(text_offset) = offset.checked_add(prefix_size) else {
            self.diagnostic(&path, offset, "string offset overflow");
            return Some(invalid_field(field, path, offset));
        };
        let (bytes, mut status) = self.read(text_offset, length, &path);
        let (mut value, shown_bytes) = match Self::render_bytes_value(BytesDisplay::Utf8, &bytes) {
            Ok(rendered) => rendered,
            Err(message) => {
                if status == FieldStatus::Complete {
                    self.diagnostic(&path, text_offset, message);
                    status = FieldStatus::Invalid;
                }
                Self::render_bytes_value(BytesDisplay::Hex, &bytes)
                    .expect("hex display is infallible")
            }
        };
        if bytes.len() > shown_bytes {
            value.push_str(&format!(" … (+{} bytes)", bytes.len() - shown_bytes));
        }
        Some(StructureField {
            name: field.name.clone(),
            r#type: "dotnet_string".into(),
            description: field.description.clone(),
            value,
            offset,
            size: prefix_size + length,
            children: Vec::new(),
            path,
            status,
            dtype: None,
            display: None,
            display_value: None,
            bit_slice: None,
        })
    }

    fn parse_c_string(
        &mut self,
        field: &TemplateField,
        maximum: u64,
        display: BytesDisplay,
        offset: u64,
        path: String,
    ) -> Option<StructureField> {
        if maximum > self.limits.max_field_bytes {
            self.diagnostic(&path, offset, "max_field_bytes exceeded");
            return Some(invalid_field(field, path, offset));
        }
        let unit_width = if display == BytesDisplay::Utf16le {
            2
        } else {
            1
        };
        let Some(maximum_extent) = maximum.checked_add(unit_width) else {
            self.diagnostic(&path, offset, "C string maximum overflow");
            return Some(invalid_field(field, path, offset));
        };
        let mut bytes = Vec::new();
        let mut consumed = 0_u64;
        let mut status = FieldStatus::Complete;
        let mut terminated = false;
        let mut chunk_target = unit_width;
        let mut conservative = false;
        'scan: while consumed < maximum_extent {
            let Some(cursor) = offset.checked_add(consumed) else {
                self.diagnostic(&path, offset, "C string offset overflow");
                status = FieldStatus::Invalid;
                break;
            };
            let remaining_document = self.read_end().saturating_sub(cursor);
            if remaining_document < unit_width || !self.in_read_window(cursor, unit_width) {
                self.diagnostic(&path, cursor, "C string is missing a terminator before EOF");
                status = FieldStatus::Truncated;
                break;
            }
            let remaining_budget = self.limits.max_total_read.saturating_sub(self.total_read);
            if remaining_budget < unit_width {
                self.diagnostic(&path, cursor, "max_total_read exceeded");
                status = FieldStatus::Invalid;
                break;
            }
            let chunk_size = (maximum_extent - consumed)
                .min(chunk_target)
                .min(remaining_document)
                .min(remaining_budget)
                / unit_width
                * unit_width;
            let read = self
                .view
                .read_with_availability(cursor, chunk_size as usize);
            let Ok((chunk, available)) = read else {
                if chunk_size > unit_width && !conservative {
                    conservative = true;
                    chunk_target = unit_width;
                    continue;
                }
                self.diagnostic(&path, cursor, "C string contains an unreadable byte");
                status = FieldStatus::Truncated;
                break;
            };
            if chunk.len() != chunk_size as usize || available.len() != chunk.len() {
                self.diagnostic(&path, cursor, "C string read was incomplete");
                status = FieldStatus::Truncated;
                break;
            }
            self.total_read += chunk_size;
            for index in (0..chunk.len()).step_by(unit_width as usize) {
                let unit_end = index + unit_width as usize;
                if available[index..unit_end].contains(&false) {
                    bytes.extend_from_slice(&chunk[..index]);
                    consumed += index as u64;
                    self.diagnostic(
                        &path,
                        cursor
                            + index as u64
                            + available[index..unit_end]
                                .iter()
                                .position(|available| !available)
                                .unwrap_or(0) as u64,
                        "C string contains an unreadable byte",
                    );
                    status = FieldStatus::Truncated;
                    break 'scan;
                }
                if chunk[index..unit_end].iter().all(|byte| *byte == 0) {
                    bytes.extend_from_slice(&chunk[..index]);
                    consumed += index as u64 + unit_width;
                    terminated = true;
                    break 'scan;
                }
            }
            bytes.extend_from_slice(&chunk);
            consumed += chunk_size;
            if !conservative {
                chunk_target = (chunk_target * 2).min(256);
            }
        }
        if !terminated && status == FieldStatus::Complete {
            self.diagnostic(
                &path,
                offset,
                "C string exceeds template maximum without NUL",
            );
            status = FieldStatus::Invalid;
        }
        let (mut value, shown_bytes) = match Self::render_bytes_value(display, &bytes) {
            Ok(rendered) => rendered,
            Err(message) => {
                if status == FieldStatus::Complete {
                    self.diagnostic(&path, offset, message);
                    status = FieldStatus::Invalid;
                }
                Self::render_bytes_value(BytesDisplay::Hex, &bytes)
                    .expect("hex display is infallible")
            }
        };
        if bytes.len() > shown_bytes {
            value.push_str(&format!(" … (+{} bytes)", bytes.len() - shown_bytes));
        }
        Some(StructureField {
            name: field.name.clone(),
            r#type: "cstring".into(),
            description: field.description.clone(),
            value,
            offset,
            size: consumed,
            children: Vec::new(),
            path,
            status,
            dtype: None,
            display: None,
            display_value: None,
            bit_slice: None,
        })
    }

    fn parse_packed_item(
        &mut self,
        item: &TemplateField,
        cursor: u64,
        path: &str,
        depth: u32,
        index: u64,
        children: &mut Vec<StructureField>,
    ) -> Result<u64, FieldStatus> {
        let indexed = format!("{path}[{index}]");
        let Some(child) =
            self.parse_field_at_path(item, cursor, path, depth + 1, indexed, &mut None)
        else {
            self.diagnostic(path, cursor, "packed item could not be parsed");
            return Err(FieldStatus::Invalid);
        };
        let next = self
            .completed_cursor
            .take()
            .or_else(|| child.offset.checked_add(child.size));
        let status = child.status;
        children.push(child);
        if status != FieldStatus::Complete {
            return Err(status);
        }
        match next.filter(|next| *next > cursor) {
            Some(next) => Ok(next),
            None => {
                self.diagnostic(path, cursor, "packed item made no forward progress");
                Err(FieldStatus::Invalid)
            }
        }
    }

    fn parse_repeat_until(
        &mut self,
        field: &TemplateField,
        offset: u64,
        path: String,
        depth: u32,
    ) -> StructureField {
        let TemplateFieldKind::RepeatUntil {
            max_count,
            sentinel_hex,
            item,
        } = &field.kind
        else {
            unreachable!("repeat_until parser requires repeat_until field")
        };
        let max_count = *max_count;
        if max_count > self.limits.max_repeat {
            self.diagnostic(&path, offset, "max_repeat exceeded");
            return invalid_field(field, path, offset);
        }
        let marker = super::template::decode_hex(sentinel_hex)
            .expect("compiled repeat_until marker is valid hex");
        let marker_size = marker.len() as u64;
        let mut cursor = offset;
        let mut children = Vec::new();
        let mut status = FieldStatus::Invalid;
        for index in 0..=max_count {
            let (bytes, read_status) = self.read(cursor, marker_size, &path);
            if read_status != FieldStatus::Complete {
                status = read_status;
                break;
            }
            if bytes == marker {
                cursor = cursor.saturating_add(marker_size);
                status = FieldStatus::Complete;
                break;
            }
            if index == max_count {
                self.diagnostic(
                    &path,
                    cursor,
                    "repeat_until maximum reached without sentinel",
                );
                break;
            }
            match self.parse_packed_item(item, cursor, &path, depth, index, &mut children) {
                Ok(next) => cursor = next,
                Err(item_status) => {
                    status = item_status;
                    break;
                }
            }
        }
        self.completed_cursor = Some(cursor);
        packed_repeat_field(
            field,
            "repeat_until",
            path,
            offset,
            cursor.saturating_sub(offset),
            children,
            status,
        )
    }

    fn parse_counted_repeat(
        &mut self,
        field: &TemplateField,
        offset: u64,
        path: String,
        depth: u32,
    ) -> StructureField {
        let TemplateFieldKind::CountedRepeat {
            max_count,
            count_dtype,
            item,
        } = &field.kind
        else {
            unreachable!("counted_repeat parser requires counted_repeat field")
        };
        let max_count = *max_count;
        let count_dtype = *count_dtype;
        if max_count > self.limits.max_repeat {
            self.diagnostic(&path, offset, "max_repeat exceeded");
            return invalid_field(field, path, offset);
        }
        let prefix_size = count_dtype.size();
        let (bytes, read_status) = self.read(offset, prefix_size, &path);
        if read_status != FieldStatus::Complete {
            return packed_repeat_field(
                field,
                "counted_repeat",
                path,
                offset,
                0,
                Vec::new(),
                read_status,
            );
        }
        let Some(count) = integer_count_value(count_dtype, &bytes) else {
            self.diagnostic(
                &path,
                offset,
                "counted_repeat has a negative or invalid count",
            );
            return packed_repeat_field(
                field,
                "counted_repeat",
                path,
                offset,
                prefix_size,
                Vec::new(),
                FieldStatus::Invalid,
            );
        };
        if count > max_count {
            self.diagnostic(&path, offset, "counted_repeat exceeds template maximum");
            return packed_repeat_field(
                field,
                "counted_repeat",
                path,
                offset,
                prefix_size,
                Vec::new(),
                FieldStatus::Invalid,
            );
        }
        let mut cursor = offset + prefix_size;
        let mut children = Vec::new();
        let mut status = FieldStatus::Complete;
        for index in 0..count {
            match self.parse_packed_item(item, cursor, &path, depth, index, &mut children) {
                Ok(next) => cursor = next,
                Err(item_status) => {
                    status = item_status;
                    break;
                }
            }
        }
        self.completed_cursor = Some(cursor);
        packed_repeat_field(
            field,
            "counted_repeat",
            path,
            offset,
            cursor - offset,
            children,
            status,
        )
    }

    fn parse_bitmask_repeat(
        &mut self,
        field: &TemplateField,
        offset: u64,
        path: String,
        depth: u32,
    ) -> StructureField {
        let TemplateFieldKind::BitmaskRepeat {
            mask_dtype,
            mask,
            item,
        } = &field.kind
        else {
            unreachable!("bitmask_repeat parser requires bitmask_repeat field")
        };
        let mask_dtype = *mask_dtype;
        let mask = *mask;
        let prefix_size = mask_dtype.size();
        let (bytes, read_status) = self.read(offset, prefix_size, &path);
        if read_status != FieldStatus::Complete {
            return packed_repeat_field(
                field,
                "bitmask_repeat",
                path,
                offset,
                0,
                Vec::new(),
                read_status,
            );
        }
        let bits =
            unsigned_scalar_value(mask_dtype, &bytes).expect("compiled bitmask dtype is unsigned");
        let mut cursor = offset + prefix_size;
        let mut children = Vec::new();
        let mut status = FieldStatus::Complete;
        for index in 0..mask_dtype.size() * 8 {
            if bits & mask & (1_u64 << index) == 0 {
                continue;
            }
            match self.parse_packed_item(item, cursor, &path, depth, index, &mut children) {
                Ok(next) => cursor = next,
                Err(item_status) => {
                    status = item_status;
                    break;
                }
            }
        }
        self.completed_cursor = Some(cursor);
        packed_repeat_field(
            field,
            "bitmask_repeat",
            path,
            offset,
            cursor - offset,
            children,
            status,
        )
    }

    fn render_bytes_value(
        display: BytesDisplay,
        bytes: &[u8],
    ) -> Result<(String, usize), &'static str> {
        match display {
            BytesDisplay::Hex => {
                let preview = &bytes[..bytes.len().min(TEMPLATE_VALUE_PREVIEW_BYTES)];
                Ok((
                    preview
                        .iter()
                        .map(|byte| format!("{byte:02X}"))
                        .collect::<Vec<_>>()
                        .join(" "),
                    preview.len(),
                ))
            }
            BytesDisplay::Ascii => {
                let preview = &bytes[..bytes.len().min(TEMPLATE_VALUE_PREVIEW_BYTES)];
                Ok((String::from_utf8_lossy(preview).into_owned(), preview.len()))
            }
            BytesDisplay::Utf8 => {
                let text = std::str::from_utf8(bytes).map_err(|_| "invalid UTF-8 text field")?;
                let mut end = text.len().min(TEMPLATE_VALUE_PREVIEW_BYTES);
                while !text.is_char_boundary(end) {
                    end -= 1;
                }
                Ok((crate::text_codec::escape_text(&text[..end]), end))
            }
            BytesDisplay::Utf16le => {
                if !bytes.len().is_multiple_of(2) {
                    return Err("UTF-16LE text field has an odd byte length");
                }
                let units = bytes
                    .chunks_exact(2)
                    .map(|pair| u16::from_le_bytes([pair[0], pair[1]]));
                let mut preview = String::new();
                let mut shown_bytes = 0;
                for character in char::decode_utf16(units) {
                    let character = character.map_err(|_| "invalid UTF-16LE text field")?;
                    let width = character.len_utf16() * 2;
                    if shown_bytes + width <= TEMPLATE_VALUE_PREVIEW_BYTES {
                        preview.push(character);
                        shown_bytes += width;
                    }
                }
                Ok((crate::text_codec::escape_text(&preview), shown_bytes))
            }
        }
    }

    fn read(&mut self, offset: u64, size: u64, path: &str) -> (Vec<u8>, FieldStatus) {
        self.read_with_severity(offset, size, path, DiagnosticSeverity::Error)
    }

    fn read_with_severity(
        &mut self,
        offset: u64,
        size: u64,
        path: &str,
        severity: DiagnosticSeverity,
    ) -> (Vec<u8>, FieldStatus) {
        if self.stopped() {
            return (Vec::new(), FieldStatus::Invalid);
        }
        if self.geometry {
            self.diagnostic(
                path,
                offset,
                "record layout requires item bytes; a uniform stride cannot be inferred",
            );
            return (Vec::new(), FieldStatus::Invalid);
        }
        if !self.in_read_window(offset, size) {
            self.diagnostic_at(
                path,
                offset,
                "field is outside the containing storage",
                severity,
            );
            return (Vec::new(), FieldStatus::Truncated);
        }
        let Some(next) = self.total_read.checked_add(size) else {
            self.diagnostic_at(path, offset, "total read overflow", severity);
            return (Vec::new(), FieldStatus::Invalid);
        };
        if next > self.limits.max_total_read {
            self.diagnostic_at(path, offset, "max_total_read exceeded", severity);
            return (Vec::new(), FieldStatus::Invalid);
        }
        self.total_read = next;
        let Ok(length) = usize::try_from(size) else {
            self.diagnostic_at(
                path,
                offset,
                "field size does not fit this platform",
                severity,
            );
            return (Vec::new(), FieldStatus::Invalid);
        };
        match self.view.read(offset, length) {
            Ok(bytes) if bytes.len() == length => (bytes, FieldStatus::Complete),
            Ok(bytes) => {
                self.diagnostic_at(path, offset, "field is truncated or unreadable", severity);
                (bytes, FieldStatus::Truncated)
            }
            Err(_) => {
                self.diagnostic_at(
                    path,
                    offset,
                    "field is unreadable or outside document",
                    severity,
                );
                (Vec::new(), FieldStatus::Truncated)
            }
        }
    }

    fn diagnostic(&mut self, path: &str, offset: u64, message: &str) {
        self.diagnostic_at(path, offset, message, DiagnosticSeverity::Error);
    }

    fn diagnostic_at(
        &mut self,
        path: &str,
        offset: u64,
        message: &str,
        severity: DiagnosticSeverity,
    ) {
        self.had_error |= severity == DiagnosticSeverity::Error;
        if self.result_budget.is_some() && self.diagnostics.len() >= 1_024 {
            return;
        }
        self.diagnostics.push(Diagnostic {
            path: path.into(),
            offset,
            message: message.into(),
            severity,
        });
    }

    fn charge_result_node(&mut self, field: &StructureField) -> bool {
        let Some(limit) = self.result_budget else {
            return true;
        };
        let estimated = std::mem::size_of::<StructureField>()
            .saturating_add(field.name.len())
            .saturating_add(field.r#type.len())
            .saturating_add(field.description.as_ref().map_or(0, String::len))
            .saturating_add(field.value.len())
            .saturating_add(field.display_value.as_ref().map_or(0, String::len))
            .saturating_add(field.path.len())
            .saturating_add(self.layout_arrays.get(&field.path).map_or(0, |array| {
                serde_json::to_vec(array).map_or(usize::MAX, |json| json.len())
            }))
            .saturating_add(self.paged_arrays.get(&field.path).map_or(0, |array| {
                std::mem::size_of::<crate::PackedArrayDescriptor>()
                    + array.element.len()
                    + field.path.len()
            }));
        let next = self.result_bytes.saturating_add(estimated);
        if next > limit {
            self.result_exhausted = true;
            self.diagnostic(&field.path, field.offset, "max_result_bytes exceeded");
            return false;
        }
        self.result_bytes = next;
        true
    }
}

fn format_scalar(dtype: ScalarType, bytes: &[u8]) -> String {
    macro_rules! value {
        ($ty:ty, $endian:ident) => {{
            let array: [u8; size_of::<$ty>()] = bytes.try_into().expect("validated scalar size");
            <$ty>::$endian(array).to_string()
        }};
    }
    match dtype {
        ScalarType::U8 => bytes[0].to_string(),
        ScalarType::I8 => (bytes[0] as i8).to_string(),
        ScalarType::U16le => value!(u16, from_le_bytes),
        ScalarType::U16be => value!(u16, from_be_bytes),
        ScalarType::I16le => value!(i16, from_le_bytes),
        ScalarType::I16be => value!(i16, from_be_bytes),
        ScalarType::U32le => value!(u32, from_le_bytes),
        ScalarType::U32be => value!(u32, from_be_bytes),
        ScalarType::I32le => value!(i32, from_le_bytes),
        ScalarType::I32be => value!(i32, from_be_bytes),
        ScalarType::U64le => value!(u64, from_le_bytes),
        ScalarType::U64be => value!(u64, from_be_bytes),
        ScalarType::I64le => value!(i64, from_le_bytes),
        ScalarType::I64be => value!(i64, from_be_bytes),
        ScalarType::F32le => value!(f32, from_le_bytes),
        ScalarType::F32be => value!(f32, from_be_bytes),
        ScalarType::F64le => value!(f64, from_le_bytes),
        ScalarType::F64be => value!(f64, from_be_bytes),
    }
}

fn integer_count_value(dtype: ScalarType, bytes: &[u8]) -> Option<u64> {
    if let Some(value) = unsigned_scalar_value(dtype, bytes) {
        return Some(value);
    }
    macro_rules! signed {
        ($ty:ty, $endian:ident) => {{
            let array: [u8; size_of::<$ty>()] = bytes.try_into().ok()?;
            u64::try_from(<$ty>::$endian(array)).ok()
        }};
    }
    match dtype {
        ScalarType::I8 => u64::try_from(bytes[0] as i8).ok(),
        ScalarType::I16le => signed!(i16, from_le_bytes),
        ScalarType::I16be => signed!(i16, from_be_bytes),
        ScalarType::I32le => signed!(i32, from_le_bytes),
        ScalarType::I32be => signed!(i32, from_be_bytes),
        ScalarType::I64le => signed!(i64, from_le_bytes),
        ScalarType::I64be => signed!(i64, from_be_bytes),
        _ => None,
    }
}

fn declared_scalar_name(field: &TemplateField, dtype: ScalarType) -> &str {
    match &field.kind {
        TemplateFieldKind::NamedScalar { name, .. } => name,
        _ => dtype.name(),
    }
}

fn unsigned_scalar_value(dtype: ScalarType, bytes: &[u8]) -> Option<u64> {
    matches!(
        dtype,
        ScalarType::U8
            | ScalarType::U16le
            | ScalarType::U16be
            | ScalarType::U32le
            | ScalarType::U32be
            | ScalarType::U64le
            | ScalarType::U64be
    )
    .then(|| match dtype {
        ScalarType::U8 => u64::from(bytes[0]),
        ScalarType::U16le => u64::from(u16::from_le_bytes(bytes.try_into().expect("scalar width"))),
        ScalarType::U16be => u64::from(u16::from_be_bytes(bytes.try_into().expect("scalar width"))),
        ScalarType::U32le => u64::from(u32::from_le_bytes(bytes.try_into().expect("scalar width"))),
        ScalarType::U32be => u64::from(u32::from_be_bytes(bytes.try_into().expect("scalar width"))),
        ScalarType::U64le => u64::from_le_bytes(bytes.try_into().expect("scalar width")),
        ScalarType::U64be => u64::from_be_bytes(bytes.try_into().expect("scalar width")),
        _ => unreachable!("unsigned types checked above"),
    })
}

fn declared_span(field: &TemplateField) -> u64 {
    match field.kind.layout() {
        TemplateFieldKind::Loop { condition, .. } => value_source_span(condition),
        TemplateFieldKind::Conditional {
            condition,
            then,
            otherwise,
        } => declared_span(then)
            .max(otherwise.as_deref().map_or(0, declared_span))
            .max(value_source_span(condition)),
        TemplateFieldKind::Assert { .. }
        | TemplateFieldKind::Local { .. }
        | TemplateFieldKind::Assign { .. }
        | TemplateFieldKind::Break
        | TemplateFieldKind::Continue
        | TemplateFieldKind::Seek { .. } => 0,
        TemplateFieldKind::RecordArray { .. } => 0,
        TemplateFieldKind::LayoutArray { span, .. } => span.unwrap_or(0),
        TemplateFieldKind::PagedArray { count, stride, .. } => stride.saturating_mul(*count),
        TemplateFieldKind::Scalar { dtype }
        | TemplateFieldKind::NamedScalar {
            resolved: Some(dtype),
            ..
        } => dtype.size(),
        TemplateFieldKind::AssertBytes { hex } => (hex.len() / 2) as u64,
        TemplateFieldKind::AssertScalar { dtype, .. } => dtype.size(),
        TemplateFieldKind::Bitfield { dtype, .. } => dtype.size(),
        TemplateFieldKind::Bytes { length, .. } => *length,
        TemplateFieldKind::DotnetString { max_bytes } => max_bytes.saturating_add(5),
        TemplateFieldKind::CString { max_bytes, display } => {
            max_bytes.saturating_add(if *display == BytesDisplay::Utf16le {
                2
            } else {
                1
            })
        }
        TemplateFieldKind::Align { boundary } => boundary.saturating_sub(1),
        TemplateFieldKind::Struct { size, fields } => size.unwrap_or_else(|| {
            fields
                .iter()
                .map(|field| field.at.saturating_add(declared_span(field)))
                .max()
                .unwrap_or(0)
        }),
        TemplateFieldKind::Use { .. }
        | TemplateFieldKind::Named { .. }
        | TemplateFieldKind::NamedScalar { resolved: None, .. } => {
            unreachable!("named definitions are expanded when a template is compiled")
        }
        TemplateFieldKind::Sequence { fields } => {
            let mut cursor = 0_u64;
            let mut span = 0_u64;
            for child in fields {
                span = span.max(cursor.saturating_add(declared_source_span(child)));
                cursor = cursor
                    .saturating_add(child.at)
                    .saturating_add(declared_span(child));
                span = span.max(cursor);
            }
            span
        }
        TemplateFieldKind::Switch {
            selector,
            cases,
            default,
            size,
            ..
        } => size.unwrap_or_else(|| {
            let branch_extent = |fields: &[TemplateField]| {
                fields
                    .iter()
                    .map(|field| field.at.saturating_add(declared_span(field)))
                    .max()
                    .unwrap_or(0)
            };
            cases
                .iter()
                .map(|case| branch_extent(&case.fields))
                .chain(std::iter::once(branch_extent(default)))
                .max()
                .unwrap_or(0)
                .max(value_source_span(selector))
        }),
        TemplateFieldKind::Repeat {
            count,
            item,
            stride,
            count_from,
        } => stride
            .unwrap_or(item.at.saturating_add(declared_span(item)))
            .saturating_mul(count.saturating_sub(1))
            .saturating_add(item.at)
            .saturating_add(declared_span(item))
            .max(count_from.as_ref().map_or(0, value_source_span)),
        TemplateFieldKind::RepeatUntil {
            max_count,
            sentinel_hex,
            item,
        } => {
            let marker_size = (sentinel_hex.len() / 2) as u64;
            declared_span(item)
                .saturating_add(marker_size)
                .saturating_mul(*max_count)
                .saturating_add(marker_size)
        }
        TemplateFieldKind::CountedRepeat {
            max_count,
            count_dtype,
            item,
        } => count_dtype
            .size()
            .saturating_add(declared_span(item).saturating_mul(*max_count)),
        TemplateFieldKind::RepeatRecords { count_from, .. } => {
            count_from.as_ref().map_or(0, value_source_span)
        }
        TemplateFieldKind::BitmaskRepeat {
            mask_dtype,
            mask,
            item,
        } => mask_dtype
            .size()
            .saturating_add(declared_span(item).saturating_mul(u64::from(mask.count_ones()))),
    }
}

fn declared_source_span(field: &TemplateField) -> u64 {
    let condition = field.when.as_ref().map_or(0, |source| {
        if source
            .expr
            .as_deref()
            .is_some_and(crate::expression::has_lazy)
        {
            return 0;
        }
        expression_source_span(source.at, source.dtype, &source.sources)
    });
    let pointer = field.at_from.as_ref().map_or(0, |source| {
        if source
            .expr
            .as_deref()
            .is_some_and(crate::expression::has_lazy)
        {
            return 0;
        }
        expression_source_span(source.at, source.dtype, &source.sources)
    });
    let length = match field.kind.layout() {
        TemplateFieldKind::PagedArray { count_from, .. }
        | TemplateFieldKind::RepeatRecords { count_from, .. } => {
            count_from.as_ref().map_or(0, value_source_span)
        }
        TemplateFieldKind::LayoutArray {
            count_from,
            span_from,
            ..
        } => count_from
            .as_ref()
            .map_or(0, value_source_span)
            .max(span_from.as_ref().map_or(0, value_source_span)),
        TemplateFieldKind::Bytes { length_from, .. } => {
            length_from.as_ref().map_or(0, value_source_span)
        }
        _ => 0,
    };
    condition.max(pointer).max(length)
}

fn value_source_span(source: &RepeatCountSource) -> u64 {
    if source
        .expr
        .as_deref()
        .is_some_and(crate::expression::has_lazy)
    {
        return 0;
    }
    let raw = if !source.view_length
        && source.field.is_none()
        && source.base == TemplateOffsetBase::Parent
    {
        source.at.saturating_add(source.dtype.size())
    } else {
        0
    };
    expression_source_span_from(raw, &source.sources)
}

fn expression_source_span(
    at: u64,
    dtype: ScalarType,
    sources: &BTreeMap<String, TemplateScalarSource>,
) -> u64 {
    expression_source_span_from(at.saturating_add(dtype.size()), sources)
}

fn source_base(parent: u64, base: TemplateOffsetBase) -> u64 {
    match base {
        TemplateOffsetBase::Parent => parent,
        TemplateOffsetBase::Document => 0,
    }
}

fn expression_source_span_from(raw: u64, sources: &BTreeMap<String, TemplateScalarSource>) -> u64 {
    sources
        .values()
        .fold(raw, |span, extra| span.max(extra.parent_span()))
}

fn invalid_field(field: &TemplateField, path: String, offset: u64) -> StructureField {
    StructureField {
        name: field.name.clone(),
        r#type: "invalid".into(),
        description: field.description.clone(),
        value: String::new(),
        offset,
        size: 0,
        children: Vec::new(),
        path,
        status: FieldStatus::Invalid,
        dtype: None,
        display: None,
        display_value: None,
        bit_slice: None,
    }
}

fn packed_repeat_field(
    field: &TemplateField,
    kind: &str,
    path: String,
    offset: u64,
    size: u64,
    children: Vec<StructureField>,
    status: FieldStatus,
) -> StructureField {
    let low = children
        .iter()
        .map(|c| c.offset)
        .min()
        .unwrap_or(offset)
        .min(offset);
    let high = children
        .iter()
        .map(|c| c.offset.saturating_add(c.size))
        .max()
        .unwrap_or(offset)
        .max(offset.saturating_add(size));
    StructureField {
        name: field.name.clone(),
        r#type: kind.into(),
        description: field.description.clone(),
        value: children.len().to_string(),
        offset: low,
        size: high - low,
        children,
        path,
        status,
        dtype: None,
        display: None,
        display_value: None,
        bit_slice: None,
    }
}

fn aggregate_status(fields: &[StructureField]) -> FieldStatus {
    if fields
        .iter()
        .any(|field| field.status == FieldStatus::Invalid)
    {
        FieldStatus::Invalid
    } else if fields
        .iter()
        .any(|field| field.status == FieldStatus::Truncated)
    {
        FieldStatus::Truncated
    } else if fields
        .iter()
        .any(|field| field.status == FieldStatus::Deferred)
    {
        FieldStatus::Deferred
    } else {
        FieldStatus::Complete
    }
}

fn container_status(children: &[StructureField], fixed: bool) -> FieldStatus {
    match aggregate_status(children) {
        FieldStatus::Deferred if fixed => FieldStatus::Complete,
        status => status,
    }
}

fn clamp_limits(limits: ParseLimits) -> ParseLimits {
    let defaults = ParseLimits::default();
    ParseLimits {
        max_depth: limits.max_depth.min(defaults.max_depth),
        max_nodes: limits.max_nodes.min(defaults.max_nodes),
        max_field_bytes: limits.max_field_bytes.min(defaults.max_field_bytes),
        max_total_read: limits.max_total_read.min(defaults.max_total_read),
        max_repeat: limits.max_repeat.min(defaults.max_repeat),
    }
}
