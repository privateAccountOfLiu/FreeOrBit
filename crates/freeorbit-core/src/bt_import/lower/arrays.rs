//! Explicit export of one selected root array, without changing installed JSON
//! import semantics or expanding the array to locate any following fields.
use super::*;
use crate::TemplateArrayDefinition;

pub(in crate::bt_import) fn convert_array(
    parsed: Parsed<'_>,
    name: &str,
    array: &str,
) -> Result<TemplateArrayDefinition, BtImportError> {
    let mut lower = Lower::new(&parsed);
    let index = parsed
        .fields
        .iter()
        .position(|statement| matches!(statement,Statement::Field(p) if p.member.name.text==array))
        .ok_or_else(|| {
            Location { line: 1, column: 1 }
                .error("selected array must be a direct top-level declaration")
        })?;
    let Statement::Field(placement) = &parsed.fields[index] else {
        unreachable!()
    };
    let member = &placement.member;
    let at = member.name.at;
    if !lower.is_uniform(member.ty) {
        return Err(at.error(
            "selected array layout depends on its own bytes; use variable-layout indexing instead",
        ));
    }
    let (fields, mut declarations) =
        lower.scope_parts(&parsed.fields[..index], BTreeMap::new(), None, 0)?;
    let (count, count_from) = match &member.count {
        Some(Count::Literal(count, _)) => (*count, None),
        Some(Count::Field(reference)) => {
            let (source, max) = lower.record_count_source(reference, &declarations)?;
            (max, Some(source))
        }
        Some(Count::ViewLength { expression, .. }) => {
            (MAX_BT_VIEW_EXTENT, Some(view_length_source(expression)))
        }
        Some(Count::Expression {
            expression,
            fields,
            cursor,
            ..
        }) => (
            MAX_BT_VIEW_EXTENT,
            Some(lower.expression_count_source(expression, fields, *cursor, &declarations)?),
        ),
        None => return Err(at.error("selected declaration is not an array")),
    };
    let single = Member {
        name: member.name,
        ty: member.ty,
        count: None,
        bit_width: member.bit_width,
        presentation: member.presentation.clone(),
    };
    let item = lower.placement(
        &single,
        placement.order.expect("root byte order"),
        &mut declarations,
        0,
        false,
    )?;
    let definition = TemplateArrayDefinition {
        sequential_prefix: true,
        prefix: TemplateDocument {
            schema_version: 1,
            id: "import.bt.array_prefix".into(),
            name: format!(
                "{}: array prefix",
                name.chars().take(64).collect::<String>()
            ),
            matchers: Vec::new(),
            definitions: lower.definitions,
            types: lower.types,
            fields,
        },
        item,
        count,
        count_from,
        offset: None,
        notes: parsed
            .display_calls
            .iter()
            .map(|call| format!("010 Editor display call (not applied): {call}"))
            .collect(),
    };
    definition.validate()?;
    Ok(definition)
}
