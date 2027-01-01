use super::*;
impl<'a> Lower<'a> {
    pub(super) fn general_loop(
        &mut self,
        statement: &Statement<'a>,
        declarations: &Declarations<'a>,
        order: Option<ByteOrder>,
        depth: usize,
    ) -> Result<TemplateField, BtImportError> {
        let Statement::Loop {
            at,
            keyword,
            post_test,
            condition,
            body,
            step,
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
        let step = if step.is_empty() {
            None
        } else {
            Some(Box::new(field(
                "step",
                TemplateFieldKind::Sequence {
                    fields: self.scope(step, declarations.clone(), order, depth + 1)?,
                },
            )))
        };
        let mut result = field(
            &format!("bt-loop-{number}"),
            TemplateFieldKind::Loop {
                condition,
                max_iterations: MAX_IMPORTED_RECORDS,
                item: Box::new(field("body", TemplateFieldKind::Sequence { fields: body })),
                step,
                post_test: *post_test,
            },
        );
        result.name = format!(
            "{} loop (line {})",
            if *keyword == "do" {
                "do-while"
            } else {
                keyword
            },
            at.line
        );
        Ok(result)
    }
}
