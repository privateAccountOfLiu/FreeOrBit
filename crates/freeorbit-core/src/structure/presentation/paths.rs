//! Exact-ID paths into validated template/named layouts. Arrays are leaves.
use super::*;

pub(super) fn check(field: &str, members: &[String]) -> Result<(), String> {
    if members.len() > 16
        || std::iter::once(field)
            .chain(members.iter().map(String::as_str))
            .any(|id| id.len() > 128 || !super::super::template::valid_id(id))
    {
        return Err(
            "presentation reference requires a valid field and at most 16 member IDs".into(),
        );
    }
    Ok(())
}

pub(super) fn field(
    owner: &TemplateField,
    id: &str,
    members: &[String],
) -> Result<MemberInfo, String> {
    check(id, members)?;
    let mut node = owner;
    for (index, id) in std::iter::once(id)
        .chain(members.iter().map(String::as_str))
        .enumerate()
    {
        node=match node.kind.layout() {
            TemplateFieldKind::Struct {fields,..} | TemplateFieldKind::Sequence {fields} =>
                fields.iter().find(|field| field.id==id)
                    .ok_or_else(|| format!("field `{}` presentation references unknown direct member `{id}`",owner.id))?,
            TemplateFieldKind::Bitfield {dtype,slices} if index==members.len() => {
                if slices.iter().any(|slice| slice.id==id) {
                    return Ok(MemberInfo {scalar:Some(*dtype),bytes:None});
                }
                return Err(format!("unknown presentation bit slice `{id}`"));
            }
            _ => return Err("presentation path requires a record or terminal bit slice; arrays are not traversable".into()),
        };
    }
    Ok(MemberInfo {
        scalar: scalar(node),
        bytes: fixed_bytes(node),
    })
}

pub(super) fn named(
    types: &crate::NamedTypeRegistry,
    name: &str,
    id: &str,
    members: &[String],
) -> Result<MemberInfo, String> {
    use crate::NamedTypeShape;
    check(id, members)?;
    let mut current = name;
    for (index, id) in std::iter::once(id)
        .chain(members.iter().map(String::as_str))
        .enumerate()
    {
        current=match types.shape(current).map_err(|e| e.to_string())? {
            NamedTypeShape::Record(fields) | NamedTypeShape::Union(fields) =>
                &fields.iter().find(|field| field.name==id)
                    .ok_or_else(|| format!("type `{name}` presentation references unknown direct member `{id}`"))?.type_name,
            NamedTypeShape::Bitfield {storage,slices} if index==members.len() => {
                if slices.iter().any(|slice| slice.id==id) {
                    return Ok(MemberInfo {scalar:Some(storage),bytes:None});
                }
                return Err(format!("unknown presentation bit slice `{id}`"));
            }
            _ => return Err("presentation path requires a record or terminal bit slice; arrays are not traversable".into()),
        };
    }
    let scalar = types.scalar_type(current).ok();
    let bytes = match types.shape(current).map_err(|e| e.to_string())? {
        NamedTypeShape::Array { element, count }
            if matches!(
                types.scalar_type(element),
                Ok(ScalarType::I8 | ScalarType::U8)
            ) =>
        {
            Some(count as u64)
        }
        _ => None,
    };
    Ok(MemberInfo { scalar, bytes })
}
