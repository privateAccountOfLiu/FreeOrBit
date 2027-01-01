//! Variable assignment and typed reads, separate from interpreter orchestration.
use super::{MAX_SCRIPT_RESULT_BYTES, ScriptEnvironment, ScriptError, ScriptValue};
use super::{
    operations::{read_scalar, scalar_at_base, scalar_size, valid_variable_name},
    parsing::{number, value, words},
    results::{self, PublishContext, PublishedResults},
    value::value_error,
    variables::Variables,
};
use crate::{ByteView, ScalarType};
use std::collections::BTreeMap;

pub(super) struct AssignmentContext<'a, V> {
    pub view: &'a V,
    pub overlay: &'a BTreeMap<u64, u8>,
    pub variables: &'a mut Variables,
    pub cursor: &'a mut u64,
    pub accessed: &'a mut usize,
    pub access_limit: usize,
    pub environment: Option<&'a ScriptEnvironment>,
}
pub(super) fn requires_read(rest: &str) -> bool {
    rest.split_whitespace()
        .nth(1)
        .is_some_and(|command| command.to_ascii_lowercase().starts_with("read_"))
}
pub(super) fn binding(rest: &str, line: usize) -> Result<(&str, &str), ScriptError> {
    let (name, expression) = rest.split_once(char::is_whitespace).ok_or_else(|| {
        value_error(
            line,
            "let expects NAME EXPRESSION or NAME READ_COMMAND ARGUMENTS",
        )
    })?;
    if !valid_variable_name(name) || name.len() > 128 {
        return Err(value_error(
            line,
            "variable name must be an identifier of at most 128 bytes",
        ));
    }
    Ok((name, expression.trim()))
}

/// Unlike ordinary assignment, this has no cursor, view or host context.
pub(super) fn run_value_only(
    rest: &str,
    line: usize,
    variables: &mut Variables,
) -> Result<(), ScriptError> {
    let (name, expression) = binding(rest, line)?;
    let assigned = value(expression, line, variables)?;
    variables.assign(name.into(), assigned, line)
}

pub(super) fn run<V: ByteView>(
    rest: &str,
    line: usize,
    context: &mut AssignmentContext<'_, V>,
) -> Result<(), ScriptError> {
    let (name, expression) = binding(rest, line)?;
    let first = expression
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let base = scalar_at_base(&first);
    let assigned = if matches!(first.as_str(), "read_typed" | "read_typed_at") {
        let absolute = first == "read_typed_at";
        let args = words(expression, if absolute { 3 } else { 2 }, line)?;
        let type_name = context
            .variables
            .type_name(args[1])
            .map_err(|error| value_error(line, error.to_string()))?;
        let count = super::type_codec::size(context.variables.types(), &type_name)
            .map_err(|message| value_error(line, message))?;
        let offset = if absolute {
            number(args[2], line, context.variables)?
        } else {
            *context.cursor
        };
        super::operations::check_range(context.view.len(), offset, count, line)?;
        super::operations::charge(context.accessed, count, context.access_limit)?;
        let mut bytes = super::operations::read_exact(context.view, offset, count, line)?;
        super::operations::apply_overlay(context.overlay, offset, &mut bytes);
        let assigned = super::type_codec::decode(context.variables.types(), &type_name, &bytes)
            .map_err(|message| value_error(line, message))?;
        if !absolute {
            *context.cursor = offset + count as u64;
        }
        assigned
    } else if first == "read_bytes" || first == "read_bytes_next" {
        let sequential = first.ends_with("_next");
        let args = words(expression, if sequential { 2 } else { 3 }, line)?;
        let offset = if sequential {
            *context.cursor
        } else {
            number(args[1], line, context.variables)?
        };
        let count = super::operations::length(
            args[if sequential { 1 } else { 2 }],
            line,
            context.variables,
        )?;
        if count > super::MAX_SCRIPT_VALUE_BYTES {
            return Err(ScriptError::ValueBytesLimit {
                limit: super::MAX_SCRIPT_VALUE_BYTES,
            });
        }
        super::operations::check_range(context.view.len(), offset, count, line)?;
        super::operations::charge(context.accessed, count, context.access_limit)?;
        let mut bytes = super::operations::read_exact(context.view, offset, count, line)?;
        super::operations::apply_overlay(context.overlay, offset, &mut bytes);
        if sequential {
            *context.cursor = offset + count as u64;
        }
        ScriptValue::Bytes { value: bytes }
    } else if scalar_size(&first).is_some() || base.is_some() {
        let args = words(expression, if base.is_some() { 2 } else { 1 }, line)?;
        let command = base.unwrap_or(&first);
        let offset = if base.is_some() {
            number(args[1], line, context.variables)?
        } else {
            *context.cursor
        };
        let raw = read_scalar(
            context.view,
            context.overlay,
            command,
            offset,
            line,
            context.accessed,
            context.access_limit,
        )?;
        let dtype =
            serde_json::from_value::<ScalarType>(serde_json::Value::String(command[5..].into()))
                .map_err(|_| value_error(line, "invalid typed read"))?;
        let value =
            ScriptValue::scalar(dtype, raw).map_err(|message| value_error(line, message))?;
        if base.is_none() {
            *context.cursor = offset + scalar_size(command).expect("validated type") as u64;
        }
        value
    } else if first.starts_with("read_") {
        let publication = first.replacen("read_", "publish_", 1);
        if !results::requires_read(&publication) {
            return Err(value_error(line, "unsupported variable read command"));
        }
        let (_, args) = expression
            .split_once(char::is_whitespace)
            .ok_or_else(|| value_error(line, "text/bytes read requires a length or range"))?;
        let mut temporary = PublishedResults::new(MAX_SCRIPT_RESULT_BYTES);
        results::run(
            &publication,
            &format!("{name} {args}"),
            line,
            &mut PublishContext {
                view: context.view,
                overlay: context.overlay,
                variables: context.variables,
                accessed: context.accessed,
                access_limit: context.access_limit,
                cursor: context.cursor,
                published: &mut temporary,
            },
        )?;
        ScriptValue::publication(&temporary.values()[0].value)
            .map_err(|message| value_error(line, message))?
    } else if expression.eq_ignore_ascii_case("tell") {
        (*context.cursor).into()
    } else if expression.eq_ignore_ascii_case("session_length") {
        if context.environment.is_some() {
            super::runtime::require_environment(context.environment, line, "inspect_session")?;
        }
        context.view.len().into()
    } else if expression.eq_ignore_ascii_case("region_count") {
        let environment =
            super::runtime::require_environment(context.environment, line, "inspect_regions")?;
        (environment.regions.len() as u64).into()
    } else {
        value(expression, line, context.variables)?
    };
    context.variables.assign(name.into(), assigned, line)
}
