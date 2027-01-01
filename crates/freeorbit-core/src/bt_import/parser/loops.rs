//! Ordered loops lower to the same bounded JSON executor, never host code.
use super::*;
impl<'a> Parser<'a> {
    pub(super) fn loop_statement(
        &mut self,
        order: &mut Option<ByteOrder>,
        depth: usize,
        type_depth: usize,
    ) -> Result<Vec<Statement<'a>>, BtImportError> {
        let keyword = self.take();
        self.charge_control(keyword.at)?;
        if keyword.text == "do" {
            let body = self.loop_body(order, depth, type_depth)?;
            self.require("while")?;
            self.require("(")?;
            let condition = self.value_expression(&[")"], true)?;
            self.require(")")?;
            self.require(";")?;
            return Ok(vec![Statement::Loop {
                at: keyword.at,
                keyword: keyword.text,
                post_test: true,
                condition,
                body,
                step: vec![],
            }]);
        }
        self.require("(")?;
        let mut prefix = Vec::new();
        let mut step = Vec::new();
        let mut eof = false;
        let condition = if keyword.text == "while" {
            let sequence = ["!", "FEof", "(", ")", ")"];
            if self.tokens[self.cursor..]
                .iter()
                .take(sequence.len())
                .map(|t| t.text)
                .eq(sequence)
            {
                self.cursor += sequence.len() - 1;
                eof = true;
                ValueExpression {
                    expression: "$cursor < $raw".into(),
                    fields: vec![],
                    cursor: true,
                    view_length: true,
                    at: keyword.at,
                }
            } else {
                self.value_expression(&[")"], true)?
            }
        } else {
            if self.consume(";") {
            } else if self.peek().text == "local" {
                prefix = self.local_statement(type_depth)?;
            } else if builtin(self.peek().text).is_some()
                || self.aliases.contains_key(self.peek().text)
            {
                prefix = self.integer_locals(type_depth)?;
            } else {
                loop {
                    prefix.push(self.assignment_part(&[",", ";"])?);
                    if !self.consume(",") {
                        break;
                    }
                }
                self.require(";")?;
            }
            let condition = if self.peek().text == ";" {
                ValueExpression {
                    expression: "1".into(),
                    fields: vec![],
                    cursor: false,
                    view_length: false,
                    at: keyword.at,
                }
            } else {
                self.value_expression(&[";"], true)?
            };
            self.require(";")?;
            if self.peek().text != ")" {
                loop {
                    step.push(self.assignment_part(&[",", ")"])?);
                    if !self.consume(",") {
                        break;
                    }
                }
            }
            condition
        };
        self.require(")")?;
        let body = self.loop_body(order, depth, type_depth)?;
        if eof && order.is_some() && matches!(body.as_slice(), [Statement::Field(_)]) {
            let mut body = body;
            let Statement::Field(placement) = body.pop().expect("single declaration") else {
                unreachable!()
            };
            if placement.member.bit_width.is_some() {
                return Err(keyword
                    .at
                    .error("a standalone bitfield cannot be repeated; wrap it in a record"));
            }
            return Ok(vec![Statement::UntilEof(placement)]);
        }
        prefix.push(Statement::Loop {
            at: keyword.at,
            keyword: keyword.text,
            post_test: false,
            condition,
            body,
            step,
        });
        Ok(prefix)
    }
    fn loop_body(
        &mut self,
        order: &mut Option<ByteOrder>,
        depth: usize,
        type_depth: usize,
    ) -> Result<Vec<Statement<'a>>, BtImportError> {
        let outer_depth = self.loop_depth;
        self.loop_depth = outer_depth + 1;
        self.loop_switch_depths.push(self.switch_depth);
        let result = if self.consume(";") {
            Ok(vec![])
        } else {
            self.body(order, depth + 1, type_depth)
        };
        self.loop_depth = outer_depth;
        self.loop_switch_depths.pop();
        result
    }
}
