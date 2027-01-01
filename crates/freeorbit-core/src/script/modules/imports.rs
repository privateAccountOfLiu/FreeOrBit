use super::{MAX_IMPORTS, MAX_SCRIPT_MODULES, ScriptError, syntax};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptImport {
    pub module: String,
    pub line: usize,
    pub alias: Option<String>,
}

/// Imports use quoted, relative slash-separated paths. Parent traversal,
/// platform prefixes and alternate separator spellings are not accepted.
pub fn validate_script_module_path(path: &str) -> Result<(), String> {
    if path.is_empty()
        || path.len() > 256
        || path.starts_with('/')
        || path
            .chars()
            .any(|c| c.is_control() || "\\:*?\"<>|".contains(c))
        || path.split('/').any(|part| {
            part.is_empty()
                || part == "."
                || part == ".."
                || part.ends_with(['.', ' '])
                || reserved_component(part)
        })
        || !path.ends_with(".fobscript")
    {
        return Err("module path must be a relative .fobscript path using /, without traversal or platform prefixes".into());
    }
    Ok(())
}

fn reserved_component(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(
                stem.get(3..),
                Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
            )
}

/// Discover imports without executing or opening anything. Compile still owns
/// full block validation; imports must be outside all executable/type blocks.
pub fn script_imports(source: &str) -> Result<Vec<ScriptImport>, ScriptError> {
    let mut imports = Vec::new();
    let mut blocks = Vec::new();
    for (index, raw) in source.lines().enumerate() {
        let raw = if index == 0 {
            raw.strip_prefix('\u{feff}').unwrap_or(raw)
        } else {
            raw
        };
        let text = raw.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let (command, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        let command = command.to_ascii_lowercase();
        let line = index + 1;
        if command == "import" {
            if !blocks.is_empty() || imports.len() == MAX_IMPORTS {
                return Err(syntax(
                    line,
                    "imports must be top-level; at most 128 imports per source",
                ));
            }
            let rest = rest.trim();
            let quoted = rest.strip_prefix('"').ok_or_else(|| {
                syntax(
                    line,
                    "import expects a quoted relative .fobscript path and optional as NAME",
                )
            })?;
            let end = quoted
                .find('"')
                .ok_or_else(|| syntax(line, "unterminated import path"))?;
            let path = &quoted[..end];
            let suffix = quoted[end + 1..].trim();
            let alias = if suffix.is_empty() {
                None
            } else {
                let words: Vec<_> = suffix.split_whitespace().collect();
                if words.len() != 2
                    || !words[0].eq_ignore_ascii_case("as")
                    || words[1].len() > 64
                    || !crate::named_types::identifier(words[1])
                {
                    return Err(syntax(
                        line,
                        "import alias expects as NAME (one identifier, at most 64 bytes)",
                    ));
                }
                Some(words[1].to_owned())
            };
            validate_script_module_path(path).map_err(|e| syntax(line, e))?;
            imports.push(ScriptImport {
                module: path.into(),
                line,
                alias,
            });
        } else if matches!(
            command.as_str(),
            "function"
                | "layout"
                | "union_layout"
                | "enum"
                | "flags"
                | "record_type"
                | "union_type"
                | "struct"
                | "array"
                | "repeat"
                | "if_eq"
                | "if_ne"
                | "if_lt"
                | "if_le"
                | "if_gt"
                | "if_ge"
        ) {
            blocks.push(command);
        } else if matches!(
            command.as_str(),
            "endfunction"
                | "endlayout"
                | "endunion_layout"
                | "endenum"
                | "endflags"
                | "endrecord"
                | "endunion"
                | "endstruct"
                | "endarray"
                | "endrepeat"
                | "endif"
        ) {
            blocks.pop();
        }
    }
    Ok(imports)
}

pub(crate) fn validate_sources(
    source: &str,
    modules: &BTreeMap<String, String>,
    limit: usize,
) -> Result<(), ScriptError> {
    if modules.len() > MAX_SCRIPT_MODULES {
        return Err(syntax(
            1,
            format!("at most {MAX_SCRIPT_MODULES} script modules are allowed"),
        ));
    }
    let mut bytes = source.len();
    for (path, contents) in modules {
        validate_script_module_path(path).map_err(|e| syntax(1, e))?;
        bytes = bytes
            .saturating_add(path.len())
            .saturating_add(contents.len());
    }
    if bytes > limit {
        return Err(ScriptError::SourceLimit { limit });
    }
    Ok(())
}

pub(super) fn validate_library(source: &str) -> Result<(), ScriptError> {
    let mut function = false;
    let mut enumeration = false;
    let mut record = false;
    for (index, raw) in source.lines().enumerate() {
        let raw = if index == 0 {
            raw.strip_prefix('\u{feff}').unwrap_or(raw)
        } else {
            raw
        };
        let text = raw.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let command = text.split_whitespace().next().unwrap().to_ascii_lowercase();
        if !function
            && !enumeration
            && !record
            && !matches!(
                command.as_str(),
                "import"
                    | "typedef"
                    | "enum"
                    | "flags"
                    | "record_type"
                    | "union_type"
                    | "array_type"
                    | "bitfield_type"
                    | "function"
                    | "layout"
                    | "union_layout"
            )
        {
            return Err(syntax(
                index + 1,
                "library modules may only declare imports, functions and types; call a function explicitly to execute operations",
            ));
        }
        match command.as_str() {
            "function" | "layout" | "union_layout" => function = true,
            "endfunction" | "endlayout" | "endunion_layout" => function = false,
            "enum" | "flags" => enumeration = true,
            "endenum" | "endflags" => enumeration = false,
            "record_type" | "union_type" | "bitfield_type" => record = true,
            "endrecord" | "endunion" | "endbitfield" => record = false,
            _ => {}
        }
    }
    Ok(())
}
