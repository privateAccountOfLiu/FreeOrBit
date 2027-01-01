//! Fixed member layout queries shared by scripting and structured clients.
use super::{NamedTypeError, NamedTypeField, NamedTypeRegistry, NamedTypeShape, error};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedTypeMember {
    pub name: String,
    pub type_name: String,
    pub offset: u64,
    pub size: u64,
}

impl NamedTypeRegistry {
    pub fn member_layout(
        &self,
        name: &str,
        member: &str,
    ) -> Result<NamedTypeMember, NamedTypeError> {
        let (fields, sequential) = self.layout_fields(name)?;
        let mut offset = 0;
        for field in fields {
            let size = self.byte_size(&field.type_name)?;
            if field.name == member {
                return Ok(NamedTypeMember {
                    name: field.name.clone(),
                    type_name: field.type_name.clone(),
                    offset,
                    size,
                });
            }
            if sequential {
                offset += size; // checked when the whole registry was compiled
            }
        }
        error(format!("{name:?} has no member {member:?}"))
    }

    pub(crate) fn member_query_work(&self, name: &str) -> Result<usize, NamedTypeError> {
        Ok(self
            .layout_fields(name)?
            .0
            .iter()
            .map(|field| field.name.len() + field.type_name.len() + 64)
            .sum())
    }

    fn layout_fields(&self, name: &str) -> Result<(&[NamedTypeField], bool), NamedTypeError> {
        match self.shape(name)? {
            NamedTypeShape::Record(fields) => Ok((fields, true)),
            NamedTypeShape::Union(fields) => Ok((fields, false)),
            _ => error(format!("{name:?} is not a record or union")),
        }
    }
}
