//! Pure, owned composite values. No host callbacks or document authority.
use super::ScriptValue;
use super::value::MAX_SCRIPT_VALUE_BYTES;
use std::collections::BTreeMap;

pub const MAX_SCRIPT_VALUE_DEPTH: usize = 32;
pub const MAX_SCRIPT_COMPOSITE_ITEMS: usize = 1024;
pub const MAX_SCRIPT_VALUE_JSON_BYTES: usize = 512 * 1024;

pub fn load_script_value_json(json: &str) -> Result<ScriptValue, String> {
    if json.len() > MAX_SCRIPT_VALUE_JSON_BYTES {
        return Err("typed value JSON exceeds 512 KiB".into());
    }
    let value: ScriptValue = serde_json::from_str(json).map_err(|e| e.to_string())?;
    value.validate()?;
    Ok(value)
}

pub(super) fn metrics(value: &ScriptValue) -> Result<usize, String> {
    let mut stack = vec![(value, 1)];
    let mut bytes = 0_usize;
    let mut nodes = 0;
    while let Some((value, depth)) = stack.pop() {
        nodes += 1;
        if nodes > MAX_SCRIPT_COMPOSITE_ITEMS + 1 || depth > MAX_SCRIPT_VALUE_DEPTH {
            return Err("composite value exceeds 1024 items or 32 value levels".into());
        }
        let own = match value {
            ScriptValue::Array { values } => {
                if values.len() > MAX_SCRIPT_COMPOSITE_ITEMS {
                    return Err("array exceeds 1024 items".into());
                }
                stack.extend(values.iter().rev().map(|v| (v, depth + 1)));
                32 + values.len() * 48
            }
            ScriptValue::Record { fields } => {
                if fields.len() > MAX_SCRIPT_COMPOSITE_ITEMS {
                    return Err("record exceeds 1024 fields".into());
                }
                let mut own = 32;
                for (name, value) in fields {
                    valid_key(name)?;
                    own += 128 + name.len();
                    stack.push((value, depth + 1));
                }
                own
            }
            ScriptValue::Text { value } => value.len(),
            ScriptValue::Float { value } => {
                if value.len() > MAX_SCRIPT_VALUE_BYTES || value.parse::<f64>().is_err() {
                    return Err("invalid floating-point observation".into());
                }
                value.len()
            }
            ScriptValue::Bytes { value } => value.len(),
            _ => 8,
        };
        bytes = bytes
            .checked_add(own)
            .filter(|v| *v <= MAX_SCRIPT_VALUE_BYTES)
            .ok_or("value storage exceeds 64 KiB including composite metadata")?;
    }
    Ok(bytes)
}

pub(super) fn valid_key(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
        return Err(
            "record keys must be nonempty text of at most 128 UTF-8 bytes without controls".into(),
        );
    }
    Ok(())
}

pub(super) fn deserialize_fields<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, ScriptValue>, D::Error> {
    struct Fields;
    impl<'de> serde::de::Visitor<'de> for Fields {
        type Value = BTreeMap<String, ScriptValue>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("distinct record fields")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> Result<Self::Value, M::Error> {
            let mut fields = BTreeMap::new();
            while let Some(key) = map.next_key::<String>()? {
                valid_key(&key).map_err(serde::de::Error::custom)?;
                if fields.len() == MAX_SCRIPT_COMPOSITE_ITEMS || fields.contains_key(&key) {
                    return Err(serde::de::Error::custom(
                        "duplicate record field or more than 1024 fields",
                    ));
                }
                fields.insert(key, map.next_value()?);
            }
            Ok(fields)
        }
    }
    deserializer.deserialize_map(Fields)
}

pub(super) fn record(fields: Vec<(String, ScriptValue)>) -> Result<ScriptValue, String> {
    let mut result = BTreeMap::new();
    for (name, value) in fields {
        valid_key(&name)?;
        if result.insert(name.clone(), value).is_some() {
            return Err(format!("duplicate record key {name:?}"));
        }
    }
    let value = ScriptValue::Record { fields: result };
    value.validate()?;
    Ok(value)
}

pub(super) fn index(value: ScriptValue, key: ScriptValue) -> Result<ScriptValue, String> {
    Ok(match value {
        ScriptValue::Array { values } => values
            .into_iter()
            .nth(position(&key)?)
            .ok_or("index outside array")?,
        ScriptValue::Record { mut fields } => {
            let ScriptValue::Text { value: name } = key else {
                return Err("record index requires a text key".into());
            };
            fields
                .remove(&name)
                .ok_or_else(|| format!("record has no field {name:?}"))?
        }
        ScriptValue::Bytes { value } => {
            u64::from(*value.get(position(&key)?).ok_or("index outside bytes")?).into()
        }
        ScriptValue::Text { value } => ScriptValue::Text {
            value: value
                .chars()
                .nth(position(&key)?)
                .ok_or("index outside text")?
                .to_string(),
        },
        _ => return Err("index requires an array, record, text or bytes".into()),
    })
}
fn position(value: &ScriptValue) -> Result<usize, String> {
    usize::try_from(value.unsigned()?).map_err(|_| "index too large".into())
}

pub(super) fn call(name: &str, mut args: Vec<ScriptValue>) -> Option<Result<ScriptValue, String>> {
    if !is_builtin(name) {
        return None;
    }
    Some((|| {
        let count = args.len();
        let expected = match name {
            "get" | "append" | "has" => 2,
            "set" => 3,
            "keys" | "json" | "from_json" => 1,
            _ => count,
        };
        if count != expected {
            return Err(format!("{name} expects {expected} arguments"));
        }
        let result = match name {
            "array" => ScriptValue::Array { values: args },
            "record" => {
                if !count.is_multiple_of(2) {
                    return Err("record expects alternating text keys and values".into());
                }
                let mut fields = Vec::new();
                let mut pairs = args.into_iter();
                while let Some(key) = pairs.next() {
                    let ScriptValue::Text { value: key } = key else {
                        return Err("record keys must be text".into());
                    };
                    fields.push((key, pairs.next().expect("checked pairs")));
                }
                return record(fields);
            }
            "get" => {
                let key = args.pop().unwrap();
                index(args.pop().unwrap(), key)?
            }
            "set" => {
                let replacement = args.pop().unwrap();
                let key = args.pop().unwrap();
                match args.pop().unwrap() {
                    ScriptValue::Array { mut values } => {
                        *values
                            .get_mut(position(&key)?)
                            .ok_or("index outside array")? = replacement;
                        ScriptValue::Array { values }
                    }
                    ScriptValue::Record { mut fields } => {
                        let ScriptValue::Text { value: key } = key else {
                            return Err("record key requires text".into());
                        };
                        valid_key(&key)?;
                        fields.insert(key, replacement);
                        ScriptValue::Record { fields }
                    }
                    _ => return Err("set requires an array or record".into()),
                }
            }
            "append" => {
                let value = args.pop().unwrap();
                let ScriptValue::Array { mut values } = args.pop().unwrap() else {
                    return Err("append requires an array".into());
                };
                values.push(value);
                ScriptValue::Array { values }
            }
            "keys" => {
                let ScriptValue::Record { fields } = args.pop().unwrap() else {
                    return Err("keys requires a record".into());
                };
                ScriptValue::Array {
                    values: fields
                        .into_keys()
                        .map(|value| ScriptValue::Text { value })
                        .collect(),
                }
            }
            "has" => {
                let key = args.pop().unwrap();
                let ScriptValue::Text { value: key } = key else {
                    return Err("has requires a text key".into());
                };
                let ScriptValue::Record { fields } = args.pop().unwrap() else {
                    return Err("has requires a record".into());
                };
                u64::from(fields.contains_key(&key)).into()
            }
            "json" => {
                let text = serde_json::to_string(&args[0]).map_err(|e| e.to_string())?;
                if text.len() > MAX_SCRIPT_VALUE_BYTES {
                    return Err("serialized value exceeds 64 KiB text limit".into());
                }
                ScriptValue::Text { value: text }
            }
            "from_json" => {
                let ScriptValue::Text { value } = &args[0] else {
                    return Err("from_json requires tagged typed-value JSON text".into());
                };
                load_script_value_json(value)?
            }
            _ => unreachable!(),
        };
        result.validate()?;
        Ok(result)
    })())
}

pub(super) fn is_builtin(name: &str) -> bool {
    matches!(
        name,
        "array" | "record" | "get" | "set" | "append" | "keys" | "has" | "json" | "from_json"
    )
}

pub(super) fn equal(left: &ScriptValue, right: &ScriptValue) -> Result<bool, String> {
    left.validate()?;
    right.validate()?;
    let mut pairs = vec![(left, right)];
    while let Some((left, right)) = pairs.pop() {
        match (left, right) {
            (ScriptValue::Array { values: a }, ScriptValue::Array { values: b }) => {
                if a.len() != b.len() {
                    return Ok(false);
                }
                pairs.extend(a.iter().zip(b));
            }
            (ScriptValue::Record { fields: a }, ScriptValue::Record { fields: b }) => {
                if a.keys().ne(b.keys()) {
                    return Ok(false);
                }
                pairs.extend(a.values().zip(b.values()));
            }
            (ScriptValue::Array { .. } | ScriptValue::Record { .. }, _)
            | (_, ScriptValue::Array { .. } | ScriptValue::Record { .. }) => return Ok(false),
            _ => {
                let numeric = |value: &ScriptValue| {
                    matches!(
                        value,
                        ScriptValue::Unsigned { .. }
                            | ScriptValue::Signed { .. }
                            | ScriptValue::Float { .. }
                    )
                };
                if !(numeric(left) && numeric(right)) && left.type_name() != right.type_name() {
                    return Ok(false);
                }
                if !left.compare(right, crate::ComparisonOp::Eq)? {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

pub(super) fn preview(value: &ScriptValue, max: usize) -> String {
    if let Err(error) = value.validate() {
        return format!("<invalid value: {error}>")
            .chars()
            .take(max)
            .collect();
    }
    let mut output = Preview {
        text: String::new(),
        left: max,
        clipped: false,
    };
    output.value(value);
    if output.clipped && max > 0 {
        output.text.pop();
        output.text.push('…');
    }
    output.text
}
struct Preview {
    text: String,
    left: usize,
    clipped: bool,
}
impl Preview {
    fn push(&mut self, text: &str) {
        for ch in text.chars() {
            if self.left == 0 {
                self.clipped = true;
                return;
            }
            self.text.push(ch);
            self.left -= 1;
        }
    }
    fn quoted(&mut self, text: &str) {
        let short: String = text.chars().take(self.left.saturating_add(1)).collect();
        self.push(&serde_json::to_string(&short).expect("text serializes"));
    }
    fn value(&mut self, value: &ScriptValue) {
        match value {
            ScriptValue::Array { values } => {
                self.push("[");
                for (i, value) in values.iter().enumerate() {
                    if self.left == 0 {
                        self.clipped = true;
                        break;
                    }
                    if i > 0 {
                        self.push(", ");
                    }
                    self.value(value);
                }
                self.push("]");
            }
            ScriptValue::Record { fields } => {
                self.push("{");
                for (i, (name, value)) in fields.iter().enumerate() {
                    if self.left == 0 {
                        self.clipped = true;
                        break;
                    }
                    if i > 0 {
                        self.push(", ");
                    }
                    self.quoted(name);
                    self.push(": ");
                    self.value(value);
                }
                self.push("}");
            }
            ScriptValue::Text { value } => self.quoted(value),
            _ => self.push(&value.preview(self.left)),
        }
    }
}
