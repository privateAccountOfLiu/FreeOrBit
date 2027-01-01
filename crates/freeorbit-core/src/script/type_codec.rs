//! Packed schema/value conversion, independent of IO, grants and overlay commits.
use std::collections::BTreeMap;

use super::{
    MAX_SCRIPT_COMPOSITE_ITEMS, MAX_SCRIPT_VALUE_BYTES, MAX_SCRIPT_VALUE_DEPTH, ScriptValue,
};
use crate::{NamedTypeRegistry, NamedTypeShape, ScalarType};

pub(super) fn size(types: &NamedTypeRegistry, name: &str) -> Result<usize, String> {
    if types.expanded_nodes(name).map_err(|e| e.to_string())?
        > (MAX_SCRIPT_COMPOSITE_ITEMS + 1) as u64
    {
        return Err("typed layout exceeds 1024 value items".into());
    }
    usize::try_from(types.byte_size(name).map_err(|e| e.to_string())?)
        .ok()
        .filter(|size| *size <= MAX_SCRIPT_VALUE_BYTES)
        .ok_or_else(|| "typed layout exceeds 64 KiB".into())
}

pub(super) fn decode(
    types: &NamedTypeRegistry,
    name: &str,
    bytes: &[u8],
) -> Result<ScriptValue, String> {
    if bytes.len() != size(types, name)? {
        return Err("typed read requires the complete fixed layout".into());
    }
    let mut decoder = Decoder {
        types,
        bytes,
        position: 0,
        retained: 0,
    };
    let value = decoder.value(name, 1)?;
    value.validate()?;
    Ok(value)
}

/// Runtime-sized homogeneous arrays use the same decoder and retained-value
/// budget as statically declared arrays; they never mutate the type registry.
pub(super) fn array_size(
    types: &NamedTypeRegistry,
    element: &str,
    count: usize,
) -> Result<usize, String> {
    let nodes = types.expanded_nodes(element).map_err(|e| e.to_string())?;
    if count > MAX_SCRIPT_COMPOSITE_ITEMS
        || nodes
            .checked_mul(count as u64)
            .is_none_or(|n| n > MAX_SCRIPT_COMPOSITE_ITEMS as u64)
    {
        return Err("typed array exceeds 1024 value items".into());
    }
    let width = types.byte_size(element).map_err(|e| e.to_string())?;
    width
        .checked_mul(count as u64)
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| *n <= MAX_SCRIPT_VALUE_BYTES)
        .ok_or_else(|| "typed array exceeds 64 KiB".into())
}

pub(super) fn decode_array(
    types: &NamedTypeRegistry,
    element: &str,
    count: usize,
    bytes: &[u8],
) -> Result<ScriptValue, String> {
    if bytes.len() != array_size(types, element, count)? {
        return Err("typed array read requires the complete layout".into());
    }
    let mut decoder = Decoder {
        types,
        bytes,
        position: 0,
        retained: 0,
    };
    decoder.charge(32 + count * 48)?;
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        values.push(decoder.value(element, 2)?);
    }
    let value = ScriptValue::Array { values };
    value.validate()?;
    Ok(value)
}

struct Decoder<'a> {
    types: &'a NamedTypeRegistry,
    bytes: &'a [u8],
    position: usize,
    retained: usize,
}
impl Decoder<'_> {
    fn scalar(&mut self, dtype: ScalarType) -> Result<ScriptValue, String> {
        let end = self.position + dtype.size() as usize;
        let bytes = self
            .bytes
            .get(self.position..end)
            .ok_or("truncated typed scalar")?;
        self.position = end;
        let text = super::operations::decode_scalar(&format!("read_{}", dtype.name()), bytes);
        ScriptValue::scalar(dtype, text)
    }

    fn charge(&mut self, bytes: usize) -> Result<(), String> {
        self.retained = self
            .retained
            .checked_add(bytes)
            .filter(|n| *n <= MAX_SCRIPT_VALUE_BYTES)
            .ok_or("typed value storage exceeds 64 KiB including metadata")?;
        Ok(())
    }
    fn value(&mut self, name: &str, depth: usize) -> Result<ScriptValue, String> {
        if depth > MAX_SCRIPT_VALUE_DEPTH {
            return Err("typed value exceeds 32 value levels".into());
        }
        Ok(match self.types.shape(name).map_err(|e| e.to_string())? {
            NamedTypeShape::Scalar(dtype) => {
                let value = self.scalar(dtype)?;
                self.charge(value.retained_bytes())?;
                value
            }
            NamedTypeShape::Bitfield { storage, slices } => {
                if depth >= MAX_SCRIPT_VALUE_DEPTH {
                    return Err("bitfield exceeds 32 value levels".into());
                }
                self.charge(
                    160 + slices
                        .iter()
                        .map(|slice| 160 + slice.id.len())
                        .sum::<usize>(),
                )?;
                let ScriptValue::Unsigned { value: raw } = self.scalar(storage)? else {
                    return Err("bitfield storage is not unsigned".into());
                };
                let mut fields =
                    BTreeMap::from([("__raw".to_owned(), ScriptValue::Unsigned { value: raw })]);
                fields.extend(slices.iter().map(|slice| {
                    (
                        slice.id.clone(),
                        ScriptValue::Unsigned {
                            value: slice.extract(raw),
                        },
                    )
                }));
                ScriptValue::Record { fields }
            }
            NamedTypeShape::Record(fields) => {
                self.charge(32 + fields.iter().map(|f| 128 + f.name.len()).sum::<usize>())?;
                let mut values = BTreeMap::new();
                for field in fields {
                    values.insert(field.name.clone(), self.value(&field.type_name, depth + 1)?);
                }
                ScriptValue::Record { fields: values }
            }
            NamedTypeShape::Union(fields) => {
                self.charge(32 + fields.iter().map(|f| 128 + f.name.len()).sum::<usize>())?;
                let base = self.position;
                let mut values = BTreeMap::new();
                for field in fields {
                    self.position = base;
                    values.insert(field.name.clone(), self.value(&field.type_name, depth + 1)?);
                }
                self.position =
                    base + self.types.byte_size(name).map_err(|e| e.to_string())? as usize;
                ScriptValue::Record { fields: values }
            }
            NamedTypeShape::Array { element, count } => {
                self.charge(32 + count * 48)?;
                let mut values = Vec::with_capacity(count);
                for _ in 0..count {
                    values.push(self.value(element, depth + 1)?);
                }
                ScriptValue::Array { values }
            }
        })
    }
}

pub(super) fn encode(
    types: &NamedTypeRegistry,
    name: &str,
    value: &ScriptValue,
) -> Result<Vec<u8>, String> {
    value.validate()?;
    let size = size(types, name)?;
    let mut bytes = Vec::with_capacity(size);
    append(types, name, value, &mut bytes)?;
    debug_assert_eq!(bytes.len(), size);
    Ok(bytes)
}

fn append(
    types: &NamedTypeRegistry,
    name: &str,
    value: &ScriptValue,
    bytes: &mut Vec<u8>,
) -> Result<(), String> {
    match (types.shape(name).map_err(|e| e.to_string())?, value) {
        (NamedTypeShape::Scalar(dtype), value) => bytes.extend(encode_scalar(dtype, value)?),
        (NamedTypeShape::Union(_), _) => {
            return Err(format!(
                "{name} has overlapping views; use write_union with an explicit member"
            ));
        }
        (NamedTypeShape::Bitfield { .. }, _) => {
            return Err(format!(
                "{name} bitfields are read-only in whole-value writes"
            ));
        }
        (NamedTypeShape::Record(schema), ScriptValue::Record { fields }) => {
            if schema.len() != fields.len() || schema.iter().any(|f| !fields.contains_key(&f.name))
            {
                return Err(format!(
                    "{name} requires exactly its declared record fields"
                ));
            }
            // BTreeMap iteration order never changes the declared binary field order.
            for field in schema {
                append(types, &field.type_name, &fields[&field.name], bytes)?;
            }
        }
        (NamedTypeShape::Array { element, count }, ScriptValue::Array { values }) => {
            if values.len() != count {
                return Err(format!("{name} requires exactly {count} array elements"));
            }
            for value in values {
                append(types, element, value, bytes)?;
            }
        }
        _ => return Err(format!("value shape does not match {name}")),
    }
    Ok(())
}

fn encode_scalar(dtype: ScalarType, value: &ScriptValue) -> Result<Vec<u8>, String> {
    let text = if dtype.name().starts_with('f') {
        let number = value.number()?;
        if dtype.size() == 4 {
            let narrow = number as f32;
            if !narrow.is_finite() || narrow == 0.0 && number != 0.0 {
                return Err("f32 write overflow or underflow".into());
            }
        }
        number.to_string()
    } else {
        let number = value.integer()?;
        if !crate::named_types::integer_fits(dtype, number) {
            return Err(format!("integer outside {} range", dtype.name()));
        }
        number.to_string()
    };
    crate::encode_scalar_value(dtype, &text).map_err(|e| e.to_string())
}
