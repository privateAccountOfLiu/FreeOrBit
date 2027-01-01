//! Compute the free names of record bodies before specializing layouts.
//! Only types/byte order of referenced outer declarations form cache keys.
use super::*;

const MAX_CAPTURES: usize = 128;

type Names<'a> = BTreeSet<&'a str>;

pub(super) fn classify<'a>(parsed: &Parsed<'a>) -> Vec<Option<Names<'a>>> {
    let mut captures = Vec::with_capacity(parsed.types.len());
    for composite in &parsed.types {
        let mut scan = Scan {
            types: &parsed.types,
            captures: &captures,
            free: Names::new(),
        };
        let mut local = Names::new();
        let result = match &composite.shape {
            Shape::Record(fields) | Shape::Union(fields) => fields
                .iter()
                .try_for_each(|field| scan.member(field, &mut local)),
            Shape::ControlRecord(fields) => scan.scope(fields, &mut local),
            Shape::Presented(ty, _) | Shape::Array(ty, _) => scan.child_type(*ty, &local),
            Shape::Enum { .. } | Shape::Bits { .. } => Some(()),
        };
        captures.push(result.map(|()| scan.free));
    }
    captures
}

struct Scan<'p, 'a> {
    types: &'p [super::super::parser::Composite<'a>],
    captures: &'p [Option<Names<'a>>],
    free: Names<'a>,
}

impl<'a> Scan<'_, 'a> {
    fn name(&mut self, name: &'a str, local: &Names<'a>) -> Option<()> {
        if !local.contains(name) {
            self.free.insert(name);
        }
        (self.free.len() <= MAX_CAPTURES).then_some(())
    }

    fn child_type(&mut self, ty: Type, local: &Names<'a>) -> Option<()> {
        if let Type::Composite(id) = ty {
            for &name in self.captures[id].as_ref()? {
                self.name(name, local)?;
            }
        }
        Some(())
    }

    fn member(&mut self, member: &Member<'a>, local: &mut Names<'a>) -> Option<()> {
        if let Some(Count::Field(reference)) = &member.count {
            self.name(reference.root.text, local)?;
        }
        if let Some(Count::Expression { fields, .. }) = &member.count {
            for reference in fields {
                self.name(reference.root.text, local)?;
            }
        }
        self.child_type(member.ty, local)?;
        if let Type::Composite(id) = member.ty
            && let Shape::Bits { members, .. } = &self.types[id].shape
        {
            local.extend(
                members
                    .iter()
                    .filter_map(|slice| (!slice.name.text.is_empty()).then_some(slice.name.text)),
            );
        } else {
            local.insert(member.name.text);
        }
        Some(())
    }

    fn scope(&mut self, statements: &[Statement<'a>], local: &mut Names<'a>) -> Option<()> {
        for statement in statements {
            match statement {
                Statement::Local { name, value, .. } => {
                    for reference in &value.fields {
                        self.name(reference.root.text, local)?;
                    }
                    local.insert(name.text);
                }
                Statement::Seek { value, .. } => {
                    for reference in &value.fields {
                        self.name(reference.root.text, local)?;
                    }
                }
                Statement::Assign { name, value } => {
                    self.name(name.text, local)?;
                    for reference in &value.fields {
                        self.name(reference.root.text, local)?;
                    }
                }
                Statement::Loop {
                    condition,
                    body,
                    step,
                    ..
                } => {
                    for reference in &condition.fields {
                        self.name(reference.root.text, local)?;
                    }
                    self.scope(body, &mut local.clone())?;
                    self.scope(step, &mut local.clone())?;
                }
                Statement::Conditional {
                    condition,
                    body,
                    default,
                    ..
                } => {
                    for reference in &condition.fields {
                        self.name(reference.root.text, local)?;
                    }
                    self.scope(body, &mut local.clone())?;
                    if let Some(body) = default {
                        self.scope(body, &mut local.clone())?;
                    }
                }
                Statement::Field(placement) | Statement::UntilEof(placement) => {
                    self.member(&placement.member, local)?;
                }
                Statement::Branch(branch) => {
                    self.name(branch.selector.root.text, local)?;
                    match &branch.selection {
                        Selection::If { value, body, .. } => self.arm(*value, body, local)?,
                        Selection::Switch(cases) => {
                            for case in cases {
                                self.arm(case.value, &case.body, local)?;
                            }
                        }
                    }
                    if let Some(default) = &branch.default {
                        self.scope(default, &mut local.clone())?;
                    }
                }
                Statement::PackingBoundary(_) | Statement::Flow { .. } => {}
            }
        }
        Some(())
    }

    fn arm(
        &mut self,
        value: Constant<'a>,
        body: &[Statement<'a>],
        local: &Names<'a>,
    ) -> Option<()> {
        if let Some(name) = value.name {
            // A mapped field shadowing an enum constant is rejected by lowering.
            self.name(name, local)?;
        }
        self.scope(body, &mut local.clone())
    }
}
