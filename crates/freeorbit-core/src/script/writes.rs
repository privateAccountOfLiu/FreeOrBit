//! Overlay-only writes. All command families share range/access checks and are
//! committed by the host as one transaction, never by an expression or parser.
use super::{
    ScriptError, ScriptValue,
    operations::{
        apply_overlay, byte, charge, check_range, encode_integer_scalar, length, read_exact,
        scalar_write_size,
    },
    parsing::{
        arguments, expression_arguments, number, offset_and_hex, offset_and_text, value, words,
    },
    value::value_error,
    variables::Variables,
};
use crate::ByteView;
use std::collections::BTreeMap;

pub(super) struct WriteContext<'a, V> {
    pub view: &'a V,
    pub overlay: &'a mut BTreeMap<u64, u8>,
    pub variables: &'a Variables,
    pub accessed: &'a mut usize,
    pub access_limit: usize,
}
pub(super) fn is_command(command: &str) -> bool {
    matches!(
        command,
        "write"
            | "write_typed"
            | "write_union"
            | "write_ascii"
            | "write_utf8"
            | "write_utf16le"
            | "write_value_ascii"
            | "write_value_utf8"
            | "write_value_utf16le"
            | "write_value_bytes"
            | "write_f32le"
            | "write_f32be"
            | "write_f64le"
            | "write_f64be"
            | "copy"
            | "fill"
            | "xor"
    ) || scalar_write_size(command).is_some()
}
pub(super) fn run<V: ByteView>(
    command: &str,
    rest: &str,
    line: usize,
    context: &mut WriteContext<'_, V>,
) -> Result<(), ScriptError> {
    let (offset, bytes) = match command {
        "write_typed" | "write_union" => {
            let union = command == "write_union";
            let (args, expression) = expression_arguments(rest, if union { 3 } else { 2 }, line)?;
            let offset = number(args[if union { 2 } else { 1 }], line, context.variables)?;
            let declared_type = context
                .variables
                .type_name(args[0])
                .map_err(|error| value_error(line, error.to_string()))?;
            let types = context.variables.types();
            let type_name = if union {
                if !matches!(
                    types
                        .shape(&declared_type)
                        .map_err(|e| value_error(line, e.to_string()))?,
                    crate::NamedTypeShape::Union(_)
                ) {
                    return Err(value_error(line, "write_union requires a union type"));
                }
                let extent = types
                    .byte_size(&declared_type)
                    .map_err(|e| value_error(line, e.to_string()))?;
                if offset
                    .checked_add(extent)
                    .is_none_or(|end| end > context.view.len())
                {
                    return Err(ScriptError::OutOfBounds { line });
                }
                types
                    .member_layout(&declared_type, args[1])
                    .map_err(|e| value_error(line, e.to_string()))?
                    .type_name
            } else {
                declared_type
            };
            let count = super::type_codec::size(types, &type_name)
                .map_err(|message| value_error(line, message))?;
            check_range(context.view.len(), offset, count, line)?;
            if count > context.access_limit.saturating_sub(*context.accessed) {
                return Err(ScriptError::AccessLimit {
                    limit: context.access_limit,
                });
            }
            (
                offset,
                super::type_codec::encode(
                    context.variables.types(),
                    &type_name,
                    &value(expression, line, context.variables)?,
                )
                .map_err(|message| value_error(line, message))?,
            )
        }
        "write" => offset_and_hex(rest, line, context.variables)?,
        "write_ascii" | "write_utf8" | "write_utf16le" => {
            let (offset, text) = offset_and_text(rest, line, context.variables)?;
            (offset, encode_text(command, text, line)?)
        }
        "write_value_ascii" | "write_value_utf8" | "write_value_utf16le" | "write_value_bytes" => {
            let args = arguments(rest, line)?;
            let first = args
                .first()
                .ok_or_else(|| value_error(line, "write_value expects OFFSET EXPRESSION"))?;
            let offset = number(first, line, context.variables)?;
            let expression = rest[first.len()..].trim();
            let bytes = match value(expression, line, context.variables)? {
                ScriptValue::Text { value } if command != "write_value_bytes" => {
                    encode_text(command, value, line)?
                }
                ScriptValue::Bytes { value } if command == "write_value_bytes" => value,
                _ => {
                    return Err(value_error(
                        line,
                        "text writes require text; write_value_bytes requires bytes",
                    ));
                }
            };
            (offset, bytes)
        }
        "copy" => {
            let args = words(rest, 3, line)?;
            let destination = number(args[0], line, context.variables)?;
            let source = number(args[1], line, context.variables)?;
            let count = length(args[2], line, context.variables)?;
            check_range(context.view.len(), source, count, line)?;
            check_range(context.view.len(), destination, count, line)?;
            charge(context.accessed, count, context.access_limit)?;
            let mut bytes = read_exact(context.view, source, count, line)?;
            apply_overlay(context.overlay, source, &mut bytes);
            (destination, bytes)
        }
        "fill" | "xor" => {
            let args = words(rest, 3, line)?;
            let offset = number(args[0], line, context.variables)?;
            let count = length(args[1], line, context.variables)?;
            let value = byte(args[2], line, context.variables)?;
            check_range(context.view.len(), offset, count, line)?;
            if count > context.access_limit.saturating_sub(*context.accessed) {
                return Err(ScriptError::AccessLimit {
                    limit: context.access_limit,
                });
            }
            let bytes = if command == "xor" {
                // Existing xor semantics charge a single byte visit, unlike copy.
                let mut bytes = read_exact(context.view, offset, count, line)?;
                apply_overlay(context.overlay, offset, &mut bytes);
                for byte in &mut bytes {
                    *byte ^= value;
                }
                bytes
            } else {
                vec![value; count]
            };
            (offset, bytes)
        }
        scalar => {
            let (args, expression) = expression_arguments(rest, 1, line)?;
            let offset = number(args[0], line, context.variables)?;
            let bytes = encode_scalar(scalar, expression, line, context.variables)?;
            (offset, bytes)
        }
    };
    check_range(context.view.len(), offset, bytes.len(), line)?;
    charge(context.accessed, bytes.len(), context.access_limit)?;
    for (position, byte) in bytes.into_iter().enumerate() {
        context.overlay.insert(offset + position as u64, byte);
    }
    Ok(())
}
fn encode_text(command: &str, text: String, line: usize) -> Result<Vec<u8>, ScriptError> {
    if command.ends_with("ascii") && !text.is_ascii() {
        return Err(value_error(
            line,
            "ASCII writes accept only ASCII characters",
        ));
    }
    Ok(if command.ends_with("utf16le") {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    } else {
        text.into_bytes()
    })
}

fn encode_scalar(
    command: &str,
    expression: &str,
    line: usize,
    variables: &Variables,
) -> Result<Vec<u8>, ScriptError> {
    if !command.starts_with("write_f") {
        return encode_integer_scalar(command, expression, line, variables);
    }
    let number = value(expression, line, variables)?
        .number()
        .map_err(|message| value_error(line, message))?;
    let mut bytes = if command.starts_with("write_f32") {
        let narrow = number as f32;
        if !narrow.is_finite() || narrow == 0.0 && number != 0.0 {
            return Err(value_error(line, "f32 write overflow or underflow"));
        }
        narrow.to_le_bytes().to_vec()
    } else {
        number.to_le_bytes().to_vec()
    };
    if command.ends_with("be") {
        bytes.reverse();
    }
    Ok(bytes)
}
