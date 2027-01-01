//! Observed, read-only structure output. This module has no document access;
//! typed reads stay in the shared publication engine.
use super::{ScriptError, ScriptResult, ScriptResultValue};
use crate::{FieldStatus, StructureField};

pub const MAX_SCRIPT_STRUCTURE_DEPTH: usize = 32;

/// Callable layout geometry. A nested union can itself be a member view.
#[derive(Clone, Copy, Default)]
pub(super) struct LayoutGeometry {
    pub union: bool,
    pub member: bool,
}

struct OpenGroup {
    field: StructureField,
    origin: u64,
    high_water: u64,
    geometry: LayoutGeometry,
}
impl OpenGroup {
    fn extent_cursor(&self, cursor: u64) -> u64 {
        if self.geometry.member {
            cursor.max(self.high_water)
        } else {
            cursor
        }
    }
}

#[derive(Default)]
pub(super) struct GeneratedStructure {
    roots: Vec<StructureField>,
    open: Vec<OpenGroup>,
}
impl GeneratedStructure {
    pub fn depth(&self) -> usize {
        self.open.len()
    }
    pub fn path(&self, name: &str) -> String {
        match self.open.last() {
            Some(parent) => format!(
                "{}.{name}[{}]",
                parent.field.path,
                parent.field.children.len()
            ),
            None => format!("script.fields.{name}[{}]", self.roots.len()),
        }
    }
    pub fn begin(&mut self, name: &str, cursor: u64, line: usize) -> Result<(), ScriptError> {
        self.begin_typed(name, "struct", cursor, line)
    }
    pub fn begin_typed(
        &mut self,
        name: &str,
        kind: &str,
        cursor: u64,
        line: usize,
    ) -> Result<(), ScriptError> {
        self.begin_with_geometry(name, kind, cursor, line, LayoutGeometry::default())
    }
    pub fn begin_with_geometry(
        &mut self,
        name: &str,
        kind: &str,
        cursor: u64,
        line: usize,
        geometry: LayoutGeometry,
    ) -> Result<(), ScriptError> {
        if self.depth() == MAX_SCRIPT_STRUCTURE_DEPTH {
            return Err(ScriptError::StructureDepthLimit {
                line,
                limit: MAX_SCRIPT_STRUCTURE_DEPTH,
            });
        }
        self.open.push(OpenGroup {
            field: node(
                name.into(),
                kind.into(),
                String::new(),
                cursor,
                0,
                self.path(name),
            ),
            origin: cursor,
            high_water: cursor,
            geometry,
        });
        Ok(())
    }
    /// Observe cursor movement even if a member subsequently rewinds. Absolute
    /// probes that leave the cursor unchanged do not contribute storage.
    pub fn observe_cursor(&mut self, cursor: u64, line: usize) -> Result<(), ScriptError> {
        for group in self.open.iter_mut().filter(|group| group.geometry.member) {
            if cursor < group.origin {
                return Err(super::value::value_error(
                    line,
                    "union view cursor moved before its origin",
                ));
            }
            group.high_water = group.high_water.max(cursor);
        }
        Ok(())
    }
    pub fn leaf(&mut self, result: ScriptResult, path: String) {
        let range = result
            .range
            .expect("field commands always publish a byte range");
        let (kind, value) = match result.value {
            ScriptResultValue::Scalar { dtype, value } => (dtype.name().into(), value),
            ScriptResultValue::NamedScalar {
                type_name,
                value,
                member,
                ..
            } => {
                let value =
                    member.map_or_else(|| value.clone(), |member| format!("{value} ({member})"));
                (type_name, value)
            }
            ScriptResultValue::Text { value } => ("text".into(), value),
            ScriptResultValue::Bytes { hex } => ("bytes".into(), hex),
            ScriptResultValue::Unsigned { .. } | ScriptResultValue::Value { .. } => {
                unreachable!("field declarations require a read")
            }
        };
        self.append(node(
            result.name,
            kind,
            value,
            range.offset,
            range.size,
            path,
        ));
    }
    pub fn close_to(&mut self, depth: usize, cursor: &mut u64) {
        while self.open.len() > depth {
            let mut group = self.open.pop().expect("open group checked");
            let extent = group.extent_cursor(*cursor);
            extend(&mut group.field, extent, 0);
            if group.geometry.member {
                *cursor = group.origin;
            } else if group.geometry.union {
                *cursor = group.field.offset + group.field.size;
            }
            self.append(group.field);
        }
    }
    pub(super) fn append(&mut self, field: StructureField) {
        if let Some(parent) = self.open.last_mut() {
            extend(&mut parent.field, field.offset, field.size);
            parent.field.children.push(field);
        } else {
            self.roots.push(field);
        }
    }
    /// Includes open ancestors, but only children actually observed so far.
    /// Debug snapshots are not completed analysis or commit authority.
    pub fn snapshot(&self, cursor: u64) -> Vec<StructureField> {
        let mut roots = self.roots.clone();
        let mut pending = None;
        for open in self.open.iter().rev() {
            let mut group = open.field.clone();
            group.value = "open".into();
            extend(&mut group, open.extent_cursor(cursor), 0);
            if let Some(child) = pending {
                let child: StructureField = child;
                extend(&mut group, child.offset, child.size);
                group.children.push(child);
            }
            pending = Some(group);
        }
        if let Some(group) = pending {
            roots.push(group);
        }
        roots
    }
    pub fn into_fields(self) -> Vec<StructureField> {
        debug_assert!(self.open.is_empty(), "compiled flow must close structures");
        self.roots
    }
}

fn extend(group: &mut StructureField, offset: u64, size: u64) {
    let end = (group.offset + group.size).max(offset + size);
    group.offset = group.offset.min(offset);
    group.size = end - group.offset;
}
pub(super) fn node(
    name: String,
    kind: String,
    value: String,
    offset: u64,
    size: u64,
    path: String,
) -> StructureField {
    StructureField {
        name,
        r#type: kind,
        description: None,
        value,
        offset,
        size,
        children: Vec::new(),
        path,
        status: FieldStatus::Complete,
        // Script output is an observed snapshot, not an editable JSON field.
        dtype: None,
        display: None,
        display_value: None,
        bit_slice: None,
    }
}

pub(super) fn publication(command: &str) -> Option<&'static str> {
    Some(match command {
        "field" => "publish_scalar_next",
        "field_bytes" => "publish_bytes_next",
        "field_ascii" => "publish_ascii_next",
        "field_utf8" => "publish_utf8_next",
        "field_utf16le" => "publish_utf16le_next",
        "field_ascii_z" => "publish_ascii_z_next",
        "field_utf8_z" => "publish_utf8_z_next",
        "field_utf16le_z" => "publish_utf16le_z_next",
        _ => return None,
    })
}
