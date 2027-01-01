//! Source locals lower to typed non-storage JSON bindings; no host execution.
use super::super::{lexer::Token, parser::ValueExpression};
use super::*;
impl<'a> Lower<'a> {
    pub(super) fn local(
        &mut self,
        name: Token<'a>,
        dtype: ScalarType,
        value: &ValueExpression<'a>,
        declarations: &mut Declarations<'a>,
    ) -> Result<TemplateField, BtImportError> {
        self.charge_statement(name.at)?;
        let source = self.expression_count_source(
            &value.expression,
            &value.fields,
            value.cursor,
            declarations,
        )?;
        declarations.insert(name.text, Some(Declaration::Local(dtype)));
        Ok(field(
            name.text,
            TemplateFieldKind::Local {
                dtype,
                value: source,
            },
        ))
    }
    pub(super) fn assign(
        &mut self,
        name: Token<'a>,
        value: &ValueExpression<'a>,
        declarations: &Declarations<'a>,
    ) -> Result<TemplateField, BtImportError> {
        self.charge_statement(name.at)?;
        if !matches!(
            declarations.get(name.text),
            Some(Some(Declaration::Local(_)))
        ) {
            return Err(name.at.error("assignment target must be a previous integer local; mapped file fields are read-only during template execution"));
        }
        let source = self.expression_count_source(
            &value.expression,
            &value.fields,
            value.cursor,
            declarations,
        )?;
        Ok(field(
            &format!("bt-assign-{}", self.lowered_statements),
            TemplateFieldKind::Assign {
                target: name.text.into(),
                value: source,
            },
        ))
    }
    pub(super) fn seek(
        &mut self,
        at: Location,
        relative: bool,
        value: &ValueExpression<'a>,
        declarations: &Declarations<'a>,
    ) -> Result<TemplateField, BtImportError> {
        self.charge_statement(at)?;
        let source = self.expression_count_source(
            &value.expression,
            &value.fields,
            value.cursor,
            declarations,
        )?;
        Ok(field(
            &format!("bt-seek-{}", self.lowered_statements),
            TemplateFieldKind::Seek {
                value: source,
                relative,
            },
        ))
    }
}
