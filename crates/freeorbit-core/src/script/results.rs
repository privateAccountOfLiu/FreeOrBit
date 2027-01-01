use super::operations::{
    NulReadBound, apply_overlay, charge, check_range, hex, length, read_exact, read_nul_terminated,
    read_scalar, valid_variable_name,
};
use super::parsing::{number, parse_text_argument, words};
use super::structure::{GeneratedStructure, LayoutGeometry};
use super::{
    MAX_SCRIPT_RESULT_BYTES, MAX_SCRIPT_RESULTS, ScriptError, ScriptResult, ScriptResultRange,
    ScriptResultValue,
};
use super::{ScriptValue, variables::Variables};
use crate::ByteView;
use std::collections::BTreeMap;

/// Owns the ordered result list and its cumulative retained-data budget.
pub(super) struct PublishedResults {
    values: Vec<ScriptResult>,
    retained_bytes: usize,
    limit: usize,
    count: usize,
    structure: GeneratedStructure,
    layouts: super::layout_values::LayoutValues,
}

impl PublishedResults {
    pub fn new(output_limit: usize) -> Self {
        Self {
            values: Vec::new(),
            retained_bytes: 0,
            limit: output_limit.min(MAX_SCRIPT_RESULT_BYTES),
            count: 0,
            structure: GeneratedStructure::default(),
            layouts: super::layout_values::LayoutValues::default(),
        }
    }
    pub fn into_parts(self) -> (Vec<ScriptResult>, Vec<crate::StructureField>) {
        (self.values, self.structure.into_fields())
    }
    pub fn values(&self) -> &[ScriptResult] {
        &self.values
    }
    pub fn structure_depth(&self) -> usize {
        self.structure.depth()
    }
    pub fn structure_snapshot(&self, cursor: u64) -> Vec<crate::StructureField> {
        self.structure.snapshot(cursor)
    }
    pub fn observe_cursor(&mut self, cursor: u64, line: usize) -> Result<(), ScriptError> {
        self.structure.observe_cursor(cursor, line)
    }
    pub fn close_structures(
        &mut self,
        depth: usize,
        cursor: &mut u64,
        line: usize,
    ) -> Result<(), ScriptError> {
        self.layouts.close_to(depth, line)?;
        self.structure.close_to(depth, cursor);
        Ok(())
    }
    pub fn begin_layout(
        &mut self,
        name: &str,
        kind: &str,
        cursor: u64,
        line: usize,
        variables: &Variables,
        geometry: LayoutGeometry,
    ) -> Result<(), ScriptError> {
        let union_kind;
        let kind = if geometry.union {
            union_kind = format!("union_layout<{kind}>");
            &union_kind
        } else {
            kind
        };
        self.charge_field(name, kind, "", &self.structure.path(name))?;
        self.structure
            .begin_with_geometry(name, kind, cursor, line, geometry)?;
        self.layouts
            .begin(name, self.structure.depth(), variables, true, false);
        Ok(())
    }
    pub fn finish_layout(
        &mut self,
        cursor: &mut u64,
        line: usize,
    ) -> Result<ScriptValue, ScriptError> {
        let depth = self.structure.depth();
        let value = self.layouts.finish(depth, line)?;
        self.structure.close_to(depth - 1, cursor);
        Ok(value)
    }
    pub fn capture_field(
        &mut self,
        name: &str,
        value: &ScriptValue,
        line: usize,
    ) -> Result<(), ScriptError> {
        self.layouts.observe(name, value, line)
    }
    pub fn field_path(&self, name: &str) -> String {
        self.structure.path(name)
    }
    /// Check expanded layout size before reading or materializing its nodes.
    pub fn check_field_nodes(&self, nodes: u64) -> Result<(), ScriptError> {
        if nodes > (MAX_SCRIPT_RESULTS - self.count) as u64 {
            return Err(ScriptError::ResultCountLimit {
                limit: MAX_SCRIPT_RESULTS,
            });
        }
        Ok(())
    }
    pub fn charge_field(
        &mut self,
        name: &str,
        kind: &str,
        value: &str,
        path: &str,
    ) -> Result<(), ScriptError> {
        self.charge_result(
            name.len() + kind.len() + value.len() + path.len() + 128,
            true,
        )
    }
    pub fn charge_field_description(&mut self, description: &str) -> Result<(), ScriptError> {
        self.charge_result(description.len(), false)
    }
    pub fn append_field(&mut self, field: crate::StructureField) {
        self.structure.append(field);
    }
    pub fn begin_structure(
        &mut self,
        name: &str,
        array: bool,
        cursor: u64,
        line: usize,
        variables: &Variables,
    ) -> Result<(), ScriptError> {
        self.charge_result(name.len() + self.structure.path(name).len() + 128, true)?;
        if array {
            self.structure.begin_typed(name, "array", cursor, line)?;
        } else {
            self.structure.begin(name, cursor, line)?;
        }
        if self.layouts.active() {
            self.layouts
                .begin(name, self.structure.depth(), variables, false, array);
        }
        Ok(())
    }
    pub fn promote_field(&mut self, line: usize) -> Result<(String, ScriptValue), ScriptError> {
        let result = self.values.last().expect("field read published one value");
        let variable = (
            result.name.clone(),
            ScriptValue::publication(&result.value)
                .map_err(|message| super::value::value_error(line, message))?,
        );
        let path = self.structure.path(&result.name);
        self.charge_result(path.len() + 128, false)?;
        self.structure
            .leaf(self.values.pop().expect("checked publication"), path);
        Ok(variable)
    }
    fn charge_result(&mut self, bytes: usize, node: bool) -> Result<(), ScriptError> {
        if node && self.count >= MAX_SCRIPT_RESULTS {
            return Err(ScriptError::ResultCountLimit {
                limit: MAX_SCRIPT_RESULTS,
            });
        }
        let next = self
            .retained_bytes
            .checked_add(bytes)
            .filter(|next| *next <= self.limit)
            .ok_or(ScriptError::ResultBytesLimit { limit: self.limit })?;
        self.retained_bytes = next;
        self.count += usize::from(node);
        Ok(())
    }
    fn remaining_bytes(&self) -> usize {
        self.limit.saturating_sub(self.retained_bytes)
    }
    fn push(
        &mut self,
        name: &str,
        value: ScriptResultValue,
        range: Option<ScriptResultRange>,
        line: usize,
    ) -> Result<(), ScriptError> {
        if !valid_variable_name(name) || name.len() > 128 {
            return Err(ScriptError::Syntax {
                line,
                message: "published names must use [A-Za-z_][A-Za-z0-9_]* and fit 128 bytes".into(),
            });
        }
        let value_bytes = match &value {
            ScriptResultValue::Unsigned { .. } => 20,
            ScriptResultValue::Scalar { dtype, value } => dtype.name().len() + value.len(),
            ScriptResultValue::NamedScalar {
                type_name,
                dtype,
                value,
                member,
            } => {
                type_name.len()
                    + dtype.name().len()
                    + value.len()
                    + member.as_ref().map_or(0, String::len)
            }
            ScriptResultValue::Text { value } => value.len(),
            ScriptResultValue::Bytes { hex } => hex.len(),
            ScriptResultValue::Value { value } => value.retained_bytes() + 32,
        };
        let next = self
            .retained_bytes
            .checked_add(name.len())
            .and_then(|size| size.checked_add(value_bytes))
            .and_then(|size| size.checked_add(32))
            .ok_or(ScriptError::ResultBytesLimit { limit: self.limit })?;
        if next > self.limit {
            return Err(ScriptError::ResultBytesLimit { limit: self.limit });
        }
        self.charge_result(next - self.retained_bytes, true)?;
        self.values.push(ScriptResult {
            name: name.to_owned(),
            value,
            range,
        });
        Ok(())
    }
}

pub(super) struct PublishContext<'a, V: ByteView> {
    pub view: &'a V,
    pub overlay: &'a BTreeMap<u64, u8>,
    pub variables: &'a Variables,
    pub accessed: &'a mut usize,
    pub access_limit: usize,
    pub cursor: &'a mut u64,
    pub published: &'a mut PublishedResults,
}
pub(super) fn is_command(command: &str) -> bool {
    matches!(
        command,
        "publish"
            | "publish_value"
            | "publish_text"
            | "publish_bytes"
            | "publish_bytes_next"
            | "publish_scalar"
            | "publish_scalar_next"
    ) || is_published_text_command(command)
}
pub(super) fn requires_read(command: &str) -> bool {
    is_command(command) && !matches!(command, "publish" | "publish_text" | "publish_value")
}
pub(super) fn run<V: ByteView>(
    command_name: &str,
    rest: &str,
    line_number: usize,
    context: &mut PublishContext<'_, V>,
) -> Result<(), ScriptError> {
    let view = context.view;
    let overlay = context.overlay;
    let variables = context.variables;
    match command_name {
        "publish_value" => {
            let (name, expression) = rest.split_once(char::is_whitespace).ok_or_else(|| {
                super::value::value_error(line_number, "publish_value expects NAME EXPRESSION")
            })?;
            let value = super::parsing::value(expression, line_number, variables)?;
            context
                .published
                .push(name, ScriptResultValue::Value { value }, None, line_number)?;
        }
        "publish" => {
            let arguments = words(rest, 2, line_number)?;
            let value = number(arguments[1], line_number, variables)?;
            context.published.push(
                arguments[0],
                ScriptResultValue::Unsigned { value },
                None,
                line_number,
            )?;
        }
        "publish_text" => {
            let (name, value) =
                rest.split_once(char::is_whitespace)
                    .ok_or_else(|| ScriptError::Syntax {
                        line: line_number,
                        message: "publish_text expects NAME TEXT".into(),
                    })?;
            let value = parse_text_argument(value, line_number)?;
            context
                .published
                .push(name, ScriptResultValue::Text { value }, None, line_number)?;
        }
        "publish_bytes" | "publish_bytes_next" => {
            let sequential = command_name == "publish_bytes_next";
            let arguments = words(rest, if sequential { 2 } else { 3 }, line_number)?;
            let name = arguments[0];
            let offset = if sequential {
                *context.cursor
            } else {
                number(arguments[1], line_number, variables)?
            };
            let count = length(
                arguments[if sequential { 1 } else { 2 }],
                line_number,
                variables,
            )?;
            if count > context.published.remaining_bytes() / 2 {
                return Err(ScriptError::ResultBytesLimit {
                    limit: context.published.limit,
                });
            }
            check_range(view.len(), offset, count, line_number)?;
            charge(context.accessed, count, context.access_limit)?;
            let mut bytes = read_exact(view, offset, count, line_number)?;
            apply_overlay(overlay, offset, &mut bytes);
            let value = hex(&bytes).replace(' ', "");
            context.published.push(
                name,
                ScriptResultValue::Bytes { hex: value },
                Some(ScriptResultRange {
                    offset,
                    size: count as u64,
                }),
                line_number,
            )?;
            if sequential {
                *context.cursor = offset + count as u64;
            }
        }
        "publish_scalar" | "publish_scalar_next" => {
            let sequential = command_name == "publish_scalar_next";
            let arguments = words(rest, if sequential { 2 } else { 3 }, line_number)?;
            let name = arguments[0];
            let offset = if sequential {
                *context.cursor
            } else {
                number(arguments[1], line_number, variables)?
            };
            let type_name = variables
                .type_name(arguments[if sequential { 1 } else { 2 }])
                .map_err(|error| super::value::value_error(line_number, error.to_string()))?;
            let dtype = variables
                .types()
                .scalar_type(&type_name)
                .map_err(|error| super::value::value_error(line_number, error.to_string()))?;
            let read_command = format!("read_{}", dtype.name());
            let size = dtype.size();
            let value = read_scalar(
                view,
                overlay,
                &read_command,
                offset,
                line_number,
                context.accessed,
                context.access_limit,
            )?;
            let publication = if variables.types().is_named(&type_name) {
                let member = value
                    .parse::<i128>()
                    .ok()
                    .and_then(|number| variables.types().member_label(&type_name, number));
                ScriptResultValue::NamedScalar {
                    type_name,
                    dtype,
                    value,
                    member,
                }
            } else {
                ScriptResultValue::Scalar { dtype, value }
            };
            context.published.push(
                name,
                publication,
                Some(ScriptResultRange { offset, size }),
                line_number,
            )?;
            if sequential {
                *context.cursor = offset + size;
            }
        }
        text_command if is_published_text_command(text_command) => {
            let sequential = command_name.ends_with("_next");
            let terminated = command_name.contains("_z");
            let unit_width: usize = if command_name.starts_with("publish_utf16le") {
                2
            } else {
                1
            };
            let arguments = words(rest, if sequential { 2 } else { 3 }, line_number)?;
            let name = arguments[0];
            let offset = if sequential {
                *context.cursor
            } else {
                number(arguments[1], line_number, variables)?
            };
            let requested = length(
                arguments[if sequential { 1 } else { 2 }],
                line_number,
                variables,
            )?;
            let byte_length =
                requested
                    .checked_mul(unit_width)
                    .ok_or_else(|| ScriptError::Syntax {
                        line: line_number,
                        message: "published text length is too large".into(),
                    })?;
            let (bytes, consumed) = if terminated {
                if requested == 0 {
                    return Err(ScriptError::Syntax {
                        line: line_number,
                        message: "NUL-terminated publish requires a positive maximum".into(),
                    });
                }
                read_nul_terminated(
                    view,
                    overlay,
                    offset,
                    NulReadBound {
                        max_bytes: byte_length,
                        unit_width,
                    },
                    line_number,
                    context.accessed,
                    context.access_limit,
                )?
            } else {
                check_range(view.len(), offset, byte_length, line_number)?;
                charge(context.accessed, byte_length, context.access_limit)?;
                let mut bytes = read_exact(view, offset, byte_length, line_number)?;
                apply_overlay(overlay, offset, &mut bytes);
                (bytes, byte_length)
            };
            let value = decode_published_text(command_name, bytes, line_number)?;
            context.published.push(
                name,
                ScriptResultValue::Text { value },
                Some(ScriptResultRange {
                    offset,
                    size: consumed as u64,
                }),
                line_number,
            )?;
            if sequential {
                *context.cursor = offset + consumed as u64;
            }
        }
        _ => unreachable!("publication command was classified before dispatch"),
    }
    Ok(())
}
fn decode_published_text(
    command: &str,
    bytes: Vec<u8>,
    line: usize,
) -> Result<String, ScriptError> {
    if command.starts_with("publish_utf16le") {
        let units = bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>();
        String::from_utf16(&units).map_err(|_| ScriptError::Syntax {
            line,
            message: "published text contains invalid UTF-16LE".into(),
        })
    } else if command.starts_with("publish_utf8") {
        String::from_utf8(bytes).map_err(|_| ScriptError::Syntax {
            line,
            message: "published text contains invalid UTF-8".into(),
        })
    } else if bytes.is_ascii() {
        Ok(String::from_utf8(bytes).expect("ASCII is valid UTF-8"))
    } else {
        Err(ScriptError::Syntax {
            line,
            message: "published text contains non-ASCII bytes".into(),
        })
    }
}

fn is_published_text_command(command: &str) -> bool {
    matches!(
        command,
        "publish_ascii"
            | "publish_utf8"
            | "publish_utf16le"
            | "publish_ascii_next"
            | "publish_utf8_next"
            | "publish_utf16le_next"
            | "publish_ascii_z"
            | "publish_utf8_z"
            | "publish_utf16le_z"
            | "publish_ascii_z_next"
            | "publish_utf8_z_next"
            | "publish_utf16le_z_next"
    )
}
