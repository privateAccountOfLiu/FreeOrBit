use std::path::{Path, PathBuf};

use freeorbit_core::{
    BytesDisplay, ScalarType, TemplateDocument, TemplateField, TemplateFieldKind, compile_template,
};

const MAX_SOURCE_BYTES: u64 = 1024 * 1024;

fn main() {
    if let Err(error) = run() {
        eprintln!("Migration failed: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let mut arguments = std::env::args_os().skip(1);
    let input = arguments
        .next()
        .map(PathBuf::from)
        .ok_or("usage: migrate_python_template <legacy.py> [output.json]")?;
    let output = arguments
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| input.with_extension("json"));
    if arguments.next().is_some() {
        return Err("too many arguments".to_owned());
    }
    let metadata = std::fs::metadata(&input).map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.len() > MAX_SOURCE_BYTES {
        return Err("input must be a regular Python file no larger than 1 MiB".to_owned());
    }
    let source = std::fs::read_to_string(&input).map_err(|error| error.to_string())?;
    let report = migrate(&input, &source)?;
    let document = TemplateDocument {
        schema_version: 1,
        id: template_id(&input),
        name: template_name(&input),
        matchers: Vec::new(),
        definitions: Default::default(),
        types: Default::default(),
        fields: report.fields,
    };
    compile_template(document.clone()).map_err(|error| error.to_string())?;
    let json = serde_json::to_vec_pretty(&document).map_err(|error| error.to_string())?;
    let temporary = output.with_extension("json.tmp");
    std::fs::write(&temporary, json).map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, &output).map_err(|error| error.to_string())?;
    println!(
        "Migrated {} static field(s) to {}",
        document.fields.len(),
        output.display()
    );
    for diagnostic in report.diagnostics {
        eprintln!("warning: {diagnostic}");
    }
    Ok(())
}

struct MigrationReport {
    fields: Vec<TemplateField>,
    diagnostics: Vec<String>,
}

fn migrate(path: &Path, source: &str) -> Result<MigrationReport, String> {
    let mut fields = Vec::new();
    let mut diagnostics = Vec::new();
    let mut saw_entry = false;
    for (line_index, line) in source.lines().enumerate() {
        let line_number = line_index + 1;
        let trimmed = line.trim();
        if trimmed.starts_with("def build_field_tree(") {
            saw_entry = true;
        }
        let Some(call) = static_append_call(trimmed) else {
            if trimmed.contains("out.append(") && !trimmed.contains("FieldNode(") {
                diagnostics.push(format!(
                    "line {line_number}: dynamic or multiline append was not converted"
                ));
            }
            continue;
        };
        match parse_builder_call(call, fields.len()) {
            Ok(field) => fields.push(field),
            Err(error) => diagnostics.push(format!("line {line_number}: {error}")),
        }
    }
    if !saw_entry {
        return Err(format!(
            "{} does not declare build_field_tree(model)",
            path.display()
        ));
    }
    if fields.is_empty() {
        return Err(
            "no supported static builder calls were found; dynamic Python requires manual declarative migration"
                .to_owned(),
        );
    }
    if source.contains("for ") || source.contains("while ") || source.contains("if ") {
        diagnostics.push(
            "control flow is intentionally not executed; review conditions/repeats manually"
                .to_owned(),
        );
    }
    Ok(MigrationReport {
        fields,
        diagnostics,
    })
}

fn static_append_call(line: &str) -> Option<&str> {
    let call = line.strip_prefix("out.append(")?.strip_suffix(')')?;
    (!call.contains("FieldNode(")).then_some(call.trim())
}

fn parse_builder_call(call: &str, index: usize) -> Result<TemplateField, String> {
    let open = call.find('(').ok_or("missing builder call")?;
    let close = call.rfind(')').ok_or("unterminated builder call")?;
    let builder = call[..open].trim();
    let arguments = split_static_arguments(&call[open + 1..close])?;
    let name = parse_string(arguments.first().ok_or("missing field name")?)?;
    let at = parse_integer(arguments.get(1).ok_or("missing field offset")?)?;
    let kind = match builder {
        "u8" => TemplateFieldKind::Scalar {
            dtype: ScalarType::U8,
        },
        "u16_le" => scalar(ScalarType::U16le),
        "u16_be" => scalar(ScalarType::U16be),
        "u32_le" => scalar(ScalarType::U32le),
        "u32_be" => scalar(ScalarType::U32be),
        "u64_le" => scalar(ScalarType::U64le),
        "u64_be" => scalar(ScalarType::U64be),
        "i32_le" => scalar(ScalarType::I32le),
        "i32_be" => scalar(ScalarType::I32be),
        "i64_le" => scalar(ScalarType::I64le),
        "i64_be" => scalar(ScalarType::I64be),
        "f32_le" => scalar(ScalarType::F32le),
        "f32_be" => scalar(ScalarType::F32be),
        "f64_le" => scalar(ScalarType::F64le),
        "f64_be" => scalar(ScalarType::F64be),
        "bytes_hex" => TemplateFieldKind::Bytes {
            length: parse_integer(arguments.get(2).ok_or("missing byte length")?)?,
            display: BytesDisplay::Hex,
            length_from: None,
        },
        _ => return Err(format!("unsupported builder `{builder}`")),
    };
    Ok(TemplateField {
        id: field_id(&name, index),
        name,
        at,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind,
    })
}

fn scalar(dtype: ScalarType) -> TemplateFieldKind {
    TemplateFieldKind::Scalar { dtype }
}

fn split_static_arguments(value: &str) -> Result<Vec<&str>, String> {
    let mut output = Vec::new();
    let mut start = 0;
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in value.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' && quote.is_some() {
            escaped = true;
        } else if matches!(character, '\'' | '"') {
            if quote == Some(character) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(character);
            }
        } else if character == ',' && quote.is_none() {
            output.push(value[start..index].trim());
            start = index + 1;
        }
    }
    if quote.is_some() {
        return Err("unterminated string literal".to_owned());
    }
    output.push(value[start..].trim());
    Ok(output)
}

fn parse_string(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    if bytes.len() < 2 || !matches!(bytes[0], b'\'' | b'"') || bytes[bytes.len() - 1] != bytes[0] {
        return Err("field name must be a static quoted string".to_owned());
    }
    let body = &value[1..value.len() - 1];
    if body.contains('\\') {
        return Err("escaped field names require manual review".to_owned());
    }
    Ok(body.to_owned())
}

fn parse_integer(value: &str) -> Result<u64, String> {
    let value = value.trim().replace('_', "");
    if let Some(hex) = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
    {
        u64::from_str_radix(hex, 16)
            .map_err(|_| "offset/length must be a static integer".to_owned())
    } else {
        value
            .parse()
            .map_err(|_| "offset/length must be a static integer".to_owned())
    }
}

fn template_name(path: &Path) -> String {
    path.file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("Migrated Template")
        .replace(['_', '-'], " ")
}

fn template_id(path: &Path) -> String {
    format!("migrated.{}", field_id(&template_name(path), 0))
}

fn field_id(name: &str, index: usize) -> String {
    let mut id = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.') {
                character.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>();
    while id.contains("__") {
        id = id.replace("__", "_");
    }
    id = id.trim_matches('_').to_owned();
    if id.is_empty() || !id.as_bytes()[0].is_ascii_alphabetic() && id.as_bytes()[0] != b'_' {
        id = format!("field_{index}_{id}");
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_only_static_builder_calls_without_executing_python() {
        let source = r#"
def build_field_tree(model):
    out = []
    out.append(u16_le("magic", 0, model))
    out.append(bytes_hex("stub", 2, 0x3A, model))
    if model.read_byte(0):
        out.append(dynamic_value())
    return out
"#;
        let report = migrate(Path::new("sample.py"), source).unwrap();
        assert_eq!(report.fields.len(), 2);
        assert!(matches!(
            report.fields[0].kind,
            TemplateFieldKind::Scalar {
                dtype: ScalarType::U16le
            }
        ));
        assert!(
            report
                .diagnostics
                .iter()
                .any(|item| item.contains("control flow"))
        );
    }
}
