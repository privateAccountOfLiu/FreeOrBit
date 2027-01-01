//! IO-free projection of decoded values onto their exact packed layout ranges.
use super::super::{
    ScriptError, ScriptValue,
    results::PublishedResults,
    structure::{MAX_SCRIPT_STRUCTURE_DEPTH, node},
    value::value_error,
};
use crate::{NamedTypeRegistry, NamedTypeShape, StructureField};

pub(in crate::script) struct Observer<'a> {
    pub types: &'a NamedTypeRegistry,
    pub published: &'a mut PublishedResults,
    pub line: usize,
}

impl Observer<'_> {
    pub fn named(
        &mut self,
        type_name: &str,
        value: &ScriptValue,
        at: Location<'_>,
    ) -> Result<StructureField, ScriptError> {
        let shape = self
            .types
            .shape(type_name)
            .map_err(|error| value_error(self.line, error.to_string()))?;
        if let NamedTypeShape::Array { element, count } = shape {
            return self.array(element, count, value, type_name, at);
        }
        if let NamedTypeShape::Bitfield { storage, slices } = shape {
            self.container(at.depth)?;
            let ScriptValue::Record { fields } = value else {
                return Err(value_error(self.line, "bitfield requires a decoded record"));
            };
            let Some(ScriptValue::Unsigned { value: raw }) = fields.get("__raw") else {
                return Err(value_error(self.line, "bitfield is missing raw storage"));
            };
            let kind = format!("bitfield<{}>", storage.name());
            let text = raw.to_string();
            self.published
                .charge_field(at.name, &kind, &text, &at.path)?;
            let mut group = node(
                at.name.into(),
                kind,
                text,
                at.offset,
                storage.size(),
                at.path,
            );
            for slice in slices {
                let child = crate::structure::bitfield::slice_node(
                    storage,
                    slice,
                    *raw,
                    at.offset,
                    &group.path,
                );
                self.published.charge_field(
                    &child.name,
                    &child.r#type,
                    &child.value,
                    &child.path,
                )?;
                if let Some(description) = &child.description {
                    self.published.charge_field_description(description)?;
                }
                group.children.push(child);
            }
            return Ok(group);
        }
        let mut text = match value {
            ScriptValue::Unsigned { value } => value.to_string(),
            ScriptValue::Signed { value } => value.to_string(),
            ScriptValue::Float { value } => value.clone(),
            ScriptValue::Record { .. } => String::new(),
            _ => {
                return Err(value_error(
                    self.line,
                    "value does not match its decoded field layout",
                ));
            }
        };
        if let Ok(number) = value.integer()
            && let Some(label) = self.types.member_label(type_name, number)
        {
            text = format!("{text} ({label})");
        }
        self.published
            .charge_field(at.name, type_name, &text, &at.path)?;
        let size = self
            .types
            .byte_size(type_name)
            .map_err(|error| value_error(self.line, error.to_string()))?;
        let mut field = node(
            at.name.into(),
            type_name.into(),
            text,
            at.offset,
            size,
            at.path,
        );
        if let NamedTypeShape::Record(schema) | NamedTypeShape::Union(schema) = shape {
            self.container(at.depth)?;
            let ScriptValue::Record { fields } = value else {
                return Err(value_error(
                    self.line,
                    "record field requires a decoded record",
                ));
            };
            let overlapping = matches!(shape, NamedTypeShape::Union(_));
            let mut offset = at.offset;
            for (index, member) in schema.iter().enumerate() {
                let path = format!("{}.{}[{index}]", field.path, member.name);
                let mut child = self.named(
                    &member.type_name,
                    &fields[&member.name],
                    Location {
                        name: member.display_name(),
                        offset,
                        path,
                        depth: at.depth + 1,
                    },
                )?;
                if let Some(description) = &member.description {
                    self.published.charge_field_description(description)?;
                    child.description = Some(description.clone());
                }
                field.children.push(child);
                if !overlapping {
                    offset += self
                        .types
                        .byte_size(&member.type_name)
                        .map_err(|error| value_error(self.line, error.to_string()))?;
                }
            }
        }
        Ok(field)
    }

    pub fn array(
        &mut self,
        element: &str,
        count: usize,
        value: &ScriptValue,
        kind: &str,
        at: Location<'_>,
    ) -> Result<StructureField, ScriptError> {
        self.container(at.depth)?;
        let ScriptValue::Array { values } = value else {
            return Err(value_error(
                self.line,
                "array field requires a decoded array",
            ));
        };
        let text = format!("{count} items");
        self.published
            .charge_field(at.name, kind, &text, &at.path)?;
        let width = self
            .types
            .byte_size(element)
            .map_err(|error| value_error(self.line, error.to_string()))?;
        let mut field = node(
            at.name.into(),
            kind.into(),
            text,
            at.offset,
            width * count as u64,
            at.path,
        );
        for (index, value) in values.iter().enumerate() {
            let path = format!("{}[{index}]", field.path);
            field.children.push(self.named(
                element,
                value,
                Location {
                    name: &format!("[{index}]"),
                    offset: at.offset + width * index as u64,
                    path,
                    depth: at.depth + 1,
                },
            )?);
        }
        Ok(field)
    }

    fn container(&self, depth: usize) -> Result<(), ScriptError> {
        if depth >= MAX_SCRIPT_STRUCTURE_DEPTH {
            return Err(ScriptError::StructureDepthLimit {
                line: self.line,
                limit: MAX_SCRIPT_STRUCTURE_DEPTH,
            });
        }
        Ok(())
    }
}

pub(in crate::script) struct Location<'a> {
    pub name: &'a str,
    pub offset: u64,
    pub path: String,
    pub depth: usize,
}
