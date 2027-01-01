use std::collections::BTreeMap;

use crate::integer_expr;

use super::ScriptError;
use super::{ScriptValue, value::value_error, variables::Variables};

pub(super) trait ValueResolver {
    fn evaluate(&self, source: &str) -> Result<ScriptValue, String>;
}
impl ValueResolver for BTreeMap<String, u64> {
    fn evaluate(&self, source: &str) -> Result<ScriptValue, String> {
        integer_expr::evaluate(source, self).map(ScriptValue::from)
    }
}
impl ValueResolver for Variables {
    fn evaluate(&self, source: &str) -> Result<ScriptValue, String> {
        super::value_expr::evaluate_with_types(
            source,
            self.values(),
            self.types(),
            self.namespace(),
            self.position(),
        )
    }
}
pub(super) fn value(
    source: &str,
    line: usize,
    variables: &impl ValueResolver,
) -> Result<ScriptValue, ScriptError> {
    variables.evaluate(source).map_err(|message| {
        value_error(
            line,
            format!("invalid value expression {source:?}: {message}"),
        )
    })
}

/// Whitespace separates arguments only outside quotes and matching groups.
pub(super) fn arguments(rest: &str, line: usize) -> Result<Vec<&str>, ScriptError> {
    let mut values = Vec::new();
    let mut start = None;
    let mut groups = Vec::new();
    let mut quoted = false;
    let mut escaped = false;
    for (index, character) in rest.char_indices() {
        if start.is_none() && !character.is_whitespace() {
            start = Some(index);
        }
        if quoted {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                quoted = false;
            }
        } else if character == '"' {
            quoted = true;
        } else if matches!(character, '(' | '[' | '{') {
            groups.push(character);
            if groups.len() > 64 {
                return Err(value_error(line, "argument nesting exceeds 64"));
            }
        } else if matches!(character, ')' | ']' | '}') {
            let expected = match character {
                ')' => '(',
                ']' => '[',
                _ => '{',
            };
            if groups.pop() != Some(expected) {
                return Err(value_error(line, "unmatched argument group"));
            }
        } else if character.is_whitespace()
            && groups.is_empty()
            && let Some(begin) = start.take()
        {
            values.push(&rest[begin..index]);
        }
    }
    if quoted || !groups.is_empty() {
        return Err(value_error(line, "unterminated quoted or grouped argument"));
    }
    if let Some(begin) = start {
        values.push(&rest[begin..]);
    }
    Ok(values)
}

pub(super) fn words(rest: &str, expected: usize, line: usize) -> Result<Vec<&str>, ScriptError> {
    let values = arguments(rest, line)?;
    if values.len() != expected {
        return Err(ScriptError::Syntax {
            line,
            message: format!("expected {expected} arguments, got {}", values.len()),
        });
    }
    Ok(values)
}

/// Fixed leading operands followed by one complete expression. Expressions can
/// contain ordinary whitespace; quoting/group validation still happens once.
pub(super) fn expression_arguments(
    rest: &str,
    leading: usize,
    line: usize,
) -> Result<(Vec<&str>, &str), ScriptError> {
    let values = arguments(rest, line)?;
    if values.len() <= leading {
        return Err(value_error(
            line,
            format!("expected {leading} leading arguments and an expression"),
        ));
    }
    let mut expression = rest.trim_start();
    for operand in &values[..leading] {
        expression = expression
            .strip_prefix(*operand)
            .expect("ordered argument slices")
            .trim_start();
    }
    Ok((values[..leading].to_vec(), expression))
}

pub(super) fn offset_and_hex(
    rest: &str,
    line: usize,
    variables: &impl ValueResolver,
) -> Result<(u64, Vec<u8>), ScriptError> {
    let Some((offset, bytes)) = rest.split_once(char::is_whitespace) else {
        return Err(ScriptError::Syntax {
            line,
            message: "expected an offset followed by hex bytes".to_owned(),
        });
    };
    let offset = number(offset, line, variables)?;
    let compact = bytes
        .split_whitespace()
        .map(|byte| byte.strip_prefix("0x").unwrap_or(byte))
        .collect::<String>();
    if compact.is_empty()
        || compact.len() % 2 != 0
        || !compact.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(ScriptError::Syntax {
            line,
            message: "hex data must contain complete byte pairs".to_owned(),
        });
    }
    let bytes = (0..compact.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&compact[index..index + 2], 16).expect("validated hex"))
        .collect();
    Ok((offset, bytes))
}

pub(super) fn offset_and_text(
    rest: &str,
    line: usize,
    variables: &impl ValueResolver,
) -> Result<(u64, String), ScriptError> {
    let Some((offset, text)) = rest.split_once(char::is_whitespace) else {
        return Err(ScriptError::Syntax {
            line,
            message: "expected an offset followed by text".to_owned(),
        });
    };
    let offset = number(offset, line, variables)?;
    parse_text_argument(text, line).map(|value| (offset, value))
}

pub(super) fn parse_text_argument(text: &str, line: usize) -> Result<String, ScriptError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ScriptError::Syntax {
            line,
            message: "text must not be empty".to_owned(),
        });
    }
    if let Some(quoted) = text.strip_prefix('"') {
        parse_quoted_text(quoted, line)
    } else {
        Ok(text.to_owned())
    }
}

fn parse_quoted_text(input: &str, line: usize) -> Result<String, ScriptError> {
    let mut chars = input.chars().peekable();
    let mut output = String::new();
    while let Some(character) = chars.next() {
        match character {
            '"' => {
                if chars.any(|trailing| !trailing.is_whitespace()) {
                    return Err(ScriptError::Syntax {
                        line,
                        message: "unexpected characters after closing quote".to_owned(),
                    });
                }
                return Ok(output);
            }
            '\\' => {
                let escaped = chars.next().ok_or_else(|| ScriptError::Syntax {
                    line,
                    message: "unterminated escape sequence".to_owned(),
                })?;
                let value = match escaped {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    '\\' => '\\',
                    '"' => '"',
                    'x' => {
                        let high = chars.next().and_then(|digit| digit.to_digit(16));
                        let low = chars.next().and_then(|digit| digit.to_digit(16));
                        let Some(value) = high.zip(low).map(|(high, low)| (high << 4) | low) else {
                            return Err(ScriptError::Syntax {
                                line,
                                message: "\\x escape requires two hexadecimal digits".to_owned(),
                            });
                        };
                        char::from_u32(value).expect("byte escape is a valid character")
                    }
                    other => {
                        return Err(ScriptError::Syntax {
                            line,
                            message: format!("unsupported escape \\{other}"),
                        });
                    }
                };
                output.push(value);
            }
            other => output.push(other),
        }
    }
    Err(ScriptError::Syntax {
        line,
        message: "unterminated quoted text".to_owned(),
    })
}

pub(super) fn number(
    value: &str,
    line: usize,
    variables: &impl ValueResolver,
) -> Result<u64, ScriptError> {
    variables
        .evaluate(value)
        .and_then(|value| value.unsigned())
        .map_err(|message| ScriptError::Syntax {
            line,
            message: format!("invalid non-negative integer {value:?}: {message}"),
        })
}

pub(super) fn signed_number(
    value: &str,
    line: usize,
    variables: &impl ValueResolver,
) -> Result<i128, ScriptError> {
    let (negative, digits) = match value.as_bytes().first() {
        Some(b'-') => (true, &value[1..]),
        Some(b'+') => (false, &value[1..]),
        _ => (false, value),
    };
    if digits.is_empty() || digits.starts_with(['+', '-']) {
        return Err(ScriptError::Syntax {
            line,
            message: format!("invalid signed integer {value:?}"),
        });
    }
    if let Ok(integer) = variables.evaluate(value).and_then(|value| value.integer()) {
        return Ok(integer);
    }
    if digits.starts_with('$') {
        let value = i128::from(number(digits, line, variables)?);
        return Ok(if negative { -value } else { value });
    }
    let parsed = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
        .map_or_else(
            || digits.parse::<i128>(),
            |hex| i128::from_str_radix(hex, 16),
        )
        .map_err(|_| ScriptError::Syntax {
            line,
            message: format!("invalid signed integer {value:?}"),
        })?;
    Ok(if negative { -parsed } else { parsed })
}

pub(super) fn move_cursor(
    cursor: u64,
    delta: i128,
    total: u64,
    line: usize,
) -> Result<u64, ScriptError> {
    let target = i128::from(cursor)
        .checked_add(delta)
        .ok_or(ScriptError::OutOfBounds { line })?;
    if target < 0 || target > i128::from(total) {
        return Err(ScriptError::OutOfBounds { line });
    }
    Ok(target as u64)
}
