//! Bounded non-storage declarations and stream-position statements.
use super::*;
impl<'a> Parser<'a> {
    pub(super) fn assignment_statement(&mut self) -> Result<Vec<Statement<'a>>, BtImportError> {
        let assignment = self.assignment_part(&[";"])?;
        self.require(";")?;
        Ok(vec![assignment])
    }
    pub(super) fn assignment_part(&mut self, end: &[&str]) -> Result<Statement<'a>, BtImportError> {
        let prefix = matches!(self.peek().text, "++" | "--").then(|| self.take());
        let name = self.identifier("assignment target")?;
        self.charge_control(name.at)?;
        let operator = prefix.unwrap_or_else(|| self.take());
        if !matches!(
            operator.text,
            "=" | "+="
                | "-="
                | "*="
                | "/="
                | "%="
                | "&="
                | "|="
                | "^="
                | "<<="
                | ">>="
                | "++"
                | "--"
        ) {
            return Err(operator
                .at
                .error("expected an integer-local assignment or increment"));
        }
        let increment = matches!(operator.text, "++" | "--");
        let mut value = if increment {
            ValueExpression {
                expression: "1".into(),
                fields: vec![],
                cursor: false,
                view_length: false,
                at: name.at,
            }
        } else {
            self.value_expression(end, true)?
        };
        if operator.text != "=" {
            let op = match operator.text {
                "++" => "+",
                "--" => "-",
                other => other.strip_suffix('=').expect("assignment operator"),
            };
            let input = value
                .fields
                .iter()
                .position(|f| f.root.text == name.text && f.members.is_empty())
                .unwrap_or(value.fields.len());
            if input == value.fields.len() {
                value.fields.push(FieldReference {
                    root: name,
                    members: vec![],
                });
            }
            value.expression = format!("$v{input} {op} ({})", value.expression);
            if value.fields.len() + usize::from(value.cursor) > 16 || value.expression.len() > 512 {
                return Err(name
                    .at
                    .error("assignment exceeds the integer expression budget"));
            }
        }
        Ok(Statement::Assign { name, value })
    }
    pub(super) fn local_statement(
        &mut self,
        depth: usize,
    ) -> Result<Vec<Statement<'a>>, BtImportError> {
        self.require("local")?;
        self.integer_locals(depth)
    }
    pub(super) fn integer_locals(
        &mut self,
        depth: usize,
    ) -> Result<Vec<Statement<'a>>, BtImportError> {
        let (ty, _) = self.ty(depth)?;
        let Type::Scalar(dtype, _) = ty else {
            return Err(self
                .peek()
                .at
                .error("local declarations require an integer scalar type"));
        };
        if dtype.raw_integer_type().is_none() {
            return Err(self
                .peek()
                .at
                .error("local declarations require an integer scalar type"));
        }
        let mut statements = Vec::new();
        loop {
            let name = self.identifier("local variable name")?;
            self.charge_control(name.at)?;
            let value = if self.consume("=") {
                self.value_expression(&[",", ";"], true)?
            } else {
                ValueExpression {
                    expression: "0".into(),
                    fields: vec![],
                    cursor: false,
                    view_length: false,
                    at: name.at,
                }
            };
            statements.push(Statement::Local { name, dtype, value });
            if !self.consume(",") {
                break;
            }
        }
        self.require(";")?;
        Ok(statements)
    }
    pub(super) fn seek_statement(&mut self) -> Result<Vec<Statement<'a>>, BtImportError> {
        let call = self.take();
        self.charge_control(call.at)?;
        self.require("(")?;
        let value = self.value_expression(&[")"], true)?;
        self.require(")")?;
        self.require(";")?;
        Ok(vec![Statement::Seek {
            at: call.at,
            relative: call.text == "FSkip",
            value,
        }])
    }
    pub(super) fn charge_control(&mut self, at: Location) -> Result<(), BtImportError> {
        if self.declarations >= 4096 {
            return Err(at.error("template exceeds 4096 declarations and statements"));
        }
        self.declarations += 1;
        Ok(())
    }
}
