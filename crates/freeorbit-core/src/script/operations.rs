use std::collections::BTreeMap;

use crate::ByteView;

use super::ScriptError;
use super::parsing::{ValueResolver, number, signed_number};

pub(super) fn read_scalar(
    view: &impl ByteView,
    overlay: &BTreeMap<u64, u8>,
    command: &str,
    offset: u64,
    line: usize,
    accessed: &mut usize,
    access_limit: usize,
) -> Result<String, ScriptError> {
    let size = scalar_size(command).expect("validated scalar command");
    check_range(view.len(), offset, size, line)?;
    charge(accessed, size, access_limit)?;
    let mut bytes = read_exact(view, offset, size, line)?;
    apply_overlay(overlay, offset, &mut bytes);
    Ok(decode_scalar(command, &bytes))
}

pub(super) fn scalar_size(command: &str) -> Option<usize> {
    match command {
        "read_u8" | "read_i8" => Some(1),
        "read_u16le" | "read_u16be" | "read_i16le" | "read_i16be" => Some(2),
        "read_u32le" | "read_u32be" | "read_i32le" | "read_i32be" | "read_f32le" | "read_f32be" => {
            Some(4)
        }
        "read_u64le" | "read_u64be" | "read_i64le" | "read_i64be" | "read_f64le" | "read_f64be" => {
            Some(8)
        }
        _ => None,
    }
}

pub(super) fn scalar_at_base(command: &str) -> Option<&str> {
    let base = command.strip_suffix("_at")?;
    scalar_size(base).map(|_| base)
}

pub(super) fn scalar_write_size(command: &str) -> Option<usize> {
    match command {
        "write_u8" | "write_i8" => Some(1),
        "write_u16le" | "write_u16be" | "write_i16le" | "write_i16be" => Some(2),
        "write_u32le" | "write_u32be" | "write_i32le" | "write_i32be" => Some(4),
        "write_u64le" | "write_u64be" | "write_i64le" | "write_i64be" => Some(8),
        _ => None,
    }
}

pub(super) fn encode_integer_scalar(
    command: &str,
    value: &str,
    line: usize,
    variables: &impl ValueResolver,
) -> Result<Vec<u8>, ScriptError> {
    let range_error = || ScriptError::Syntax {
        line,
        message: format!("value {value:?} is outside the range of {command}"),
    };
    macro_rules! unsigned {
        ($type:ty) => {
            <$type>::try_from(number(value, line, variables)?)
                .map(|value| value.to_le_bytes().to_vec())
                .map_err(|_| range_error())
        };
    }
    macro_rules! signed {
        ($type:ty) => {
            <$type>::try_from(signed_number(value, line, variables)?)
                .map(|value| value.to_le_bytes().to_vec())
                .map_err(|_| range_error())
        };
    }
    let mut bytes = match command {
        "write_u8" => unsigned!(u8),
        "write_i8" => signed!(i8),
        "write_u16le" => unsigned!(u16),
        "write_i16le" => signed!(i16),
        "write_u32le" => unsigned!(u32),
        "write_i32le" => signed!(i32),
        "write_u64le" => unsigned!(u64),
        "write_i64le" => signed!(i64),
        "write_u16be" => unsigned!(u16),
        "write_i16be" => signed!(i16),
        "write_u32be" => unsigned!(u32),
        "write_i32be" => signed!(i32),
        "write_u64be" => unsigned!(u64),
        "write_i64be" => signed!(i64),
        _ => unreachable!("integer scalar command was validated before encoding"),
    }?;
    if command.ends_with("be") && bytes.len() > 1 {
        bytes.reverse();
    }
    Ok(bytes)
}

pub(super) fn decode_scalar(command: &str, bytes: &[u8]) -> String {
    match command {
        "read_u8" => u8::from_ne_bytes([bytes[0]]).to_string(),
        "read_i8" => i8::from_ne_bytes([bytes[0]]).to_string(),
        "read_u16le" => u16::from_le_bytes([bytes[0], bytes[1]]).to_string(),
        "read_u16be" => u16::from_be_bytes([bytes[0], bytes[1]]).to_string(),
        "read_i16le" => i16::from_le_bytes([bytes[0], bytes[1]]).to_string(),
        "read_i16be" => i16::from_be_bytes([bytes[0], bytes[1]]).to_string(),
        "read_u32le" => u32::from_le_bytes(bytes.try_into().expect("validated width")).to_string(),
        "read_u32be" => u32::from_be_bytes(bytes.try_into().expect("validated width")).to_string(),
        "read_i32le" => i32::from_le_bytes(bytes.try_into().expect("validated width")).to_string(),
        "read_i32be" => i32::from_be_bytes(bytes.try_into().expect("validated width")).to_string(),
        "read_f32le" => format!(
            "{}",
            f32::from_le_bytes(bytes.try_into().expect("validated width"))
        ),
        "read_f32be" => format!(
            "{}",
            f32::from_be_bytes(bytes.try_into().expect("validated width"))
        ),
        "read_u64le" => u64::from_le_bytes(bytes.try_into().expect("validated width")).to_string(),
        "read_u64be" => u64::from_be_bytes(bytes.try_into().expect("validated width")).to_string(),
        "read_i64le" => i64::from_le_bytes(bytes.try_into().expect("validated width")).to_string(),
        "read_i64be" => i64::from_be_bytes(bytes.try_into().expect("validated width")).to_string(),
        "read_f64le" => format!(
            "{}",
            f64::from_le_bytes(bytes.try_into().expect("validated width"))
        ),
        "read_f64be" => format!(
            "{}",
            f64::from_be_bytes(bytes.try_into().expect("validated width"))
        ),
        _ => unreachable!("scalar command was validated before decoding"),
    }
}

pub(super) fn length(
    value: &str,
    line: usize,
    variables: &impl ValueResolver,
) -> Result<usize, ScriptError> {
    usize::try_from(number(value, line, variables)?).map_err(|_| ScriptError::Syntax {
        line,
        message: "length is too large".to_owned(),
    })
}

pub(super) fn byte(
    value: &str,
    line: usize,
    variables: &impl ValueResolver,
) -> Result<u8, ScriptError> {
    u8::try_from(number(value, line, variables)?).map_err(|_| ScriptError::Syntax {
        line,
        message: "byte value must be in 0..=255".to_owned(),
    })
}

pub(super) fn check_range(
    total: u64,
    offset: u64,
    length: usize,
    line: usize,
) -> Result<(), ScriptError> {
    if offset > total || length as u64 > total - offset {
        Err(ScriptError::OutOfBounds { line })
    } else {
        Ok(())
    }
}

pub(super) fn valid_variable_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

pub(super) fn read_exact(
    view: &impl ByteView,
    offset: u64,
    size: usize,
    line: usize,
) -> Result<Vec<u8>, ScriptError> {
    let mut bytes = vec![0; size];
    let actual = view.read_into(offset, &mut bytes)?;
    if actual != size {
        return Err(ScriptError::IncompleteRead {
            line,
            offset,
            expected: size,
            actual,
        });
    }
    Ok(bytes)
}

pub(super) struct NulReadBound {
    pub max_bytes: usize,
    pub unit_width: usize,
}

pub(super) fn read_nul_terminated(
    view: &impl ByteView,
    overlay: &BTreeMap<u64, u8>,
    offset: u64,
    bound: NulReadBound,
    line: usize,
    accessed: &mut usize,
    access_limit: usize,
) -> Result<(Vec<u8>, usize), ScriptError> {
    let NulReadBound {
        max_bytes: maximum,
        unit_width,
    } = bound;
    let missing = || ScriptError::UnterminatedString {
        line,
        offset,
        limit: maximum,
    };
    let mut output = Vec::new();
    let mut consumed = 0_usize;
    let mut chunk_target = unit_width;
    let mut conservative = false;
    while consumed < maximum {
        let cursor = offset.checked_add(consumed as u64).ok_or_else(missing)?;
        if view.len().saturating_sub(cursor) < unit_width as u64 {
            return Err(missing());
        }
        let remaining_budget = access_limit.saturating_sub(*accessed);
        if remaining_budget < unit_width {
            return Err(ScriptError::AccessLimit {
                limit: access_limit,
            });
        }
        let size = (maximum - consumed)
            .min(chunk_target)
            .min((view.len() - cursor).min(usize::MAX as u64) as usize)
            .min(remaining_budget)
            / unit_width
            * unit_width;
        let mut chunk = vec![0; size];
        match view.read_into(cursor, &mut chunk) {
            Ok(actual) if actual == size => {
                charge(accessed, size, access_limit)?;
                apply_overlay(overlay, cursor, &mut chunk);
                if let Some(index) = chunk
                    .chunks_exact(unit_width)
                    .position(|unit| unit.iter().all(|byte| *byte == 0))
                {
                    let end = index * unit_width;
                    output.extend_from_slice(&chunk[..end]);
                    return Ok((output, consumed + end + unit_width));
                }
                output.extend_from_slice(&chunk);
                consumed += size;
                if !conservative {
                    // Common short strings do not read past their NUL. Larger
                    // strings switch to bounded chunks to avoid per-byte I/O.
                    chunk_target = if consumed < 8 {
                        unit_width
                    } else {
                        (chunk_target * 2).clamp(16, 256).max(unit_width)
                    };
                }
            }
            Ok(actual) if size == unit_width || conservative => {
                return Err(ScriptError::IncompleteRead {
                    line,
                    offset: cursor,
                    expected: size,
                    actual,
                });
            }
            Err(error) if size == unit_width || conservative => return Err(error.into()),
            _ => {
                conservative = true;
                chunk_target = unit_width;
            }
        }
    }
    Err(missing())
}

pub(super) fn charge(current: &mut usize, count: usize, limit: usize) -> Result<(), ScriptError> {
    *current = current.saturating_add(count);
    if *current > limit {
        Err(ScriptError::AccessLimit { limit })
    } else {
        Ok(())
    }
}

pub(super) fn append_output(
    output: &mut String,
    line: &str,
    limit: usize,
) -> Result<(), ScriptError> {
    let separator = usize::from(!output.is_empty());
    if output
        .len()
        .saturating_add(separator)
        .saturating_add(line.len())
        > limit
    {
        return Err(ScriptError::OutputLimit { limit });
    }
    if !output.is_empty() {
        output.push('\n');
    }
    output.push_str(line);
    Ok(())
}

pub(super) fn apply_overlay(overlay: &BTreeMap<u64, u8>, offset: u64, bytes: &mut [u8]) {
    for (position, byte) in bytes.iter_mut().enumerate() {
        if let Some(value) = overlay.get(&(offset + position as u64)) {
            *byte = *value;
        }
    }
}

pub(super) fn coalesce_overlay(overlay: BTreeMap<u64, u8>) -> Vec<(u64, Vec<u8>)> {
    let mut edits: Vec<(u64, Vec<u8>)> = Vec::new();
    for (offset, byte) in overlay {
        if let Some((start, bytes)) = edits.last_mut()
            && *start + bytes.len() as u64 == offset
        {
            bytes.push(byte);
        } else {
            edits.push((offset, vec![byte]));
        }
    }
    edits
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn escape_ascii(bytes: &[u8]) -> String {
    let mut output = String::new();
    for &byte in bytes {
        match byte {
            b'\n' => output.push_str("\\n"),
            b'\r' => output.push_str("\\r"),
            b'\t' => output.push_str("\\t"),
            b'\\' => output.push_str("\\\\"),
            0x20..=0x7E => output.push(byte as char),
            _ => output.push_str(&format!("\\x{byte:02X}")),
        }
    }
    output
}

pub(super) use crate::text_codec::escape_text;

pub(super) fn escape_utf8(bytes: &[u8]) -> String {
    let mut output = String::new();
    let mut offset = 0;
    while offset < bytes.len() {
        match std::str::from_utf8(&bytes[offset..]) {
            Ok(text) => {
                output.push_str(&escape_text(text));
                break;
            }
            Err(error) => {
                let valid = error.valid_up_to();
                if valid > 0 {
                    output.push_str(&escape_text(
                        std::str::from_utf8(&bytes[offset..offset + valid])
                            .expect("valid prefix reported by UTF-8 decoder"),
                    ));
                    offset += valid;
                    continue;
                }
                let invalid = error.error_len().unwrap_or(bytes.len() - offset);
                for byte in &bytes[offset..offset + invalid] {
                    output.push_str(&format!("\\x{byte:02X}"));
                }
                offset += invalid;
            }
        }
    }
    output
}
