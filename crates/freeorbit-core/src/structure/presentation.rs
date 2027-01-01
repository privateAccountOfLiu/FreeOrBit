//! Bounded data-only record text. No expressions can change layout or bytes.
use super::model::{
    ScalarType, TemplateField, TemplateFieldKind, TemplatePresentation, TemplateTextPart,
};
mod expressions;
mod paths;
pub(crate) mod renderer;

pub(super) const MAX_TEXT_BYTES: usize = 1024;
pub(super) const MAX_ASCII_BYTES: u64 = 256;
const MAX_PARTS: usize = 32;

impl TemplatePresentation {
    pub(crate) fn retained_size(&self) -> usize {
        self.value
            .iter()
            .chain(&self.comment)
            .map(|part| {
                let bytes = match part {
                    TemplateTextPart::Literal { text } => text.len(),
                    TemplateTextPart::SignedDecimal { field, members }
                    | TemplateTextPart::UnsignedDecimal { field, members }
                    | TemplateTextPart::Ascii { field, members } => {
                        field.len() + 32 + members.iter().map(|id| id.len() + 24).sum::<usize>()
                    }
                    TemplateTextPart::Number {
                        field,
                        members,
                        expr,
                        ..
                    } => {
                        field.len()
                            + 32
                            + members.iter().map(|id| id.len() + 24).sum::<usize>()
                            + expr.as_ref().map_or(0, String::len)
                    }
                    TemplateTextPart::Choice { cases, fallback } => {
                        fallback.as_ref().map_or(0, String::len)
                            + cases
                                .iter()
                                .map(|case| {
                                    72 + case.field.len()
                                        + case.text.len()
                                        + case.members.iter().map(|id| id.len() + 24).sum::<usize>()
                                })
                                .sum::<usize>()
                    }
                };
                bytes + 96
            })
            .sum()
    }
}

pub(super) fn validate(field: &TemplateField) -> Result<u64, String> {
    let Some(text) = &field.presentation else {
        return Ok(0);
    };
    if text.scalar {
        let dtype = scalar(field)
            .ok_or_else(|| format!("field `{}` scalar presentation requires a scalar", field.id))?;
        return validate_parts(text, &field.id, |id, members| {
            scalar_input(dtype, id, members)
        });
    }
    if !matches!(
        field.kind.layout(),
        TemplateFieldKind::Struct { .. } | TemplateFieldKind::Sequence { .. }
    ) {
        return Err(format!(
            "field `{}` presentation requires a record",
            field.id
        ));
    }
    validate_parts(text, &field.id, |id, members| {
        paths::field(field, id, members)
    })
}

pub(crate) fn validate_named(
    types: &crate::NamedTypeRegistry,
    name: &str,
    text: &TemplatePresentation,
) -> Result<(), String> {
    if text.scalar {
        let dtype = types
            .scalar_type(name)
            .map_err(|_| format!("type `{name}` scalar presentation requires a scalar"))?;
        return validate_parts(text, name, |id, members| scalar_input(dtype, id, members))
            .map(|_| ());
    }
    let crate::NamedTypeShape::Record(_) = types.shape(name).map_err(|e| e.to_string())? else {
        return Err(format!("type `{name}` presentation requires a record"));
    };
    validate_parts(text, name, |id, members| {
        paths::named(types, name, id, members)
    })
    .map(|_| ())
}

struct MemberInfo {
    scalar: Option<ScalarType>,
    bytes: Option<u64>,
}

fn scalar_input(dtype: ScalarType, id: &str, members: &[String]) -> Result<MemberInfo, String> {
    if id != "raw" || !members.is_empty() {
        return Err("scalar presentation may reference only its immutable raw value".into());
    }
    Ok(MemberInfo {
        scalar: Some(dtype),
        bytes: None,
    })
}

fn validate_parts(
    text: &TemplatePresentation,
    owner: &str,
    mut member: impl FnMut(&str, &[String]) -> Result<MemberInfo, String>,
) -> Result<u64, String> {
    if text.value.is_empty() && text.comment.is_empty() {
        return Err(format!("field `{owner}` presentation is empty"));
    }
    let mut reads = 0;
    for parts in [&text.value, &text.comment] {
        if parts.len() > MAX_PARTS {
            return Err(format!(
                "field `{}` presentation exceeds {MAX_PARTS} parts",
                owner
            ));
        }
        let mut output = 0;
        for part in parts {
            let required = match part {
                TemplateTextPart::Literal { text } => text.len(),
                TemplateTextPart::SignedDecimal { field: id, members }
                | TemplateTextPart::UnsignedDecimal { field: id, members } => {
                    integer_member(member(id, members)?, id)?;
                    11
                }
                TemplateTextPart::Choice { cases, fallback } => {
                    if !(1..=16).contains(&cases.len()) {
                        return Err("presentation choice requires 1..16 cases".into());
                    }
                    let mut values = std::collections::BTreeSet::new();
                    let mut bytes = fallback.as_ref().map_or(0, String::len);
                    for case in cases {
                        integer_member(member(&case.field, &case.members)?, &case.field)?;
                        if !values.insert((
                            case.field.as_str(),
                            &case.members,
                            case.equals,
                            case.op as u8,
                        )) {
                            return Err(format!(
                                "duplicate presentation choice case {} == {}",
                                case.field, case.equals
                            ));
                        }
                        bytes = bytes.max(case.text.len());
                    }
                    bytes
                }
                TemplateTextPart::Number {
                    field: id,
                    members,
                    expr,
                    options,
                } => {
                    let dtype = member(id, members)?.scalar.ok_or_else(|| {
                        format!("presentation member `{id}` must be a numeric scalar")
                    })?;
                    let floating = matches!(
                        dtype,
                        ScalarType::F32le
                            | ScalarType::F32be
                            | ScalarType::F64le
                            | ScalarType::F64be
                    );
                    if floating != (options.format == crate::NumberTextFormat::FixedFloat) {
                        return Err(format!(
                            "presentation member `{id}` has an incompatible number format"
                        ));
                    }
                    expressions::validate(expr.as_deref(), floating)?;
                    options.validate()?
                }
                TemplateTextPart::Ascii { field: id, members } => {
                    let size = member(id,members)?.bytes.filter(|size| (1..=MAX_ASCII_BYTES).contains(size))
                        .ok_or_else(|| format!("presentation member `{id}` must be a fixed 1..{MAX_ASCII_BYTES}-byte field or byte array"))?;
                    reads += size;
                    size as usize
                }
            };
            output += required;
            if output > MAX_TEXT_BYTES {
                return Err(format!(
                    "field `{}` presentation exceeds {MAX_TEXT_BYTES} output bytes",
                    owner
                ));
            }
        }
    }
    Ok(reads)
}

fn integer_member(info: MemberInfo, id: &str) -> Result<(), String> {
    if info.scalar.and_then(ScalarType::raw_integer_type).is_none() {
        return Err(format!(
            "presentation member `{id}` must be an integer scalar"
        ));
    }
    Ok(())
}

fn scalar(field: &TemplateField) -> Option<ScalarType> {
    match field.kind.layout() {
        TemplateFieldKind::Scalar { dtype }
        | TemplateFieldKind::Local { dtype, .. }
        | TemplateFieldKind::NamedScalar {
            resolved: Some(dtype),
            ..
        } => Some(*dtype),
        _ => None,
    }
}

pub(super) fn fixed_bytes(field: &TemplateField) -> Option<u64> {
    match field.kind.layout() {
        TemplateFieldKind::Bytes {
            length,
            length_from: None,
            ..
        } => Some(*length),
        TemplateFieldKind::PagedArray {
            count,
            count_from: None,
            stride: 1,
            ..
        } => Some(*count),
        TemplateFieldKind::Repeat {
            count,
            item,
            count_from: None,
            stride: Some(1),
        } if item.at == 0
            && item.at_from.is_none()
            && item.when.is_none()
            && scalar(item).is_some_and(|dtype| dtype.size() == 1) =>
        {
            Some(*count)
        }
        _ => None,
    }
}
