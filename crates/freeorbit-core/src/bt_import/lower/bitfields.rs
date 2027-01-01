//! Lower one padded storage unit to the shared JSON named bitfield.
use super::*;
use std::borrow::Cow;

pub(super) fn storage_id(at: Location) -> String {
    super::super::parser::member_paths::storage_id(at)
}

impl<'a> Lower<'a> {
    pub(super) fn bit_group(&self, member: &Member<'_>) -> Option<&[Member<'a>]> {
        if let Type::Composite(id) = member.ty
            && let Shape::Bits { members, .. } = &self.ast.types[id].shape
        {
            Some(members)
        } else {
            None
        }
    }

    pub(super) fn member_id<'m>(&self, member: &Member<'m>) -> Cow<'m, str> {
        if self.bit_group(member).is_some() {
            Cow::Owned(storage_id(member.name.at))
        } else {
            Cow::Borrowed(member.name.text)
        }
    }

    pub(super) fn member_symbols<'m>(&self, member: &Member<'m>) -> Vec<&'m str>
    where
        'a: 'm,
    {
        match self.bit_group(member) {
            Some(members) => members
                .iter()
                .filter_map(|slice| (!slice.name.text.is_empty()).then_some(slice.name.text))
                .collect(),
            None => vec![member.name.text],
        }
    }

    pub(super) fn declare_slices(
        &self,
        member: &Member<'a>,
        order: ByteOrder,
        declarations: &mut Declarations<'a>,
    ) {
        let Type::Composite(id) = member.ty else {
            return;
        };
        let Shape::Bits {
            little,
            big,
            members,
        } = &self.ast.types[id].shape
        else {
            return;
        };
        let dtype = if order == ByteOrder::Big {
            *big
        } else {
            *little
        };
        for slice in members.iter().filter(|slice| !slice.name.text.is_empty()) {
            declarations.insert(
                slice.name.text,
                Some(Declaration::Slice {
                    at: member.name.at,
                    dtype,
                    width: slice.bit_width.expect("packed slice"),
                }),
            );
        }
    }

    pub(super) fn lower_bits(
        &self,
        storage: ScalarType,
        members: &[Member<'a>],
        msb_first: bool,
    ) -> Result<NamedTypeDefinition, BtImportError> {
        let mut used = 0_u8;
        let mut slices = Vec::new();
        for member in members {
            let width = member.bit_width.expect("packed bit member");
            let lsb = if msb_first {
                storage.size() as u8 * 8 - used - width
            } else {
                used
            };
            used += width;
            let mut presentation = Presentation::default();
            let mut ty = member.ty;
            while let Type::Composite(id) = ty {
                let Shape::Presented(target, attributes) = &self.ast.types[id].shape else {
                    break;
                };
                let mut inherited = attributes.clone();
                inherited.overlay(&presentation);
                presentation = inherited;
                ty = *target;
            }
            presentation.overlay(&member.presentation);
            if presentation.has_text_recipe() {
                return Err(member
                    .name
                    .at
                    .error("record display callbacks cannot be applied to bitfields"));
            }
            if member.name.text.is_empty() {
                continue;
            }
            if member.name.text == "__raw" {
                return Err(member
                    .name
                    .at
                    .error("__raw is reserved for bitfield storage"));
            }
            let mut enum_values = BTreeMap::new();
            if let Type::Composite(id) = ty
                && let Shape::Enum { members, .. } = &self.ast.types[id].shape
            {
                let max = u64::MAX >> (64 - width);
                for (label, value) in members {
                    if value.parse::<u64>().is_ok_and(|number| number <= max) {
                        enum_values
                            .entry(value.clone())
                            .or_insert_with(|| label.clone());
                    }
                }
            }
            slices.push(crate::TemplateBitSlice {
                id: member.name.text.into(),
                description: presentation.description(member.name.at)?,
                name: presentation.name.unwrap_or_else(|| member.name.text.into()),
                lsb,
                width,
                enum_values,
            });
        }
        Ok(if slices.is_empty() {
            NamedTypeDefinition::Alias {
                target: storage.name().into(),
            }
        } else {
            NamedTypeDefinition::Bitfield { storage, slices }
        })
    }
}
