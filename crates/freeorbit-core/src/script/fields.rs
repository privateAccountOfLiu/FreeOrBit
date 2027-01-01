//! Field commands coordinate one bounded read, an owned value and its range tree.
//! Layouts remain in the shared registry; presentation and commits live elsewhere.
pub(in crate::script) mod observation;

use super::{
    ScriptError, ScriptValue,
    operations::{apply_overlay, charge, check_range, length, read_exact, valid_variable_name},
    parsing::{expression_arguments, words},
    results::{self, PublishContext},
    structure, type_codec,
    value::value_error,
};
use crate::{ByteView, NamedTypeShape};

pub(super) fn is_command(command: &str) -> bool {
    command == "field_array" || structure::publication(command).is_some()
}

pub(super) fn run<V: ByteView>(
    command: &str,
    rest: &str,
    line: usize,
    context: &mut PublishContext<'_, V>,
) -> Result<(String, ScriptValue), ScriptError> {
    if !matches!(command, "field" | "field_array") {
        return scalar_or_text(command, rest, line, context);
    }
    let (args, count) = if command == "field_array" {
        let (args, expression) = expression_arguments(rest, 2, line)?;
        (args, Some(length(expression, line, context.variables)?))
    } else {
        (words(rest, 2, line)?, None)
    };
    let name = args[0];
    if !valid_variable_name(name) || name.len() > 128 {
        return Err(value_error(
            line,
            "field name must be an identifier of at most 128 bytes",
        ));
    }
    let type_name = context
        .variables
        .type_name(args[1])
        .map_err(|error| value_error(line, error.to_string()))?;
    let types = context.variables.types();
    if count.is_none() && matches!(types.shape(&type_name), Ok(NamedTypeShape::Scalar(_))) {
        // Preserve scalar output/enum annotations and its established budgets.
        return scalar_or_text(command, rest, line, context);
    }
    let (size, nodes) = match count {
        Some(count) => (
            type_codec::array_size(types, &type_name, count)
                .map_err(|message| value_error(line, message))?,
            types
                .expanded_nodes(&type_name)
                .map_err(|error| value_error(line, error.to_string()))?
                * count as u64
                + 1,
        ),
        None => (
            type_codec::size(types, &type_name).map_err(|message| value_error(line, message))?,
            types
                .expanded_nodes(&type_name)
                .map_err(|error| value_error(line, error.to_string()))?,
        ),
    };
    context.published.check_field_nodes(nodes)?;
    let offset = *context.cursor;
    check_range(context.view.len(), offset, size, line)?;
    charge(context.accessed, size, context.access_limit)?;
    // Empty layouts must work at EOF and on native backends which reject an
    // empty read buffer. A zero-byte declaration performs no backend call.
    let mut bytes = if size == 0 {
        Vec::new()
    } else {
        read_exact(context.view, offset, size, line)?
    };
    apply_overlay(context.overlay, offset, &mut bytes);
    let value = match count {
        Some(count) => type_codec::decode_array(types, &type_name, count, &bytes),
        None => type_codec::decode(types, &type_name, &bytes),
    }
    .map_err(|message| value_error(line, message))?;
    let path = context.published.field_path(name);
    let depth = context.published.structure_depth();
    let at = observation::Location {
        name,
        offset,
        path,
        depth,
    };
    let mut observer = observation::Observer {
        types,
        published: context.published,
        line,
    };
    let field = match count {
        Some(count) => observer.array(
            &type_name,
            count,
            &value,
            &format!("{type_name}[{count}]"),
            at,
        )?,
        None => observer.named(&type_name, &value, at)?,
    };
    observer.published.append_field(field);
    *context.cursor = offset + size as u64;
    Ok((name.into(), value))
}

fn scalar_or_text<V: ByteView>(
    command: &str,
    rest: &str,
    line: usize,
    context: &mut PublishContext<'_, V>,
) -> Result<(String, ScriptValue), ScriptError> {
    results::run(
        structure::publication(command).expect("classified field"),
        rest,
        line,
        context,
    )?;
    context.published.promote_field(line)
}
