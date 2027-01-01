use super::{BtImportError, Location};

const MAX_TOKENS: usize = 32_768;

#[derive(Clone, Copy)]
pub(super) struct Token<'a> {
    pub text: &'a str,
    pub at: Location,
}

pub(super) fn lex(source: &str) -> Result<Vec<Token<'_>>, BtImportError> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut lexer = Lexer {
        source,
        cursor: 0,
        at: Location { line: 1, column: 1 },
    };
    let mut tokens = Vec::new();
    while let Some(byte) = lexer.next() {
        let at = lexer.at;
        let start = lexer.cursor;
        match byte {
            byte if byte.is_ascii_whitespace() => {
                lexer.step();
                continue;
            }
            b'/' if lexer.rest().starts_with("//") => {
                while lexer.next().is_some_and(|byte| byte != b'\n') {
                    lexer.step();
                }
                continue;
            }
            b'/' if lexer.rest().starts_with("/*") => {
                lexer.step();
                lexer.step();
                while !lexer.rest_bytes().starts_with(b"*/") {
                    if lexer.next().is_none() {
                        return Err(at.error("unterminated block comment"));
                    }
                    lexer.step();
                }
                lexer.step();
                lexer.step();
                continue;
            }
            b'{' | b'}' | b'[' | b']' | b'(' | b')' | b';' | b',' | b':' => lexer.step(),
            b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' => {
                lexer.step();
                if lexer.next() == Some(b'=')
                    || matches!(byte, b'+' | b'-') && lexer.next() == Some(byte)
                    || matches!(byte, b'&' | b'|') && lexer.next() == Some(byte)
                {
                    lexer.step();
                }
            }
            b'<' | b'>' | b'=' | b'!' => {
                lexer.step();
                if lexer.next() == Some(b'=')
                    || matches!(byte, b'<' | b'>') && lexer.next() == Some(byte)
                {
                    lexer.step();
                    if matches!(byte, b'<' | b'>')
                        && lexer.source.as_bytes()[start + 1] == byte
                        && lexer.next() == Some(b'=')
                    {
                        lexer.step();
                    }
                }
            }
            b'"' | b'\'' => lexer.quoted(byte, at)?,
            byte if byte.is_ascii_alphanumeric() || byte == b'_' => {
                while lexer
                    .next()
                    .is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
                {
                    lexer.step();
                }
            }
            b'#' => return Err(at.error("preprocessor directives and includes are not imported")),
            // Keep unsupported punctuation opaque so a later callback body
            // cannot mask the parser's diagnostic for an earlier declaration.
            _ => {
                let width = lexer
                    .rest()
                    .chars()
                    .next()
                    .expect("nonempty input")
                    .len_utf8();
                for _ in 0..width {
                    lexer.step();
                }
            }
        }
        if tokens.len() >= MAX_TOKENS {
            return Err(at.error("template exceeds 32768 tokens"));
        }
        tokens.push(Token {
            text: &source[start..lexer.cursor],
            at,
        });
    }
    tokens.push(Token {
        text: "",
        at: lexer.at,
    });
    Ok(tokens)
}

struct Lexer<'a> {
    source: &'a str,
    cursor: usize,
    at: Location,
}
impl Lexer<'_> {
    fn quoted(&mut self, delimiter: u8, at: Location) -> Result<(), BtImportError> {
        self.step();
        loop {
            match self.next() {
                Some(byte) if byte == delimiter => {
                    self.step();
                    return Ok(());
                }
                Some(b'\\') => {
                    self.step();
                    match self.next() {
                        Some(b'\n' | b'\r') | None => break,
                        Some(_) => self.step(),
                    }
                }
                Some(b'\n' | b'\r') | None => break,
                Some(_) => self.step(),
            }
        }
        Err(at.error("unterminated quoted literal"))
    }

    fn next(&self) -> Option<u8> {
        self.source.as_bytes().get(self.cursor).copied()
    }
    fn rest(&self) -> &str {
        &self.source[self.cursor..]
    }
    fn rest_bytes(&self) -> &[u8] {
        &self.source.as_bytes()[self.cursor..]
    }
    fn step(&mut self) {
        if self.next() == Some(b'\n') {
            self.at.line += 1;
            self.at.column = 1;
        } else {
            self.at.column += 1;
        }
        self.cursor += 1;
    }
}
