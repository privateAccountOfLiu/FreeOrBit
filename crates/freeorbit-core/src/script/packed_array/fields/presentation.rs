//! Render against the decoded page, never the native view or display strings.
use super::*;
use crate::{
    Diagnostic, DiagnosticSeverity, NamedTypeShape, TemplatePresentation,
    structure::presentation::renderer::{self, ReadKind, Value},
};

pub(super) fn apply(
    types: &NamedTypeRegistry,
    name: &str,
    value: &ScriptValue,
    field: &mut StructureField,
    budget: &mut PublishedResults,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), PackedArrayError> {
    match (types.shape(name)?, value) {
        (
            NamedTypeShape::Record(members) | NamedTypeShape::Union(members),
            ScriptValue::Record { fields },
        ) => {
            for (member, child) in members.iter().zip(&mut field.children) {
                apply(
                    types,
                    &member.type_name,
                    &fields[&member.name],
                    child,
                    budget,
                    diagnostics,
                )?;
            }
        }
        (NamedTypeShape::Array { element, .. }, ScriptValue::Array { values }) => {
            for (value, child) in values.iter().zip(&mut field.children) {
                apply(types, element, value, child, budget, diagnostics)?;
            }
        }
        _ => {}
    }
    let Some(text) = types.presentation(name) else {
        return Ok(());
    };
    render(text, value, field, budget, diagnostics)
}

fn render(
    text: &TemplatePresentation,
    record: &ScriptValue,
    field: &mut StructureField,
    budget: &mut PublishedResults,
    diagnostics: &mut Vec<Diagnostic>,
) -> Result<(), PackedArrayError> {
    let mut read = |name: &str, members: &[String], kind| {
        let mut value = if text.scalar {
            if name != "raw" || !members.is_empty() {
                return None;
            }
            record
        } else {
            let ScriptValue::Record { fields } = record else {
                return None;
            };
            fields.get(name)?
        };
        for member in members {
            let ScriptValue::Record { fields } = value else {
                return None;
            };
            value = fields.get(member)?;
        }
        match kind {
            ReadKind::Integer => value.integer().ok().map(Value::Integer),
            ReadKind::Float => value.number().ok().map(Value::Float),
            ReadKind::Ascii => {
                let ScriptValue::Array { values } = value else {
                    return None;
                };
                let bytes = values
                    .iter()
                    .map(|value| {
                        let value = value.integer().ok()?;
                        (-128..=255).contains(&value).then_some(value as u8)
                    })
                    .collect::<Option<Vec<_>>>()?;
                renderer::ascii(&bytes).map(Value::Ascii)
            }
        }
    };
    let scalar = text.scalar;
    for (parts, comment) in [(&text.value, false), (&text.comment, true)] {
        if parts.is_empty() {
            continue;
        }
        if let Some(text) = renderer::render(parts, &mut read) {
            budget
                .charge_field_description(&text)
                .map_err(|e| PackedArrayError::Value(e.to_string()))?;
            if comment && !text.is_empty() {
                let description = field.description.get_or_insert_with(String::new);
                if !description.is_empty() {
                    description.push_str("\n\n");
                }
                description.push_str(&text);
            } else if !comment {
                if scalar {
                    field.display_value = Some(text);
                } else {
                    field.value = text;
                }
            }
        } else {
            let diagnostic = Diagnostic {
                path: field.path.clone(),
                offset: field.offset,
                message: if comment {
                    if scalar {
                        "scalar comment text is unavailable"
                    } else {
                        "record comment text is unavailable"
                    }
                } else {
                    if scalar {
                        "scalar value text is unavailable"
                    } else {
                        "record value text is unavailable"
                    }
                }
                .into(),
                severity: DiagnosticSeverity::Warning,
            };
            budget
                .charge_field_description(&diagnostic.path)
                .and_then(|()| budget.charge_field_description(&diagnostic.message))
                .map_err(|e| PackedArrayError::Value(e.to_string()))?;
            diagnostics.push(diagnostic);
        }
    }
    Ok(())
}
