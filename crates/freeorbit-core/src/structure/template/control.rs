//! A control transfer cannot cross positional/stride storage boundaries.
use super::*;
pub(super) fn validate(fields: &[TemplateField], in_loop: bool) -> Result<(), TemplateError> {
    for field in fields {
        match field.kind.layout() {
            TemplateFieldKind::Conditional {
                then, otherwise, ..
            } => {
                validate(std::slice::from_ref(then.as_ref()), in_loop)?;
                if let Some(otherwise) = otherwise {
                    validate(std::slice::from_ref(otherwise.as_ref()), in_loop)?;
                }
            }
            TemplateFieldKind::Break | TemplateFieldKind::Continue if !in_loop => {
                return invalid(
                    "loop control requires a loop body/step and cannot cross a positional or repeated storage boundary",
                );
            }
            TemplateFieldKind::Loop { item, step, .. } => {
                validate(std::slice::from_ref(item.as_ref()), true)?;
                if let Some(step) = step {
                    validate(std::slice::from_ref(step.as_ref()), true)?;
                }
            }
            TemplateFieldKind::Sequence { fields } => validate(fields, in_loop)?,
            TemplateFieldKind::Switch {
                cases,
                default,
                size,
                ..
            } => {
                for case in cases {
                    validate(&case.fields, in_loop && size.is_none())?;
                }
                validate(default, in_loop && size.is_none())?;
            }
            TemplateFieldKind::Struct { fields, .. } => validate(fields, false)?,
            TemplateFieldKind::Repeat { item, .. }
            | TemplateFieldKind::RepeatRecords { item, .. }
            | TemplateFieldKind::RepeatUntil { item, .. }
            | TemplateFieldKind::CountedRepeat { item, .. }
            | TemplateFieldKind::BitmaskRepeat { item, .. }
            | TemplateFieldKind::RecordArray { item, .. } => {
                validate(std::slice::from_ref(item.as_ref()), false)?;
            }
            _ => {}
        }
    }
    Ok(())
}
