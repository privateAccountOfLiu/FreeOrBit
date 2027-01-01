//! Count private expanded named-layout caches too: serde intentionally skips
//! those compiler-only fields, but retained readers still own their memory.
use super::*;

pub(super) fn size(
    item: &TemplateField,
    source: Option<&TemplateValueSource>,
    scopes: &[FieldBindings],
    limit: usize,
) -> Result<usize, TemplateArrayError> {
    let mut remaining = limit;
    charge(&(item, source), &mut remaining)?;
    hidden(&item.kind, &mut remaining)?;
    fn captures(scope: &FieldBindings) -> usize {
        scope.iter().fold(0usize, |sum, (name, value)| {
            sum.saturating_add(96 + name.len())
                .saturating_add(match value {
                    Some(FieldBinding::Members(m)) => captures(m),
                    _ => 0,
                })
        })
    }
    let bytes = scopes
        .iter()
        .map(captures)
        .fold(0usize, usize::saturating_add);
    remaining = remaining.checked_sub(bytes).ok_or_else(exceeded)?;
    Ok(limit - remaining)
}

fn charge(value: &impl Serialize, remaining: &mut usize) -> Result<(), TemplateArrayError> {
    let bytes =
        crate::structure::template::serialized_size(value, *remaining).ok_or_else(exceeded)?;
    *remaining -= bytes;
    Ok(())
}
fn hidden(kind: &TemplateFieldKind, remaining: &mut usize) -> Result<(), TemplateArrayError> {
    match kind {
        TemplateFieldKind::Conditional {
            then, otherwise, ..
        } => {
            hidden(&then.kind, remaining)?;
            if let Some(otherwise) = otherwise {
                hidden(&otherwise.kind, remaining)?;
            }
        }
        TemplateFieldKind::Loop { item, step, .. } => {
            hidden(&item.kind, remaining)?;
            if let Some(step) = step {
                hidden(&step.kind, remaining)?;
            }
        }
        TemplateFieldKind::Named {
            resolved: Some(layout),
            ..
        } => {
            charge(layout, remaining)?;
            hidden(layout, remaining)?;
        }
        TemplateFieldKind::Struct { fields, .. } | TemplateFieldKind::Sequence { fields } => {
            for field in fields {
                hidden(&field.kind, remaining)?;
            }
        }
        TemplateFieldKind::Switch { cases, default, .. } => {
            for field in cases.iter().flat_map(|case| &case.fields).chain(default) {
                hidden(&field.kind, remaining)?;
            }
        }
        TemplateFieldKind::RecordArray { item, .. }
        | TemplateFieldKind::Repeat { item, .. }
        | TemplateFieldKind::RepeatRecords { item, .. }
        | TemplateFieldKind::RepeatUntil { item, .. }
        | TemplateFieldKind::CountedRepeat { item, .. }
        | TemplateFieldKind::BitmaskRepeat { item, .. } => hidden(&item.kind, remaining)?,
        _ => {}
    }
    Ok(())
}
fn exceeded() -> TemplateArrayError {
    invalid("record array readers exceed the shared 1 MiB retained-data budget")
}
