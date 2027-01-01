use super::*;
impl<'a> Lower<'a> {
    pub(super) fn conditional(
        &mut self,
        statement: &Statement<'a>,
        declarations: &Declarations<'a>,
        order: Option<ByteOrder>,
        depth: usize,
    ) -> Result<TemplateField, BtImportError> {
        let Statement::Conditional {
            at,
            condition,
            body,
            default,
        } = statement
        else {
            unreachable!()
        };
        self.charge_statement(*at)?;
        let number = self.lowered_statements;
        let condition = self.expression_count_source(
            &condition.expression,
            &condition.fields,
            condition.cursor,
            declarations,
        )?;
        let body = self.scope(body, declarations.clone(), order, depth + 1)?;
        let otherwise = default
            .as_ref()
            .map(|body| {
                self.scope(body, declarations.clone(), order, depth + 1)
                    .map(|fields| Box::new(field("else", TemplateFieldKind::Sequence { fields })))
            })
            .transpose()?;
        let mut result = field(
            &format!("bt-condition-{number}"),
            TemplateFieldKind::Conditional {
                condition,
                then: Box::new(field("then", TemplateFieldKind::Sequence { fields: body })),
                otherwise,
            },
        );
        result.name = format!("if expression (line {})", at.line);
        Ok(result)
    }
}
