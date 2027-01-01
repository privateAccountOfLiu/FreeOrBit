//! Prove that an instance's own bytes cannot change its extent. This is stricter
//! than 010's first-item stride guess: only immutable outer bindings may select
//! branches or size member arrays. Actual elements still use bounded sequences.
use super::*;

pub(super) fn classify<'a>(
    parsed: &Parsed<'a>,
    captures: &[Option<BTreeSet<&'a str>>],
) -> Vec<bool> {
    let mut uniform = Vec::with_capacity(parsed.types.len());
    for ty in &parsed.types {
        let proof = Proof {
            parsed,
            captures,
            uniform: &uniform,
        };
        let mut local = BTreeSet::new();
        uniform.push(match &ty.shape {
            Shape::Record(fields) | Shape::Union(fields) => {
                fields.iter().all(|field| proof.member(field, &mut local))
            }
            Shape::ControlRecord(statements) => proof.scope(statements, &mut local),
            Shape::Array(ty, _) | Shape::Presented(ty, _) => proof.child(*ty, &local),
            Shape::Enum { .. } | Shape::Bits { .. } => true,
        });
    }
    uniform
}

struct Proof<'p, 'a> {
    parsed: &'p Parsed<'a>,
    captures: &'p [Option<BTreeSet<&'a str>>],
    uniform: &'p [bool],
}

impl<'a> Proof<'_, 'a> {
    fn child(&self, ty: Type, local: &BTreeSet<&'a str>) -> bool {
        match ty {
            Type::Scalar(..) => true,
            Type::Composite(id) => {
                self.uniform[id]
                    && self.captures[id]
                        .as_ref()
                        .is_some_and(|free| free.is_disjoint(local))
            }
        }
    }

    fn member(&self, member: &Member<'a>, local: &mut BTreeSet<&'a str>) -> bool {
        if matches!(&member.count, Some(Count::Field(reference)) if local.contains(reference.root.text))
            || matches!(&member.count, Some(Count::Expression { fields, cursor, .. }) if *cursor || fields.iter().any(|reference| local.contains(reference.root.text)))
            || !self.child(member.ty, local)
        {
            return false;
        }
        if let Type::Composite(id) = member.ty
            && let Shape::Bits { members, .. } = &self.parsed.types[id].shape
        {
            local.extend(
                members
                    .iter()
                    .filter_map(|slice| (!slice.name.text.is_empty()).then_some(slice.name.text)),
            );
        } else {
            local.insert(member.name.text);
        }
        true
    }

    fn scope(&self, statements: &[Statement<'a>], local: &mut BTreeSet<&'a str>) -> bool {
        statements.iter().all(|statement| match statement {
            Statement::Local { name, value, .. } => {
                if value.cursor
                    || value
                        .fields
                        .iter()
                        .any(|field| local.contains(field.root.text))
                {
                    local.insert(name.text);
                } else {
                    local.remove(name.text);
                }
                true
            }
            Statement::Seek { .. }
            | Statement::Assign { .. }
            | Statement::Loop { .. }
            | Statement::Flow { .. } => false,
            Statement::Field(placement) => self.member(&placement.member, local),
            Statement::UntilEof(_) => false,
            Statement::PackingBoundary(_) => true,
            Statement::Branch(branch) => {
                !local.contains(branch.selector.root.text)
                    && match &branch.selection {
                        Selection::If { body, .. } => self.scope(body, &mut local.clone()),
                        Selection::Switch(cases) => cases
                            .iter()
                            .all(|case| self.scope(&case.body, &mut local.clone())),
                    }
                    && branch
                        .default
                        .as_ref()
                        .is_none_or(|body| self.scope(body, &mut local.clone()))
            }
            Statement::Conditional {
                condition,
                body,
                default,
                ..
            } => {
                !condition.cursor
                    && condition
                        .fields
                        .iter()
                        .all(|r| !local.contains(r.root.text))
                    && self.scope(body, &mut local.clone())
                    && default
                        .as_ref()
                        .is_none_or(|body| self.scope(body, &mut local.clone()))
            }
        })
    }
}

impl Lower<'_> {
    pub(super) fn is_uniform(&self, ty: Type) -> bool {
        match ty {
            Type::Scalar(..) => true,
            Type::Composite(id) => self.uniform_types[id],
        }
    }
}
