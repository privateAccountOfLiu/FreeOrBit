use std::collections::BTreeMap;

use super::model::{
    ParseLimits, TemplateField, TemplateFieldKind, TemplateSwitchCase, TemplateUseLayout,
};
use super::template::TemplateError;

/// Resolves reusable declarative layouts before static validation or parsing.
/// The source document is kept intact for editing and serialization.
pub(super) struct DefinitionExpander<'a> {
    definitions: &'a BTreeMap<String, Vec<TemplateField>>,
    limits: &'a ParseLimits,
    types: &'a crate::NamedScalarRegistry,
    nodes: u64,
    retained_bytes: usize,
}

impl<'a> DefinitionExpander<'a> {
    pub(super) fn new(
        definitions: &'a BTreeMap<String, Vec<TemplateField>>,
        limits: &'a ParseLimits,
        types: &'a crate::NamedScalarRegistry,
    ) -> Self {
        Self {
            definitions,
            limits,
            types,
            nodes: 0,
            retained_bytes: 0,
        }
    }

    pub(super) fn expand_fields(
        &mut self,
        fields: &[TemplateField],
        stack: &mut Vec<String>,
        depth: u32,
    ) -> Result<Vec<TemplateField>, TemplateError> {
        fields
            .iter()
            .map(|field| self.expand_field(field, stack, depth))
            .collect()
    }

    fn expand_field(
        &mut self,
        field: &TemplateField,
        stack: &mut Vec<String>,
        depth: u32,
    ) -> Result<TemplateField, TemplateError> {
        if depth > self.limits.max_depth {
            return Err(TemplateError::Validation(
                "template nesting exceeds max_depth".into(),
            ));
        }
        self.nodes += 1;
        if self.nodes > self.limits.max_nodes {
            return Err(TemplateError::Validation(
                "expanded template exceeds max_nodes".into(),
            ));
        }
        self.charge_metadata(
            field.id.len()
                + field.name.len()
                + field.description.as_ref().map_or(0, String::len)
                + field
                    .presentation
                    .as_ref()
                    .map_or(0, |text| text.retained_size())
                + field
                    .enum_values
                    .iter()
                    .map(|(key, value)| key.len() + value.len() + 64)
                    .sum::<usize>()
                + 256,
        )?;
        // Never clone a caller-supplied compiler cache (or a whole subtree) here.
        let mut expanded = TemplateField {
            id: field.id.clone(),
            name: field.name.clone(),
            at: field.at,
            at_from: field.at_from.clone(),
            description: field.description.clone(),
            presentation: field.presentation.clone(),
            enum_values: field.enum_values.clone(),
            when: field.when.clone(),
            kind: TemplateFieldKind::Scalar {
                dtype: crate::ScalarType::U8,
            },
        };
        let normalized = match &field.kind {
            TemplateFieldKind::Named { name, .. }
                if matches!(
                    self.types.shape(name).map_err(type_error)?,
                    crate::NamedTypeShape::Scalar(_)
                ) =>
            {
                Some(TemplateFieldKind::NamedScalar {
                    name: name.clone(),
                    resolved: None,
                    flags: false,
                })
            }
            _ => None,
        };
        let kind = match normalized.as_ref().unwrap_or(&field.kind) {
            TemplateFieldKind::RecordArray {
                item,
                count,
                count_from,
            } => TemplateFieldKind::RecordArray {
                item: Box::new(self.expand_field(item, stack, depth + 1)?),
                count: *count,
                count_from: count_from.clone(),
            },
            TemplateFieldKind::LayoutArray {
                program,
                count,
                count_from,
                span,
                span_from,
            } => {
                // Charge code, typed arguments and scalar source metadata
                // before cloning expanded uses.
                self.charge_metadata(
                    serde_json::to_vec(&(program, count_from, span_from))
                        .map_err(|error| TemplateError::Validation(error.to_string()))?
                        .len(),
                )?;
                TemplateFieldKind::LayoutArray {
                    program: program.clone(),
                    count: *count,
                    count_from: count_from.clone(),
                    span: *span,
                    span_from: span_from.clone(),
                }
            }
            TemplateFieldKind::PagedArray {
                element,
                count,
                count_from,
                ..
            } => {
                self.charge_metadata(element.len() + 64)?;
                TemplateFieldKind::PagedArray {
                    element: element.clone(),
                    count: *count,
                    count_from: count_from.clone(),
                    stride: self.types.byte_size(element).map_err(type_error)?,
                }
            }
            TemplateFieldKind::Named { name, .. } => {
                if !field.enum_values.is_empty() {
                    return Err(TemplateError::Validation(
                        "composite fields cannot carry scalar enum labels".into(),
                    ));
                }
                self.charge_metadata(name.len() + 64)?;
                if expanded.presentation.is_none()
                    && let Some(presentation) = self.types.presentation(name)
                {
                    self.charge_metadata(presentation.retained_size())?;
                    expanded.presentation = Some(presentation.clone());
                }
                TemplateFieldKind::Named {
                    name: name.clone(),
                    resolved: Some(Box::new(self.named_layout(name, stack, depth)?)),
                }
            }
            TemplateFieldKind::NamedScalar { name, .. } => {
                let dtype = self
                    .types
                    .scalar_type(name)
                    .map_err(|error| TemplateError::Validation(error.to_string()))?;
                let labels = self.types.labels(name);
                self.charge_metadata(
                    name.len()
                        + 64
                        + labels
                            .iter()
                            .map(|(key, value)| key.len() + value.len() + 64)
                            .sum::<usize>(),
                )?;
                if !labels.is_empty() && !field.enum_values.is_empty() {
                    return Err(TemplateError::Validation(format!(
                        "field `{}` cannot override named enum labels",
                        field.id
                    )));
                }
                if !labels.is_empty() {
                    expanded.enum_values = labels;
                }
                let declared = format!("Declared type: {name} ({})", dtype.name());
                expanded.description = Some(match &field.description {
                    Some(description) if description.len() + declared.len() < 4096 => {
                        format!("{description}\n{declared}")
                    }
                    Some(description) => description.clone(),
                    None => declared,
                });
                TemplateFieldKind::NamedScalar {
                    name: name.clone(),
                    resolved: Some(dtype),
                    flags: self.types.is_flags(name),
                }
            }
            TemplateFieldKind::Use {
                definition,
                layout,
                size,
            } => {
                let Some(fields) = self.definitions.get(definition) else {
                    return Err(TemplateError::Validation(format!(
                        "field `{}` references unknown definition `{definition}`",
                        field.id
                    )));
                };
                if stack.iter().any(|name| name == definition) {
                    return Err(TemplateError::Validation(format!(
                        "circular definition reference `{definition}`"
                    )));
                }
                stack.push(definition.clone());
                let expanded = self.expand_fields(fields, stack, depth + 1)?;
                stack.pop();
                match layout {
                    TemplateUseLayout::Struct => TemplateFieldKind::Struct {
                        size: *size,
                        fields: expanded,
                    },
                    TemplateUseLayout::Sequence if size.is_none() => {
                        TemplateFieldKind::Sequence { fields: expanded }
                    }
                    TemplateUseLayout::Sequence => {
                        return Err(TemplateError::Validation(format!(
                            "field `{}` cannot set size on a sequence layout",
                            field.id
                        )));
                    }
                }
            }
            TemplateFieldKind::Struct { size, fields } => TemplateFieldKind::Struct {
                size: *size,
                fields: self.expand_fields(fields, stack, depth + 1)?,
            },
            TemplateFieldKind::Sequence { fields } => TemplateFieldKind::Sequence {
                fields: self.expand_fields(fields, stack, depth + 1)?,
            },
            TemplateFieldKind::Loop {
                condition,
                max_iterations,
                item,
                step,
                post_test,
            } => TemplateFieldKind::Loop {
                condition: condition.clone(),
                max_iterations: *max_iterations,
                post_test: *post_test,
                item: Box::new(self.expand_field(item, stack, depth + 1)?),
                step: step
                    .as_ref()
                    .map(|step| self.expand_field(step, stack, depth + 1).map(Box::new))
                    .transpose()?,
            },
            TemplateFieldKind::Conditional {
                condition,
                then,
                otherwise,
            } => TemplateFieldKind::Conditional {
                condition: condition.clone(),
                then: Box::new(self.expand_field(then, stack, depth + 1)?),
                otherwise: otherwise
                    .as_deref()
                    .map(|branch| self.expand_field(branch, stack, depth + 1).map(Box::new))
                    .transpose()?,
            },
            TemplateFieldKind::Switch {
                selector,
                cases,
                default,
                strict,
                size,
            } => TemplateFieldKind::Switch {
                selector: selector.clone(),
                cases: cases
                    .iter()
                    .map(|case| {
                        Ok(TemplateSwitchCase {
                            value: case.value,
                            fields: self.expand_fields(&case.fields, stack, depth + 1)?,
                        })
                    })
                    .collect::<Result<_, TemplateError>>()?,
                default: self.expand_fields(default, stack, depth + 1)?,
                strict: *strict,
                size: *size,
            },
            TemplateFieldKind::Repeat {
                count,
                item,
                stride,
                count_from,
            } => TemplateFieldKind::Repeat {
                count: *count,
                item: Box::new(self.expand_field(item, stack, depth + 1)?),
                stride: *stride,
                count_from: count_from.clone(),
            },
            TemplateFieldKind::RepeatUntil {
                max_count,
                sentinel_hex,
                item,
            } => TemplateFieldKind::RepeatUntil {
                max_count: *max_count,
                sentinel_hex: sentinel_hex.clone(),
                item: Box::new(self.expand_field(item, stack, depth + 1)?),
            },
            TemplateFieldKind::CountedRepeat {
                max_count,
                count_dtype,
                item,
            } => TemplateFieldKind::CountedRepeat {
                max_count: *max_count,
                count_dtype: *count_dtype,
                item: Box::new(self.expand_field(item, stack, depth + 1)?),
            },
            TemplateFieldKind::RepeatRecords {
                max_count,
                count,
                count_from,
                item,
            } => TemplateFieldKind::RepeatRecords {
                max_count: *max_count,
                count: *count,
                count_from: count_from.clone(),
                item: Box::new(self.expand_field(item, stack, depth + 1)?),
            },
            TemplateFieldKind::BitmaskRepeat {
                mask_dtype,
                mask,
                item,
            } => TemplateFieldKind::BitmaskRepeat {
                mask_dtype: *mask_dtype,
                mask: *mask,
                item: Box::new(self.expand_field(item, stack, depth + 1)?),
            },
            kind => kind.clone(),
        };
        Ok(TemplateField { kind, ..expanded })
    }
    fn charge_metadata(&mut self, bytes: usize) -> Result<(), TemplateError> {
        self.retained_bytes = self
            .retained_bytes
            .checked_add(bytes)
            .filter(|size| *size <= super::template::MAX_TEMPLATE_RESULT_JSON_BYTES)
            .ok_or(TemplateError::ExpansionLimit {
                limit: super::template::MAX_TEMPLATE_RESULT_JSON_BYTES,
            })?;
        Ok(())
    }

    fn named_layout(
        &mut self,
        name: &str,
        stack: &mut Vec<String>,
        depth: u32,
    ) -> Result<TemplateFieldKind, TemplateError> {
        match self.types.shape(name).map_err(type_error)? {
            crate::NamedTypeShape::Record(fields) | crate::NamedTypeShape::Union(fields) => {
                let overlapping = matches!(
                    self.types.shape(name).map_err(type_error)?,
                    crate::NamedTypeShape::Union(_)
                );
                let mut at = 0;
                let mut expanded = Vec::new();
                for field in fields {
                    let mut child = named_field(&field.name, &field.type_name, at);
                    child.name = field.display_name().into();
                    child.description = field.description.clone();
                    expanded.push(self.expand_field(&child, stack, depth + 1)?);
                    if !overlapping {
                        at += self.types.byte_size(&field.type_name).map_err(type_error)?;
                    }
                }
                if overlapping {
                    at = self.types.byte_size(name).map_err(type_error)?;
                }
                Ok(TemplateFieldKind::Struct {
                    size: (at != 0).then_some(at),
                    fields: expanded,
                })
            }
            crate::NamedTypeShape::Array { element, count } => {
                let child = named_field("item", element, 0);
                let item = Box::new(self.expand_field(&child, stack, depth + 1)?);
                Ok(TemplateFieldKind::Repeat {
                    count: count as u64,
                    item,
                    stride: Some(self.types.byte_size(element).map_err(type_error)?),
                    count_from: None,
                })
            }
            crate::NamedTypeShape::Bitfield { storage, slices } => {
                self.charge_metadata(
                    serde_json::to_vec(slices)
                        .map_err(|error| TemplateError::Validation(error.to_string()))?
                        .len(),
                )?;
                Ok(TemplateFieldKind::Bitfield {
                    dtype: storage,
                    slices: slices.to_vec(),
                })
            }
            crate::NamedTypeShape::Scalar(_) => unreachable!("scalars use named_scalar"),
        }
    }
}

fn type_error(error: crate::NamedTypeError) -> TemplateError {
    TemplateError::Validation(error.to_string())
}

fn named_field(id: &str, name: &str, at: u64) -> TemplateField {
    TemplateField {
        id: id.into(),
        name: id.into(),
        at,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: BTreeMap::new(),
        when: None,
        kind: TemplateFieldKind::Named {
            name: name.into(),
            resolved: None,
        },
    }
}
