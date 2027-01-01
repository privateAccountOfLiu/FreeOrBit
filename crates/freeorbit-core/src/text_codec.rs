/// Escapes control characters for a single-line, lossless text editor.
pub(crate) fn escape_text(text: &str) -> String {
    let mut output = String::new();
    for character in text.chars() {
        match character {
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\\' => output.push_str("\\\\"),
            character if character.is_control() => {
                output.push_str(&format!("\\u{{{:04X}}}", character as u32));
            }
            character => output.push(character),
        }
    }
    output
}

/// Inverse of `escape_text`; also accepts `\0` and escaped quotes for entry.
pub(crate) fn unescape_text(input: &str) -> Result<String, String> {
    let mut chars = input.chars();
    let mut output = String::new();
    while let Some(character) = chars.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }
        let escaped = chars
            .next()
            .ok_or_else(|| "unterminated text escape".to_owned())?;
        match escaped {
            'n' => output.push('\n'),
            'r' => output.push('\r'),
            't' => output.push('\t'),
            '0' => output.push('\0'),
            '\\' => output.push('\\'),
            '"' => output.push('"'),
            'u' => {
                if chars.next() != Some('{') {
                    return Err("Unicode escape must use \\u{HEX}".to_owned());
                }
                let mut digits = String::new();
                loop {
                    match chars.next() {
                        Some('}') if !digits.is_empty() => break,
                        Some(digit) if digit.is_ascii_hexdigit() && digits.len() < 6 => {
                            digits.push(digit);
                        }
                        _ => return Err("invalid Unicode escape".to_owned()),
                    }
                }
                let codepoint = u32::from_str_radix(&digits, 16)
                    .map_err(|_| "invalid Unicode escape".to_owned())?;
                let decoded = char::from_u32(codepoint)
                    .ok_or_else(|| "Unicode escape is not a scalar value".to_owned())?;
                output.push(decoded);
            }
            other => return Err(format!("unsupported text escape \\{other}")),
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::{escape_text, unescape_text};

    #[test]
    fn escaped_text_round_trips_controls_unicode_and_backslashes() {
        let original = "猫\n\\\0😀\t";
        assert_eq!(unescape_text(&escape_text(original)).unwrap(), original);
        assert_eq!(unescape_text(r"A\u{1F600}\0").unwrap(), "A😀\0");
    }

    #[test]
    fn malformed_escapes_are_rejected() {
        for input in [r"\", r"\q", r"\u1234", r"\u{}", r"\u{D800}"] {
            assert!(unescape_text(input).is_err(), "{input}");
        }
    }
}
