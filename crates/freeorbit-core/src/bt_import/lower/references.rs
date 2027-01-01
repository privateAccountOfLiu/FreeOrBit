//! Resolve source-level record members to exact IDs and their declared byte
//! order. No offset is inferred: runtime reuses the mapped observation.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Declaration {
    Local(ScalarType),
    Mapped {
        ty: Type,
        order: ByteOrder,
    },
    Slice {
        at: Location,
        dtype: ScalarType,
        width: u8,
    },
}

// Non-scalar/array declarations still shadow inherited names and constants.
pub(super) type Declarations<'a> = BTreeMap<&'a str, Option<Declaration>>;
pub(super) type CaptureKey<'a> = Vec<(&'a str, Option<Declaration>)>;

pub(super) struct Reference {
    root: String,
    members: Vec<String>,
    pub dtype: ScalarType,
    bit_width: Option<u8>,
}

impl Reference {
    pub(super) fn into_source(self, raw_type: ScalarType) -> TemplateValueSource {
        TemplateValueSource {
            field: Some(self.root),
            members: self.members,
            ..value_source(raw_type)
        }
    }
}

impl Lower<'_> {
    pub(super) fn expression_count_source(
        &self,
        expression: &str,
        fields: &[FieldReference<'_>],
        cursor: bool,
        declarations: &Declarations<'_>,
    ) -> Result<TemplateValueSource, BtImportError> {
        let mut source = view_length_source(expression);
        if cursor {
            source.sources.insert(
                "cursor".into(),
                crate::TemplateScalarSource {
                    at: 0,
                    dtype: ScalarType::U64le,
                    field: None,
                    members: vec![],
                    view_length: false,
                    cursor: true,
                    base: TemplateOffsetBase::Parent,
                },
            );
        }
        for (index, field) in fields.iter().enumerate() {
            let reason = "array expression requires previous integer fields";
            let resolved = self.reference(field, declarations, reason, reason)?;
            source.sources.insert(
                format!("v{index}"),
                crate::TemplateScalarSource {
                    at: 0,
                    dtype: resolved.dtype,
                    field: Some(resolved.root),
                    members: resolved.members,
                    view_length: false,
                    cursor: false,
                    base: TemplateOffsetBase::Parent,
                },
            );
        }
        Ok(source)
    }

    pub(super) fn record_count_source(
        &self,
        reference: &FieldReference<'_>,
        declarations: &Declarations<'_>,
    ) -> Result<(TemplateValueSource, u64), BtImportError> {
        let reason = "array count must refer to a previous 8/16/32-bit integer field, a 64-bit integer field, or a bit slice up to 32 bits";
        let resolved = self.reference(reference, declarations, reason, reason)?;
        let (dtype, max) = if let Some(width @ 1..=32) = resolved.bit_width {
            (resolved.dtype, (1_u64 << width) - 1)
        } else {
            count_type(resolved.dtype).ok_or_else(|| reference.root.at.error(reason))?
        };
        Ok((resolved.into_source(dtype), max))
    }

    pub(super) fn reference(
        &self,
        reference: &FieldReference<'_>,
        declarations: &Declarations<'_>,
        root_error: &str,
        scalar_error: &str,
    ) -> Result<Reference, BtImportError> {
        let declaration = declarations
            .get(reference.root.text)
            .copied()
            .flatten()
            .ok_or_else(|| reference.root.at.error(root_error))?;
        let (ty, order) = match declaration {
            Declaration::Local(dtype) => (Type::Scalar(dtype, dtype), ByteOrder::Little),
            Declaration::Mapped { ty, order } => (ty, order),
            Declaration::Slice { at, dtype, width } => {
                if let Some(member) = reference.members.first() {
                    return Err(member
                        .at
                        .error("member reference requires a record or union"));
                }
                return Ok(Reference {
                    root: super::bitfields::storage_id(at),
                    members: vec![reference.root.text.into()],
                    dtype,
                    bit_width: Some(width),
                });
            }
        };
        let resolved =
            super::super::parser::member_paths::resolve(&self.ast.types, ty, &reference.members)?;
        let last = reference.members.last().copied().unwrap_or(reference.root);
        if resolved.count.is_some() {
            return Err(last
                .at
                .error("an array member cannot supply an integer value"));
        }
        let dtype = resolved
            .scalar_pair(&self.ast.types)
            .map(|(little, big)| if order == ByteOrder::Big { big } else { little })
            .filter(|dtype| dtype.raw_integer_type().is_some())
            .ok_or_else(|| last.at.error(scalar_error))?;
        Ok(Reference {
            root: reference.root.text.into(),
            members: resolved.ids,
            dtype,
            bit_width: resolved.bit_width,
        })
    }
}
