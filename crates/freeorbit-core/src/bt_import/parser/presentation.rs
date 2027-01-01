//! Literal attributes and references to data-only display formatters.
use super::*;

#[derive(Clone, Default)]
pub(in crate::bt_import) struct Presentation {
    pub name: Option<String>,
    pub comment: Option<TextSource>,
    pub value: Option<TextSource>,
    hints: BTreeMap<String, String>,
    pub optimize: Option<bool>,
}

#[derive(Clone)]
pub(in crate::bt_import) enum TextSource {
    Literal(String),
    Callback { name: String, at: Location },
}

impl Presentation {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.comment.is_none()
            && self.value.is_none()
            && self.hints.is_empty()
            && self.optimize.is_none()
    }

    pub fn overlay(&mut self, local: &Self) {
        if let Some(name) = &local.name {
            self.name = Some(name.clone());
        }
        if let Some(comment) = &local.comment {
            self.comment = Some(comment.clone());
        }
        if let Some(value) = &local.value {
            self.value = Some(value.clone());
        }
        self.hints.extend(local.hints.clone());
        if local.optimize.is_some() {
            self.optimize = local.optimize;
        }
    }

    pub fn description(&self, at: Location) -> Result<Option<String>, BtImportError> {
        let mut description = match &self.comment {
            Some(TextSource::Literal(text)) => text.clone(),
            _ => String::new(),
        };
        if !self.hints.is_empty() {
            if !description.trim().is_empty() {
                description.push_str("\n\n");
            }
            description.push_str("010 Editor display hints (not applied): ");
            for (index, (key, value)) in self.hints.iter().enumerate() {
                if index != 0 {
                    description.push_str(", ");
                }
                description.push_str(key);
                description.push('=');
                description.push_str(value);
            }
        }
        if description.len() > 4096 {
            return Err(at.error("combined attribute description exceeds 4096 bytes"));
        }
        Ok((!description.trim().is_empty()).then_some(description))
    }

    pub fn has_text_recipe(&self) -> bool {
        self.value.is_some() || matches!(&self.comment, Some(TextSource::Callback { .. }))
    }
}

impl Parser<'_> {
    pub(super) fn presentation(
        &mut self,
        allow_optimize: bool,
    ) -> Result<Presentation, BtImportError> {
        let mut result = Presentation::default();
        if !self.consume("<") {
            return Ok(result);
        }
        let mut seen = BTreeSet::new();
        loop {
            let key = self.identifier("template attribute")?;
            if !seen.insert(key.text) {
                return Err(key
                    .at
                    .error(format!("duplicate template attribute `{}`", key.text)));
            }
            match key.text {
                "optimize" if !allow_optimize => {
                    return Err(key.at.error("optimize changes layout and is only supported on array declarations or typedefs"));
                }
                "write" => return Err(key.at.error(format!(
                    "template attributes `{}` use custom read/write callbacks, which are not imported",
                    key.text
                ))),
                "size" | "pos" | "localpos" | "edit" | "disasm" => {
                    return Err(key.at.error(format!(
                        "template attribute `{}` changes layout, editing or analysis and is not imported",
                        key.text
                    )));
                }
                "read" | "name" | "comment" | "format" | "style" | "fgcolor" | "bgcolor" | "open" | "hidden" | "optimize" => {}
                _ => return Err(key.at.error(format!("unknown template attribute `{}`", key.text))),
            }
            self.require("=")?;
            let value = self.take();
            match key.text {
                "optimize" => {
                    result.optimize = Some(match value.text {
                        "true" => true,
                        "false" => false,
                        _ => return Err(value.at.error("optimize requires literal true or false")),
                    });
                }
                "read" | "comment" => {
                    let text = if valid_identifier(value.text) && value.text.len() <= 64 {
                        let name = value.text.to_owned();
                        self.callback_refs.entry(name.clone()).or_insert(value.at);
                        TextSource::Callback { name, at: value.at }
                    } else {
                        TextSource::Literal(decode_text(value, key.text)?)
                    };
                    if key.text == "read" {
                        result.value = Some(text);
                    } else {
                        result.comment = Some(text);
                    }
                }
                "name" => {
                    let text = decode_text(value, key.text)?;
                    if text.trim().is_empty()
                        || text.len() > 256
                        || text.chars().any(char::is_control)
                    {
                        return Err(value
                            .at
                            .error("name must be one non-empty line of at most 256 bytes"));
                    }
                    result.name = Some(text);
                }
                name => {
                    let valid = match name {
                        "format" => matches!(
                            value.text,
                            "hex" | "decimal" | "decimalhex" | "octal" | "binary"
                        ),
                        "style" => valid_identifier(value.text) && value.text.len() <= 64,
                        "fgcolor" | "bgcolor" => {
                            literal(value).is_ok_and(|number| number <= 0xff_ffff)
                        }
                        "open" => matches!(value.text, "true" | "false" | "suppress"),
                        "hidden" => matches!(value.text, "true" | "false"),
                        _ => unreachable!("attributes checked above"),
                    };
                    if !valid {
                        return Err(value.at.error(format!(
                            "template attribute `{name}` requires a supported literal; callbacks and expressions are not imported"
                        )));
                    }
                    result.hints.insert(name.into(), value.text.into());
                }
            }
            if self.consume(">") {
                return Ok(result);
            }
            self.require(",")?;
        }
    }
}

pub(super) fn decode_text(token: Token<'_>, attribute: &str) -> Result<String, BtImportError> {
    let Some(text) = token
        .text
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
    else {
        return Err(token.at.error(format!(
            "template attribute `{attribute}` requires a quoted literal; callbacks and expressions are not imported"
        )));
    };
    let mut chars = text.chars();
    let mut output = String::new();
    while let Some(ch) = chars.next() {
        let decoded = match ch {
            '\\' => match chars.next() {
                Some('\\') => '\\',
                Some('"') => '"',
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                _ => {
                    return Err(token
                        .at
                        .error("unsupported escape in template attribute string"));
                }
            },
            ch if ch.is_control() => {
                return Err(token
                    .at
                    .error("control character in template attribute string"));
            }
            ch => ch,
        };
        output.push(decoded);
        if output.len() > 4096 {
            return Err(token
                .at
                .error("template attribute string exceeds 4096 bytes"));
        }
    }
    Ok(output)
}
