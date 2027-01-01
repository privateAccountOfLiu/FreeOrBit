//! Range-tree projection shares the script decoder/observer, not UI formatting.
use super::super::{
    fields::observation::{Location, Observer},
    results::PublishedResults,
};
use super::*;
use crate::StructureField;
mod presentation;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackedArrayFieldPage {
    pub page: PackedArrayPage,
    pub fields: Vec<StructureField>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<crate::Diagnostic>,
}

/// Decodes one page and projects original absolute indexes/ranges. Leaf scalar
/// metadata permits the host's normal version-checked template editing flow;
/// the returned DTO itself confers no edit/commit authority.
pub fn read_packed_array_field_page(
    view: &impl ByteView,
    request: &PackedArrayPageRequest,
    path: &str,
    cancellation: Option<&AtomicBool>,
) -> Result<PackedArrayFieldPage, PackedArrayError> {
    if path.len() > 8192 {
        return invalid("array field path exceeds 8192 bytes");
    }
    let page = read_packed_array_page(view, request, cancellation)?;
    let types = NamedTypeRegistry::compile(&request.layout.types)?;
    let mut published = PublishedResults::new(MAX_PACKED_ARRAY_PAGE_BYTES);
    let mut fields = Vec::with_capacity(page.values.len());
    let mut diagnostics = Vec::new();
    for (position, value) in page.values.iter().enumerate() {
        if cancellation.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err(PackedArrayError::Cancelled);
        }
        let index = page.start + position as u64;
        let mut observer = Observer {
            types: &types,
            published: &mut published,
            line: 0,
        };
        let mut field = observer
            .named(
                &page.array.element,
                value,
                Location {
                    name: &format!("[{index}]"),
                    offset: page.array.offset + index * page.array.stride,
                    path: format!("{path}[{index}]"),
                    depth: 1,
                },
            )
            .map_err(|error| PackedArrayError::Value(error.to_string()))?;
        enable_scalars(&mut field, &types);
        presentation::apply(
            &types,
            &page.array.element,
            value,
            &mut field,
            &mut published,
            &mut diagnostics,
        )?;
        fields.push(field);
    }
    if !request.binding.is_current(view) {
        return Err(PackedArrayError::Stale);
    }
    let result = PackedArrayFieldPage {
        page,
        fields,
        diagnostics,
    };
    let bytes =
        serde_json::to_vec(&result).map_err(|error| PackedArrayError::Value(error.to_string()))?;
    if bytes.len() > MAX_PACKED_ARRAY_PAGE_BYTES {
        return invalid(
            "rendered field page exceeds the 64 KiB result budget; request fewer items",
        );
    }
    Ok(result)
}

fn enable_scalars(field: &mut StructureField, types: &NamedTypeRegistry) {
    field.dtype = types.scalar_type(&field.r#type).ok().or_else(|| {
        field
            .r#type
            .starts_with("bitfield<")
            .then(|| field.children.first()?.bit_slice.map(|slice| slice.storage))
            .flatten()
    });
    for child in &mut field.children {
        enable_scalars(child, types);
    }
}
