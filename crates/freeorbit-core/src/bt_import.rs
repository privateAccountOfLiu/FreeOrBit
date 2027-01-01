//! Bounded, non-executing importer for a declaration subset of Binary Templates.
use crate::{ByteOrder, TemplateDocument, compile_template};
use thiserror::Error;

mod lexer;
mod lower;
mod parser;

pub const MAX_BT_SOURCE_BYTES: usize = 256 * 1024;

#[derive(Debug, Error)]
pub enum BtImportError {
    #[error("Binary Template source exceeds {limit} bytes")]
    SourceLimit { limit: usize },
    #[error("line {line}, column {column}: {message}")]
    Syntax {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("converted template: {0}")]
    Template(#[from] crate::TemplateError),
    #[error("converted template array: {0}")]
    Array(#[from] crate::TemplateArrayError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Location {
    line: usize,
    column: usize,
}
impl Location {
    fn error(self, message: impl Into<String>) -> BtImportError {
        BtImportError::Syntax {
            line: self.line,
            column: self.column,
            message: message.into(),
        }
    }
}

/// Translates supported declarations to schema-v1 JSON data without running
/// the source, opening includes or reading the selected binary document.
/// `initial_order` is the file's byte order before an explicit endian call.
pub fn import_bt_template(
    source: &str,
    name: &str,
    initial_order: ByteOrder,
) -> Result<TemplateDocument, BtImportError> {
    if source.len() > MAX_BT_SOURCE_BYTES {
        return Err(BtImportError::SourceLimit {
            limit: MAX_BT_SOURCE_BYTES,
        });
    }
    let parsed = parser::parse(lexer::lex(source)?, initial_order)?;
    let document = lower::convert(parsed, name)?;
    compile_template(document.clone())?;
    Ok(document)
}

/// Exports an explicit uniform-array configuration for a non-GUI paging host.
/// This does not install a template or infer a stride from record bytes.
pub fn import_bt_template_array(
    source: &str,
    name: &str,
    array: &str,
    initial_order: ByteOrder,
) -> Result<crate::TemplateArrayDefinition, BtImportError> {
    if source.len() > MAX_BT_SOURCE_BYTES {
        return Err(BtImportError::SourceLimit {
            limit: MAX_BT_SOURCE_BYTES,
        });
    }
    let parsed = parser::parse(lexer::lex(source)?, initial_order)?;
    lower::convert_array(parsed, name, array)
}
