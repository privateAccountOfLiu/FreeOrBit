//! Resolve formatter names to validated template text operations.
use super::*;

impl Lower<'_> {
    pub(super) fn presented_name(
        &mut self,
        target: &str,
        text: &TemplatePresentation,
        at: Location,
    ) -> Result<String, BtImportError> {
        if matches!(self.types.get(target), Some(NamedTypeDefinition::Presented { presentation, .. }) if presentation == text)
        {
            return Ok(target.into());
        }
        if let Some((name, _)) = self.types.iter().find(|(_, definition)|
            matches!(definition, NamedTypeDefinition::Presented { target: base, presentation } if base == target && presentation == text)
        ) {
            return Ok(name.clone());
        }
        let name = format!("Bt_display_{}", self.types.len());
        self.add_type(
            name.clone(),
            NamedTypeDefinition::Presented {
                target: target.into(),
                presentation: text.clone(),
            },
            at,
        )?;
        Ok(name)
    }

    pub(super) fn text_presentation(
        &self,
        presentation: &Presentation,
        ty: Type,
        at: Location,
    ) -> Result<Option<TemplatePresentation>, BtImportError> {
        if !presentation.has_text_recipe() {
            return Ok(None);
        }
        let ty = bare_type(&self.ast.types, ty);
        let scalar = super::super::parser::member_paths::resolve(&self.ast.types, ty, &[])?
            .scalar_pair(&self.ast.types)
            .is_some();
        if !scalar && !matches!(ty, Type::Composite(id) if self.ast.types[id].shape.is_record()) {
            return Err(
                at.error("read and computed comment presentation require a record or scalar")
            );
        }
        let compile = |source: &TextSource| match source {
            TextSource::Literal(text) => Ok(vec![TemplateTextPart::Literal { text: text.clone() }]),
            TextSource::Callback { name, at } => {
                let callback = self
                    .ast
                    .callbacks
                    .get(name.as_str())
                    .ok_or_else(|| at.error("display callback was not defined"))?;
                if callback.target != ty {
                    return Err(at.error(format!(
                        "display callback `{name}` expects a different {} type",
                        if scalar { "scalar" } else { "record" }
                    )));
                }
                Ok(callback.parts.clone())
            }
        };
        let value = presentation
            .value
            .as_ref()
            .map(compile)
            .transpose()?
            .unwrap_or_default();
        let comment = match &presentation.comment {
            Some(source @ TextSource::Callback { .. }) => compile(source)?,
            _ => Vec::new(),
        };
        Ok(Some(TemplatePresentation {
            scalar,
            value,
            comment,
        }))
    }
}
