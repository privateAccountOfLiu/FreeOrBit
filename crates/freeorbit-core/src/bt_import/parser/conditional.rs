//! Keep legacy simple predicates stable; richer checked predicates use an if node.
use super::*;
impl<'a> Parser<'a> {
    pub(super) fn compound_if_condition(&self) -> bool {
        let mut at = self.cursor + 1;
        let token = |i: usize| self.tokens.get(i).map_or("", |t| t.text);
        if token(at) != "(" {
            return false;
        }
        at += 1;
        if token(at) == "!" {
            at += 1;
        }
        if !valid_identifier(token(at)) {
            return true;
        }
        at += 1;
        while token(at) == "." {
            at += 1;
            if !valid_identifier(token(at)) {
                return true;
            }
            at += 1;
        }
        if crate::ComparisonOp::from_operator(token(at)).is_some() {
            at += 1;
            if token(at) == "-" {
                at += 1;
            }
            at += 1;
        }
        token(at) != ")"
    }
    pub(super) fn conditional_statement(
        &mut self,
        order: &mut Option<ByteOrder>,
        depth: usize,
        type_depth: usize,
    ) -> Result<Vec<Statement<'a>>, BtImportError> {
        let at = self.take().at;
        self.charge_control(at)?;
        self.require("(")?;
        let condition = self.value_expression(&[")"], true)?;
        self.require(")")?;
        let mut then_order = *order;
        let body = self.body(&mut then_order, depth + 1, type_depth)?;
        let mut else_order = *order;
        let default = if self.consume("else") {
            Some(self.body(&mut else_order, depth + 1, type_depth)?)
        } else {
            None
        };
        if then_order != else_order {
            return Err(at.error("both paths must finish with the same byte order"));
        }
        *order = then_order;
        Ok(vec![Statement::Conditional {
            at,
            condition,
            body,
            default,
        }])
    }
}
