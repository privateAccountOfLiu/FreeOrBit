//! Typed observations for lexical value sources. These never read the view
//! or infer values from the rendered structure tree.
use crate::ScalarType;
use std::collections::BTreeMap;

pub(super) type FieldBindings = BTreeMap<String, Option<FieldBinding>>;

#[derive(Debug, Clone)]
pub(super) enum FieldBinding {
    Scalar(BoundScalar),
    Float(f64),
    Members(FieldBindings),
}

#[derive(Debug, Clone, Copy)]
pub(super) struct BoundScalar {
    pub raw_type: ScalarType,
    pub declared_type: ScalarType,
    pub bits: u64,
    pub local: bool,
}

impl FieldBinding {
    pub(super) fn scalar(&self) -> Option<BoundScalar> {
        match self {
            Self::Scalar(scalar) => Some(*scalar),
            Self::Members(_) | Self::Float(_) => None,
        }
    }

    pub(super) fn from_scalar(dtype: ScalarType, bytes: &[u8]) -> Option<Self> {
        use ScalarType::*;
        Some(match dtype {
            F32le => Self::Float(f32::from_le_bytes(bytes.try_into().ok()?).into()),
            F32be => Self::Float(f32::from_be_bytes(bytes.try_into().ok()?).into()),
            F64le => Self::Float(f64::from_le_bytes(bytes.try_into().ok()?)),
            F64be => Self::Float(f64::from_be_bytes(bytes.try_into().ok()?)),
            _ => {
                let raw_type = dtype.raw_integer_type()?;
                Self::Scalar(BoundScalar {
                    raw_type,
                    declared_type: dtype,
                    bits: super::unsigned_scalar_value(raw_type, bytes)?,
                    local: false,
                })
            }
        })
    }
}

pub(super) fn resolve(
    scopes: &[FieldBindings],
    field: &str,
    members: &[String],
) -> Option<BoundScalar> {
    // Choose a declaration first, not the first *value* that resolves.
    // A shadowing non-record, missing child, or failed field is final.
    let scope = scopes
        .iter()
        .rev()
        .find(|scope| scope.contains_key(field))?;
    lookup(scope, field, members)?.scalar()
}

pub(super) fn lookup<'a>(
    scope: &'a FieldBindings,
    field: &str,
    members: &[String],
) -> Option<&'a FieldBinding> {
    let mut binding = scope.get(field)?.as_ref()?;
    for member in members {
        let FieldBinding::Members(children) = binding else {
            return None;
        };
        binding = children.get(member)?.as_ref()?;
    }
    Some(binding)
}
