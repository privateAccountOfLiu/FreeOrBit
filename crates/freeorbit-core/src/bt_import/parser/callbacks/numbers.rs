//! Parse bounded numeric format specifications, not C expressions or varargs.
use super::*;
use crate::{NumberTextFormat as F, NumberTextSpec};
use std::{iter::Peekable, str::Chars};

pub(super) struct Format {
    pub code: char,
    options: NumberTextSpec,
    simple: bool,
}

impl Format {
    pub(super) fn expression_part(&self, expression: String) -> TemplateTextPart {
        TemplateTextPart::Number {
            field: "raw".into(),
            members: Vec::new(),
            expr: Some(expression),
            options: self.options.clone(),
        }
    }
    pub(super) fn parse(
        chars: &mut Peekable<Chars<'_>>,
        at: Location,
    ) -> Result<Self, BtImportError> {
        let zero_pad = chars.next_if_eq(&'0').is_some();
        let width = digits(chars, 64, at)?.unwrap_or(0);
        let precision = if chars.next_if_eq(&'.').is_some() {
            Some(
                digits(chars, 16, at)?
                    .ok_or_else(|| at.error("callback precision requires digits"))?,
            )
        } else {
            None
        };
        let length = chars.next_if(|ch| matches!(ch, 'l' | 'L'));
        let code = chars
            .next()
            .ok_or_else(|| at.error("unterminated callback format code"))?;
        if length.is_some_and(|length| match length {
            'l' => code != 'f',
            'L' => !matches!(code, 'd' | 'i' | 'u' | 'x' | 'X'),
            _ => unreachable!(),
        }) {
            return Err(at.error("unsupported callback format length modifier"));
        }
        if code == 's' && (zero_pad || width != 0 || precision.is_some() || length.is_some()) {
            return Err(at.error("callback string width and precision are not imported"));
        }
        let format = match code {
            'd' | 'i' => F::SignedDecimal,
            'u' | 's' => F::UnsignedDecimal,
            'x' => F::HexLower,
            'X' => F::HexUpper,
            'f' => F::FixedFloat,
            _ => return Err(at.error("unsupported callback format code")),
        };
        let options = NumberTextSpec {
            format,
            width,
            precision,
            zero_pad,
            integer_bits: if length == Some('L') || code == 'f' {
                64
            } else {
                32
            },
        };
        options.validate().map_err(|message| at.error(message))?;
        Ok(Self {
            code,
            options,
            simple: width == 0 && !zero_pad && precision.is_none() && length.is_none(),
        })
    }

    pub(super) fn part(&self, field: String, members: Vec<String>) -> TemplateTextPart {
        match (self.simple, self.code) {
            (true, 'd' | 'i') => TemplateTextPart::SignedDecimal { field, members },
            (true, 'u') => TemplateTextPart::UnsignedDecimal { field, members },
            _ => TemplateTextPart::Number {
                field,
                members,
                expr: None,
                options: self.options.clone(),
            },
        }
    }
}

fn digits(
    chars: &mut Peekable<Chars<'_>>,
    maximum: u8,
    at: Location,
) -> Result<Option<u8>, BtImportError> {
    let mut value = None;
    while let Some(ch) = chars.next_if(char::is_ascii_digit) {
        let next = value
            .unwrap_or(0_u8)
            .checked_mul(10)
            .and_then(|n| n.checked_add(ch as u8 - b'0'));
        value = Some(next.filter(|value| *value <= maximum).ok_or_else(|| {
            at.error(format!("callback format width/precision exceeds {maximum}"))
        })?);
    }
    Ok(value)
}
