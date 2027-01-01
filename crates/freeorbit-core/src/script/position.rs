//! Immutable expression inputs, never a source handle or a metadata capability.
#[derive(Clone, Copy)]
pub(super) struct Position {
    cursor: u64,
    end: u64,
}

impl Position {
    pub fn new(cursor: u64, end: u64) -> Result<Self, String> {
        if cursor > end {
            return Err("parser cursor is outside its view".into());
        }
        Ok(Self { cursor, end })
    }

    pub fn query(self, name: &str) -> u64 {
        match name {
            "tell" => self.cursor,
            "view_end" => self.end,
            "remaining" => self.end - self.cursor,
            "eof" => u64::from(self.cursor == self.end),
            _ => unreachable!("position queries are validated by the caller"),
        }
    }
}

pub(super) fn is_query(name: &str) -> bool {
    matches!(name, "tell" | "view_end" | "remaining" | "eof")
}
