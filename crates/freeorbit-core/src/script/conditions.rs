//! Shared pure predicates for branches, loops and assertions.
use super::{ScriptError, parsing, value::value_error, variables::Variables};
const MAX_CONDITION_BYTES: usize = 1024;
pub(super) fn validate(source: &str, line: usize) -> Result<(), ScriptError> {
    if source.is_empty() || source.len() > MAX_CONDITION_BYTES {
        return Err(value_error(
            line,
            "condition requires 1..1024 bytes of expression text",
        ));
    }
    super::value_expr::validate_syntax(source).map_err(|message| value_error(line, message))
}
pub(super) fn evaluate(
    source: &str,
    line: usize,
    variables: &Variables,
) -> Result<bool, ScriptError> {
    parsing::value(source, line, variables)?
        .truthy()
        .map_err(|message| value_error(line, message))
}
