use std::collections::{BTreeMap, HashSet};
use std::io::{self, Write};

use serde::Serialize;
use thiserror::Error;
mod control;

use super::definitions::DefinitionExpander;
use super::model::{
    BytesDisplay, CompiledMatcher, CompiledTemplate, ParseLimits, RepeatCountSource, ScalarType,
    TemplateBitSlice, TemplateDocument, TemplateField, TemplateFieldKind, TemplateMatcher,
    TemplateParseRequest,
};

pub const MAX_TEMPLATE_JSON_BYTES: usize = 1024 * 1024;
pub const MAX_TEMPLATE_PARSE_REQUEST_JSON_BYTES: usize = 2 * MAX_TEMPLATE_JSON_BYTES;
pub const MAX_TEMPLATE_RESULT_JSON_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum TemplateError {
    #[error("template execution was cancelled")]
    Cancelled,
    #[error("document changed during template execution")]
    StaleDocument,
    #[error("invalid template JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unsupported schema_version {0}; expected 1")]
    Schema(u32),
    #[error("invalid template: {0}")]
    Validation(String),
    #[error("template definition exceeds {limit} bytes")]
    DefinitionLimit { limit: usize },
    #[error("template parse request JSON exceeds {limit} bytes")]
    RequestLimit { limit: usize },
    #[error("template result exceeds {limit} bytes")]
    ResultLimit { limit: usize },
    #[error("expanded template definition exceeds {limit} bytes")]
    ExpansionLimit { limit: usize },
}

pub fn load_template_json(json: &str) -> Result<CompiledTemplate, TemplateError> {
    if json.len() > MAX_TEMPLATE_JSON_BYTES {
        return Err(TemplateError::DefinitionLimit {
            limit: MAX_TEMPLATE_JSON_BYTES,
        });
    }
    compile_template(serde_json::from_str(json)?)
}

/// Load an untrusted transport request with a cap applied before JSON parsing.
/// This checks the embedded template while leaving document access to the host.
pub fn load_template_parse_request_json(json: &str) -> Result<TemplateParseRequest, TemplateError> {
    if json.len() > MAX_TEMPLATE_PARSE_REQUEST_JSON_BYTES {
        return Err(TemplateError::RequestLimit {
            limit: MAX_TEMPLATE_PARSE_REQUEST_JSON_BYTES,
        });
    }
    let request: TemplateParseRequest = serde_json::from_str(json)?;
    validate_document(&request.template)?;
    Ok(request)
}

pub fn compile_template(document: TemplateDocument) -> Result<CompiledTemplate, TemplateError> {
    let (span, matchers, fields) = validate_document(&document)?;
    Ok(CompiledTemplate {
        document,
        fields,
        matchers,
        span,
    })
}

pub(super) fn compile_template_ref(
    document: &TemplateDocument,
) -> Result<CompiledTemplate, TemplateError> {
    let (span, matchers, fields) = validate_document(document)?;
    Ok(CompiledTemplate {
        document: document.clone(),
        fields,
        matchers,
        span,
    })
}

struct BoundedJsonWriter {
    written: usize,
    limit: usize,
}

impl Write for BoundedJsonWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.written = self.written.saturating_add(bytes.len());
        if self.written > self.limit {
            return Err(io::Error::other("JSON value exceeds limit"));
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn fits_serialized_limit(value: &impl Serialize, limit: usize) -> bool {
    serialized_size(value, limit).is_some()
}

pub(super) fn serialized_size(value: &impl Serialize, limit: usize) -> Option<usize> {
    let mut writer = BoundedJsonWriter { written: 0, limit };
    serde_json::to_writer(&mut writer, value).ok()?;
    Some(writer.written)
}

pub(super) fn check_result_size(value: &impl Serialize) -> Result<(), TemplateError> {
    if fits_serialized_limit(value, MAX_TEMPLATE_RESULT_JSON_BYTES) {
        Ok(())
    } else {
        Err(TemplateError::ResultLimit {
            limit: MAX_TEMPLATE_RESULT_JSON_BYTES,
        })
    }
}

fn validate_document(
    document: &TemplateDocument,
) -> Result<(u64, Vec<CompiledMatcher>, Vec<TemplateField>), TemplateError> {
    if document.schema_version != 1 {
        return Err(TemplateError::Schema(document.schema_version));
    }
    if !valid_id(&document.id) || document.id.len() > 128 {
        return invalid("template id must use [A-Za-z_][A-Za-z0-9_.-]* and be at most 128 bytes");
    }
    if document.name.trim().is_empty() || document.name.len() > 256 {
        return invalid("template name must be non-empty and at most 256 bytes");
    }
    if !fits_serialized_limit(document, MAX_TEMPLATE_JSON_BYTES) {
        return Err(TemplateError::DefinitionLimit {
            limit: MAX_TEMPLATE_JSON_BYTES,
        });
    }
    let limits = ParseLimits::default();
    if document.definitions.len() > 256 {
        return invalid("template has more than 256 named definitions");
    }
    let types = crate::NamedScalarRegistry::compile(&document.types)
        .map_err(|error| TemplateError::Validation(error.to_string()))?;
    let mut expander = DefinitionExpander::new(&document.definitions, &limits, &types);
    for (name, definition) in &document.definitions {
        if !valid_id(name) || name.len() > 128 || definition.is_empty() {
            return invalid("definition names must be valid IDs with non-empty fields");
        }
        let fields = expander.expand_fields(definition, &mut vec![name.clone()], 1)?;
        if !fits_serialized_limit(&fields, MAX_TEMPLATE_RESULT_JSON_BYTES) {
            return Err(TemplateError::ExpansionLimit {
                limit: MAX_TEMPLATE_RESULT_JSON_BYTES,
            });
        }
        validate_fields_impl(&fields, 1, &limits, true)?;
    }
    let fields = expander.expand_fields(&document.fields, &mut Vec::new(), 1)?;
    if !fits_serialized_limit(&fields, MAX_TEMPLATE_RESULT_JSON_BYTES) {
        return Err(TemplateError::ExpansionLimit {
            limit: MAX_TEMPLATE_RESULT_JSON_BYTES,
        });
    }
    let span = validate_fields(&fields, 1, &limits)?;
    control::validate(&fields, false)?;
    let (nodes, total_read) = estimate_fields(&fields)?;
    if nodes > limits.max_nodes {
        return invalid("expanded template exceeds max_nodes");
    }
    if total_read > limits.max_total_read {
        return invalid("expanded template exceeds max_total_read");
    }
    let mut matchers = Vec::with_capacity(document.matchers.len());
    for matcher in &document.matchers {
        match matcher {
            TemplateMatcher::Extension { extension } => {
                let extension = extension.trim_start_matches('.');
                if extension.is_empty() || extension.contains(['/', '\\']) {
                    return invalid("invalid extension matcher");
                }
                matchers.push(CompiledMatcher::Extension(extension.to_ascii_lowercase()));
            }
            TemplateMatcher::Magic { offset, hex } => {
                let bytes = decode_hex(hex)?;
                if bytes.is_empty() {
                    return invalid("magic matcher must not be empty");
                }
                if bytes.len() as u64 > limits.max_field_bytes {
                    return invalid("magic matcher exceeds max_field_bytes");
                }
                offset
                    .checked_add(bytes.len() as u64)
                    .ok_or_else(|| TemplateError::Validation("magic offset overflow".into()))?;
                matchers.push(CompiledMatcher::Magic {
                    offset: *offset,
                    bytes,
                });
            }
        }
    }
    Ok((span, matchers, fields))
}

fn estimate_fields(fields: &[TemplateField]) -> Result<(u64, u64), TemplateError> {
    fields.iter().try_fold((0_u64, 0_u64), |total, field| {
        let field = estimate_field(field)?;
        Ok((
            total
                .0
                .checked_add(field.0)
                .ok_or_else(|| TemplateError::Validation("expanded node count overflow".into()))?,
            total
                .1
                .checked_add(field.1)
                .ok_or_else(|| TemplateError::Validation("expanded read size overflow".into()))?,
        ))
    })
}

fn estimate_field(field: &TemplateField) -> Result<(u64, u64), TemplateError> {
    let estimate: Result<(u64, u64), TemplateError> = match field.kind.layout() {
        TemplateFieldKind::Conditional {
            condition,
            then,
            otherwise,
        } => {
            let yes = estimate_field(then)?;
            let no = otherwise
                .as_deref()
                .map(estimate_field)
                .transpose()?
                .unwrap_or((0, 0));
            Ok((
                yes.0.max(no.0).saturating_add(1),
                yes.1.max(no.1).saturating_add(source_read_size(condition)),
            ))
        }
        TemplateFieldKind::Break | TemplateFieldKind::Continue => Ok((1, 0)),
        TemplateFieldKind::Loop {
            condition,
            item,
            step,
            ..
        } => {
            let body = estimate_field(item)?;
            let step = step
                .as_ref()
                .map(|s| estimate_field(s))
                .transpose()?
                .unwrap_or((0, 0));
            // General loops have runtime-dependent work. Admit the bounded
            // program once; all iterations share Parser's cumulative meters.
            let nodes = body.0.saturating_add(step.0).saturating_add(2);
            let reads = body
                .1
                .saturating_add(step.1)
                .saturating_add(source_read_size(condition));
            Ok((nodes, reads))
        }
        TemplateFieldKind::Assert {
            condition: value, ..
        }
        | TemplateFieldKind::Local { value, .. }
        | TemplateFieldKind::Assign { value, .. }
        | TemplateFieldKind::Seek { value, .. } => Ok((1, source_read_size(value))),
        TemplateFieldKind::PagedArray { count_from, .. }
        | TemplateFieldKind::RecordArray { count_from, .. } => {
            Ok((1, count_from.as_ref().map_or(0, source_read_size)))
        }
        TemplateFieldKind::LayoutArray {
            count_from,
            span_from,
            ..
        } => Ok((
            1,
            count_from.as_ref().map_or(0, source_read_size)
                + span_from.as_ref().map_or(0, source_read_size),
        )),
        TemplateFieldKind::Scalar { dtype }
        | TemplateFieldKind::NamedScalar {
            resolved: Some(dtype),
            ..
        } => Ok((1, dtype.size())),
        TemplateFieldKind::AssertBytes { hex } => Ok((1, (hex.len() / 2) as u64)),
        TemplateFieldKind::AssertScalar { dtype, .. } => Ok((1, dtype.size())),
        TemplateFieldKind::Bitfield { dtype, slices } => Ok((
            u64::try_from(slices.len())
                .unwrap_or(u64::MAX)
                .saturating_add(1),
            dtype.size(),
        )),
        TemplateFieldKind::Bytes {
            length,
            length_from,
            ..
        } => Ok((
            1,
            length
                .checked_add(length_from.as_ref().map_or(0, source_read_size))
                .ok_or_else(|| {
                    TemplateError::Validation("expanded byte read size overflow".into())
                })?,
        )),
        TemplateFieldKind::DotnetString { max_bytes } => Ok((
            1,
            max_bytes.checked_add(5).ok_or_else(|| {
                TemplateError::Validation("expanded string read size overflow".into())
            })?,
        )),
        TemplateFieldKind::CString { max_bytes, display } => Ok((
            1,
            max_bytes
                .checked_add(if *display == BytesDisplay::Utf16le {
                    2
                } else {
                    1
                })
                .ok_or_else(|| {
                    TemplateError::Validation("expanded C string read size overflow".into())
                })?,
        )),
        TemplateFieldKind::Align { .. } => Ok((1, 0)),
        TemplateFieldKind::Struct { fields, .. } | TemplateFieldKind::Sequence { fields } => {
            let children = estimate_fields(fields)?;
            Ok((
                children.0.checked_add(1).ok_or_else(|| {
                    TemplateError::Validation("expanded node count overflow".into())
                })?,
                children.1,
            ))
        }
        TemplateFieldKind::Use { .. }
        | TemplateFieldKind::Named { .. }
        | TemplateFieldKind::NamedScalar { resolved: None, .. } => {
            return invalid("named definitions were not expanded before estimation");
        }
        TemplateFieldKind::Switch {
            selector,
            cases,
            default,
            ..
        } => {
            let mut branch = estimate_fields(default)?;
            for case in cases {
                let estimate = estimate_fields(&case.fields)?;
                branch.0 = branch.0.max(estimate.0);
                branch.1 = branch.1.max(estimate.1);
            }
            Ok((
                branch.0.checked_add(1).ok_or_else(|| {
                    TemplateError::Validation("expanded node count overflow".into())
                })?,
                branch
                    .1
                    .checked_add(source_read_size(selector))
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded read size overflow".into())
                    })?,
            ))
        }
        TemplateFieldKind::Repeat {
            count,
            item,
            count_from,
            ..
        } => {
            let item = estimate_field(item)?;
            let count_read = count_from.as_ref().map_or(0, source_read_size);
            Ok((
                item.0
                    .checked_mul(*count)
                    .and_then(|value| value.checked_add(1))
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded node count overflow".into())
                    })?,
                item.1
                    .checked_mul(*count)
                    .and_then(|value| value.checked_add(count_read))
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded read size overflow".into())
                    })?,
            ))
        }
        TemplateFieldKind::RepeatUntil {
            max_count,
            sentinel_hex,
            item,
        } => {
            let item = estimate_field(item)?;
            let marker_size = u64::try_from(sentinel_hex.len() / 2).unwrap_or(u64::MAX);
            Ok((
                item.0
                    .checked_mul(*max_count)
                    .and_then(|value| value.checked_add(1))
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded node count overflow".into())
                    })?,
                item.1
                    .checked_mul(*max_count)
                    .and_then(|value| {
                        marker_size
                            .checked_mul(max_count.saturating_add(1))
                            .and_then(|markers| value.checked_add(markers))
                    })
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded read size overflow".into())
                    })?,
            ))
        }
        TemplateFieldKind::CountedRepeat {
            max_count,
            count_dtype,
            item,
        } => {
            let item = estimate_field(item)?;
            Ok((
                item.0
                    .checked_mul(*max_count)
                    .and_then(|value| value.checked_add(1))
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded node count overflow".into())
                    })?,
                item.1
                    .checked_mul(*max_count)
                    .and_then(|value| value.checked_add(count_dtype.size()))
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded read size overflow".into())
                    })?,
            ))
        }
        TemplateFieldKind::RepeatRecords {
            max_count,
            count,
            count_from,
            item,
        } => {
            let item = estimate_field(item)?;
            let n = count.unwrap_or(*max_count);
            Ok((
                item.0
                    .checked_mul(n)
                    .and_then(|nodes| nodes.checked_add(1))
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded node count overflow".into())
                    })?,
                item.1
                    .checked_mul(n)
                    .and_then(|bytes| {
                        bytes.checked_add(count_from.as_ref().map_or(0, source_read_size))
                    })
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded read size overflow".into())
                    })?,
            ))
        }
        TemplateFieldKind::BitmaskRepeat {
            mask_dtype,
            mask,
            item,
        } => {
            let item = estimate_field(item)?;
            let count = u64::from(mask.count_ones());
            Ok((
                item.0
                    .checked_mul(count)
                    .and_then(|value| value.checked_add(1))
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded node count overflow".into())
                    })?,
                item.1
                    .checked_mul(count)
                    .and_then(|value| value.checked_add(mask_dtype.size()))
                    .ok_or_else(|| {
                        TemplateError::Validation("expanded read size overflow".into())
                    })?,
            ))
        }
    };
    let (nodes, reads) = estimate?;
    let presentation_read =
        super::presentation::validate(field).map_err(TemplateError::Validation)?;
    let condition_read = field.when.as_ref().map_or(0, |source| {
        expression_read_size(source.dtype, &source.sources)
    });
    let offset_read = field.at_from.as_ref().map_or(0, |source| {
        expression_read_size(source.dtype, &source.sources)
    });
    Ok((
        nodes,
        reads
            .checked_add(condition_read)
            .and_then(|size| size.checked_add(offset_read))
            .and_then(|size| size.checked_add(presentation_read))
            .ok_or_else(|| {
                TemplateError::Validation("expanded scalar source read size overflow".into())
            })?,
    ))
}

fn validate_fields(
    fields: &[TemplateField],
    depth: u32,
    limits: &ParseLimits,
) -> Result<u64, TemplateError> {
    validate_fields_impl(fields, depth, limits, false)
}
fn validate_fields_impl(
    fields: &[TemplateField],
    depth: u32,
    limits: &ParseLimits,
    definition: bool,
) -> Result<u64, TemplateError> {
    if depth > limits.max_depth {
        return invalid("template nesting exceeds max_depth");
    }
    let mut ids = HashSet::new();
    let mut span = 0;
    for field in fields {
        if !definition
            && matches!(
                field.kind.layout(),
                TemplateFieldKind::Seek { .. } | TemplateFieldKind::Assign { .. }
            )
        {
            return invalid("seek and assignment statements require a sequential layout");
        }
        validate_field_header(field, &mut ids)?;
        let size = field_size(field, depth, limits)?;
        let end = add_declared_extent(field.at, size, extent_can_vary(field)).ok_or_else(|| {
            TemplateError::Validation(format!("field `{}` offset overflow", field.id))
        })?;
        if field.at_from.is_none() {
            span = span.max(end);
        }
        span = span.max(field_source_span(field));
    }
    Ok(span)
}

fn validate_field_header(
    field: &TemplateField,
    ids: &mut HashSet<String>,
) -> Result<(), TemplateError> {
    if !valid_id(&field.id) || field.id.len() > 128 {
        return invalid(&format!("invalid field id `{}`", field.id));
    }
    if !ids.insert(field.id.clone()) {
        return invalid(&format!("duplicate field id `{}` in scope", field.id));
    }
    if field.name.trim().is_empty() || field.name.len() > 256 {
        return invalid(&format!("field `{}` name must be 1..256 bytes", field.id));
    }
    if field
        .description
        .as_deref()
        .is_some_and(|description| description.trim().is_empty() || description.len() > 4096)
    {
        return invalid(&format!(
            "field `{}` description must be non-empty and at most 4096 bytes",
            field.id
        ));
    }
    Ok(())
}

fn validate_condition(
    field: &TemplateField,
    condition: &super::model::TemplateCondition,
) -> Result<(), TemplateError> {
    let max = validate_source_expression(
        &field.id,
        "condition",
        condition.at,
        condition.dtype,
        condition.expr.as_deref(),
        &condition.sources,
        1,
    )?;
    let max = if condition.expr.is_some() {
        u64::MAX
    } else {
        max
    };
    if condition.equals > max
        || condition
            .mask
            .is_some_and(|mask| mask == 0 || mask > max || condition.equals & !mask != 0)
    {
        return invalid(&format!(
            "field `{}` condition value or mask is outside dtype",
            field.id
        ));
    }
    Ok(())
}

fn validate_unsigned_source(
    field_id: &str,
    label: &str,
    at: u64,
    dtype: ScalarType,
) -> Result<u64, TemplateError> {
    let max = match dtype {
        ScalarType::U8 => u8::MAX as u64,
        ScalarType::U16le | ScalarType::U16be => u16::MAX as u64,
        ScalarType::U32le | ScalarType::U32be => u32::MAX as u64,
        ScalarType::U64le | ScalarType::U64be => u64::MAX,
        _ => {
            return invalid(&format!(
                "field `{field_id}` {label} requires an unsigned scalar"
            ));
        }
    };
    at.checked_add(dtype.size()).ok_or_else(|| {
        TemplateError::Validation(format!("field `{field_id}` {label} offset overflow"))
    })?;
    Ok(max)
}

fn validate_scalar_scale(field_id: &str, label: &str, scale: u64) -> Result<(), TemplateError> {
    if scale == 0 {
        return invalid(&format!(
            "field `{field_id}` {label} scale must be positive"
        ));
    }
    Ok(())
}

fn validate_value_source(
    field_id: &str,
    label: &str,
    source: &RepeatCountSource,
) -> Result<u64, TemplateError> {
    validate_statement_source(field_id, label, source, false)
}

fn validate_statement_source(
    field_id: &str,
    label: &str,
    source: &RepeatCountSource,
    signed: bool,
) -> Result<u64, TemplateError> {
    validate_source_reference(
        field_id,
        label,
        source.field.as_deref(),
        &source.members,
        source.at,
        source.base,
    )?;
    validate_view_length(
        field_id,
        label,
        source.view_length,
        source.field.as_deref(),
        source.at,
        source.dtype,
        source.base,
    )?;
    validate_source_expression_mode(
        field_id,
        label,
        source.at,
        source.dtype,
        source.expr.as_deref(),
        &source.sources,
        ExpressionPolicy {
            scale: source.scale,
            signed,
        },
    )
}

fn validate_source_reference(
    field_id: &str,
    label: &str,
    field: Option<&str>,
    members: &[String],
    at: u64,
    base: super::model::TemplateOffsetBase,
) -> Result<(), TemplateError> {
    if members.len() > 16
        || !members.is_empty() && field.is_none()
        || members.iter().any(|id| id.len() > 128 || !valid_id(id))
    {
        return invalid(&format!(
            "field `{field_id}` {label} requires a root field and at most 16 valid member IDs"
        ));
    }
    if let Some(id) = field
        && (!valid_id(id)
            || id.len() > 128
            || at != 0
            || base != super::model::TemplateOffsetBase::Parent)
    {
        return invalid(&format!(
            "field `{field_id}` {label} requires a valid referenced field ID, at 0 and parent base"
        ));
    }
    Ok(())
}

fn validate_view_length(
    field_id: &str,
    label: &str,
    view_length: bool,
    field: Option<&str>,
    at: u64,
    dtype: ScalarType,
    base: super::model::TemplateOffsetBase,
) -> Result<(), TemplateError> {
    if view_length
        && (field.is_some()
            || at != 0
            || dtype != ScalarType::U64le
            || base != super::model::TemplateOffsetBase::Parent)
    {
        return invalid(&format!(
            "field `{field_id}` {label} view_length requires at 0, dtype u64le, parent base and no field"
        ));
    }
    Ok(())
}

fn validate_source_expression(
    field_id: &str,
    label: &str,
    at: u64,
    dtype: ScalarType,
    expression: Option<&str>,
    sources: &BTreeMap<String, super::model::TemplateScalarSource>,
    scale: u64,
) -> Result<u64, TemplateError> {
    validate_source_expression_mode(
        field_id,
        label,
        at,
        dtype,
        expression,
        sources,
        ExpressionPolicy {
            scale,
            signed: false,
        },
    )
}

struct ExpressionPolicy {
    scale: u64,
    signed: bool,
}
fn validate_source_expression_mode(
    field_id: &str,
    label: &str,
    at: u64,
    dtype: ScalarType,
    expression: Option<&str>,
    sources: &BTreeMap<String, super::model::TemplateScalarSource>,
    policy: ExpressionPolicy,
) -> Result<u64, TemplateError> {
    let max = validate_unsigned_source(
        field_id,
        label,
        at,
        if policy.signed {
            dtype.raw_integer_type().unwrap_or(dtype)
        } else {
            dtype
        },
    )?;
    let scale = policy.scale;
    validate_scalar_scale(field_id, label, scale)?;
    if sources.len() > 16 {
        return invalid(&format!(
            "field `{field_id}` {label} has too many expression sources"
        ));
    }
    let Some(expression) = expression else {
        if !sources.is_empty() {
            return invalid(&format!(
                "field `{field_id}` {label} has sources but no expression"
            ));
        }
        return Ok(max);
    };
    if expression.is_empty() || expression.len() > 512 {
        return invalid(&format!(
            "field `{field_id}` {label} expression must be 1..512 bytes"
        ));
    }
    let mut variables = BTreeMap::from([("raw".to_owned(), 0_u64)]);
    for (name, extra) in sources {
        if name == "raw" || !valid_variable_name(name) {
            return invalid(&format!(
                "field `{field_id}` {label} has an invalid source name"
            ));
        }
        validate_source_reference(
            field_id,
            label,
            extra.field.as_deref(),
            &extra.members,
            extra.at,
            extra.base,
        )?;
        validate_view_length(
            field_id,
            label,
            extra.view_length,
            extra.field.as_deref(),
            extra.at,
            extra.dtype,
            extra.base,
        )?;
        if extra.cursor
            && (extra.view_length
                || extra.field.is_some()
                || extra.at != 0
                || extra.dtype != ScalarType::U64le
                || extra.base != super::model::TemplateOffsetBase::Parent)
        {
            return invalid(
                "cursor source requires at 0, u64le, parent base and no field/view_length",
            );
        }
        let dtype = if extra.field.is_some() || policy.signed {
            extra.dtype.raw_integer_type().ok_or_else(|| {
                TemplateError::Validation(format!(
                    "field `{field_id}` {label} requires an integer expression binding"
                ))
            })?
        } else {
            extra.dtype
        };
        validate_unsigned_source(field_id, label, extra.at, dtype)?;
        variables.insert(name.clone(), 0);
    }
    (if policy.signed {
        crate::integer_expr::validate_signed_syntax(expression, &variables)
    } else {
        crate::integer_expr::validate_syntax(expression, &variables)
    })
    .map_err(|message| {
        TemplateError::Validation(format!("field `{field_id}` {label} expression: {message}"))
    })?;
    Ok(max)
}

fn source_read_size(source: &RepeatCountSource) -> u64 {
    expression_read_size(source.dtype, &source.sources)
        - if source.view_length || source.field.is_some() {
            source.dtype.size()
        } else {
            0
        }
}

fn source_span(source: &RepeatCountSource) -> u64 {
    if source
        .expr
        .as_deref()
        .is_some_and(crate::expression::has_lazy)
    {
        return 0;
    }
    let raw = if !source.view_length
        && source.field.is_none()
        && source.base == super::model::TemplateOffsetBase::Parent
    {
        source.at.saturating_add(source.dtype.size())
    } else {
        0
    };
    expression_span_from(raw, &source.sources)
}

fn expression_read_size(
    dtype: ScalarType,
    sources: &BTreeMap<String, super::model::TemplateScalarSource>,
) -> u64 {
    dtype.size() + sources.values().map(|extra| extra.read_size()).sum::<u64>()
}

fn expression_span(
    at: u64,
    dtype: ScalarType,
    sources: &BTreeMap<String, super::model::TemplateScalarSource>,
) -> u64 {
    expression_span_from(at.saturating_add(dtype.size()), sources)
}

fn expression_span_from(
    raw: u64,
    sources: &BTreeMap<String, super::model::TemplateScalarSource>,
) -> u64 {
    sources
        .values()
        .fold(raw, |span, extra| span.max(extra.parent_span()))
}

fn field_source_span(field: &TemplateField) -> u64 {
    let conditional = field.when.as_ref().map_or(0, |source| {
        if source
            .expr
            .as_deref()
            .is_some_and(crate::expression::has_lazy)
        {
            return 0;
        }
        expression_span(source.at, source.dtype, &source.sources)
    });
    let pointer = field.at_from.as_ref().map_or(0, |source| {
        if source
            .expr
            .as_deref()
            .is_some_and(crate::expression::has_lazy)
        {
            return 0;
        }
        expression_span(source.at, source.dtype, &source.sources)
    });
    let length = match field.kind.layout() {
        TemplateFieldKind::Conditional { condition, .. } => source_span(condition),
        TemplateFieldKind::Loop { condition, .. } => source_span(condition),
        TemplateFieldKind::Assert {
            condition: value, ..
        }
        | TemplateFieldKind::Local { value, .. }
        | TemplateFieldKind::Assign { value, .. }
        | TemplateFieldKind::Seek { value, .. } => source_span(value),
        TemplateFieldKind::PagedArray { count_from, .. }
        | TemplateFieldKind::RecordArray { count_from, .. }
        | TemplateFieldKind::RepeatRecords { count_from, .. } => {
            count_from.as_ref().map_or(0, source_span)
        }
        TemplateFieldKind::LayoutArray {
            count_from,
            span_from,
            ..
        } => count_from
            .as_ref()
            .map_or(0, source_span)
            .max(span_from.as_ref().map_or(0, source_span)),
        TemplateFieldKind::Bytes { length_from, .. } => length_from.as_ref().map_or(0, source_span),
        _ => 0,
    };
    conditional.max(pointer).max(length)
}

/// Whether the field's actual end is unknown until runtime parsing or indexing.
/// Explicit container extents are usable before their children are resolved.
pub(super) fn needs_layout_extent(field: &TemplateField) -> bool {
    match field.kind.layout() {
        TemplateFieldKind::Conditional {
            then, otherwise, ..
        } => needs_layout_extent(then) || otherwise.as_deref().is_some_and(needs_layout_extent),
        TemplateFieldKind::Loop { .. } => true,
        TemplateFieldKind::Seek { .. } => true,
        TemplateFieldKind::RecordArray { .. } => true,
        TemplateFieldKind::LayoutArray { span, .. } => span.is_none(),
        TemplateFieldKind::RepeatRecords { .. } => true,
        TemplateFieldKind::Struct { size: None, fields }
        | TemplateFieldKind::Sequence { fields } => fields.iter().any(needs_layout_extent),
        TemplateFieldKind::Switch {
            size: None,
            cases,
            default,
            ..
        } => cases
            .iter()
            .flat_map(|case| &case.fields)
            .chain(default)
            .any(needs_layout_extent),
        TemplateFieldKind::Repeat { item, .. }
        | TemplateFieldKind::RepeatUntil { item, .. }
        | TemplateFieldKind::CountedRepeat { item, .. }
        | TemplateFieldKind::BitmaskRepeat { item, .. } => needs_layout_extent(item),
        _ => false,
    }
}

// A dynamic upper bound is not an actual byte position. Independent maxima
// may sum past u64 even though the selected/count-resolved geometry fits.
// Saturate only such bounds; fixed geometry must still reject overflow.
fn add_declared_extent(left: u64, right: u64, dynamic: bool) -> Option<u64> {
    left.checked_add(right)
        .or_else(|| dynamic.then_some(u64::MAX))
}

fn extent_can_vary(field: &TemplateField) -> bool {
    match field.kind.layout() {
        TemplateFieldKind::Conditional { .. } => true,
        TemplateFieldKind::Loop { .. } => true,
        TemplateFieldKind::Seek { .. } => true,
        TemplateFieldKind::RecordArray {
            count_from, item, ..
        } => count_from.is_some() || extent_can_vary(item),
        TemplateFieldKind::PagedArray { count_from, .. }
        | TemplateFieldKind::Bytes {
            length_from: count_from,
            ..
        } => count_from.is_some(),
        TemplateFieldKind::LayoutArray {
            span, span_from, ..
        } => span.is_none() || span_from.is_some(),
        TemplateFieldKind::RepeatRecords { .. }
        | TemplateFieldKind::RepeatUntil { .. }
        | TemplateFieldKind::CountedRepeat { .. }
        | TemplateFieldKind::BitmaskRepeat { .. }
        | TemplateFieldKind::CString { .. }
        | TemplateFieldKind::DotnetString { .. }
        | TemplateFieldKind::Align { .. } => true,
        TemplateFieldKind::Struct { size: None, fields }
        | TemplateFieldKind::Sequence { fields } => fields.iter().any(extent_can_vary),
        TemplateFieldKind::Switch { size: None, .. } => true,
        TemplateFieldKind::Repeat {
            count_from, item, ..
        } => count_from.is_some() || extent_can_vary(item),
        _ => false,
    }
}

fn field_size(
    field: &TemplateField,
    depth: u32,
    limits: &ParseLimits,
) -> Result<u64, TemplateError> {
    if depth > limits.max_depth {
        return invalid("template nesting exceeds max_depth");
    }
    super::presentation::validate(field).map_err(TemplateError::Validation)?;
    if let Some(condition) = &field.when {
        validate_condition(field, condition)?;
    }
    if let Some(source) = &field.at_from {
        validate_source_expression(
            &field.id,
            "at_from",
            source.at,
            source.dtype,
            source.expr.as_deref(),
            &source.sources,
            source.scale,
        )?;
    }
    if !field.enum_values.is_empty() {
        let (TemplateFieldKind::Scalar { dtype }
        | TemplateFieldKind::NamedScalar {
            resolved: Some(dtype),
            ..
        }) = *field.kind.layout()
        else {
            return invalid(&format!(
                "field `{}` enum labels require an integer scalar",
                field.id
            ));
        };
        if field.enum_values.len() > 256
            || field.enum_values.iter().any(|(key, label)| {
                key.parse::<i128>().map_or(true, |number| {
                    !crate::named_types::integer_fits(dtype, number)
                }) || label.trim().is_empty()
                    || label.len() > 512
            })
        {
            return invalid(&format!(
                "field `{}` enum labels must be 1..256 non-empty entries of at most 512 bytes",
                field.id
            ));
        }
    }
    match field.kind.layout() {
        TemplateFieldKind::Break | TemplateFieldKind::Continue => {
            if field.at != 0 || field.at_from.is_some() {
                return invalid("loop control requires at 0 without a pointer");
            }
            Ok(0)
        }
        TemplateFieldKind::Assert { condition, message } => {
            if field.at != 0 || field.at_from.is_some() {
                return invalid("assert requires at 0 and no at_from");
            }
            if message.as_deref().is_some_and(|s| {
                s.trim().is_empty() || s.len() > 512 || s.chars().any(char::is_control)
            }) {
                return invalid("assert message must be nonempty single-line text up to 512 bytes");
            }
            validate_statement_source(&field.id, "assert condition", condition, true)?;
            Ok(0)
        }
        TemplateFieldKind::Local { dtype, value } => {
            if dtype.raw_integer_type().is_none() || field.at != 0 || field.at_from.is_some() {
                return invalid("local requires an integer dtype, at 0 and no at_from");
            }
            validate_statement_source(&field.id, "local value", value, true)?;
            Ok(0)
        }
        TemplateFieldKind::Loop {
            condition,
            max_iterations,
            item,
            step,
            ..
        } => {
            if *max_iterations == 0 || *max_iterations > limits.max_repeat {
                return invalid("loop max_iterations is outside max_repeat");
            }
            validate_statement_source(&field.id, "loop condition", condition, true)?;
            for part in std::iter::once(item.as_ref()).chain(step.as_deref()) {
                if part.at != 0 || part.at_from.is_some() || part.when.is_some() {
                    return invalid(
                        "loop item and step require unconditional at 0 without pointers",
                    );
                }
                validate_field_header(part, &mut HashSet::new())?;
                field_size(part, depth + 1, limits)?;
            }
            Ok(source_span(condition))
        }
        TemplateFieldKind::Conditional {
            condition,
            then,
            otherwise,
        } => {
            validate_statement_source(&field.id, "if condition", condition, true)?;
            let mut maximum = source_span(condition);
            for branch in std::iter::once(then.as_ref()).chain(otherwise.as_deref()) {
                if branch.at != 0 || branch.at_from.is_some() || branch.when.is_some() {
                    return invalid("if branches require unconditional at 0 without pointers");
                }
                validate_field_header(branch, &mut HashSet::new())?;
                maximum = maximum.max(field_size(branch, depth + 1, limits)?);
            }
            Ok(maximum)
        }
        TemplateFieldKind::Assign { target, value } => {
            if !valid_id(target) || target.len() > 128 || field.at != 0 || field.at_from.is_some() {
                return invalid("assign requires a lexical target id, at 0 and no at_from");
            }
            validate_statement_source(&field.id, "assignment value", value, true)?;
            Ok(0)
        }
        TemplateFieldKind::Seek { value, .. } => {
            if field.at != 0 || field.at_from.is_some() {
                return invalid("seek requires at 0 and no at_from");
            }
            validate_statement_source(&field.id, "cursor position", value, true)?;
            Ok(0)
        }
        TemplateFieldKind::RecordArray {
            item,
            count,
            count_from,
        } => {
            if item.at != 0 || item.at_from.is_some() {
                return invalid("record_array item requires at 0 without a pointer");
            }
            validate_field_header(item, &mut HashSet::new())?;
            let item_size = field_size(item, depth + 1, limits)?;
            if let Some(source) = count_from {
                validate_value_source(&field.id, "count_from", source)?;
                if source.add > *count {
                    return invalid("record array count_from add exceeds maximum");
                }
            }
            // This is a declared upper bound, not a guessed runtime stride.
            // Keep finite bounds usable inside explicitly sized containers.
            item_size
                .checked_mul(*count)
                .or_else(|| (count_from.is_some() || extent_can_vary(item)).then_some(u64::MAX))
                .ok_or_else(|| TemplateError::Validation("record array extent overflow".into()))
        }
        TemplateFieldKind::LayoutArray {
            program,
            count,
            count_from,
            span,
            span_from,
        } => {
            if let Some(source) = span_from {
                let Some(maximum) = span else {
                    return invalid("layout_array span_from requires a maximum span");
                };
                validate_value_source(&field.id, "span_from", source)?;
                if source.add > *maximum {
                    return invalid("layout array span_from add exceeds span maximum");
                }
            }
            program
                .validate()
                .map_err(|error| TemplateError::Validation(error.to_string()))?;
            if let Some(source) = count_from {
                validate_value_source(&field.id, "count_from", source)?;
                if source.add > *count {
                    return invalid("layout array count_from add exceeds count maximum");
                }
            }
            Ok(span.unwrap_or(0))
        }
        TemplateFieldKind::PagedArray {
            count,
            count_from,
            stride,
            ..
        } => {
            if let Some(source) = count_from {
                validate_value_source(&field.id, "count_from", source)?;
                if source.add > *count {
                    return invalid("paged array count_from add exceeds count maximum");
                }
            }
            stride
                .checked_mul(*count)
                .ok_or_else(|| TemplateError::Validation("paged array extent overflow".into()))
        }
        TemplateFieldKind::Scalar { dtype }
        | TemplateFieldKind::NamedScalar {
            resolved: Some(dtype),
            ..
        } => Ok(dtype.size()),
        TemplateFieldKind::AssertBytes { hex } => {
            let bytes = decode_hex(hex)?;
            if bytes.is_empty() || bytes.len() as u64 > limits.max_field_bytes {
                return invalid(&format!(
                    "field `{}` assert_bytes must contain 1..max_field_bytes bytes",
                    field.id
                ));
            }
            Ok(bytes.len() as u64)
        }
        TemplateFieldKind::AssertScalar {
            dtype,
            equals,
            mask,
            ..
        } => {
            let max = validate_unsigned_source(&field.id, "assert_scalar", 0, *dtype)?;
            if *equals > max
                || mask.is_some_and(|mask| mask == 0 || mask > max || equals & !mask != 0)
            {
                return invalid(&format!(
                    "field `{}` assert_scalar value or mask is outside dtype",
                    field.id
                ));
            }
            Ok(dtype.size())
        }
        TemplateFieldKind::Bitfield { dtype, slices } => {
            validate_bit_slices(field, *dtype, slices, depth, limits)?;
            Ok(dtype.size())
        }
        TemplateFieldKind::Bytes {
            length,
            display,
            length_from,
        } => {
            if *length == 0 {
                return invalid(&format!("field `{}` has zero length", field.id));
            }
            if *length > limits.max_field_bytes {
                return invalid(&format!("field `{}` exceeds max_field_bytes", field.id));
            }
            if *display == BytesDisplay::Utf16le
                && length_from.is_none()
                && !length.is_multiple_of(2)
            {
                return invalid(&format!(
                    "field `{}` UTF-16LE length must be even",
                    field.id
                ));
            }
            if let Some(source) = length_from {
                validate_value_source(&field.id, "length_from", source)?;
                if source.add > *length {
                    return invalid(&format!(
                        "field `{}` length_from add exceeds its length maximum",
                        field.id
                    ));
                }
            }
            Ok(*length)
        }
        TemplateFieldKind::DotnetString { max_bytes } => {
            if *max_bytes == 0 || *max_bytes > limits.max_field_bytes {
                return invalid(&format!(
                    "field `{}` string maximum is outside max_field_bytes",
                    field.id
                ));
            }
            max_bytes.checked_add(5).ok_or_else(|| {
                TemplateError::Validation(format!("field `{}` string size overflow", field.id))
            })
        }
        TemplateFieldKind::CString { max_bytes, display } => {
            if *max_bytes > limits.max_field_bytes
                || !matches!(
                    display,
                    BytesDisplay::Ascii | BytesDisplay::Utf8 | BytesDisplay::Utf16le
                )
                || (*display == BytesDisplay::Utf16le && !max_bytes.is_multiple_of(2))
            {
                return invalid(&format!(
                    "field `{}` C string requires ASCII, UTF-8 or UTF-16LE, an even UTF-16LE maximum, and a maximum within max_field_bytes",
                    field.id
                ));
            }
            max_bytes
                .checked_add(if *display == BytesDisplay::Utf16le {
                    2
                } else {
                    1
                })
                .ok_or_else(|| {
                    TemplateError::Validation(format!(
                        "field `{}` C string size overflow",
                        field.id
                    ))
                })
        }
        TemplateFieldKind::Align { boundary } => {
            if !crate::alignment::valid_boundary(*boundary) {
                return invalid(&format!(
                    "field `{}` alignment must be a power of two in 2..=4096",
                    field.id
                ));
            }
            Ok(boundary - 1)
        }
        TemplateFieldKind::Struct { size, fields } => {
            let children = validate_fields(fields, depth + 1, limits)?;
            if matches!(size, Some(0)) {
                return invalid(&format!("struct `{}` has zero size", field.id));
            }
            if let Some(size) = size {
                if children > *size {
                    return invalid(&format!("children exceed struct `{}` size", field.id));
                }
                Ok(*size)
            } else {
                Ok(children)
            }
        }
        TemplateFieldKind::Use { .. }
        | TemplateFieldKind::Named { .. }
        | TemplateFieldKind::NamedScalar { resolved: None, .. } => {
            invalid("named definitions were not expanded before validation")
        }
        TemplateFieldKind::Sequence { fields } => {
            if depth + 1 > limits.max_depth {
                return invalid("template nesting exceeds max_depth");
            }
            let mut ids = HashSet::new();
            let mut cursor = 0_u64;
            let mut span = 0_u64;
            let mut dynamic_cursor = false;
            for child in fields {
                validate_field_header(child, &mut ids)?;
                if child.at_from.is_some() {
                    return invalid(&format!(
                        "sequence `{}` cannot contain an at_from child",
                        field.id
                    ));
                }
                let child_size = field_size(child, depth + 1, limits)?;
                span = span.max(
                    add_declared_extent(cursor, field_source_span(child), dynamic_cursor)
                        .ok_or_else(|| {
                            TemplateError::Validation(format!(
                                "sequence `{}` source overflow",
                                field.id
                            ))
                        })?,
                );
                let dynamic_child = extent_can_vary(child);
                cursor = add_declared_extent(cursor, child.at, dynamic_cursor)
                    .and_then(|offset| {
                        add_declared_extent(offset, child_size, dynamic_cursor || dynamic_child)
                    })
                    .ok_or_else(|| {
                        TemplateError::Validation(format!("sequence `{}` size overflow", field.id))
                    })?;
                span = span.max(cursor);
                dynamic_cursor |= dynamic_child;
            }
            Ok(span)
        }
        TemplateFieldKind::Switch {
            selector,
            cases,
            default,
            strict,
            size,
        } => {
            let max = validate_value_source(&field.id, "switch selector", selector)?;
            if cases.len() > 256 || (cases.is_empty() && default.is_empty()) {
                return invalid(&format!(
                    "switch `{}` requires a branch and at most 256 cases",
                    field.id
                ));
            }
            if *strict && !default.is_empty() {
                return invalid(&format!(
                    "switch `{}` cannot combine strict mode with a default branch",
                    field.id
                ));
            }
            let mut values = HashSet::new();
            let mut extent = source_span(selector);
            for case in cases {
                let reachable = selector.expr.is_some()
                    || case
                        .value
                        .checked_sub(selector.add)
                        .filter(|value| value % selector.scale == 0)
                        .is_some_and(|value| value / selector.scale <= max);
                if !reachable || !values.insert(case.value) {
                    return invalid(&format!(
                        "switch `{}` has a duplicate or out-of-range case value",
                        field.id
                    ));
                }
                extent = extent.max(validate_fields(&case.fields, depth + 1, limits)?);
            }
            extent = extent.max(validate_fields(default, depth + 1, limits)?);
            if size.is_some_and(|size| size < extent) {
                return invalid(&format!(
                    "switch `{}` size is smaller than its selector or branch",
                    field.id
                ));
            }
            Ok(size.unwrap_or(extent))
        }
        TemplateFieldKind::Repeat {
            count,
            item,
            stride,
            count_from,
        } => {
            if needs_layout_extent(item) && (stride.is_none() || item.at_from.is_some()) {
                return invalid(&format!(
                    "repeat `{}` with an unknown item extent requires an explicit stride and a fixed item offset",
                    field.id
                ));
            }
            let named = matches!(field.kind, TemplateFieldKind::Named { .. });
            if *count == 0 && !named || *count > limits.max_repeat {
                return invalid(&format!("repeat `{}` count is outside limits", field.id));
            }
            if let Some(source) = count_from {
                validate_value_source(&field.id, "count_from", source)?;
                if source.add > *count {
                    return invalid(&format!(
                        "repeat `{}` count_from add exceeds its count maximum",
                        field.id
                    ));
                }
            }
            let declared_item_end = item
                .at
                .checked_add(field_size(item, depth + 1, limits)?)
                .ok_or_else(|| {
                    TemplateError::Validation(format!("repeat `{}` item overflow", field.id))
                })?;
            let item_data_end = if item.at_from.is_some() {
                0
            } else {
                declared_item_end
            };
            let item_source_end = field_source_span(item);
            if *count == 0 {
                return Ok(0);
            }
            let stride = stride.unwrap_or(item_data_end.max(item_source_end));
            if stride == 0 && !named || stride < item_data_end {
                return invalid(&format!("repeat `{}` stride is too small", field.id));
            }
            stride
                .checked_mul(count - 1)
                .and_then(|base| base.checked_add(item_data_end.max(item_source_end)))
                .map(|extent| extent.max(count_from.as_ref().map_or(0, source_span)))
                .ok_or_else(|| {
                    TemplateError::Validation(format!("repeat `{}` size overflow", field.id))
                })
        }
        TemplateFieldKind::RepeatUntil {
            max_count,
            sentinel_hex,
            item,
        } => {
            if *max_count == 0 || *max_count > limits.max_repeat {
                return invalid(&format!(
                    "repeat_until `{}` count is outside limits",
                    field.id
                ));
            }
            let marker = decode_hex(sentinel_hex)?;
            if marker.is_empty() || marker.len() > 8 {
                return invalid(&format!(
                    "repeat_until `{}` marker must be 1..8 bytes",
                    field.id
                ));
            }
            let item_size = validate_packed_item(field, item, depth, limits)?;
            let marker_size = marker.len() as u64;
            item_size
                .checked_add(marker_size)
                .and_then(|per_item| per_item.checked_mul(*max_count))
                .and_then(|size| size.checked_add(marker_size))
                .ok_or_else(|| {
                    TemplateError::Validation(format!("repeat_until `{}` size overflow", field.id))
                })
        }
        TemplateFieldKind::CountedRepeat {
            max_count,
            count_dtype,
            item,
        } => {
            if *max_count == 0 || *max_count > limits.max_repeat {
                return invalid(&format!(
                    "counted_repeat `{}` count is outside limits",
                    field.id
                ));
            }
            if !integer_count_dtype(*count_dtype) {
                return invalid(&format!(
                    "counted_repeat `{}` requires an integer count",
                    field.id
                ));
            }
            let item_size = validate_packed_item(field, item, depth, limits)?;
            item_size
                .checked_mul(*max_count)
                .and_then(|items| items.checked_add(count_dtype.size()))
                .ok_or_else(|| {
                    TemplateError::Validation(format!(
                        "counted_repeat `{}` size overflow",
                        field.id
                    ))
                })
        }
        TemplateFieldKind::RepeatRecords {
            max_count,
            count,
            count_from,
            item,
        } => {
            if *max_count == 0
                || *max_count > limits.max_repeat
                || count.is_some_and(|value| value > *max_count)
                || count.is_some() && count_from.is_some()
            {
                return invalid(&format!(
                    "repeat_records `{}` has conflicting or out-of-range counts",
                    field.id
                ));
            }
            if let Some(source) = count_from {
                validate_value_source(&field.id, "count_from", source)?;
                if source.add > *max_count {
                    return invalid("repeat_records count_from add exceeds its count maximum");
                }
            }
            validate_packed_item(field, item, depth, limits)?;
            // The count limit bounds work, not the available storage or the
            // size of a variable record. Fence actual reads during the walk.
            Ok(count_from.as_ref().map_or(0, source_span))
        }
        TemplateFieldKind::BitmaskRepeat {
            mask_dtype,
            mask,
            item,
        } => {
            let max = validate_unsigned_source(&field.id, "bitmask", 0, *mask_dtype)?;
            if *mask == 0 || *mask > max || u64::from(mask.count_ones()) > limits.max_repeat {
                return invalid(&format!(
                    "bitmask_repeat `{}` mask is outside limits",
                    field.id
                ));
            }
            let item_size = validate_packed_item(field, item, depth, limits)?;
            item_size
                .checked_mul(u64::from(mask.count_ones()))
                .and_then(|items| items.checked_add(mask_dtype.size()))
                .ok_or_else(|| {
                    TemplateError::Validation(format!(
                        "bitmask_repeat `{}` size overflow",
                        field.id
                    ))
                })
        }
    }
}

fn validate_packed_item(
    parent: &TemplateField,
    item: &TemplateField,
    depth: u32,
    limits: &ParseLimits,
) -> Result<u64, TemplateError> {
    if item.at != 0
        || item.at_from.is_some()
        || item.when.is_some()
        || matches!(item.kind, TemplateFieldKind::Align { .. })
    {
        return invalid(&format!(
            "packed repeat `{}` requires an unconditional item at offset zero",
            parent.id
        ));
    }
    let size = field_size(item, depth + 1, limits)?;
    if size == 0 && !needs_layout_extent(item) {
        return invalid(&format!("packed repeat `{}` item has zero size", parent.id));
    }
    Ok(size.max(field_source_span(item)))
}

fn integer_count_dtype(dtype: ScalarType) -> bool {
    !matches!(
        dtype,
        ScalarType::F32le | ScalarType::F32be | ScalarType::F64le | ScalarType::F64be
    )
}

fn validate_bit_slices(
    field: &TemplateField,
    dtype: ScalarType,
    slices: &[TemplateBitSlice],
    depth: u32,
    limits: &ParseLimits,
) -> Result<(), TemplateError> {
    if depth >= limits.max_depth {
        return invalid(&format!(
            "bitfield `{}` requires 1..64 slices within max_depth",
            field.id
        ));
    }
    validate_bit_definition(&field.id, dtype, slices)
}

pub(crate) fn validate_bit_definition(
    id: &str,
    dtype: ScalarType,
    slices: &[TemplateBitSlice],
) -> Result<(), TemplateError> {
    validate_unsigned_source(id, "bitfield storage", 0, dtype)?;
    if slices.is_empty() || slices.len() > 64 {
        return invalid(&format!("bitfield `{id}` requires 1..64 slices"));
    }
    let storage_bits = dtype.size() * 8;
    let mut ids = HashSet::new();
    let mut used = 0_u64;
    for slice in slices {
        if !valid_id(&slice.id)
            || slice.id.len() > 128
            || !ids.insert(&slice.id)
            || slice.name.trim().is_empty()
            || slice.name.len() > 256
        {
            return invalid(&format!(
                "bitfield `{}` has an invalid or duplicate slice id/name",
                id
            ));
        }
        if slice
            .description
            .as_deref()
            .is_some_and(|description| description.trim().is_empty() || description.len() > 4096)
        {
            return invalid(&format!(
                "bitfield `{}` slice `{}` has an invalid description",
                id, slice.id
            ));
        }
        let end = u64::from(slice.lsb) + u64::from(slice.width);
        if slice.width == 0 || end > storage_bits {
            return invalid(&format!(
                "bitfield `{}` slice `{}` extends outside {} bits",
                id, slice.id, storage_bits
            ));
        }
        let value_mask = if slice.width == 64 {
            u64::MAX
        } else {
            (1_u64 << slice.width) - 1
        };
        let bit_mask = value_mask << slice.lsb;
        if used & bit_mask != 0 {
            return invalid(&format!("bitfield `{id}` has overlapping slices"));
        }
        used |= bit_mask;
        if slice.enum_values.len() > 256
            || slice.enum_values.iter().any(|(key, label)| {
                key.parse::<u64>().map_or(true, |value| value > value_mask)
                    || label.trim().is_empty()
                    || label.len() > 256
            })
        {
            return invalid(&format!(
                "bitfield `{}` slice `{}` has invalid enum labels",
                id, slice.id
            ));
        }
    }
    Ok(())
}

pub(super) fn decode_hex(hex: &str) -> Result<Vec<u8>, TemplateError> {
    if !hex.len().is_multiple_of(2) || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return invalid("hex byte string must contain an even number of hexadecimal digits");
    }
    (0..hex.len())
        .step_by(2)
        .map(|index| {
            u8::from_str_radix(&hex[index..index + 2], 16)
                .map_err(|_| TemplateError::Validation("invalid hex byte string".into()))
        })
        .collect()
}

pub(super) fn valid_id(id: &str) -> bool {
    let mut bytes = id.bytes();
    matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

fn valid_variable_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    matches!(bytes.next(), Some(b'A'..=b'Z' | b'a'..=b'z' | b'_'))
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn invalid<T>(message: &str) -> Result<T, TemplateError> {
    Err(TemplateError::Validation(message.into()))
}
