//! Shared, IO-free text execution. A caller supplies already authorized values.
use crate::{NumberTextFormat, TemplateTextPart, number_text::NumberTextValue};

#[derive(Clone, Copy)]
pub(crate) enum ReadKind {
    Integer,
    Float,
    Ascii,
}

pub(crate) enum Value {
    Integer(i128),
    Float(f64),
    Ascii(String),
}

pub(crate) fn render(
    parts: &[TemplateTextPart],
    mut read: impl FnMut(&str, &[String], ReadKind) -> Option<Value>,
) -> Option<String> {
    let mut text = String::new();
    for part in parts {
        match part {
            TemplateTextPart::Literal { text: literal } => text.push_str(literal),
            TemplateTextPart::SignedDecimal { field, members }
            | TemplateTextPart::UnsignedDecimal { field, members } => {
                let Value::Integer(value) = read(field, members, ReadKind::Integer)? else {
                    return None;
                };
                let value = if matches!(part, TemplateTextPart::SignedDecimal { .. }) {
                    i32::try_from(value).ok()?.to_string()
                } else {
                    u32::try_from(value).ok()?.to_string()
                };
                text.push_str(&value);
            }
            TemplateTextPart::Choice { cases, fallback } => {
                let mut selected = fallback.as_deref();
                for case in cases {
                    let Value::Integer(value) =
                        read(&case.field, &case.members, ReadKind::Integer)?
                    else {
                        return None;
                    };
                    if case.op.evaluate_i128(value, i128::from(case.equals)) {
                        selected = Some(&case.text);
                        break;
                    }
                }
                text.push_str(selected?);
            }
            TemplateTextPart::Number {
                field,
                members,
                expr,
                options,
            } => {
                let value = if options.format == NumberTextFormat::FixedFloat {
                    let Value::Float(value) = read(field, members, ReadKind::Float)? else {
                        return None;
                    };
                    NumberTextValue::Float(value)
                } else {
                    let Value::Integer(value) = read(field, members, ReadKind::Integer)? else {
                        return None;
                    };
                    NumberTextValue::Integer(super::expressions::evaluate(expr.as_deref(), value)?)
                };
                text.push_str(&options.render(value).ok()?);
            }
            TemplateTextPart::Ascii { field, members } => {
                let Value::Ascii(value) = read(field, members, ReadKind::Ascii)? else {
                    return None;
                };
                text.push_str(&value);
            }
        }
        if text.len() > super::MAX_TEXT_BYTES {
            return None;
        }
    }
    Some(text)
}

pub(crate) fn ascii(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.len() > super::MAX_ASCII_BYTES as usize {
        return None;
    }
    let end = bytes
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(bytes.len());
    let bytes = &bytes[..end];
    bytes
        .iter()
        .all(|byte| (b' '..=b'~').contains(byte))
        .then(|| std::str::from_utf8(bytes).ok().map(str::to_owned))
        .flatten()
}
