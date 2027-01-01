//! Parse a declaration AST; no document, runtime values or external access.
use super::{BtImportError, Location, lexer::Token};
use crate::{ByteOrder, ScalarType};
use std::collections::{BTreeMap, BTreeSet};
mod bitfields;
mod branches;
mod callbacks;
mod conditional;
mod counts;
mod display_calls;
mod enumeration;
mod loops;
pub(super) mod member_paths;
mod presentation;
mod statements;
pub(super) use branches::{Branch, Constant, Selection};
pub(super) use callbacks::{Callback, bare_type};
pub(super) use presentation::{Presentation, TextSource};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Type {
    Scalar(ScalarType, ScalarType),
    Composite(usize),
}

pub(super) enum Shape<'a> {
    Record(Vec<Member<'a>>),
    ControlRecord(Vec<Statement<'a>>),
    Union(Vec<Member<'a>>),
    Array(Type, u64),
    Presented(Type, Presentation),
    Bits {
        little: ScalarType,
        big: ScalarType,
        members: Vec<Member<'a>>,
    },
    Enum {
        little: ScalarType,
        big: ScalarType,
        members: BTreeMap<String, String>,
    },
}

impl<'a> Shape<'a> {
    pub(super) fn is_record(&self) -> bool {
        matches!(self, Self::Record(_) | Self::ControlRecord(_))
    }

    /// Only unconditional declarations are visible through a record path.
    pub(super) fn direct_members(&self) -> impl Iterator<Item = &Member<'a>> {
        let (members, statements): (&[_], &[_]) = match self {
            Self::Record(members) | Self::Union(members) => (members, &[]),
            Self::ControlRecord(statements) => (&[], statements),
            _ => (&[], &[]),
        };
        members
            .iter()
            .chain(statements.iter().filter_map(|statement| match statement {
                Statement::Field(placement) => Some(&placement.member),
                _ => None,
            }))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TagKind {
    Struct,
    Union,
    Enum,
}

pub(super) struct Composite<'a> {
    pub name: Option<&'a str>,
    pub at: Location,
    pub shape: Shape<'a>,
}

pub(super) struct Member<'a> {
    pub name: Token<'a>,
    pub ty: Type,
    pub count: Option<Count<'a>>,
    pub bit_width: Option<u8>,
    pub presentation: Presentation,
}

pub(super) enum Count<'a> {
    Literal(u64, Location),
    Field(FieldReference<'a>),
    ViewLength {
        expression: String,
        at: Location,
    },
    Expression {
        expression: String,
        fields: Vec<FieldReference<'a>>,
        cursor: bool,
        at: Location,
    },
}

pub(super) struct ValueExpression<'a> {
    pub expression: String,
    pub fields: Vec<FieldReference<'a>>,
    pub cursor: bool,
    pub view_length: bool,
    pub at: Location,
}

pub(super) struct FieldReference<'a> {
    pub root: Token<'a>,
    pub members: Vec<Token<'a>>,
}

impl FieldReference<'_> {
    pub fn label(&self) -> String {
        std::iter::once(self.root.text)
            .chain(self.members.iter().map(|member| member.text))
            .collect::<Vec<_>>()
            .join(".")
    }
}

impl Count<'_> {
    fn at(&self) -> Location {
        match self {
            Self::Literal(_, at) | Self::ViewLength { at, .. } | Self::Expression { at, .. } => *at,
            Self::Field(reference) => reference.root.at,
        }
    }
}

pub(super) struct Placement<'a> {
    pub member: Member<'a>,
    /// None inherits the byte order of the containing record instance.
    pub order: Option<ByteOrder>,
}

pub(super) enum Statement<'a> {
    Local {
        name: Token<'a>,
        dtype: ScalarType,
        value: ValueExpression<'a>,
    },
    Assign {
        name: Token<'a>,
        value: ValueExpression<'a>,
    },
    Loop {
        at: Location,
        keyword: &'a str,
        post_test: bool,
        condition: ValueExpression<'a>,
        body: Vec<Statement<'a>>,
        step: Vec<Statement<'a>>,
    },
    Flow {
        at: Location,
        continuing: bool,
    },
    Conditional {
        at: Location,
        condition: ValueExpression<'a>,
        body: Vec<Statement<'a>>,
        default: Option<Vec<Statement<'a>>>,
    },
    Seek {
        at: Location,
        relative: bool,
        value: ValueExpression<'a>,
    },
    Field(Placement<'a>),
    Branch(Box<Branch<'a>>),
    UntilEof(Placement<'a>),
    PackingBoundary(Location),
}

pub(super) struct Parsed<'a> {
    pub types: Vec<Composite<'a>>,
    pub fields: Vec<Statement<'a>>,
    pub callbacks: BTreeMap<&'a str, Callback>,
    pub display_calls: Vec<String>,
}

pub(super) fn parse(
    tokens: Vec<Token<'_>>,
    initial_order: ByteOrder,
) -> Result<Parsed<'_>, BtImportError> {
    Parser {
        tokens,
        cursor: 0,
        types: Vec::new(),
        aliases: BTreeMap::new(),
        tags: BTreeMap::new(),
        constants: BTreeMap::new(),
        callbacks: BTreeMap::new(),
        callback_refs: BTreeMap::new(),
        fixed_sizes: BTreeMap::new(),
        declarations: 0,
        loop_depth: 0,
        switch_depth: 0,
        loop_switch_depths: Vec::new(),
    }
    .root(initial_order)
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    cursor: usize,
    types: Vec<Composite<'a>>,
    aliases: BTreeMap<&'a str, Type>,
    tags: BTreeMap<&'a str, (TagKind, Type)>,
    constants: BTreeMap<&'a str, i128>,
    callbacks: BTreeMap<&'a str, Callback>,
    callback_refs: BTreeMap<String, Location>,
    fixed_sizes: BTreeMap<usize, u64>,
    declarations: usize,
    loop_depth: usize,
    switch_depth: usize,
    loop_switch_depths: Vec<usize>,
}

impl<'a> Parser<'a> {
    fn root(mut self, order: ByteOrder) -> Result<Parsed<'a>, BtImportError> {
        let mut order = Some(order);
        let mut fields = Vec::new();
        let mut display_calls = Vec::new();
        while !self.peek().text.is_empty() {
            if matches!(
                self.peek().text,
                "SetBackColor" | "SetForeColor" | "SetColor"
            ) {
                display_calls.push(self.display_call(&fields)?);
                if display_calls.len() > 128
                    || display_calls.iter().map(String::len).sum::<usize>() > 3500
                {
                    return Err(self
                        .peek()
                        .at
                        .error("display calls exceed the import metadata budget"));
                }
                continue;
            }
            if self.peek().text == "string"
                && self
                    .tokens
                    .get(self.cursor + 2)
                    .is_some_and(|token| token.text == "(")
            {
                self.formatter()?;
                continue;
            }
            if !self.consume("typedef") {
                fields.extend(self.statement(&mut order, 0, 0)?);
                continue;
            }
            let (ty, _) = self.ty(0)?;
            for member in self.members(ty, true)? {
                if builtin(member.name.text).is_some()
                    || self.aliases.contains_key(member.name.text)
                {
                    return Err(member
                        .name
                        .at
                        .error("duplicate typedef or built-in type name"));
                }
                let mut ty = match member.count {
                    None => member.ty,
                    Some(Count::Literal(count, at)) => {
                        self.push_type(Some(member.name.text), at, Shape::Array(member.ty, count))?
                    }
                    Some(count) => {
                        return Err(count.at().error("typedef arrays require a constant count"));
                    }
                };
                if self
                    .tags
                    .get(member.name.text)
                    .is_some_and(|(_, tagged)| *tagged != ty)
                {
                    return Err(member
                        .name
                        .at
                        .error("typedef conflicts with an existing type tag"));
                }
                if let Type::Composite(id) = ty {
                    self.types[id].name.get_or_insert(member.name.text);
                }
                if !member.presentation.is_empty() {
                    ty = self.push_type(
                        Some(member.name.text),
                        member.name.at,
                        Shape::Presented(ty, member.presentation),
                    )?;
                }
                self.aliases.insert(member.name.text, ty);
            }
        }
        for (name, at) in &self.callback_refs {
            if !self.callbacks.contains_key(name.as_str()) {
                return Err(at.error(format!("display callback `{name}` is not defined")));
            }
        }
        for (name, callback) in &self.callbacks {
            if !self.callback_refs.contains_key(*name) {
                return Err(callback.at.error(format!(
                    "function `{name}` is not used as a display callback"
                )));
            }
        }
        if fields
            .iter()
            .all(|field| matches!(field, Statement::PackingBoundary(_)))
        {
            return Err(self.peek().at.error("template declares no mapped fields"));
        }
        for statement in &fields {
            if let Statement::Field(placement) | Statement::UntilEof(placement) = statement
                && self.constants.contains_key(placement.member.name.text)
            {
                return Err(placement
                    .member
                    .name
                    .at
                    .error("top-level field conflicts with an enum constant"));
            }
        }
        let fields = self.pack_statements(fields)?;
        Ok(Parsed {
            types: self.types,
            fields,
            callbacks: self.callbacks,
            display_calls,
        })
    }

    fn ty(&mut self, depth: usize) -> Result<(Type, bool), BtImportError> {
        let token = self.identifier("type name")?;
        if depth >= 32 {
            return Err(token.at.error("composite nesting exceeds 32 levels"));
        }
        match token.text {
            "struct" | "union" => self.composite(token, depth),
            "enum" => self.enumeration(token, depth),
            "signed" | "unsigned" => {
                let name = self.identifier("integer storage after signed or unsigned")?;
                let pair = match (token.text, name.text) {
                    ("signed", "char") => builtin("int8"),
                    ("unsigned", "char") => builtin("uint8"),
                    ("signed", "short") => builtin("int16"),
                    ("unsigned", "short") => builtin("uint16"),
                    ("signed", "int" | "long") => builtin("int32"),
                    ("unsigned", "int" | "long") => builtin("uint32"),
                    ("signed", "__int64") => builtin("int64"),
                    ("unsigned", "__int64") => builtin("uint64"),
                    _ => None,
                }
                .ok_or_else(|| name.at.error("unsupported signed/unsigned type spelling"))?;
                Ok((pair, false))
            }
            name => {
                if matches!(
                    name,
                    "local" | "if" | "for" | "while" | "switch" | "return" | "FSeek" | "FSkip"
                ) {
                    return Err(token.at.error(format!(
                        "`{name}` is not supported by the declaration importer"
                    )));
                }
                self.aliases
                    .get(name)
                    .copied()
                    .or_else(|| builtin(name))
                    .or_else(|| self.tags.get(name).map(|(_, ty)| *ty))
                    .map(|ty| (ty, false))
                    .ok_or_else(|| {
                        token
                            .at
                            .error(format!("unknown or unsupported type/statement `{name}`"))
                    })
            }
        }
    }

    fn composite(
        &mut self,
        keyword: Token<'a>,
        depth: usize,
    ) -> Result<(Type, bool), BtImportError> {
        let is_union = keyword.text == "union";
        let kind = if is_union {
            TagKind::Union
        } else {
            TagKind::Struct
        };
        let tag = if self.peek().text == "{" {
            None
        } else {
            Some(self.identifier("composite tag")?)
        };
        if !self.consume("{") {
            let tag = tag.expect("anonymous composite has body");
            return self.resolve_tag(tag, kind).map(|ty| (ty, false));
        }
        if depth > 0
            && let Some(tag) = tag
        {
            return Err(tag.at.error("nested tagged definitions are not imported; use an anonymous type or a prior top-level tag"));
        }
        let shape = if is_union {
            Shape::Union(self.union_members(keyword.at, depth + 1)?)
        } else {
            self.record_body(keyword.at, depth + 1)?
        };
        let ty = self.push_type(tag.map(|tag| tag.text), keyword.at, shape)?;
        if let Some(tag) = tag {
            self.register_tag(tag, kind, ty)?;
        }
        Ok((ty, tag.is_some()))
    }

    fn union_members(
        &mut self,
        at: Location,
        type_depth: usize,
    ) -> Result<Vec<Member<'a>>, BtImportError> {
        let mut members = Vec::new();
        let mut names = BTreeSet::new();
        while !self.consume("}") {
            let (ty, _) = self.ty(type_depth)?;
            for member in self.members(ty, false)? {
                if let Some(count) = &member.count
                    && !matches!(count, Count::Literal(..))
                {
                    return Err(count
                        .at()
                        .error("union members require constant array counts"));
                }
                if member.bit_width.is_some() {
                    return Err(member
                        .name
                        .at
                        .error("direct union bitfields are not imported"));
                }
                if !member.name.text.is_empty() && !names.insert(member.name.text) {
                    return Err(member
                        .name
                        .at
                        .error("duplicate member names are not imported"));
                }
                members.push(member);
            }
        }
        if members.is_empty() {
            return Err(at.error("empty composites are not imported"));
        }
        Ok(members)
    }

    fn record_body(&mut self, at: Location, type_depth: usize) -> Result<Shape<'a>, BtImportError> {
        let outer_loop_depth = self.loop_depth;
        self.loop_depth = 0;
        let result = self.record_body_inner(at, type_depth);
        self.loop_depth = outer_loop_depth;
        result
    }
    fn record_body_inner(
        &mut self,
        at: Location,
        type_depth: usize,
    ) -> Result<Shape<'a>, BtImportError> {
        let mut statements = Vec::new();
        let mut names = BTreeSet::new();
        while !self.consume("}") {
            let parsed = self.statement(&mut None, 0, type_depth)?;
            for statement in &parsed {
                if let Statement::Field(placement) = statement {
                    let name = placement.member.name;
                    if !name.text.is_empty() && !names.insert(name.text) {
                        return Err(name.at.error("duplicate member names are not imported"));
                    }
                }
            }
            statements.extend(parsed);
        }
        if statements.is_empty() {
            return Err(at.error("empty composites are not imported"));
        }
        let statements = self.pack_statements(statements)?;
        if statements
            .iter()
            .all(|statement| matches!(statement, Statement::Field(_)))
        {
            Ok(Shape::Record(
                statements
                    .into_iter()
                    .map(|statement| {
                        let Statement::Field(placement) = statement else {
                            unreachable!()
                        };
                        placement.member
                    })
                    .collect(),
            ))
        } else {
            Ok(Shape::ControlRecord(statements))
        }
    }

    fn members(&mut self, ty: Type, typedef: bool) -> Result<Vec<Member<'a>>, BtImportError> {
        let mut members = Vec::new();
        loop {
            let name = if self.peek().text == ":" {
                Token {
                    text: "",
                    at: self.peek().at,
                }
            } else {
                self.identifier("field or typedef name")?
            };
            if self.declarations == 4096 {
                return Err(name.at.error("template exceeds 4096 declarations"));
            }
            self.declarations += 1;
            if self.peek().text == "(" {
                return Err(self
                    .peek()
                    .at
                    .error("functions and parameterized declarations are not imported"));
            }
            let count = if self.consume("[") {
                let parsed = self.array_count()?;
                self.require("]")?;
                if self.peek().text == "[" {
                    return Err(self
                        .peek()
                        .at
                        .error("multidimensional declarators are not imported"));
                }
                Some(parsed)
            } else {
                None
            };
            let bit_width = if self.consume(":") {
                if typedef || count.is_some() {
                    return Err(name
                        .at
                        .error("bitfields cannot be arrays or typedef declarations"));
                }
                let width = self.take();
                let bits = literal(width)?;
                if !(1..=64).contains(&bits) {
                    return Err(width.at.error("padded bitfield width must be 1..64"));
                }
                Some(bits as u8)
            } else {
                None
            };
            let presentation = self.presentation(typedef || count.is_some())?;
            members.push(Member {
                name,
                ty,
                count,
                bit_width,
                presentation,
            });
            if !self.consume(",") {
                break;
            }
        }
        if self.peek().text == "=" {
            return Err(self
                .peek()
                .at
                .error("initializers and assignments are not imported"));
        }
        self.require(";")?;
        Ok(members)
    }

    fn push_type(
        &mut self,
        name: Option<&'a str>,
        at: Location,
        shape: Shape<'a>,
    ) -> Result<Type, BtImportError> {
        if self.types.len() >= 128 {
            return Err(at.error("template exceeds 128 composite declarations"));
        }
        let id = self.types.len();
        self.types.push(Composite { name, at, shape });
        Ok(Type::Composite(id))
    }

    fn resolve_tag(&self, tag: Token<'_>, kind: TagKind) -> Result<Type, BtImportError> {
        self.tags
            .get(tag.text)
            .filter(|(defined, _)| *defined == kind)
            .map(|(_, ty)| *ty)
            .ok_or_else(|| {
                tag.at
                    .error("type tag must be defined before use with the same keyword")
            })
    }

    fn register_tag(
        &mut self,
        tag: Token<'a>,
        kind: TagKind,
        ty: Type,
    ) -> Result<(), BtImportError> {
        if self.tags.contains_key(tag.text)
            || self.aliases.contains_key(tag.text)
            || builtin(tag.text).is_some()
        {
            return Err(tag.at.error("duplicate or conflicting type tag"));
        }
        self.tags.insert(tag.text, (kind, ty));
        Ok(())
    }

    fn field_reference(&mut self) -> Result<FieldReference<'a>, BtImportError> {
        let root = self.identifier("previous integer field")?;
        let mut members = Vec::new();
        while self.consume(".") {
            if members.len() == 16 {
                return Err(self.peek().at.error("field reference exceeds 16 members"));
            }
            members.push(self.identifier("direct member name")?);
        }
        Ok(FieldReference { root, members })
    }

    fn identifier(&mut self, expected: &str) -> Result<Token<'a>, BtImportError> {
        let token = self.take();
        if !valid_identifier(token.text) || token.text.len() > 64 {
            Err(token.at.error(format!(
                "expected {expected} (identifier of up to 64 ASCII bytes)"
            )))
        } else {
            Ok(token)
        }
    }
    fn require(&mut self, text: &str) -> Result<(), BtImportError> {
        if self.consume(text) {
            Ok(())
        } else {
            Err(self.peek().at.error(format!("expected `{text}`")))
        }
    }
    fn consume(&mut self, text: &str) -> bool {
        if self.peek().text == text {
            self.take();
            true
        } else {
            false
        }
    }
    fn peek(&self) -> Token<'a> {
        self.tokens[self.cursor]
    }
    fn take(&mut self) -> Token<'a> {
        let token = self.peek();
        if !token.text.is_empty() {
            self.cursor += 1;
        }
        token
    }
}

fn valid_identifier(name: &str) -> bool {
    crate::named_types::identifier(name)
}

fn literal(token: Token<'_>) -> Result<u64, BtImportError> {
    let text = token.text;
    let value = if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16)
    } else if let Some(binary) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
        u64::from_str_radix(binary, 2)
    } else if let Some(hex) = text.strip_suffix('h').or_else(|| text.strip_suffix('H')) {
        u64::from_str_radix(hex, 16)
    } else if text.len() > 1 && text.starts_with('0') {
        u64::from_str_radix(text, 8)
    } else {
        text.parse()
    };
    value.map_err(|_| token.at.error("invalid or overflowing integer literal"))
}

fn builtin(name: &str) -> Option<Type> {
    use ScalarType::*;
    let pair = match name {
        "char" | "byte" | "CHAR" | "BYTE" | "int8" | "INT8" => (I8, I8),
        "uchar" | "ubyte" | "UCHAR" | "UBYTE" | "uint8" | "UINT8" => (U8, U8),
        "short" | "int16" | "SHORT" | "INT16" => (I16le, I16be),
        "ushort" | "uint16" | "USHORT" | "UINT16" | "WORD" => (U16le, U16be),
        "int" | "int32" | "long" | "INT" | "INT32" | "LONG" => (I32le, I32be),
        "uint" | "uint32" | "ulong" | "UINT" | "UINT32" | "ULONG" | "DWORD" => (U32le, U32be),
        "int64" | "quad" | "QUAD" | "INT64" | "__int64" => (I64le, I64be),
        "uint64" | "uquad" | "UQUAD" | "UINT64" | "QWORD" | "__uint64" => (U64le, U64be),
        "float" | "FLOAT" => (F32le, F32be),
        "double" | "DOUBLE" => (F64le, F64be),
        _ => return None,
    };
    Some(Type::Scalar(pair.0, pair.1))
}
