//! Format published records without exposing a callback execution context.
use super::*;
use crate::TemplateTextPart;

impl Parser<'_> {
    pub(super) fn apply_presentation(
        &mut self,
        field: &TemplateField,
        bindings: &FieldBindings,
        record: &mut StructureField,
    ) {
        if self.geometry {
            return;
        }
        let Some(presentation) = &field.presentation else {
            return;
        };
        if record.status != FieldStatus::Complete
            || !self.in_read_window(record.offset, record.size)
            || self.stopped()
        {
            return;
        }
        if !presentation.value.is_empty() {
            if let Some(value) =
                self.render_record_text(&presentation.value, bindings, record, presentation.scalar)
            {
                if presentation.scalar {
                    record.display_value = Some(value);
                } else {
                    record.value = value;
                }
            } else {
                self.diagnostic_at(
                    &record.path,
                    record.offset,
                    if presentation.scalar {
                        "scalar value text is unavailable"
                    } else {
                        "record value text is unavailable"
                    },
                    DiagnosticSeverity::Warning,
                );
            }
        }
        if !presentation.comment.is_empty() && !self.stopped() {
            if let Some(comment) = self.render_record_text(
                &presentation.comment,
                bindings,
                record,
                presentation.scalar,
            ) {
                if !comment.is_empty() {
                    let description = record.description.get_or_insert_with(String::new);
                    if !description.is_empty() {
                        description.push_str("\n\n");
                    }
                    description.push_str(&comment);
                }
            } else {
                self.diagnostic_at(
                    &record.path,
                    record.offset,
                    if presentation.scalar {
                        "scalar comment text is unavailable"
                    } else {
                        "record comment text is unavailable"
                    },
                    DiagnosticSeverity::Warning,
                );
            }
        }
    }

    fn render_record_text(
        &mut self,
        parts: &[TemplateTextPart],
        bindings: &FieldBindings,
        record: &StructureField,
        scalar: bool,
    ) -> Option<String> {
        use super::super::presentation::renderer::{self, ReadKind, Value};
        renderer::render(parts, |field, members, kind| match kind {
            ReadKind::Integer => member_integer(field, members, bindings).map(Value::Integer),
            ReadKind::Float => {
                if !scalar {
                    member_path(record, field, members)?;
                }
                let FieldBinding::Float(value) = bindings::lookup(bindings, field, members)? else {
                    return None;
                };
                Some(Value::Float(*value))
            }
            ReadKind::Ascii => {
                let child = member_path(record, field, members)?;
                if !(1..=super::super::presentation::MAX_ASCII_BYTES).contains(&child.size)
                    || child.offset < record.offset
                    || child.offset.checked_add(child.size)?
                        > record.offset.checked_add(record.size)?
                {
                    return None;
                }
                let (bytes, status) = self.read_with_severity(
                    child.offset,
                    child.size,
                    &child.path,
                    DiagnosticSeverity::Warning,
                );
                if status != FieldStatus::Complete {
                    return None;
                }
                renderer::ascii(&bytes).map(Value::Ascii)
            }
        })
    }
}

fn member_integer(field: &str, members: &[String], bindings: &FieldBindings) -> Option<i128> {
    let raw = bindings::lookup(bindings, field, members)?.scalar()?;
    let dtype = raw.declared_type;
    Some(if dtype == raw.raw_type {
        i128::from(raw.bits)
    } else {
        let shift = 64 - dtype.size() * 8;
        i128::from(((raw.bits << shift) as i64) >> shift)
    })
}

fn member_path<'a>(
    record: &'a StructureField,
    field: &str,
    members: &[String],
) -> Option<&'a StructureField> {
    let mut node = record;
    for id in std::iter::once(field).chain(members.iter().map(String::as_str)) {
        node = direct_member(node, &format!("{}.", node.path), id)?;
    }
    Some(node)
}

fn direct_member<'a>(
    record: &'a StructureField,
    prefix: &str,
    field: &str,
) -> Option<&'a StructureField> {
    record.children.iter().find(|child| {
        child.status == FieldStatus::Complete && child.path.strip_prefix(prefix) == Some(field)
    })
}
