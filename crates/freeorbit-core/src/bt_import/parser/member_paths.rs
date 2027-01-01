//! Shared AST member resolution for layout operands and display recipes.
use super::*;

pub(in crate::bt_import) fn storage_id(at: Location) -> String {
    format!("__bt_bits_{}_{}", at.line, at.column)
}

pub(in crate::bt_import) struct ResolvedMember<'p, 'a> {
    pub ids: Vec<String>,
    pub ty: Type,
    pub count: Option<&'p Count<'a>>,
    pub bit_width: Option<u8>,
}

impl ResolvedMember<'_, '_> {
    pub fn scalar_pair(&self, types: &[Composite<'_>]) -> Option<(ScalarType, ScalarType)> {
        if self.count.is_some() {
            return None;
        }
        match bare_type(types, self.ty) {
            Type::Scalar(le, be) => Some((le, be)),
            Type::Composite(id) => match types[id].shape {
                Shape::Enum { little, big, .. } => Some((little, big)),
                _ => None,
            },
        }
    }

    pub fn ascii(&self, types: &[Composite<'_>]) -> bool {
        matches!(
            bare_type(types, self.ty),
            Type::Scalar(ScalarType::I8 | ScalarType::U8, _)
        ) && matches!(self.count, Some(Count::Literal(1..=256, _)))
    }
}

pub(in crate::bt_import) fn resolve<'p, 'a>(
    types: &'p [Composite<'a>],
    mut ty: Type,
    path: &[Token<'a>],
) -> Result<ResolvedMember<'p, 'a>, BtImportError> {
    let mut result = ResolvedMember {
        ids: Vec::new(),
        ty,
        count: None,
        bit_width: None,
    };
    for token in path {
        if result.count.is_some() {
            return Err(token
                .at
                .error("arrays are not traversable by a member reference"));
        }
        let Type::Composite(id) = bare_type(types, ty) else {
            return Err(token
                .at
                .error("member reference requires a record or union"));
        };
        let shape = &types[id].shape;
        if !shape.is_record() && !matches!(shape, Shape::Union(_)) {
            return Err(token
                .at
                .error("member reference requires a record or union, not an array or scalar"));
        }
        if let Some(member)=shape.direct_members().find(|member|
            member.name.text==token.text && !matches!(member.ty,Type::Composite(id) if matches!(types[id].shape,Shape::Bits {..}))
        ) {
            ty=member.ty;
            result.count=member.count.as_ref();
        } else if let Some((group,slice,little,big))=shape.direct_members().find_map(|member| {
            let Type::Composite(id)=member.ty else {return None};
            let Shape::Bits {little,big,members}= &types[id].shape else {return None};
            let slice=members.iter().find(|slice| slice.name.text==token.text)?;
            Some((member,slice,*little,*big))
        }) {
            result.ids.push(storage_id(group.name.at));
            ty=Type::Scalar(little,big);
            result.bit_width=slice.bit_width;
        } else {
            return Err(token.at.error(format!("unknown record member `{}`; a direct record member is required at each path segment",token.text)))
        }
        result.ids.push(token.text.into());
        if result.ids.len() > 16 {
            return Err(token.at.error("resolved member path exceeds 16 IDs"));
        }
        result.ty = ty;
    }
    Ok(result)
}
