//! Deterministic bounded library linking; no filesystem or host capabilities.
use super::ScriptError;

mod imports;
mod linker;
mod locations;
pub(super) use imports::validate_sources;
pub use imports::{ScriptImport, script_imports, validate_script_module_path};
pub(super) use linker::link;
pub(super) use locations::{LinkedSource, SourceRange};

pub const MAX_SCRIPT_MODULES: usize = 32;
pub const MAX_SCRIPT_IMPORT_DEPTH: usize = 16;
pub(super) const MAX_IMPORTS: usize = 128;

pub(super) fn syntax(line: usize, message: impl Into<String>) -> ScriptError {
    ScriptError::Syntax {
        line,
        message: message.into(),
    }
}
pub(super) fn module_error(name: Option<&str>, error: ScriptError) -> ScriptError {
    let line = match error {
        ScriptError::Syntax { line, .. } => line,
        _ => return error,
    };
    match name {
        Some(module) => ScriptError::Module {
            module: module.into(),
            line,
            error: Box::new(error),
        },
        None => error,
    }
}
