//! Shared projection of validated bit slices in ordinary and packed-page trees.
use super::model::{BitSliceRange, FieldStatus, ScalarType, StructureField, TemplateBitSlice};

pub(crate) fn slice_node(
    storage: ScalarType,
    slice: &TemplateBitSlice,
    raw: u64,
    offset: u64,
    parent: &str,
) -> StructureField {
    let value = slice.extract(raw).to_string();
    let mut kind = if slice.width == 1 {
        format!("bit {}", slice.lsb)
    } else {
        format!(
            "bits {}:{}",
            u16::from(slice.lsb) + u16::from(slice.width) - 1,
            slice.lsb
        )
    };
    if let Some(label) = slice.enum_values.get(&value) {
        kind.push_str(&format!(" ({label})"));
    }
    StructureField {
        name: slice.name.clone(),
        r#type: kind,
        description: slice.description.clone(),
        value,
        offset,
        size: storage.size(),
        children: Vec::new(),
        path: format!("{parent}.{}", slice.id),
        status: FieldStatus::Complete,
        dtype: None,
        display: None,
        display_value: None,
        bit_slice: Some(BitSliceRange {
            storage,
            lsb: slice.lsb,
            width: slice.width,
        }),
    }
}
