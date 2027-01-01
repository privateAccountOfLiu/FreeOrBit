//! Validate the entire graph, including unused definitions, without expanding arrays.
use std::collections::BTreeSet;

use super::*;

fn presentation_bytes(text: Option<&str>, maximum: usize) -> Result<usize, NamedTypeError> {
    match text {
        None => Ok(0),
        Some(text) if !text.trim().is_empty() && text.len() <= maximum => Ok(text.len()),
        Some(_) => error(format!(
            "field presentation must contain 1..{maximum} bytes of text"
        )),
    }
}

pub(super) fn compile(
    definitions: &BTreeMap<String, NamedTypeDefinition>,
    location: &mut Option<String>,
) -> Result<NamedTypeRegistry, NamedTypeError> {
    validate_metadata(definitions, location)?;
    let mut resolved = BTreeMap::new();
    for name in definitions.keys() {
        resolve(name, definitions, &mut resolved, &mut Vec::new(), location)?;
    }
    let mut all_members = BTreeMap::new();
    for (name, definition) in definitions {
        *location = Some(name.clone());
        if let NamedTypeDefinition::Enum { members, .. }
        | NamedTypeDefinition::Flags { members, .. } = definition
        {
            let dtype = resolved[name].dtype.expect("validated enum storage");
            let mut parsed = BTreeMap::new();
            for (member, literal) in members {
                let number = parse_integer_literal(literal)?;
                if !integer_fits(dtype, number) {
                    return error(format!("{name}.{member} does not fit {}", dtype.name()));
                }
                parsed.insert(member.clone(), number);
            }
            all_members.insert(name.clone(), parsed);
        }
    }
    let registry = NamedTypeRegistry {
        definitions: definitions.clone(),
        resolved,
        members: all_members,
    };
    for (name, definition) in definitions {
        if let NamedTypeDefinition::Presented { presentation, .. } = definition {
            *location = Some(name.clone());
            crate::structure::presentation::validate_named(&registry, name, presentation)
                .map_err(NamedTypeError)?;
        }
    }
    Ok(registry)
}

fn validate_metadata(
    definitions: &BTreeMap<String, NamedTypeDefinition>,
    location: &mut Option<String>,
) -> Result<(), NamedTypeError> {
    if definitions.len() > MAX_NAMED_TYPES {
        return error("more than 128 named types");
    }
    let mut bytes = 0usize;
    let mut count = 0usize;
    for (name, definition) in definitions {
        *location = Some(name.clone());
        if !crate::name_scope::qualified(name) || primitive(name).is_some() {
            return error(format!("{name:?} is invalid or shadows a primitive type"));
        }
        charge(&mut bytes, name.len())?;
        charge(&mut bytes, 128)?;
        match definition {
            NamedTypeDefinition::Alias { target }
            | NamedTypeDefinition::Presented { target, .. } => {
                reference(target, &mut bytes)?;
                if let NamedTypeDefinition::Presented { presentation, .. } = definition {
                    charge(&mut bytes, presentation.retained_size())?;
                }
            }
            NamedTypeDefinition::Enum { storage, members }
            | NamedTypeDefinition::Flags { storage, members } => {
                if members.is_empty() || members.len() > MAX_TYPE_MEMBERS {
                    return error(format!("enum {name} needs 1..256 members"));
                }
                reference(storage, &mut bytes)?;
                count += members.len();
                for (member, value) in members {
                    if !identifier(member) || value.len() > 64 {
                        return error(format!("invalid member {name}.{member}"));
                    }
                    charge(&mut bytes, member.len() + value.len() + 128)?;
                }
            }
            NamedTypeDefinition::Record { fields } | NamedTypeDefinition::Union { fields } => {
                if fields.len() > MAX_TYPE_MEMBERS {
                    return error(format!("record {name} has more than 256 fields"));
                }
                count += fields.len();
                let mut seen = BTreeSet::new();
                for field in fields {
                    if !identifier(&field.name) || !seen.insert(&field.name) {
                        return error(format!("invalid or duplicate field {name}.{}", field.name));
                    }
                    let label_bytes = presentation_bytes(field.label.as_deref(), 256)?;
                    let description_bytes = presentation_bytes(field.description.as_deref(), 4096)?;
                    charge(
                        &mut bytes,
                        field.name.len() + label_bytes + description_bytes + 128,
                    )?;
                    reference(&field.type_name, &mut bytes)?;
                }
            }
            NamedTypeDefinition::Array { element, count } => {
                if *count > MAX_TYPE_ARRAY_ITEMS {
                    return error("array count exceeds 1024");
                }
                reference(element, &mut bytes)?;
            }
            NamedTypeDefinition::Bitfield { storage, slices } => {
                crate::structure::validate_bit_definition(name, *storage, slices)
                    .map_err(|error| NamedTypeError(error.to_string()))?;
                count += slices.len();
                for slice in slices {
                    if !identifier(&slice.id) || slice.id == "__raw" {
                        return error(format!(
                            "invalid or reserved bitfield slice identifier {name}.{}",
                            slice.id
                        ));
                    }
                    charge(
                        &mut bytes,
                        slice.id.len()
                            + slice.name.len()
                            + slice.description.as_ref().map_or(0, String::len)
                            + 128,
                    )?;
                    for (key, label) in &slice.enum_values {
                        charge(&mut bytes, key.len() + label.len() + 64)?;
                    }
                }
            }
        }
        if count > MAX_TOTAL_MEMBERS {
            return error("type metadata exceeds 1024 members");
        }
    }
    Ok(())
}

fn reference(name: &str, bytes: &mut usize) -> Result<(), NamedTypeError> {
    if !crate::name_scope::qualified(name) {
        return error(
            "type reference must contain identifiers separated by ::, at most 16 namespace levels",
        );
    }
    charge(bytes, name.len())
}

fn charge(bytes: &mut usize, amount: usize) -> Result<(), NamedTypeError> {
    *bytes = bytes
        .checked_add(amount)
        .ok_or_else(|| NamedTypeError("type metadata overflow".into()))?;
    if *bytes > MAX_TYPE_DEFINITION_BYTES {
        return error("type metadata exceeds 64 KiB");
    }
    Ok(())
}

fn resolve(
    name: &str,
    definitions: &BTreeMap<String, NamedTypeDefinition>,
    resolved: &mut BTreeMap<String, ResolvedType>,
    stack: &mut Vec<String>,
    location: &mut Option<String>,
) -> Result<ResolvedType, NamedTypeError> {
    if let Some(dtype) = primitive(name) {
        return Ok(ResolvedType {
            dtype: Some(dtype),
            enumeration: None,
            composite: None,
            bytes: dtype.size(),
            nodes: 1,
            depth: 0,
        });
    }
    if stack.len() >= MAX_TYPE_DEPTH || stack.iter().any(|entry| entry == name) {
        return error(format!("cycle or more than 32 references at {name:?}"));
    }
    let definition = definitions
        .get(name)
        .ok_or_else(|| NamedTypeError(format!("unknown type {name:?}")))?;
    *location = Some(name.to_owned());
    if let Some(value) = resolved.get(name) {
        // Cached subgraphs still consume their full depth along the current path.
        if stack.len() + value.depth > MAX_TYPE_DEPTH {
            return error(format!("more than 32 references at {name:?}"));
        }
        return Ok(value.clone());
    }
    stack.push(name.to_owned());
    let value = match definition {
        NamedTypeDefinition::Alias { target } | NamedTypeDefinition::Presented { target, .. } => {
            let mut base = resolve(target, definitions, resolved, stack, location)?;
            base.depth += 1;
            base
        }
        NamedTypeDefinition::Enum { storage, .. } | NamedTypeDefinition::Flags { storage, .. } => {
            let mut base = resolve(storage, definitions, resolved, stack, location)?;
            if base.enumeration.is_some() || base.dtype.and_then(integer_range).is_none() {
                *location = Some(name.to_owned());
                return error(format!(
                    "enum {name} storage must resolve to a plain integer"
                ));
            }
            if matches!(definition, NamedTypeDefinition::Flags { .. })
                && base
                    .dtype
                    .and_then(integer_range)
                    .is_none_or(|range| range.0 != 0)
            {
                *location = Some(name.to_owned());
                return error(format!(
                    "flags {name} storage must resolve to a plain unsigned integer"
                ));
            }
            base.enumeration = Some(name.to_owned());
            base.depth += 1;
            base
        }
        NamedTypeDefinition::Record { fields } | NamedTypeDefinition::Union { fields } => {
            let mut value = composite(name);
            for field in fields {
                let child = resolve(&field.type_name, definitions, resolved, stack, location)?;
                *location = Some(name.to_owned());
                value.bytes = if matches!(definition, NamedTypeDefinition::Union { .. }) {
                    value.bytes.max(child.bytes)
                } else {
                    checked_sum(value.bytes, child.bytes)?
                };
                value.nodes = checked_sum(value.nodes, child.nodes)?;
                value.depth = value.depth.max(child.depth + 1);
            }
            value
        }
        NamedTypeDefinition::Array { element, count } => {
            // Even zero-length arrays must reference valid, nonrecursive elements.
            let child = resolve(element, definitions, resolved, stack, location)?;
            *location = Some(name.to_owned());
            let mut value = composite(name);
            value.bytes = checked_product(child.bytes, *count)?;
            value.nodes = checked_sum(1, checked_product(child.nodes, *count)?)?;
            value.depth = child.depth + 1;
            value
        }
        NamedTypeDefinition::Bitfield { storage, slices } => {
            let mut value = composite(name);
            value.bytes = storage.size();
            value.nodes = 1 + slices.len() as u64;
            value
        }
    };
    stack.pop();
    resolved.insert(name.to_owned(), value.clone());
    Ok(value)
}

fn composite(name: &str) -> ResolvedType {
    ResolvedType {
        dtype: None,
        enumeration: None,
        composite: Some(name.to_owned()),
        bytes: 0,
        nodes: 1,
        depth: 1,
    }
}

fn checked_sum(left: u64, right: u64) -> Result<u64, NamedTypeError> {
    left.checked_add(right)
        .ok_or_else(|| NamedTypeError("expanded layout size overflow".into()))
}

fn checked_product(size: u64, count: usize) -> Result<u64, NamedTypeError> {
    size.checked_mul(count as u64)
        .ok_or_else(|| NamedTypeError("expanded layout size overflow".into()))
}
