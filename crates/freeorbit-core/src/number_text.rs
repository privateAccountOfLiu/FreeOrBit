//! Bounded numeric text shared by template presentation and pure scripts.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumberTextFormat {
    SignedDecimal,
    UnsignedDecimal,
    HexLower,
    HexUpper,
    FixedFloat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NumberTextSpec {
    pub format: NumberTextFormat,
    #[serde(default)]
    pub width: u8,
    #[serde(default)]
    pub precision: Option<u8>,
    #[serde(default)]
    pub zero_pad: bool,
    #[serde(default = "default_integer_bits")]
    pub integer_bits: u8,
}

const fn default_integer_bits() -> u8 {
    64
}

pub(crate) enum NumberTextValue {
    Integer(i128),
    Float(f64),
}

impl NumberTextSpec {
    pub fn validate(&self) -> Result<usize, String> {
        if self.width > 64 || !matches!(self.integer_bits, 32 | 64) {
            return Err("number text requires width 0..64 and integer_bits 32 or 64".into());
        }
        let maximum = if self.format == NumberTextFormat::FixedFloat {
            if self.precision.is_some_and(|precision| precision > 16) || self.integer_bits != 64 {
                return Err("fixed float text requires precision 0..16 and integer_bits 64".into());
            }
            // A finite f64 needs at most 309 whole digits, sign, dot, and
            // sixteen fractional digits. No exponent or locale expansion.
            327
        } else {
            if self.precision.is_some() {
                return Err("integer number text does not support precision".into());
            }
            20
        };
        Ok(maximum.max(usize::from(self.width)))
    }

    pub(crate) fn render(&self, value: NumberTextValue) -> Result<String, String> {
        self.validate()?;
        let text = match (self.format, value) {
            (NumberTextFormat::FixedFloat, NumberTextValue::Float(value)) if value.is_finite() => {
                let precision = usize::from(self.precision.unwrap_or(6));
                format!("{value:.precision$}")
            }
            (NumberTextFormat::SignedDecimal, NumberTextValue::Integer(value)) => {
                let value = if self.integer_bits == 32 {
                    i64::from(
                        i32::try_from(value).map_err(|_| "number text integer is outside i32")?,
                    )
                } else {
                    i64::try_from(value).map_err(|_| "number text integer is outside i64")?
                };
                value.to_string()
            }
            (format, NumberTextValue::Integer(value)) if format != NumberTextFormat::FixedFloat => {
                let value = if self.integer_bits == 32 {
                    u64::from(
                        u32::try_from(value).map_err(|_| "number text integer is outside u32")?,
                    )
                } else {
                    u64::try_from(value).map_err(|_| "number text integer is outside u64")?
                };
                match format {
                    NumberTextFormat::UnsignedDecimal => value.to_string(),
                    NumberTextFormat::HexLower => format!("{value:x}"),
                    NumberTextFormat::HexUpper => format!("{value:X}"),
                    _ => unreachable!(),
                }
            }
            _ => return Err("number text requires a finite float or a matching integer".into()),
        };
        let padding = usize::from(self.width).saturating_sub(text.len());
        if padding == 0 {
            return Ok(text);
        }
        if self.zero_pad {
            if let Some(magnitude) = text.strip_prefix('-') {
                return Ok(format!("-{}{magnitude}", "0".repeat(padding)));
            }
            Ok(format!("{}{text}", "0".repeat(padding)))
        } else {
            Ok(format!("{}{text}", " ".repeat(padding)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formats_exact_integers_signs_floats_and_bounded_widths() {
        let mut spec = NumberTextSpec {
            format: NumberTextFormat::HexUpper,
            width: 4,
            precision: None,
            zero_pad: true,
            integer_bits: 64,
        };
        assert_eq!(spec.render(NumberTextValue::Integer(42)).unwrap(), "002A");
        assert_eq!(
            spec.render(NumberTextValue::Integer(u64::MAX.into()))
                .unwrap(),
            "FFFFFFFFFFFFFFFF"
        );
        spec.format = NumberTextFormat::SignedDecimal;
        assert_eq!(spec.render(NumberTextValue::Integer(-42)).unwrap(), "-042");
        spec.format = NumberTextFormat::FixedFloat;
        spec.integer_bits = 64;
        spec.width = 7;
        spec.zero_pad = false;
        spec.precision = Some(2);
        assert_eq!(
            spec.render(NumberTextValue::Float(-1.25)).unwrap(),
            "  -1.25"
        );
        assert!(
            spec.render(NumberTextValue::Float(f64::MAX)).unwrap().len()
                <= spec.validate().unwrap()
        );
        assert!(spec.render(NumberTextValue::Float(f64::NAN)).is_err());
        spec.width = 65;
        assert!(spec.render(NumberTextValue::Float(0.0)).is_err());
    }
}
