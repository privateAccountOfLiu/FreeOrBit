//! Bounded grammar compiles to an arena before any consumer operations run.
use super::{Key, Node, Program, Semantics};
pub(super) fn parse<'a, S: Semantics>(
    source: &'a str,
    semantics: &S,
) -> Result<Program<'a>, String> {
    let mut parser = Parser {
        source,
        position: 0,
        steps: 0,
        nodes: Vec::new(),
        semantics,
    };
    let root = parser.expression(0, 0)?;
    parser.whitespace();
    if parser.position != source.len() {
        return Err(format!(
            "unexpected expression input at byte {}",
            parser.position + 1
        ));
    }
    Ok(Program {
        nodes: parser.nodes,
        root,
    })
}
struct Parser<'a, 's, S> {
    source: &'a str,
    position: usize,
    steps: usize,
    nodes: Vec<Node<'a>>,
    semantics: &'s S,
}
impl<'a, S: Semantics> Parser<'a, '_, S> {
    fn push(&mut self, node: Node<'a>) -> Result<usize, String> {
        if self.nodes.len() >= 4096 {
            return Err("expression exceeds work (4096) limit".into());
        }
        let id = self.nodes.len();
        self.nodes.push(node);
        Ok(id)
    }
    fn whitespace(&mut self) {
        while self
            .source
            .as_bytes()
            .get(self.position)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.position += 1;
        }
    }
    fn expression(&mut self, minimum: u8, depth: usize) -> Result<usize, String> {
        if depth >= 64 || self.steps >= 4096 {
            return Err("expression exceeds depth (64) or work (4096) limit".into());
        }
        self.steps += 1;
        self.whitespace();
        let mut value = match self.source.as_bytes().get(self.position).copied() {
            Some(b'[') => {
                self.position += 1;
                let items = self.arguments(b']', "missing closing array bracket", 1024, depth)?;
                self.push(Node::Array(items))?
            }
            Some(b'{') => {
                self.position += 1;
                let mut fields = Vec::new();
                self.whitespace();
                if self.source.as_bytes().get(self.position) != Some(&b'}') {
                    loop {
                        if fields.len() == 1024 {
                            return Err("record literal exceeds 1024 fields".into());
                        }
                        self.whitespace();
                        let key = if self.source.as_bytes().get(self.position) == Some(&b'"') {
                            Key::Quoted(self.quoted_source()?)
                        } else {
                            if !self.identifier_start() {
                                return Err(
                                    "record key must be an identifier or quoted text".into()
                                );
                            }
                            Key::Identifier(self.identifier())
                        };
                        self.whitespace();
                        self.consume(b':', "record key requires a colon")?;
                        let item = self.expression(0, depth + 1)?;
                        fields.push((key, item));
                        self.whitespace();
                        if self.source.as_bytes().get(self.position) != Some(&b',') {
                            break;
                        }
                        self.position += 1;
                    }
                }
                self.consume(b'}', "missing closing record brace")?;
                self.push(Node::Record(fields))?
            }
            Some(b'(') => {
                self.position += 1;
                let value = self.expression(0, depth + 1)?;
                self.whitespace();
                self.consume(b')', "missing closing parenthesis")?;
                value
            }
            Some(op @ (b'~' | b'+' | b'-' | b'!')) => {
                self.position += 1;
                let node = self.expression(11, depth + 1)?;
                self.push(Node::Unary(
                    match op {
                        b'~' => "~",
                        b'+' => "+",
                        b'-' => "-",
                        _ => "!",
                    },
                    node,
                ))?
            }
            Some(b'$') => {
                self.position += 1;
                let start = self.position;
                self.identifier();
                while self.source[self.position..].starts_with("::") {
                    self.position += 2;
                    if self.identifier().is_empty() {
                        return Err("namespace qualifier requires an identifier".into());
                    }
                }
                if self.source.as_bytes().get(self.position) == Some(&b'.')
                    && self
                        .source
                        .as_bytes()
                        .get(self.position + 1)
                        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
                {
                    self.position += 1;
                    self.identifier();
                }
                self.push(Node::Variable(&self.source[start..self.position]))?
            }
            Some(b'"') => {
                let source = self.quoted_source()?;
                self.push(Node::Literal(source))?
            }
            Some(b'0'..=b'9') => {
                let start = self.position;
                let hex = self.source[start..].starts_with("0x")
                    || self.source[start..].starts_with("0X");
                while let Some(byte) = self.source.as_bytes().get(self.position).copied() {
                    let sign = !hex
                        && matches!(byte, b'+' | b'-')
                        && self.position > start
                        && matches!(self.source.as_bytes()[self.position - 1], b'e' | b'E');
                    if byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_') || sign {
                        self.position += 1;
                    } else {
                        break;
                    }
                }
                self.push(Node::Literal(&self.source[start..self.position]))?
            }
            Some(_) if self.identifier_start() => {
                let name = self.identifier();
                self.whitespace();
                self.consume(b'(', "built-in call requires parentheses")?;
                let args = self.arguments(
                    b')',
                    "missing closing built-in parenthesis",
                    self.semantics.maximum_call_arguments(name),
                    depth,
                )?;
                self.push(Node::Call(name, args))?
            }
            _ => return Err(format!("expected value at byte {}", self.position + 1)),
        };
        loop {
            self.whitespace();
            if self.source.as_bytes().get(self.position) == Some(&b'[') {
                self.position += 1;
                let key = self.expression(0, depth + 1)?;
                self.whitespace();
                self.consume(b']', "missing closing index bracket")?;
                value = self.push(Node::Index(value, key))?;
                continue;
            }
            if self.source.as_bytes().get(self.position) == Some(&b'.') {
                self.position += 1;
                if !self.identifier_start() {
                    return Err("member access requires an identifier".into());
                }
                let member = self.identifier();
                value = self.push(Node::Member(value, member))?;
                continue;
            }
            if minimum == 0 && self.source.as_bytes().get(self.position) == Some(&b'?') {
                self.position += 1;
                let yes = self.expression(0, depth + 1)?;
                self.whitespace();
                self.consume(b':', "conditional expression requires a colon")?;
                let no = self.expression(0, depth + 1)?;
                value = self.push(Node::Select(value, yes, no))?;
                continue;
            }
            let remaining = &self.source[self.position..];
            let Some((operator, precedence)) = operator(remaining) else {
                break;
            };
            if precedence < minimum {
                break;
            }
            self.position += operator.len();
            let right = self.expression(precedence + 1, depth + 1)?;
            value = self.push(Node::Binary(operator, value, right))?;
        }
        Ok(value)
    }
    fn arguments(
        &mut self,
        end: u8,
        message: &str,
        max: usize,
        depth: usize,
    ) -> Result<Vec<usize>, String> {
        let mut args = Vec::new();
        self.whitespace();
        if self.source.as_bytes().get(self.position) != Some(&end) {
            loop {
                if args.len() == max {
                    return Err(if end == b']' {
                        "array literal exceeds 1024 items"
                    } else {
                        "built-in call exceeds its argument limit"
                    }
                    .into());
                }
                args.push(self.expression(0, depth + 1)?);
                self.whitespace();
                if self.source.as_bytes().get(self.position) != Some(&b',') {
                    break;
                }
                self.position += 1;
            }
        }
        self.consume(end, message)?;
        Ok(args)
    }
    fn identifier_start(&self) -> bool {
        self.source
            .as_bytes()
            .get(self.position)
            .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
    }
    fn identifier(&mut self) -> &'a str {
        let start = self.position;
        while self
            .source
            .as_bytes()
            .get(self.position)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        {
            self.position += 1;
        }
        &self.source[start..self.position]
    }
    fn quoted_source(&mut self) -> Result<&'a str, String> {
        let start = self.position;
        self.position += 1;
        while let Some(byte) = self.source.as_bytes().get(self.position).copied() {
            self.position += 1;
            if byte == b'\\' {
                self.position = (self.position + 1).min(self.source.len());
            } else if byte == b'"' {
                return Ok(&self.source[start..self.position]);
            }
        }
        Err("unterminated quoted text".into())
    }
    fn consume(&mut self, byte: u8, message: &str) -> Result<(), String> {
        if self.source.as_bytes().get(self.position) != Some(&byte) {
            return Err(message.into());
        }
        self.position += 1;
        Ok(())
    }
}
fn operator(source: &str) -> Option<(&'static str, u8)> {
    [
        ("||", 1),
        ("&&", 2),
        ("<<", 8),
        (">>", 8),
        ("<=", 7),
        (">=", 7),
        ("==", 6),
        ("!=", 6),
        ("|", 3),
        ("^", 4),
        ("&", 5),
        ("<", 7),
        (">", 7),
        ("+", 9),
        ("-", 9),
        ("*", 10),
        ("/", 10),
        ("%", 10),
    ]
    .into_iter()
    .find(|(operator, _)| source.starts_with(operator))
}
