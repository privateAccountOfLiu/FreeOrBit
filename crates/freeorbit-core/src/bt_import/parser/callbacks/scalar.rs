//! Scalar formatter operands use the shared bounded integer grammar, not code.
use super::*;
impl<'a> Parser<'a> {
    pub(super) fn scalar_argument(
        &mut self,
        param: Token<'a>,
    ) -> Result<Argument<'a>, BtImportError> {
        let at = self.peek().at;
        let mut expression = String::new();
        let mut depth = 0usize;
        loop {
            let token = self.peek();
            if depth == 0 && matches!(token.text, "," | ")") {
                break;
            }
            let text = if token.text == param.text {
                "$raw".into()
            } else if token
                .text
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_digit)
            {
                literal(token)?.to_string()
            } else if matches!(
                token.text,
                "(" | ")"
                    | "+"
                    | "-"
                    | "*"
                    | "/"
                    | "%"
                    | "~"
                    | "!"
                    | "&"
                    | "|"
                    | "^"
                    | "<<"
                    | ">>"
                    | "=="
                    | "!="
                    | "<"
                    | "<="
                    | ">"
                    | ">="
                    | "&&"
                    | "||"
                    | "?"
                    | ":"
            ) {
                if token.text == "(" {
                    depth += 1;
                }
                if token.text == ")" {
                    depth = depth.saturating_sub(1);
                }
                token.text.to_owned()
            } else {
                return Err(token.at.error("scalar display expressions permit only the parameter, integer literals and checked operators"));
            };
            if depth > 64 || expression.len() + text.len() + 1 > 512 {
                return Err(at.error("scalar display expression exceeds depth or 512-byte limit"));
            }
            self.take();
            expression.push_str(&text);
            expression.push(' ');
        }
        let expression = expression.trim().to_owned();
        crate::integer_expr::validate_signed_syntax(
            &expression,
            &BTreeMap::from([("raw".into(), 0)]),
        )
        .map_err(|message| at.error(message))?;
        let identity = expression
            .chars()
            .filter(|c| !c.is_ascii_whitespace() && !matches!(c, '(' | ')'))
            .collect::<String>();
        if identity == "$raw" {
            return Ok(Argument::Member(FieldReference {
                root: Token { text: "raw", at },
                members: Vec::new(),
            }));
        }
        Ok(Argument::Expression { expression, at })
    }
}
