//! Transport-safe values. Floats use canonical decimal text so NaN/infinity
//! observations never become JSON null or lose their type.
use super::{ScriptError, ScriptResultValue};
use crate::{ComparisonOp, ScalarType};
use serde::{Deserialize, Serialize};

pub const MAX_SCRIPT_VALUE_BYTES: usize = 64 * 1024;
pub const MAX_SCRIPT_VARIABLES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ScriptValue {
    Unsigned {
        value: u64,
    },
    Signed {
        value: i64,
    },
    Float {
        value: String,
    },
    Text {
        value: String,
    },
    Bytes {
        value: Vec<u8>,
    },
    Array {
        values: Vec<ScriptValue>,
    },
    Record {
        #[serde(deserialize_with = "super::composite::deserialize_fields")]
        fields: std::collections::BTreeMap<String, ScriptValue>,
    },
}
impl From<u64> for ScriptValue {
    fn from(value: u64) -> Self {
        Self::Unsigned { value }
    }
}
impl ScriptValue {
    pub(super) fn truthy(&self) -> Result<bool, String> {
        match self {
            Self::Unsigned { value } => Ok(*value != 0),
            Self::Signed { value } => Ok(*value != 0),
            Self::Float { .. } => Ok(self.number()? != 0.0),
            _ => Err("logical condition requires a numeric scalar".into()),
        }
    }
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Unsigned { .. } => "u64",
            Self::Signed { .. } => "i64",
            Self::Float { .. } => "f64",
            Self::Text { .. } => "text",
            Self::Bytes { .. } => "bytes",
            Self::Array { .. } => "array",
            Self::Record { .. } => "record",
        }
    }
    /// Escaped and bounded display suitable for narrow UI and debug watches.
    pub fn preview(&self, max_chars: usize) -> String {
        match self {
            Self::Array { .. } | Self::Record { .. } => super::composite::preview(self, max_chars),
            Self::Unsigned { value } => format!("{value} (0x{value:X})"),
            Self::Signed { value } => value.to_string(),
            Self::Float { value } => value.chars().take(max_chars).collect(),
            Self::Text { value } => {
                let short: String = value.chars().take(max_chars).collect();
                format!(
                    "{}{}",
                    serde_json::to_string(&short).expect("text serializes"),
                    if short.len() < value.len() { "…" } else { "" }
                )
            }
            Self::Bytes { value } => {
                let short = super::operations::hex(&value[..value.len().min(max_chars / 3)]);
                format!(
                    "[{short}{}] ({} bytes)",
                    if value.len() > max_chars / 3 {
                        " …"
                    } else {
                        ""
                    },
                    value.len()
                )
            }
        }
    }
    pub(super) fn retained_bytes(&self) -> usize {
        match self {
            Self::Array { .. } | Self::Record { .. } => {
                super::composite::metrics(self).unwrap_or(MAX_SCRIPT_VALUE_BYTES + 1)
            }
            Self::Text { value } | Self::Float { value } => value.len(),
            Self::Bytes { value } => value.len(),
            _ => 8,
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        super::composite::metrics(self).map(|_| ())
    }
    pub(super) fn unsigned(&self) -> Result<u64, String> {
        match self {
            Self::Unsigned { value } => Ok(*value),
            Self::Signed { value } => {
                u64::try_from(*value).map_err(|_| "expected non-negative integer".into())
            }
            _ => Err("expected integer; use an explicit checked conversion".into()),
        }
    }
    pub(super) fn integer(&self) -> Result<i128, String> {
        match self {
            Self::Unsigned { value } => Ok(i128::from(*value)),
            Self::Signed { value } => Ok(i128::from(*value)),
            _ => Err("expected integer".into()),
        }
    }
    pub(super) fn float(value: f64) -> Self {
        Self::Float {
            value: value.to_string(),
        }
    }
    pub(super) fn number(&self) -> Result<f64, String> {
        let value = match self {
            Self::Float { value } => value
                .parse::<f64>()
                .map_err(|_| "invalid floating-point value")?,
            Self::Unsigned { .. } | Self::Signed { .. } => {
                let integer = self.integer()?;
                let floating = integer as f64;
                if floating as i128 != integer {
                    return Err(
                        "integer cannot be converted to f64 without losing precision".into(),
                    );
                }
                floating
            }
            _ => return Err("expected numeric value".into()),
        };
        if !value.is_finite() {
            return Err("non-finite floating-point value is observation-only".into());
        }
        Ok(value)
    }
    pub(super) fn scalar(dtype: ScalarType, value: String) -> Result<Self, String> {
        let name = dtype.name();
        if name.starts_with('u') {
            value
                .parse()
                .map(|value| Self::Unsigned { value })
                .map_err(|_| "invalid unsigned scalar".into())
        } else if name.starts_with('i') {
            value
                .parse()
                .map(|value| Self::Signed { value })
                .map_err(|_| "invalid signed scalar".into())
        } else if name.starts_with("f32") {
            value
                .parse::<f32>()
                .map(|value| Self::float(f64::from(value)))
                .map_err(|_| "invalid floating-point scalar".into())
        } else {
            value
                .parse::<f64>()
                .map(Self::float)
                .map_err(|_| "invalid floating-point scalar".into())
        }
    }
    pub(super) fn publication(value: &ScriptResultValue) -> Result<Self, String> {
        Ok(match value {
            ScriptResultValue::Unsigned { value } => (*value).into(),
            ScriptResultValue::Scalar { dtype, value }
            | ScriptResultValue::NamedScalar { dtype, value, .. } => {
                Self::scalar(*dtype, value.clone())?
            }
            ScriptResultValue::Text { value } => Self::Text {
                value: value.clone(),
            },
            ScriptResultValue::Bytes { hex } => {
                if hex.len() % 2 != 0 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                    return Err("invalid published bytes".into());
                }
                Self::Bytes {
                    value: (0..hex.len())
                        .step_by(2)
                        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16))
                        .collect::<Result<_, _>>()
                        .map_err(|_| "invalid published bytes")?,
                }
            }
            ScriptResultValue::Value { value } => value.clone(),
        })
    }
    pub(super) fn compare(&self, rhs: &Self, comparison: ComparisonOp) -> Result<bool, String> {
        if matches!(self, Self::Array { .. } | Self::Record { .. })
            || matches!(rhs, Self::Array { .. } | Self::Record { .. })
        {
            if !matches!(comparison, ComparisonOp::Eq | ComparisonOp::Ne) {
                return Err("composite values support equality comparisons only".into());
            }
            let equal = super::composite::equal(self, rhs)?;
            return Ok(if comparison == ComparisonOp::Eq {
                equal
            } else {
                !equal
            });
        }
        use std::cmp::Ordering;
        let order = match (self, rhs) {
            (Self::Text { value: left }, Self::Text { value: right }) => left.cmp(right),
            (Self::Bytes { value: left }, Self::Bytes { value: right }) => left.cmp(right),
            (
                Self::Unsigned { .. } | Self::Signed { .. },
                Self::Unsigned { .. } | Self::Signed { .. },
            ) => self.integer()?.cmp(&rhs.integer()?),
            (
                Self::Unsigned { .. } | Self::Signed { .. } | Self::Float { .. },
                Self::Unsigned { .. } | Self::Signed { .. } | Self::Float { .. },
            ) => self
                .number()?
                .partial_cmp(&rhs.number()?)
                .expect("finite values have an ordering"),
            _ => return Err("comparison requires matching text/bytes or numeric values".into()),
        };
        Ok(match comparison {
            ComparisonOp::Eq => order == Ordering::Equal,
            ComparisonOp::Ne => order != Ordering::Equal,
            ComparisonOp::Lt => order == Ordering::Less,
            ComparisonOp::Le => order != Ordering::Greater,
            ComparisonOp::Gt => order == Ordering::Greater,
            ComparisonOp::Ge => order != Ordering::Less,
        })
    }
}
pub(super) fn value_error(line: usize, message: impl Into<String>) -> ScriptError {
    ScriptError::Syntax {
        line,
        message: message.into(),
    }
}
