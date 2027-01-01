//! Variable records lower to reusable JSON sequences, not guessed strides.
use super::*;

pub(super) fn classify(parsed: &Parsed<'_>) -> Vec<bool> {
    let mut variable = Vec::with_capacity(parsed.types.len());
    for ty in &parsed.types {
        // AST references are to previously defined types.
        let has_variable_extent = |ty| match ty {
            Type::Scalar(..) => false,
            Type::Composite(id) => variable[id],
        };
        variable.push(match &ty.shape {
            Shape::Enum { .. } | Shape::Bits { .. } => false,
            Shape::ControlRecord(_) => true,
            Shape::Array(element, _) | Shape::Presented(element, _) => {
                has_variable_extent(*element)
            }
            Shape::Record(fields) | Shape::Union(fields) => fields.iter().any(|field| {
                matches!(
                    field.count,
                    Some(Count::Field(_) | Count::ViewLength { .. } | Count::Expression { .. })
                ) || has_variable_extent(field.ty)
            }),
        });
    }
    variable
}

impl<'a> Lower<'a> {
    pub(super) fn is_variable(&self, ty: Type) -> bool {
        match ty {
            Type::Scalar(..) => false,
            Type::Composite(id) => self.variable_types[id],
        }
    }

    pub(super) fn sequence(
        &mut self,
        ty: Type,
        order: ByteOrder,
        depth: usize,
        outer: &Declarations<'a>,
    ) -> Result<(String, Presentation), BtImportError> {
        let Type::Composite(id) = ty else {
            unreachable!("only defined types can be variable records");
        };
        let composite = &self.ast.types[id];
        if depth >= 32 {
            return Err(composite.at.error("resolved type depth exceeds 32 levels"));
        }
        match &composite.shape {
            Shape::Presented(target, presentation) => {
                let (definition, mut inherited) =
                    self.sequence(*target, order, depth + 1, outer)?;
                inherited.overlay(presentation);
                return Ok((definition, inherited));
            }
            Shape::Record(_) | Shape::ControlRecord(_) => {}
            Shape::Union(_) => {
                return Err(composite
                    .at
                    .error("variable-size union members are not imported"));
            }
            Shape::Array(..) => {
                return Err(composite
                    .at
                    .error("arrays of variable-size records are not imported"));
            }
            Shape::Enum { .. } | Shape::Bits { .. } => {
                unreachable!("packed scalars and bit groups always have fixed extent")
            }
        }
        let capture = self.captures[id]
            .as_ref()
            .ok_or_else(|| {
                composite
                    .at
                    .error("record layout exceeds 128 captured names")
            })?
            .iter()
            .filter_map(|name| outer.get(name).map(|value| (*name, *value)))
            .collect::<references::CaptureKey<'a>>();
        let big = order == ByteOrder::Big;
        let key = (id, big);
        let variants = self
            .sequence_variants
            .get(&key)
            .map_or(&[][..], Vec::as_slice);
        let existing = variants.iter().position(|signature| signature == &capture);
        let variant = existing.unwrap_or(variants.len());
        let endian = if big { "be" } else { "le" };
        let mut definition = format!("bt_sequence_{id}_{endian}");
        if variant != 0 {
            definition.push_str(&format!("_{variant}"));
        }
        if existing.is_none() {
            let mut declarations = capture.iter().copied().collect();
            let fields = match &composite.shape {
                Shape::Record(members) => members
                    .iter()
                    .map(|member| self.placement(member, order, &mut declarations, depth + 1, true))
                    .collect::<Result<Vec<_>, _>>()?,
                Shape::ControlRecord(statements) => {
                    self.scope(statements, declarations, Some(order), depth + 1)?
                }
                _ => unreachable!(),
            };
            if self.definitions.len() >= 256 {
                return Err(composite
                    .at
                    .error("record layout exceeds 256 specialized definitions"));
            }
            self.sequence_variants.entry(key).or_default().push(capture);
            self.definitions.insert(definition.clone(), fields);
        }
        Ok((definition, Presentation::default()))
    }
}
