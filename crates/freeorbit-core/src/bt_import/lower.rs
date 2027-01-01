//! Convert declaration order into the existing packed registry and sequence
//! parser. Endianness is specialized at instance use, not at type definition.
use super::{
    BtImportError, Location,
    parser::{
        Branch, Constant, Count, FieldReference, Member, Parsed, Presentation, Selection, Shape,
        Statement, TextSource, Type, bare_type,
    },
};
use crate::{
    ByteOrder, NamedTypeDefinition, NamedTypeField, ScalarType, TemplateDocument, TemplateField,
    TemplateFieldKind, TemplateOffsetBase, TemplatePresentation, TemplateSwitchCase,
    TemplateTextPart, TemplateUseLayout, TemplateValueSource,
};
use std::collections::{BTreeMap, BTreeSet};
mod arrays;
mod bitfields;
pub(super) use arrays::convert_array;
mod branches;
mod captures;
mod conditional;
mod loops;
mod presentation;
mod references;
mod sequences;
mod statements;
mod uniformity;
use references::{Declaration, Declarations};

const MAX_IMPORTED_RECORDS: u64 = 1024;
const MAX_LOWERED_STATEMENTS: usize = 16_384;
// 010 Editor's FileSize and local cursor use signed 64-bit byte positions.
const MAX_BT_VIEW_EXTENT: u64 = i64::MAX as u64;

#[derive(Clone)]
struct Resolved {
    name: String,
    size: u64,
    scalar: Option<ScalarType>,
    presentation: Presentation,
}

pub(super) fn convert(parsed: Parsed<'_>, name: &str) -> Result<TemplateDocument, BtImportError> {
    let mut lower = Lower::new(&parsed);
    let fields = lower.scope(&parsed.fields, BTreeMap::new(), None, 0)?;
    let display: String = name.trim().chars().take(64).collect();
    let id: String = display
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let mut layout = field("layout", TemplateFieldKind::Sequence { fields });
    if !parsed.display_calls.is_empty() {
        layout.description = Some(format!(
            "010 Editor display calls (not applied):\n{}",
            parsed.display_calls.join("\n")
        ));
    }
    Ok(TemplateDocument {
        schema_version: 1,
        id: format!("import.bt.{id}"),
        name: if display.is_empty() {
            "Imported Binary Template".into()
        } else {
            display
        },
        matchers: Vec::new(),
        definitions: lower.definitions,
        types: lower.types,
        fields: vec![layout],
    })
}

impl<'a> Lower<'a> {
    fn new(ast: &'a Parsed<'a>) -> Self {
        let captures = captures::classify(ast);
        Self {
            ast,
            types: BTreeMap::new(),
            specialized: BTreeMap::new(),
            definitions: BTreeMap::new(),
            variable_types: sequences::classify(ast),
            uniform_types: uniformity::classify(ast, &captures),
            captures,
            sequence_variants: BTreeMap::new(),
            branches: 0,
            lowered_statements: 0,
        }
    }
    fn charge_statement(&mut self, at: Location) -> Result<(), BtImportError> {
        if self.lowered_statements >= MAX_LOWERED_STATEMENTS {
            return Err(at.error("specialized template exceeds 16384 lowered statements"));
        }
        self.lowered_statements += 1;
        Ok(())
    }

    fn scope(
        &mut self,
        statements: &[Statement<'a>],
        declarations: Declarations<'a>,
        record_order: Option<ByteOrder>,
        depth: usize,
    ) -> Result<Vec<TemplateField>, BtImportError> {
        self.scope_parts(statements, declarations, record_order, depth)
            .map(|(fields, _)| fields)
    }

    fn scope_parts(
        &mut self,
        statements: &[Statement<'a>],
        mut declarations: Declarations<'a>,
        record_order: Option<ByteOrder>,
        depth: usize,
    ) -> Result<(Vec<TemplateField>, Declarations<'a>), BtImportError> {
        let mut names = BTreeSet::new();
        let mut fields = Vec::new();
        for statement in statements {
            let field = match statement {
                Statement::Local { name, dtype, value } => {
                    if !names.insert(name.text) {
                        return Err(name.at.error("duplicate field or local name"));
                    }
                    self.local(*name, *dtype, value, &mut declarations)?
                }
                Statement::Seek {
                    at,
                    relative,
                    value,
                } => self.seek(*at, *relative, value, &declarations)?,
                Statement::Assign { name, value } => self.assign(*name, value, &declarations)?,
                Statement::Loop { .. } => {
                    self.general_loop(statement, &declarations, record_order, depth)?
                }
                Statement::Conditional { .. } => {
                    self.conditional(statement, &declarations, record_order, depth)?
                }
                Statement::Flow { at, continuing } => {
                    self.charge_statement(*at)?;
                    field(
                        &format!("bt-flow-{}", self.lowered_statements),
                        if *continuing {
                            TemplateFieldKind::Continue
                        } else {
                            TemplateFieldKind::Break
                        },
                    )
                }
                Statement::PackingBoundary(_) => unreachable!("parser resolves packing boundaries"),
                Statement::Field(placement) => {
                    let name = placement.member.name;
                    for symbol in self.member_symbols(&placement.member) {
                        if !names.insert(symbol) {
                            return Err(name.at.error("duplicate field names are not imported"));
                        }
                    }
                    self.placement(
                        &placement.member,
                        placement.order.or(record_order).expect("mapped order"),
                        &mut declarations,
                        depth,
                        record_order.is_some(),
                    )?
                }
                Statement::Branch(branch) => {
                    self.branch(branch, &declarations, record_order, depth)?
                }
                Statement::UntilEof(placement) => {
                    let name = placement.member.name;
                    if !names.insert(name.text) {
                        return Err(name.at.error("duplicate field names are not imported"));
                    }
                    let mut local = declarations.clone();
                    let mut item = self.placement(
                        &placement.member,
                        placement.order.expect("root loop order"),
                        &mut local,
                        depth,
                        false,
                    )?;
                    let display = item.name.clone();
                    let description = item.description.take();
                    let mut repeated =
                        field(name.text, records(item, MAX_IMPORTED_RECORDS, None, None));
                    repeated.name = display;
                    repeated.description = description;
                    declarations.insert(name.text, None);
                    repeated
                }
            };
            fields.push(field);
        }
        Ok((fields, declarations))
    }

    fn placement(
        &mut self,
        member: &Member<'a>,
        order: ByteOrder,
        declarations: &mut Declarations<'a>,
        depth: usize,
        local_bits: bool,
    ) -> Result<TemplateField, BtImportError> {
        let at = member.name.at;
        self.charge_statement(at)?;
        let id = self.member_id(member);
        let declaration = (member.count.is_none() && self.bit_group(member).is_none()).then_some(
            Declaration::Mapped {
                ty: member.ty,
                order,
            },
        );
        if self.is_variable(member.ty) {
            let (definition, mut presentation) =
                self.sequence(member.ty, order, depth, declarations)?;
            presentation.overlay(&member.presentation);
            let text = self.text_presentation(&presentation, member.ty, at)?;
            let mut item = field(
                member.name.text,
                TemplateFieldKind::Use {
                    definition,
                    layout: TemplateUseLayout::Sequence,
                    size: None,
                },
            );
            item.presentation = text.clone();
            let kind = match &member.count {
                None => item.kind,
                Some(_) if presentation.optimize != Some(false) && !self.is_uniform(member.ty) => {
                    return Err(
                        at.error("arrays of variable-size records require explicit optimize=false")
                    );
                }
                Some(count)
                    if self.is_uniform(member.ty) && presentation.optimize != Some(false) =>
                {
                    let (count, count_from) = match count {
                        Count::Literal(count, _) => (*count, None),
                        Count::Field(reference) => {
                            let (source, maximum) =
                                self.record_count_source(reference, declarations)?;
                            (maximum, Some(source))
                        }
                        Count::ViewLength { expression, .. } => {
                            (MAX_BT_VIEW_EXTENT, Some(view_length_source(expression)))
                        }
                        Count::Expression {
                            expression,
                            fields,
                            cursor,
                            ..
                        } => (
                            MAX_BT_VIEW_EXTENT,
                            Some(self.expression_count_source(
                                expression,
                                fields,
                                *cursor,
                                declarations,
                            )?),
                        ),
                    };
                    TemplateFieldKind::RecordArray {
                        item: Box::new(item),
                        count,
                        count_from,
                    }
                }
                Some(Count::Literal(count, at)) => {
                    if *count > MAX_IMPORTED_RECORDS {
                        return Err(
                            at.error("variable record array exceeds the 1024-record import limit")
                        );
                    }
                    records(item, (*count).max(1), Some(*count), None)
                }
                Some(Count::Field(reference)) => {
                    let (source, maximum) = self.record_count_source(reference, declarations)?;
                    records(item, maximum.min(MAX_IMPORTED_RECORDS), None, Some(source))
                }
                Some(Count::ViewLength { expression, .. }) => records(
                    item,
                    MAX_IMPORTED_RECORDS,
                    None,
                    Some(view_length_source(expression)),
                ),
                Some(Count::Expression {
                    expression,
                    fields,
                    cursor,
                    ..
                }) => records(
                    item,
                    MAX_IMPORTED_RECORDS,
                    None,
                    Some(self.expression_count_source(
                        expression,
                        fields,
                        *cursor,
                        declarations,
                    )?),
                ),
            };
            declarations.insert(member.name.text, declaration);
            let mut field = presented_field(member.name.text, kind, presentation, at)?;
            if member.count.is_none() {
                field.presentation = text;
            }
            return Ok(field);
        }
        let mut layout = self.resolve(member.ty, order, at, depth)?;
        let mut presentation = std::mem::take(&mut layout.presentation);
        presentation.overlay(&member.presentation);
        let text = self.text_presentation(&presentation, member.ty, at)?;
        if member.count.is_some() {
            self.check_not_array(member.ty, at)?;
            if let Some(text) = &text {
                layout.name = self.presented_name(&layout.name, text, at)?;
            }
        }
        let kind = match &member.count {
            None => match member.ty {
                Type::Scalar(..) => TemplateFieldKind::Scalar {
                    dtype: layout.scalar.expect("primitive resolves to a scalar"),
                },
                Type::Composite(_) => TemplateFieldKind::Named {
                    name: layout.name,
                    resolved: None,
                },
            },
            Some(Count::Literal(count, location)) => {
                layout
                    .size
                    .checked_mul(*count)
                    .ok_or_else(|| location.error("array extent overflows u64"))?;
                TemplateFieldKind::PagedArray {
                    element: layout.name,
                    count: *count,
                    count_from: None,
                    stride: 0,
                }
            }
            Some(Count::Field(reference)) => {
                let (source, maximum) = self.record_count_source(reference, declarations)?;
                TemplateFieldKind::PagedArray {
                    element: layout.name,
                    count: maximum.min(
                        MAX_BT_VIEW_EXTENT
                            .checked_div(layout.size)
                            .ok_or_else(|| at.error("array element must have nonzero extent"))?,
                    ),
                    count_from: Some(source),
                    stride: 0,
                }
            }
            Some(Count::ViewLength { expression, at }) => {
                let count = MAX_BT_VIEW_EXTENT.checked_div(layout.size).ok_or_else(|| {
                    at.error("view-length array element must have nonzero extent")
                })?;
                TemplateFieldKind::PagedArray {
                    element: layout.name,
                    count,
                    count_from: Some(view_length_source(expression)),
                    stride: 0,
                }
            }
            Some(Count::Expression {
                expression,
                fields,
                cursor,
                at,
            }) => {
                let count = MAX_BT_VIEW_EXTENT
                    .checked_div(layout.size)
                    .ok_or_else(|| at.error("expression array element must have nonzero extent"))?;
                TemplateFieldKind::PagedArray {
                    element: layout.name,
                    count,
                    count_from: Some(self.expression_count_source(
                        expression,
                        fields,
                        *cursor,
                        declarations,
                    )?),
                    stride: 0,
                }
            }
        };
        // The initializer/count can refer to the enclosing scope; subsequent
        // statements must see the newly declared name, even if not a scalar.
        for symbol in self.member_symbols(member) {
            declarations.insert(symbol, declaration);
        }
        if local_bits {
            self.declare_slices(member, order, declarations);
        }
        let mut field = presented_field(&id, kind, presentation, at)?;
        if self.bit_group(member).is_some() {
            field.name = "Bitfield storage".into();
        }
        if member.count.is_none() {
            field.presentation = text;
        }
        Ok(field)
    }
}

fn records(
    item: TemplateField,
    max_count: u64,
    count: Option<u64>,
    count_from: Option<TemplateValueSource>,
) -> TemplateFieldKind {
    TemplateFieldKind::RepeatRecords {
        max_count,
        count,
        count_from,
        item: Box::new(item),
    }
}

fn presented_field(
    id: &str,
    kind: TemplateFieldKind,
    presentation: Presentation,
    at: Location,
) -> Result<TemplateField, BtImportError> {
    let mut field = field(id, kind);
    field.description = presentation.description(at)?;
    if let Some(name) = presentation.name {
        field.name = name;
    }
    Ok(field)
}

fn view_length_source(expression: &str) -> TemplateValueSource {
    TemplateValueSource {
        view_length: true,
        expr: Some(expression.into()),
        ..value_source(ScalarType::U64le)
    }
}

fn value_source(dtype: ScalarType) -> TemplateValueSource {
    TemplateValueSource {
        at: 0,
        dtype,
        field: None,
        members: Vec::new(),
        view_length: false,
        base: TemplateOffsetBase::Parent,
        expr: None,
        sources: Default::default(),
        scale: 1,
        add: 0,
    }
}

fn field(name: &str, kind: TemplateFieldKind) -> TemplateField {
    TemplateField {
        id: name.into(),
        name: name.into(),
        at: 0,
        at_from: None,
        description: None,
        presentation: None,
        enum_values: Default::default(),
        when: None,
        kind,
    }
}

fn count_type(dtype: ScalarType) -> Option<(ScalarType, u64)> {
    use ScalarType::*;
    Some(match dtype {
        U8 => (U8, u8::MAX.into()),
        I8 => (U8, i8::MAX as u64),
        U16le | U16be => (dtype, u16::MAX.into()),
        I16le => (U16le, i16::MAX as u64),
        I16be => (U16be, i16::MAX as u64),
        U32le | U32be => (dtype, u32::MAX.into()),
        I32le => (U32le, i32::MAX as u64),
        I32be => (U32be, i32::MAX as u64),
        U64le | U64be => (dtype, u64::MAX),
        I64le => (U64le, i64::MAX as u64),
        I64be => (U64be, i64::MAX as u64),
        _ => return None,
    })
}

struct Lower<'a> {
    ast: &'a Parsed<'a>,
    types: BTreeMap<String, NamedTypeDefinition>,
    specialized: BTreeMap<(usize, bool), Resolved>,
    definitions: BTreeMap<String, Vec<TemplateField>>,
    variable_types: Vec<bool>,
    uniform_types: Vec<bool>,
    captures: Vec<Option<BTreeSet<&'a str>>>,
    sequence_variants: BTreeMap<(usize, bool), Vec<references::CaptureKey<'a>>>,
    branches: usize,
    lowered_statements: usize,
}

impl Lower<'_> {
    fn resolve(
        &mut self,
        ty: Type,
        order: ByteOrder,
        at: Location,
        depth: usize,
    ) -> Result<Resolved, BtImportError> {
        if depth >= 32 {
            return Err(at.error("resolved type depth exceeds 32 levels"));
        }
        if self.is_variable(ty) {
            return Err(at.error("variable-size records cannot be used in a packed type"));
        }
        let big = order == ByteOrder::Big;
        let id = match ty {
            Type::Scalar(le, be) => {
                let dtype = if big { be } else { le };
                return Ok(Resolved {
                    name: dtype.name().into(),
                    size: dtype.size(),
                    scalar: Some(dtype),
                    presentation: Presentation::default(),
                });
            }
            Type::Composite(id) => id,
        };
        if let Some(resolved) = self.specialized.get(&(id, big)) {
            return Ok(resolved.clone());
        }
        let composite = &self.ast.types[id];
        if let Shape::Presented(target, presentation) = &composite.shape {
            let mut resolved = self.resolve(*target, order, composite.at, depth + 1)?;
            resolved.presentation.overlay(presentation);
            if let Some(text) = self.text_presentation(&resolved.presentation, ty, composite.at)? {
                resolved.name = self.presented_name(&resolved.name, &text, composite.at)?;
            }
            self.specialized.insert((id, big), resolved.clone());
            return Ok(resolved);
        }
        let label: String = composite
            .name
            .unwrap_or("anonymous")
            .chars()
            .take(46)
            .collect();
        let name = format!("Bt_{id}_{label}_{}", if big { "be" } else { "le" });
        let (definition, size, scalar) = match &composite.shape {
            Shape::Enum {
                little,
                big: big_endian,
                members,
            } => {
                let dtype = if big { *big_endian } else { *little };
                (
                    NamedTypeDefinition::Enum {
                        storage: dtype.name().into(),
                        members: members.clone(),
                    },
                    dtype.size(),
                    Some(dtype),
                )
            }
            Shape::Bits {
                little,
                big: big_endian,
                members,
            } => {
                let dtype = if big { *big_endian } else { *little };
                (self.lower_bits(dtype, members, big)?, dtype.size(), None)
            }
            Shape::Array(element, count) => {
                self.check_not_array(*element, composite.at)?;
                let element = self.resolve(*element, order, composite.at, depth + 1)?;
                let (definition, size) = self.fixed_array(element, *count, composite.at)?;
                (definition, size, None)
            }
            Shape::Record(members) | Shape::Union(members) => {
                let union = matches!(&composite.shape, Shape::Union(_));
                let mut fields = Vec::with_capacity(members.len());
                let mut size = 0_u64;
                for member in members {
                    let at = member.name.at;
                    let mut ty = self.resolve(member.ty, order, at, depth + 1)?;
                    let mut presentation = std::mem::take(&mut ty.presentation);
                    presentation.overlay(&member.presentation);
                    let text = self.text_presentation(&presentation, member.ty, at)?;
                    if let Some(text) = text {
                        // Member-level metadata can override the typedef recipe
                        // without changing other instances of its packed type.
                        ty.name = self.presented_name(&ty.name, &text, at)?;
                    }
                    if let Some(Count::Literal(count, literal)) = member.count {
                        self.check_not_array(member.ty, at)?;
                        let (definition, size) = self.fixed_array(ty, count, literal)?;
                        let name = format!("Bt_array_{}", self.types.len());
                        self.add_type(name.clone(), definition, at)?;
                        ty = Resolved {
                            name,
                            size,
                            scalar: None,
                            presentation: Presentation::default(),
                        };
                    }
                    size = if union {
                        size.max(ty.size)
                    } else {
                        size.checked_add(ty.size)
                            .ok_or_else(|| at.error("packed record extent overflows u64"))?
                    };
                    fields.push(NamedTypeField {
                        name: self.member_id(member).into_owned(),
                        type_name: ty.name,
                        description: presentation.description(at)?,
                        label: presentation
                            .name
                            .or_else(|| self.bit_group(member).map(|_| "Bitfield storage".into())),
                    });
                }
                (
                    if union {
                        NamedTypeDefinition::Union { fields }
                    } else {
                        NamedTypeDefinition::Record { fields }
                    },
                    size,
                    None,
                )
            }
            Shape::Presented(..) => unreachable!("presentation resolved before layout"),
            Shape::ControlRecord(..) => unreachable!("control records lower to sequences"),
        };
        self.add_type(name.clone(), definition, composite.at)?;
        let resolved = Resolved {
            name,
            size,
            scalar,
            presentation: Presentation::default(),
        };
        self.specialized.insert((id, big), resolved.clone());
        Ok(resolved)
    }

    fn fixed_array(
        &self,
        element: Resolved,
        count: u64,
        at: Location,
    ) -> Result<(NamedTypeDefinition, u64), BtImportError> {
        if count > crate::named_types::MAX_TYPE_ARRAY_ITEMS as u64 {
            return Err(at.error("packed type member arrays are limited to 1024 items; top-level paged arrays can be larger"));
        }
        let size = element
            .size
            .checked_mul(count)
            .ok_or_else(|| at.error("packed array extent overflows u64"))?;
        Ok((
            NamedTypeDefinition::Array {
                element: element.name,
                count: count as usize,
            },
            size,
        ))
    }

    fn add_type(
        &mut self,
        name: String,
        definition: NamedTypeDefinition,
        at: Location,
    ) -> Result<(), BtImportError> {
        if self.types.len() >= crate::named_types::MAX_NAMED_TYPES {
            return Err(at.error("endian-specialized packed catalog exceeds 128 types"));
        }
        self.types.insert(name, definition);
        Ok(())
    }

    fn check_not_array(&self, mut ty: Type, at: Location) -> Result<(), BtImportError> {
        while let Type::Composite(id) = ty {
            match &self.ast.types[id].shape {
                Shape::Array(..) => {
                    return Err(at.error("array of an array typedef is not imported"));
                }
                Shape::Presented(target, _) => ty = *target,
                _ => break,
            }
        }
        Ok(())
    }
}
