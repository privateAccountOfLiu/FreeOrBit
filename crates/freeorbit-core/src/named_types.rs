//! Bounded, transport-neutral packed types, aliases and integer enumerations.
//! Resolution is independent of byte access, UI state, and script permissions.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{ScalarType, TemplateBitSlice};
mod flags;
mod layout;
mod resolution;
pub use flags::NamedFlagValue;
pub use layout::NamedTypeMember;

pub const MAX_NAMED_TYPES: usize = 128;
pub const MAX_TYPE_MEMBERS: usize = 256;
pub const MAX_TYPE_ARRAY_ITEMS: usize = 1024;
pub const MAX_TYPE_DEFINITION_BYTES: usize = 64 * 1024;
const MAX_TOTAL_MEMBERS: usize = 1024;
const MAX_TYPE_DEPTH: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NamedTypeDefinition {
    Alias {
        target: String,
    },
    /// Bounded, data-only record text; storage is exactly the target's layout.
    Presented {
        target: String,
        presentation: crate::TemplatePresentation,
    },
    /// Explicit integer literals are strings so full u64/i64 values survive JSON.
    Enum {
        storage: String,
        members: BTreeMap<String, String>,
    },
    /// Unsigned bit masks; zero, composite masks and aliases are allowed.
    Flags {
        storage: String,
        members: BTreeMap<String, String>,
    },
    Record {
        fields: Vec<NamedTypeField>,
    },
    /// Overlapping packed views; extent is the largest member, without padding.
    Union {
        fields: Vec<NamedTypeField>,
    },
    Array {
        element: String,
        count: usize,
    },
    Bitfield {
        storage: ScalarType,
        slices: Vec<TemplateBitSlice>,
    },
}

/// Compatibility names retained for scalar-only callers and serialized DTOs.
pub type ScalarTypeDefinition = NamedTypeDefinition;
pub type NamedScalarRegistry = NamedTypeRegistry;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedTypeField {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: String,
    /// Optional presentation; the identifier remains the value and path key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl NamedTypeField {
    pub fn new(name: impl Into<String>, type_name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            type_name: type_name.into(),
            label: None,
            description: None,
        }
    }

    pub(crate) fn display_name(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedTypeShape<'a> {
    Scalar(ScalarType),
    Record(&'a [NamedTypeField]),
    Union(&'a [NamedTypeField]),
    Array {
        element: &'a str,
        count: usize,
    },
    Bitfield {
        storage: ScalarType,
        slices: &'a [TemplateBitSlice],
    },
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("invalid named type: {0}")]
pub struct NamedTypeError(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedType {
    dtype: Option<ScalarType>,
    enumeration: Option<String>,
    composite: Option<String>,
    bytes: u64,
    nodes: u64,
    depth: usize,
}

/// Compiled once; aliases share enum identities rather than copying member maps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamedTypeRegistry {
    definitions: BTreeMap<String, ScalarTypeDefinition>,
    resolved: BTreeMap<String, ResolvedType>,
    members: BTreeMap<String, BTreeMap<String, i128>>,
}

impl NamedTypeRegistry {
    /// Resolve a reference in a lexical library namespace. Primitive storage
    /// names stay intrinsic; other root references must explicitly start with ::.
    pub(crate) fn scoped_name(
        &self,
        namespace: &str,
        name: &str,
    ) -> Result<String, NamedTypeError> {
        let name = type_reference(namespace, name)?;
        if primitive(&name).is_none() && !self.is_named(&name) {
            return error(format!("unknown type {name:?}"));
        }
        Ok(name)
    }
    pub fn compile(
        definitions: &BTreeMap<String, ScalarTypeDefinition>,
    ) -> Result<Self, NamedTypeError> {
        Self::compile_located(definitions).map_err(|(_, error)| error)
    }

    /// Keep declaration identity separate from human-readable error strings.
    pub(crate) fn compile_located(
        definitions: &BTreeMap<String, ScalarTypeDefinition>,
    ) -> Result<Self, (Option<String>, NamedTypeError)> {
        let mut location = None;
        resolution::compile(definitions, &mut location).map_err(|error| (location, error))
    }

    pub fn definitions(&self) -> &BTreeMap<String, ScalarTypeDefinition> {
        &self.definitions
    }

    pub fn presentation(&self, name: &str) -> Option<&crate::TemplatePresentation> {
        let mut name = name;
        for _ in 0..MAX_TYPE_DEPTH {
            match self.definitions.get(name)? {
                NamedTypeDefinition::Presented { presentation, .. } => return Some(presentation),
                NamedTypeDefinition::Alias { target } => name = target,
                _ => return None,
            }
        }
        None
    }

    pub fn scalar_type(&self, name: &str) -> Result<ScalarType, NamedTypeError> {
        match self.shape(name)? {
            NamedTypeShape::Scalar(dtype) => Ok(dtype),
            _ => error(format!("{name:?} is a composite type, not a scalar")),
        }
    }

    /// Aliases borrow their canonical layout; no array elements are materialized.
    pub fn shape(&self, name: &str) -> Result<NamedTypeShape<'_>, NamedTypeError> {
        if let Some(dtype) = primitive(name) {
            return Ok(NamedTypeShape::Scalar(dtype));
        }
        let resolved = self.resolved_type(name)?;
        if let Some(dtype) = resolved.dtype {
            return Ok(NamedTypeShape::Scalar(dtype));
        }
        match resolved
            .composite
            .as_ref()
            .and_then(|name| self.definitions.get(name))
        {
            Some(NamedTypeDefinition::Record { fields }) => Ok(NamedTypeShape::Record(fields)),
            Some(NamedTypeDefinition::Union { fields }) => Ok(NamedTypeShape::Union(fields)),
            Some(NamedTypeDefinition::Array { element, count }) => Ok(NamedTypeShape::Array {
                element,
                count: *count,
            }),
            Some(NamedTypeDefinition::Bitfield { storage, slices }) => {
                Ok(NamedTypeShape::Bitfield {
                    storage: *storage,
                    slices,
                })
            }
            _ => error(format!("missing compiled layout for {name:?}")),
        }
    }

    pub fn byte_size(&self, name: &str) -> Result<u64, NamedTypeError> {
        if let Some(dtype) = primitive(name) {
            return Ok(dtype.size());
        }
        Ok(self.resolved_type(name)?.bytes)
    }

    /// Includes container nodes, useful to reject oversized observations before IO.
    pub fn expanded_nodes(&self, name: &str) -> Result<u64, NamedTypeError> {
        if primitive(name).is_some() {
            return Ok(1);
        }
        Ok(self.resolved_type(name)?.nodes)
    }

    fn resolved_type(&self, name: &str) -> Result<&ResolvedType, NamedTypeError> {
        self.resolved
            .get(name)
            .ok_or_else(|| NamedTypeError(format!("unknown type {name:?}")))
    }

    pub fn is_named(&self, name: &str) -> bool {
        self.resolved.contains_key(name)
    }

    /// Qualified constants are read-only. Aliases of enums retain their members.
    pub fn constant(&self, qualified: &str) -> Option<(ScalarType, i128)> {
        let (name, member) = qualified.split_once('.')?;
        let resolved = self.resolved.get(name)?;
        let members = self.members.get(resolved.enumeration.as_ref()?)?;
        Some((resolved.dtype?, *members.get(member)?))
    }

    pub fn member_label(&self, name: &str, number: i128) -> Option<String> {
        if self.is_flags(name) {
            return self
                .flag_info(name, u64::try_from(number).ok()?)
                .ok()?
                .label();
        }
        let enumeration = self.resolved.get(name)?.enumeration.as_ref()?;
        let (member, _) = self.members[enumeration]
            .iter()
            .find(|(_, value)| **value == number)?;
        Some(format!("{enumeration}.{member}"))
    }

    /// Decimal keys match decoded values. Duplicate values use the first
    /// lexicographic member, while all qualified constants remain available.
    pub fn labels(&self, name: &str) -> BTreeMap<String, String> {
        let Some(enumeration) = self
            .resolved
            .get(name)
            .and_then(|resolved| resolved.enumeration.as_ref())
        else {
            return BTreeMap::new();
        };
        let mut labels = BTreeMap::new();
        for (member, number) in &self.members[enumeration] {
            labels
                .entry(number.to_string())
                .or_insert_with(|| format!("{enumeration}.{member}"));
        }
        labels
    }
}

pub(crate) fn interpret_flag_labels(
    value: u64,
    labels: &BTreeMap<String, String>,
) -> Option<String> {
    flags::interpret(
        value,
        labels
            .iter()
            .filter_map(|(mask, label)| mask.parse().ok().map(|mask| (mask, label.as_str()))),
    )
    .label()
}

pub(crate) fn identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().enumerate().all(|(index, byte)| {
            byte == b'_' || byte.is_ascii_alphabetic() || index > 0 && byte.is_ascii_digit()
        })
}

pub(crate) fn type_reference(namespace: &str, name: &str) -> Result<String, NamedTypeError> {
    let intrinsic = name.strip_prefix("::").unwrap_or(name);
    if primitive(intrinsic).is_some() {
        return Ok(intrinsic.to_owned());
    }
    crate::name_scope::reference(namespace, name).map_err(NamedTypeError)
}

pub(crate) fn primitive(name: &str) -> Option<ScalarType> {
    if name.len() > 128 {
        return None;
    }
    serde_json::from_value(serde_json::Value::String(name.to_ascii_lowercase())).ok()
}

pub(crate) fn parse_integer_literal(source: &str) -> Result<i128, NamedTypeError> {
    let (negative, digits) = if let Some(rest) = source.strip_prefix('-') {
        (true, rest)
    } else {
        (false, source.strip_prefix('+').unwrap_or(source))
    };
    let parsed = if let Some(hex) = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return error(format!("invalid integer literal {source:?}"));
        }
        i128::from_str_radix(hex, 16)
    } else {
        // Reject extra signs and whitespace rather than normalizing malformed literals.
        if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return error(format!("invalid integer literal {source:?}"));
        }
        digits.parse::<i128>()
    }
    .map_err(|_| NamedTypeError(format!("invalid integer literal {source:?}")))?;
    if negative {
        parsed
            .checked_neg()
            .ok_or_else(|| NamedTypeError("integer literal overflow".into()))
    } else {
        Ok(parsed)
    }
}

pub(crate) fn integer_fits(dtype: ScalarType, value: i128) -> bool {
    integer_range(dtype).is_some_and(|(minimum, maximum)| (minimum..=maximum).contains(&value))
}

pub(crate) fn integer_range(dtype: ScalarType) -> Option<(i128, i128)> {
    use ScalarType::*;
    Some(match dtype {
        U8 => (0, u8::MAX.into()),
        U16le | U16be => (0, u16::MAX.into()),
        U32le | U32be => (0, u32::MAX.into()),
        U64le | U64be => (0, u64::MAX.into()),
        I8 => (i8::MIN.into(), i8::MAX.into()),
        I16le | I16be => (i16::MIN.into(), i16::MAX.into()),
        I32le | I32be => (i32::MIN.into(), i32::MAX.into()),
        I64le | I64be => (i64::MIN.into(), i64::MAX.into()),
        F32le | F32be | F64le | F64be => return None,
    })
}

fn error<T>(message: impl Into<String>) -> Result<T, NamedTypeError> {
    Err(NamedTypeError(message.into()))
}
