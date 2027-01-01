//! Typed expressions over owned values and optional immutable parser position.
//! No byte reads, host callbacks or mutation.
use super::{ScriptValue, value::MAX_SCRIPT_VALUE_BYTES};
use crate::expression::{self, Semantics};
use std::collections::BTreeMap;

pub const MAX_SCRIPT_VALUE_EXPRESSION_WORK: usize = 1024 * 1024;
pub(super) fn validate_syntax(source: &str) -> Result<(), String> {
    expression::validate(
        source,
        &Values {
            variables: &BTreeMap::new(),
            types: &crate::NamedScalarRegistry::default(),
            namespace: "",
            position: None,
            work: 0,
        },
    )
}
pub(super) fn evaluate_with_types(
    source: &str,
    variables: &BTreeMap<String, ScriptValue>,
    types: &crate::NamedScalarRegistry,
    namespace: &str,
    position: Option<super::position::Position>,
) -> Result<ScriptValue, String> {
    expression::evaluate(
        source,
        Values {
            variables,
            types,
            namespace,
            position,
            work: 0,
        },
    )
}
struct Values<'a> {
    variables: &'a BTreeMap<String, ScriptValue>,
    types: &'a crate::NamedScalarRegistry,
    namespace: &'a str,
    position: Option<super::position::Position>,
    work: usize,
}
impl Values<'_> {
    fn bounded(&mut self, value: ScriptValue) -> Result<ScriptValue, String> {
        value.validate()?;
        let bytes = value.retained_bytes();
        if bytes > MAX_SCRIPT_VALUE_BYTES {
            return Err("expression value exceeds 64 KiB".into());
        }
        self.work = self
            .work
            .checked_add(bytes)
            .filter(|work| *work <= MAX_SCRIPT_VALUE_EXPRESSION_WORK)
            .ok_or("expression value work exceeds 1 MiB")?;
        Ok(value)
    }
}
impl Semantics for Values<'_> {
    type Value = ScriptValue;
    fn truthy(&mut self, value: &ScriptValue) -> Result<bool, String> {
        value.truthy()
    }
    fn literal(&mut self, source: &str) -> Result<ScriptValue, String> {
        let value = if source.starts_with('"') {
            ScriptValue::Text {
                value: super::parsing::parse_text_argument(source, 0).map_err(
                    |error| match error {
                        super::ScriptError::Syntax { message, .. } => message,
                        other => other.to_string(),
                    },
                )?,
            }
        } else if !source.starts_with("0x")
            && !source.starts_with("0X")
            && source.contains(['.', 'e', 'E'])
        {
            let value = source.parse::<f64>().map_err(|_| "invalid float literal")?;
            if !value.is_finite() {
                return Err("float literal is not finite".into());
            }
            ScriptValue::float(value)
        } else {
            let (digits, radix) = crate::expression::integer_literal(source)?;
            u64::from_str_radix(&digits, radix)
                .map(ScriptValue::from)
                .map_err(|_| "invalid unsigned integer")?
        };
        self.bounded(value)
    }
    fn variable(&mut self, name: &str) -> Result<ScriptValue, String> {
        let value = if let Some(value) = self.variables.get(name) {
            value.validate()?;
            value.clone()
        } else if let Some((dtype, number)) =
            name.split_once('.').and_then(|(type_name, member)| {
                let type_name = self.types.scoped_name(self.namespace, type_name).ok()?;
                self.types.constant(&format!("{type_name}.{member}"))
            })
        {
            ScriptValue::scalar(dtype, number.to_string())?
        } else if let Some((base, member)) = name.split_once('.') {
            let value = self
                .variables
                .get(base)
                .ok_or_else(|| format!("undefined variable {base:?}"))?;
            value.validate()?;
            let ScriptValue::Record { fields } = value else {
                return Err("member access requires a record".into());
            };
            fields
                .get(member)
                .ok_or_else(|| format!("record has no field {member:?}"))?
                .clone()
        } else {
            return Err(format!("undefined variable or enum member {name:?}"));
        };
        self.bounded(value)
    }
    fn unary(&mut self, operator: &str, value: ScriptValue) -> Result<ScriptValue, String> {
        let result = match operator {
            "!" => ScriptValue::from(u64::from(!self.truthy(&value)?)),
            "+" => {
                if !matches!(
                    value,
                    ScriptValue::Unsigned { .. }
                        | ScriptValue::Signed { .. }
                        | ScriptValue::Float { .. }
                ) {
                    return Err("unary + requires a number".into());
                }
                value
            }
            "-" => match value {
                ScriptValue::Float { .. } => ScriptValue::float(-value.number()?),
                _ => ScriptValue::Signed {
                    value: i64::try_from(-value.integer()?)
                        .map_err(|_| "signed negation overflow")?,
                },
            },
            "~" => match value {
                ScriptValue::Unsigned { value } => (!value).into(),
                ScriptValue::Signed { value } => ScriptValue::Signed { value: !value },
                _ => return Err("bitwise complement requires integer".into()),
            },
            _ => unreachable!("parser only emits supported unary operators"),
        };
        self.bounded(result)
    }
    fn binary(
        &mut self,
        operator: &str,
        left: ScriptValue,
        right: ScriptValue,
    ) -> Result<ScriptValue, String> {
        if let Some(op) = crate::ComparisonOp::from_operator(operator) {
            return Ok(ScriptValue::from(u64::from(left.compare(&right, op)?)));
        }
        let result = if operator == "+"
            && matches!(
                (&left, &right),
                (ScriptValue::Array { .. }, ScriptValue::Array { .. })
            ) {
            let (ScriptValue::Array { mut values }, ScriptValue::Array { values: rhs }) =
                (left, right)
            else {
                unreachable!();
            };
            if values.len().saturating_add(rhs.len()) > super::MAX_SCRIPT_COMPOSITE_ITEMS {
                return Err("concatenated array exceeds 1024 items".into());
            }
            values.extend(rhs);
            ScriptValue::Array { values }
        } else if operator == "+"
            && matches!(
                (&left, &right),
                (ScriptValue::Text { .. }, ScriptValue::Text { .. })
                    | (ScriptValue::Bytes { .. }, ScriptValue::Bytes { .. })
            )
        {
            if left
                .retained_bytes()
                .checked_add(right.retained_bytes())
                .is_none_or(|bytes| bytes > MAX_SCRIPT_VALUE_BYTES)
            {
                return Err("concatenated value exceeds 64 KiB".into());
            }
            match (left, right) {
                (ScriptValue::Text { mut value }, ScriptValue::Text { value: rhs }) => {
                    value.push_str(&rhs);
                    ScriptValue::Text { value }
                }
                (ScriptValue::Bytes { mut value }, ScriptValue::Bytes { value: rhs }) => {
                    value.extend(rhs);
                    ScriptValue::Bytes { value }
                }
                _ => unreachable!(),
            }
        } else if matches!(left, ScriptValue::Float { .. })
            || matches!(right, ScriptValue::Float { .. })
        {
            let a = left.number()?;
            let b = right.number()?;
            let value = match operator {
                "+" => a + b,
                "-" => a - b,
                "*" => a * b,
                "/" => a / b,
                "%" => a % b,
                _ => return Err("bitwise operations require integers".into()),
            };
            if !value.is_finite() {
                return Err("floating-point overflow or zero divisor".into());
            }
            ScriptValue::float(value)
        } else if let (ScriptValue::Unsigned { value: a }, ScriptValue::Unsigned { value: b }) =
            (&left, &right)
        {
            let value = match operator {
                "+" => a.checked_add(*b),
                "-" => a.checked_sub(*b),
                "*" => a.checked_mul(*b),
                "/" => a.checked_div(*b),
                "%" => a.checked_rem(*b),
                "&" => Some(a & b),
                "|" => Some(a | b),
                "^" => Some(a ^ b),
                "<<" if *b < 64 => u64::try_from(u128::from(*a) << b).ok(),
                ">>" if *b < 64 => Some(a >> b),
                _ => None,
            }
            .ok_or("integer overflow, underflow, zero divisor or shift outside 0..63")?;
            value.into()
        } else {
            let a = left.integer()?;
            let b = right.integer()?;
            let value = match operator {
                "+" => a.checked_add(b),
                "-" => a.checked_sub(b),
                "*" => a.checked_mul(b),
                "/" => a.checked_div(b),
                "%" => a.checked_rem(b),
                "&" => Some(a & b),
                "|" => Some(a | b),
                "^" => Some(a ^ b),
                "<<" if (0..64).contains(&b) => a.checked_shl(b as u32),
                ">>" if (0..64).contains(&b) => Some(a >> b),
                _ => None,
            }
            .and_then(|value| i64::try_from(value).ok())
            .ok_or("signed overflow, zero divisor or shift outside 0..63")?;
            ScriptValue::Signed { value }
        };
        self.bounded(result)
    }
    fn call(&mut self, name: &str, args: Vec<ScriptValue>) -> Result<ScriptValue, String> {
        if crate::integer_expr::builtins::arity(name).is_some() {
            let values = args
                .iter()
                .map(ScriptValue::integer)
                .collect::<Result<Vec<_>, _>>()?;
            let result = crate::integer_expr::builtins::call(name, &values, false)?;
            let value = if args
                .iter()
                .all(|arg| matches!(arg, ScriptValue::Unsigned { .. }))
            {
                ScriptValue::from(u64::try_from(result).map_err(|_| "unsigned integer overflow")?)
            } else {
                ScriptValue::Signed {
                    value: i64::try_from(result).map_err(|_| "signed integer overflow")?,
                }
            };
            return self.bounded(value);
        }
        if super::position::is_query(name) {
            if !args.is_empty() {
                return Err(format!("{name} expects no arguments"));
            }
            let position = self
                .position
                .ok_or("parser position is unavailable in a value-only expression")?;
            return self.bounded(position.query(name).into());
        }
        if name == "offsetof" {
            let [
                ScriptValue::Text { value: type_name },
                ScriptValue::Text { value: member },
            ] = args.as_slice()
            else {
                return Err("offsetof expects text type and direct member names".into());
            };
            let type_name = self
                .types
                .scoped_name(self.namespace, type_name)
                .map_err(|error| error.to_string())?;
            self.work = self
                .work
                .checked_add(
                    self.types
                        .member_query_work(&type_name)
                        .map_err(|e| e.to_string())?,
                )
                .filter(|work| *work <= MAX_SCRIPT_VALUE_EXPRESSION_WORK)
                .ok_or("expression value work exceeds 1 MiB")?;
            return self.bounded(
                self.types
                    .member_layout(&type_name, member)
                    .map_err(|e| e.to_string())?
                    .offset
                    .into(),
            );
        }
        if name == "flag_info" {
            let [ScriptValue::Text { value: type_name }, value] = args.as_slice() else {
                return Err("flag_info expects a text type name and an unsigned mask".into());
            };
            let type_name = self
                .types
                .scoped_name(self.namespace, type_name)
                .map_err(|error| error.to_string())?;
            self.work = self
                .work
                .checked_add(
                    self.types
                        .flag_work(&type_name)
                        .map_err(|e| e.to_string())?,
                )
                .filter(|work| *work <= MAX_SCRIPT_VALUE_EXPRESSION_WORK)
                .ok_or("expression value work exceeds 1 MiB")?;
            let info = self
                .types
                .flag_info(&type_name, value.unsigned()?)
                .map_err(|e| e.to_string())?;
            return self.bounded(ScriptValue::Record {
                fields: BTreeMap::from([
                    ("value".into(), info.value.into()),
                    (
                        "members".into(),
                        ScriptValue::Array {
                            values: info
                                .members
                                .into_iter()
                                .map(|value| ScriptValue::Text { value })
                                .collect(),
                        },
                    ),
                    ("unknown_bits".into(), info.unknown_bits.into()),
                    ("unlabeled_bits".into(), info.unlabeled_bits.into()),
                ]),
            });
        }
        if name == "sizeof" {
            let [ScriptValue::Text { value: name }] = args.as_slice() else {
                return Err("sizeof expects one text type name".into());
            };
            let name = self
                .types
                .scoped_name(self.namespace, name)
                .map_err(|error| error.to_string())?;
            return self.bounded(
                self.types
                    .byte_size(&name)
                    .map_err(|e| e.to_string())?
                    .into(),
            );
        }
        if super::composite::is_builtin(name) {
            return self
                .bounded(super::composite::call(name, args).expect("known composite builtin")?);
        }
        self.bounded(builtin(name, &args)?)
    }
    fn maximum_call_arguments(&self, name: &str) -> usize {
        match name {
            "array" => super::MAX_SCRIPT_COMPOSITE_ITEMS,
            "record" => super::MAX_SCRIPT_COMPOSITE_ITEMS * 2,
            _ => 8,
        }
    }
    fn array(&mut self, values: Vec<ScriptValue>) -> Result<ScriptValue, String> {
        self.bounded(ScriptValue::Array { values })
    }
    fn record(&mut self, fields: Vec<(String, ScriptValue)>) -> Result<ScriptValue, String> {
        self.bounded(super::composite::record(fields)?)
    }
    fn key(&mut self, source: &str) -> Result<String, String> {
        let ScriptValue::Text { value } = self.literal(source)? else {
            unreachable!();
        };
        super::composite::valid_key(&value)?;
        Ok(value)
    }
    fn index(&mut self, value: ScriptValue, key: ScriptValue) -> Result<ScriptValue, String> {
        self.bounded(super::composite::index(value, key)?)
    }
    fn member(&mut self, value: ScriptValue, name: &str) -> Result<ScriptValue, String> {
        if !matches!(value, ScriptValue::Record { .. }) {
            return Err("member access requires a record".into());
        }
        self.index(value, ScriptValue::Text { value: name.into() })
    }
}

fn builtin(name: &str, args: &[ScriptValue]) -> Result<ScriptValue, String> {
    let expected = if matches!(name, "substr" | "slice") {
        3
    } else if matches!(name, "at" | "number_text") {
        2
    } else {
        1
    };
    if args.len() != expected {
        return Err(format!("{name} expects {expected} arguments"));
    }
    let first = &args[0];
    Ok(match name {
        "number_text" => super::number_text::format(first, &args[1])?,
        "len" => match first {
            ScriptValue::Text { value } => (value.len() as u64).into(),
            ScriptValue::Bytes { value } => (value.len() as u64).into(),
            ScriptValue::Array { values } => (values.len() as u64).into(),
            ScriptValue::Record { fields } => (fields.len() as u64).into(),
            _ => return Err("len requires text, bytes, an array or record".into()),
        },
        "chars" => match first {
            ScriptValue::Text { value } => (value.chars().count() as u64).into(),
            _ => return Err("chars requires text".into()),
        },
        "u64" => {
            let value = match first {
                ScriptValue::Text { value } => {
                    let (digits, radix) = crate::expression::integer_literal(value)?;
                    u64::from_str_radix(&digits, radix).map_err(|_| "invalid u64 text")?
                }
                ScriptValue::Float { .. } => {
                    let n = first.number()?;
                    if n.fract() != 0.0 || !(0.0..18446744073709551616.0).contains(&n) {
                        return Err("f64 is not an integral u64 in range".into());
                    }
                    n as u64
                }
                _ => first.unsigned()?,
            };
            value.into()
        }
        "i64" => {
            let value = match first {
                ScriptValue::Text { value } => {
                    value.parse::<i64>().map_err(|_| "invalid i64 text")?
                }
                ScriptValue::Float { .. } => {
                    let n = first.number()?;
                    if n.fract() != 0.0
                        || !(-9223372036854775808.0..9223372036854775808.0).contains(&n)
                    {
                        return Err("f64 is not an integral i64 in range".into());
                    }
                    n as i64
                }
                _ => i64::try_from(first.integer()?).map_err(|_| "integer outside i64 range")?,
            };
            ScriptValue::Signed { value }
        }
        "f64" => {
            let value = if let ScriptValue::Text { value } = first {
                value.parse::<f64>().map_err(|_| "invalid f64 text")?
            } else {
                first.number()?
            };
            if !value.is_finite() {
                return Err("f64 conversion requires a finite value".into());
            }
            ScriptValue::float(value)
        }
        "text" => ScriptValue::Text {
            value: match first {
                ScriptValue::Unsigned { value } => value.to_string(),
                ScriptValue::Signed { value } => value.to_string(),
                ScriptValue::Float { value } | ScriptValue::Text { value } => value.clone(),
                ScriptValue::Bytes { value } => {
                    String::from_utf8(value.clone()).map_err(|_| "bytes are not valid UTF-8")?
                }
                ScriptValue::Array { .. } | ScriptValue::Record { .. } => {
                    return Err("use json to serialize composite values".into());
                }
            },
        },
        "bytes" => ScriptValue::Bytes {
            value: match first {
                ScriptValue::Text { value } => value.as_bytes().to_vec(),
                ScriptValue::Bytes { value } => value.clone(),
                ScriptValue::Array { values } => values
                    .iter()
                    .map(|v| {
                        u8::try_from(v.unsigned()?)
                            .map_err(|_| "array item is outside byte range".to_owned())
                    })
                    .collect::<Result<_, String>>()?,
                _ => return Err("bytes requires text or bytes".into()),
            },
        },
        "hex" => match first {
            ScriptValue::Bytes { value } => {
                if value.len() > MAX_SCRIPT_VALUE_BYTES / 2 {
                    return Err("hex value exceeds 64 KiB".into());
                }
                ScriptValue::Text {
                    value: super::operations::hex(value).replace(' ', ""),
                }
            }
            _ => return Err("hex requires bytes".into()),
        },
        "unhex" => match first {
            ScriptValue::Text { value } => {
                let compact: String = value
                    .chars()
                    .filter(|character| !character.is_ascii_whitespace())
                    .collect();
                if !compact.len().is_multiple_of(2)
                    || !compact.bytes().all(|byte| byte.is_ascii_hexdigit())
                {
                    return Err("unhex requires complete hexadecimal byte pairs".into());
                }
                ScriptValue::Bytes {
                    value: (0..compact.len())
                        .step_by(2)
                        .map(|index| {
                            u8::from_str_radix(&compact[index..index + 2], 16)
                                .expect("validated hex pairs")
                        })
                        .collect(),
                }
            }
            _ => return Err("unhex requires text".into()),
        },
        "substr" | "slice" => {
            let start =
                usize::try_from(args[1].unsigned()?).map_err(|_| "slice start too large")?;
            let count =
                usize::try_from(args[2].unsigned()?).map_err(|_| "slice length too large")?;
            let end = start.checked_add(count).ok_or("slice range overflow")?;
            match first {
                ScriptValue::Text { value } if name == "substr" => {
                    if end > value.chars().count() {
                        return Err("substring outside text".into());
                    }
                    ScriptValue::Text {
                        value: value.chars().skip(start).take(count).collect(),
                    }
                }
                ScriptValue::Bytes { value } if name == "slice" => ScriptValue::Bytes {
                    value: value.get(start..end).ok_or("slice outside bytes")?.to_vec(),
                },
                ScriptValue::Array { values } if name == "slice" => ScriptValue::Array {
                    values: values
                        .get(start..end)
                        .ok_or("slice outside array")?
                        .to_vec(),
                },
                _ => return Err("substr requires text; slice requires bytes or an array".into()),
            }
        }
        "at" => super::composite::index(first.clone(), args[1].clone())?,
        _ => return Err(format!("unknown pure built-in {name:?}")),
    })
}
