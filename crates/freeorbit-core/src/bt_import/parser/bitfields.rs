//! Coalesce adjacent padded declarations before lowering. Extents are byte-order independent.
use super::*;

impl<'a> Parser<'a> {
    pub(super) fn pack_statements(
        &mut self,
        statements: Vec<Statement<'a>>,
    ) -> Result<Vec<Statement<'a>>, BtImportError> {
        let mut statements = statements.into_iter().peekable();
        let mut result = Vec::new();
        let mut after_bits = false;
        let mut boundary = None;
        while let Some(statement) = statements.next() {
            match statement {
                Statement::PackingBoundary(at) => {
                    if after_bits {
                        boundary = Some(at);
                    }
                }
                Statement::Field(first) if first.member.bit_width.is_some() => {
                    if let Some(at) = boundary {
                        return Err(at.error("endian calls or control flow between adjacent bitfield declarations are not imported"));
                    }
                    let order = first.order;
                    let mut group = vec![first.member];
                    while matches!(statements.peek(), Some(Statement::Field(next)) if next.order == order && next.member.bit_width.is_some())
                    {
                        let Some(Statement::Field(next)) = statements.next() else {
                            unreachable!()
                        };
                        group.push(next.member);
                    }
                    result.extend(
                        self.pack_members(group)?
                            .into_iter()
                            .map(|member| Statement::Field(Placement { member, order })),
                    );
                    after_bits = true;
                }
                statement @ Statement::Branch(_) if after_bits => {
                    if let Statement::Branch(branch) = &statement {
                        boundary = Some(branch.at);
                    }
                    result.push(statement);
                }
                statement @ (Statement::Local { .. }
                | Statement::Assign { .. }
                | Statement::Loop { .. }
                | Statement::Conditional { .. }
                | Statement::Flow { .. }
                | Statement::Seek { .. })
                    if after_bits =>
                {
                    boundary = Some(match &statement {
                        Statement::Local { name, .. } | Statement::Assign { name, .. } => name.at,
                        Statement::Conditional { at, .. } => *at,
                        Statement::Seek { at, .. }
                        | Statement::Loop { at, .. }
                        | Statement::Flow { at, .. } => *at,
                        _ => unreachable!(),
                    });
                    result.push(statement);
                }
                statement => {
                    after_bits = false;
                    boundary = None;
                    result.push(statement);
                }
            }
        }
        Ok(result)
    }

    pub(super) fn pack_members(
        &mut self,
        members: Vec<Member<'a>>,
    ) -> Result<Vec<Member<'a>>, BtImportError> {
        let mut members = members.into_iter().peekable();
        let mut result = Vec::new();
        while let Some(first) = members.next() {
            let Some(width) = first.bit_width else {
                result.push(first);
                continue;
            };
            let name = first.name;
            let (little, big) = self.bit_storage(&first)?;
            let capacity = little.size() as u8 * 8;
            let mut used = width;
            let mut group = vec![first];
            while let Some(next) = members.peek() {
                let Some(width) = next.bit_width else {
                    break;
                };
                let (next_storage, _) = self.bit_storage(next)?;
                if next_storage.size() != little.size()
                    || u16::from(used) + u16::from(width) > u16::from(capacity)
                {
                    break;
                }
                used += width;
                group.push(members.next().expect("peeked member"));
            }
            let ty = self.push_type(
                None,
                name.at,
                Shape::Bits {
                    little,
                    big,
                    members: group,
                },
            )?;
            result.push(Member {
                name,
                ty,
                count: None,
                bit_width: None,
                presentation: Presentation::default(),
            });
        }
        Ok(result)
    }

    fn bit_storage(&self, member: &Member<'a>) -> Result<(ScalarType, ScalarType), BtImportError> {
        let storage = match bare_type(&self.types, member.ty) {
            Type::Scalar(little, big) => Some((little, big)),
            Type::Composite(id) => match &self.types[id].shape {
                Shape::Enum { little, big, .. } => Some((*little, *big)),
                _ => None,
            },
        };
        let (little, big) = storage
            .filter(|(dtype, _)| dtype.raw_integer_type() == Some(*dtype))
            .ok_or_else(|| {
                member
                    .name
                    .at
                    .error("padded bitfields require unsigned integer or enum storage")
            })?;
        if u64::from(member.bit_width.expect("bitfield")) > little.size() * 8 {
            return Err(member
                .name
                .at
                .error("bitfield width exceeds its storage unit"));
        }
        Ok((little, big))
    }
}
