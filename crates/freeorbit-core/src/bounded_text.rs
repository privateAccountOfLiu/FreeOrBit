//! Format diagnostics directly into a UTF-8 byte-bounded buffer.
pub(crate) fn display(value: impl std::fmt::Display, limit: usize) -> String {
    use std::fmt::Write;
    struct Buffer {
        text: String,
        limit: usize,
    }
    impl Write for Buffer {
        fn write_str(&mut self, text: &str) -> std::fmt::Result {
            let mut end = text.len().min(self.limit.saturating_sub(self.text.len()));
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            self.text.push_str(&text[..end]);
            if end == text.len() {
                Ok(())
            } else {
                Err(std::fmt::Error)
            }
        }
    }
    let mut buffer = Buffer {
        text: String::new(),
        limit,
    };
    let _ = write!(&mut buffer, "{value}");
    buffer.text
}
