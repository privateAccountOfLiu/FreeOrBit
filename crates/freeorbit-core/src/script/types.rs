//! Compile-time type declarations. This collector never reads document bytes.
use std::collections::BTreeMap;

use crate::{
    NamedScalarRegistry, NamedTypeField, ScalarType, ScalarTypeDefinition, TemplateBitSlice,
    named_types,
};

use super::{ScriptError, parsing::words, value::value_error};

#[derive(Default)]
pub(super) struct TypeDeclarations {
    definitions: BTreeMap<String, ScalarTypeDefinition>,
    definition_lines: BTreeMap<String, usize>,
    open: Option<OpenEnum>,
    record: Option<OpenRecord>,
    bitfield: Option<OpenBitfield>,
    pub ends: BTreeMap<usize, usize>,
    last_line: usize,
}
struct OpenEnum {
    name: String,
    storage: String,
    members: BTreeMap<String, String>,
    start: usize,
    line: usize,
    next: i128,
    flags: bool,
}
struct OpenRecord {
    name: String,
    namespace: String,
    fields: Vec<NamedTypeField>,
    start: usize,
    line: usize,
    union: bool,
}
struct OpenBitfield {
    name: String,
    storage: ScalarType,
    slices: Vec<TemplateBitSlice>,
    start: usize,
    line: usize,
}

impl TypeDeclarations {
    /// Metadata never executes; declaration blocks cannot contain executable lines.
    pub fn consume(
        &mut self,
        command: &str,
        rest: &str,
        line: usize,
        pc: usize,
        top_level: bool,
        namespace: &str,
    ) -> Result<bool, ScriptError> {
        if let Some(open) = self.bitfield.as_mut() {
            match command {
                "slice" => {
                    let args = words(rest, 3, line)?;
                    let parse = |value| {
                        named_types::parse_integer_literal(value)
                            .ok()
                            .and_then(|n| u8::try_from(n).ok())
                            .ok_or_else(|| {
                                value_error(line, "slice expects NAME LSB WIDTH integer literals")
                            })
                    };
                    if open.slices.len() == 64
                        || !named_types::identifier(args[0])
                        || args[0] == "__raw"
                    {
                        return Err(value_error(
                            line,
                            "invalid bitfield slice name or more than 64 slices",
                        ));
                    }
                    open.slices.push(TemplateBitSlice {
                        id: args[0].into(),
                        name: args[0].into(),
                        lsb: parse(args[1])?,
                        width: parse(args[2])?,
                        description: None,
                        enum_values: BTreeMap::new(),
                    });
                }
                "endbitfield" if rest.is_empty() => {
                    let open = self.bitfield.take().expect("bitfield checked");
                    self.ends.insert(open.start, pc);
                    self.definitions.insert(
                        open.name,
                        ScalarTypeDefinition::Bitfield {
                            storage: open.storage,
                            slices: open.slices,
                        },
                    );
                }
                _ => {
                    return Err(value_error(
                        line,
                        "a bitfield_type accepts only slice and endbitfield",
                    ));
                }
            }
            self.last_line = line;
            return Ok(true);
        }
        if let Some(open) = self.record.as_mut() {
            match command {
                "member" => {
                    let args = words(rest, 2, line)?;
                    if !named_types::identifier(args[0])
                        || open.fields.len() >= crate::MAX_TYPE_MEMBERS
                        || open.fields.iter().any(|field| field.name == args[0])
                    {
                        return Err(value_error(
                            line,
                            "record member needs distinct NAME TYPE identifiers; at most 256 fields",
                        ));
                    }
                    open.fields.push(NamedTypeField::new(
                        args[0],
                        named_types::type_reference(&open.namespace, args[1])
                            .map_err(|error| value_error(line, error.to_string()))?,
                    ));
                }
                "endrecord" | "endunion"
                    if rest.is_empty() && (command == "endunion") == open.union =>
                {
                    let open = self.record.take().expect("record checked");
                    self.ends.insert(open.start, pc);
                    let definition = if open.union {
                        ScalarTypeDefinition::Union {
                            fields: open.fields,
                        }
                    } else {
                        ScalarTypeDefinition::Record {
                            fields: open.fields,
                        }
                    };
                    self.definitions.insert(open.name, definition);
                }
                _ => {
                    return Err(value_error(
                        line,
                        if open.union {
                            "a union_type accepts only member and endunion"
                        } else {
                            "a record_type accepts only member and endrecord"
                        },
                    ));
                }
            }
            self.last_line = line;
            return Ok(true);
        }
        if self.open.is_some() {
            match command {
                "member" => {
                    let args: Vec<_> = rest.split_whitespace().collect();
                    if !(1..=2).contains(&args.len()) || !named_types::identifier(args[0]) {
                        return Err(value_error(
                            line,
                            "member expects NAME and an optional integer literal",
                        ));
                    }
                    let open = self.open.as_mut().expect("enum checked");
                    if open.members.len() >= crate::MAX_TYPE_MEMBERS
                        || open.members.contains_key(args[0])
                    {
                        return Err(value_error(
                            line,
                            "duplicate member or more than 256 members",
                        ));
                    }
                    let number = args
                        .get(1)
                        .map_or(Ok(open.next), |literal| {
                            named_types::parse_integer_literal(literal)
                        })
                        .map_err(|error| value_error(line, error.to_string()))?;
                    open.next = if open.flags {
                        let mask = u64::try_from(number).map_err(|_| {
                            value_error(line, "flags member must be an unsigned 64-bit literal")
                        })?;
                        if mask == 0 {
                            1
                        } else {
                            1_i128 << (64 - mask.leading_zeros())
                        }
                    } else {
                        number
                            .checked_add(1)
                            .ok_or_else(|| value_error(line, "enum increment overflow"))?
                    };
                    open.members.insert(args[0].into(), number.to_string());
                }
                "endenum" | "endflags"
                    if rest.is_empty()
                        && (command == "endflags")
                            == self.open.as_ref().expect("enum checked").flags =>
                {
                    let open = self.open.take().expect("enum checked");
                    self.ends.insert(open.start, pc);
                    let definition = if open.flags {
                        ScalarTypeDefinition::Flags {
                            storage: open.storage,
                            members: open.members,
                        }
                    } else {
                        ScalarTypeDefinition::Enum {
                            storage: open.storage,
                            members: open.members,
                        }
                    };
                    self.definitions.insert(open.name, definition);
                }
                _ => {
                    return Err(value_error(
                        line,
                        if self.open.as_ref().expect("enum checked").flags {
                            "flags accepts only member and endflags"
                        } else {
                            "an enum accepts only member and endenum"
                        },
                    ));
                }
            }
            self.last_line = line;
            return Ok(true);
        }
        if matches!(
            command,
            "member" | "endenum" | "endflags" | "endrecord" | "endunion" | "slice" | "endbitfield"
        ) {
            return Err(value_error(
                line,
                "member/end marker requires an open type declaration",
            ));
        }
        if !matches!(
            command,
            "typedef"
                | "enum"
                | "flags"
                | "record_type"
                | "union_type"
                | "array_type"
                | "bitfield_type"
        ) {
            return Ok(false);
        }
        let expected = match command {
            "record_type" | "union_type" => 1,
            "array_type" => 3,
            _ => 2,
        };
        let args = words(rest, expected, line)?;
        if !top_level || !named_types::identifier(args[0]) {
            return Err(value_error(
                line,
                "type declarations require top-level NAME TYPE identifiers",
            ));
        }
        let name = crate::name_scope::reference(namespace, args[0])
            .map_err(|message| value_error(line, message))?;
        if named_types::primitive(args[0]).is_some() {
            return Err(value_error(
                line,
                "type declarations cannot shadow primitive storage names",
            ));
        }
        let target = if expected > 1 {
            named_types::type_reference(namespace, args[1])
                .map_err(|error| value_error(line, error.to_string()))?
        } else {
            String::new()
        };
        if self.definitions.len() >= crate::MAX_NAMED_TYPES || self.definitions.contains_key(&name)
        {
            return Err(value_error(line, "duplicate type or more than 128 types"));
        }
        if command == "bitfield_type" {
            let storage = named_types::primitive(args[1])
                .filter(|dtype| dtype.raw_integer_type() == Some(*dtype))
                .ok_or_else(|| {
                    value_error(line, "bitfield_type requires primitive unsigned storage")
                })?;
            self.bitfield = Some(OpenBitfield {
                name: name.clone(),
                storage,
                slices: Vec::new(),
                start: pc,
                line,
            });
        } else if matches!(command, "record_type" | "union_type") {
            self.record = Some(OpenRecord {
                name: name.clone(),
                namespace: namespace.into(),
                fields: Vec::new(),
                start: pc,
                line,
                union: command == "union_type",
            });
        } else if command == "array_type" {
            let count = named_types::parse_integer_literal(args[2])
                .ok()
                .and_then(|n| usize::try_from(n).ok())
                .filter(|n| *n <= crate::MAX_TYPE_ARRAY_ITEMS)
                .ok_or_else(|| {
                    value_error(
                        line,
                        "array_type count must be an integer literal from 0 to 1024",
                    )
                })?;
            self.definitions.insert(
                name.clone(),
                ScalarTypeDefinition::Array {
                    element: target,
                    count,
                },
            );
            self.ends.insert(pc, pc);
        } else if command == "typedef" {
            self.definitions
                .insert(name.clone(), ScalarTypeDefinition::Alias { target });
            self.ends.insert(pc, pc);
        } else {
            self.open = Some(OpenEnum {
                name: name.clone(),
                storage: target,
                members: BTreeMap::new(),
                start: pc,
                line,
                next: if command == "flags" { 1 } else { 0 },
                flags: command == "flags",
            });
        }
        self.definition_lines.insert(name, line);
        self.last_line = line;
        Ok(true)
    }

    pub fn finish(&self) -> Result<NamedScalarRegistry, ScriptError> {
        if let Some(open) = &self.bitfield {
            return Err(value_error(
                open.line,
                "bitfield_type is missing endbitfield",
            ));
        }
        if let Some(open) = &self.record {
            return Err(value_error(
                open.line,
                if open.union {
                    "union_type is missing endunion"
                } else {
                    "record_type is missing endrecord"
                },
            ));
        }
        if let Some(open) = &self.open {
            return Err(value_error(
                open.line,
                if open.flags {
                    "flags is missing endflags"
                } else {
                    "enum is missing endenum"
                },
            ));
        }
        NamedScalarRegistry::compile_located(&self.definitions).map_err(|(name, error)| {
            value_error(
                name.and_then(|name| self.definition_lines.get(&name).copied())
                    .unwrap_or(self.last_line.max(1)),
                error.to_string(),
            )
        })
    }
}

pub(super) fn is_metadata(command: &str) -> bool {
    matches!(
        command,
        "function"
            | "layout"
            | "typedef"
            | "enum"
            | "flags"
            | "member"
            | "endenum"
            | "endflags"
            | "record_type"
            | "endrecord"
            | "union_type"
            | "endunion"
            | "array_type"
            | "bitfield_type"
            | "slice"
            | "endbitfield"
    )
}
