//! Read-free layout probing. Opaque item leaves deliberately publish no numeric
//! observations: a local count/selector cannot accidentally use invented zeroes.
use super::*;

pub(super) fn is_geometry_leaf(kind: &TemplateFieldKind) -> bool {
    matches!(
        kind,
        TemplateFieldKind::Scalar { .. }
            | TemplateFieldKind::NamedScalar { .. }
            | TemplateFieldKind::Bitfield { .. }
            | TemplateFieldKind::Bytes { .. }
            | TemplateFieldKind::AssertScalar { .. }
            | TemplateFieldKind::AssertBytes { .. }
    )
}

impl Parser<'_> {
    pub(super) fn parse_geometry_leaf(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
    ) -> Option<StructureField> {
        let mut node = StructureField {
            name: field.name.clone(),
            r#type: "geometry".into(),
            description: None,
            value: String::new(),
            offset,
            size: 0,
            children: Vec::new(),
            path,
            status: FieldStatus::Complete,
            dtype: None,
            display: None,
            display_value: None,
            bit_slice: None,
        };
        match field.kind.layout() {
            TemplateFieldKind::Scalar { dtype }
            | TemplateFieldKind::NamedScalar {
                resolved: Some(dtype),
                ..
            }
            | TemplateFieldKind::AssertScalar { dtype, .. } => {
                node.size = dtype.size();
                node.dtype = Some(*dtype);
            }
            TemplateFieldKind::AssertBytes { hex } => node.size = (hex.len() / 2) as u64,
            TemplateFieldKind::Bytes {
                length,
                length_from,
                ..
            } => {
                let (size, status) = self.resolve_bounded_scalar(
                    *length,
                    length_from.as_ref(),
                    base,
                    &node.path,
                    "bytes length",
                );
                node.size = size;
                node.status = status;
            }
            TemplateFieldKind::Bitfield { dtype, slices } => {
                node.size = dtype.size();
                for slice in slices {
                    if self.nodes >= self.limits.max_nodes {
                        self.diagnostic(
                            &node.path,
                            offset,
                            "max_nodes exceeded in bitfield geometry",
                        );
                        node.status = FieldStatus::Invalid;
                        break;
                    }
                    self.nodes += 1;
                    let mut child =
                        super::super::bitfield::slice_node(*dtype, slice, 0, offset, &node.path);
                    child.value.clear();
                    if !self.charge_result_node(&child) {
                        node.status = FieldStatus::Invalid;
                        break;
                    }
                    node.children.push(child);
                }
            }
            _ => unreachable!("geometry leaf classification"),
        }
        Some(node)
    }
}
