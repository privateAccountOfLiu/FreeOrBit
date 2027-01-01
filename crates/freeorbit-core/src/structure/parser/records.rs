//! A bounded sequential record walk shares the ordinary field parser.
use super::*;

impl Parser<'_> {
    pub(super) fn parse_records(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
        depth: u32,
    ) -> StructureField {
        let outer = self.read_window;
        let (start, end) = self.array_window;
        self.read_window = Some(match outer {
            Some((low, high)) => (start.max(low), end.min(high)),
            None => (start, end),
        });
        let result = self.parse_records_in_window(field, base, offset, path, depth);
        self.read_window = outer;
        result
    }

    fn parse_records_in_window(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
        depth: u32,
    ) -> StructureField {
        let TemplateFieldKind::RepeatRecords {
            max_count,
            count,
            count_from,
            item,
        } = field.kind.layout()
        else {
            unreachable!("classified repeat_records")
        };
        let mut children = Vec::new();
        let mut cursor = offset;
        let status = 'walk: {
            if !self.in_read_window(offset, 0) {
                self.diagnostic(
                    &path,
                    offset,
                    "repeat_records starts outside the containing storage",
                );
                break 'walk FieldStatus::Truncated;
            }
            let exact = if let Some(source) = count_from {
                let (value, status) = self.resolve_bounded_scalar(
                    *max_count,
                    Some(source),
                    base,
                    &path,
                    "record count",
                );
                if status != FieldStatus::Complete {
                    break 'walk status;
                }
                Some(value)
            } else {
                *count
            };
            let limit = (*max_count).min(self.limits.max_repeat);
            if exact.is_some_and(|count| count > limit) {
                self.diagnostic(&path, offset, "record count exceeds max_repeat");
                break 'walk FieldStatus::Invalid;
            }
            for index in 0..exact.unwrap_or(limit) {
                if cursor == self.read_end() {
                    if exact.is_some() {
                        self.diagnostic(
                            &path,
                            cursor,
                            "end of storage before all records were parsed",
                        );
                        break 'walk FieldStatus::Truncated;
                    }
                    break 'walk FieldStatus::Complete;
                }
                match self.parse_packed_item(item, cursor, &path, depth, index, &mut children) {
                    Ok(next) => cursor = next,
                    Err(status) => break 'walk status,
                }
            }
            if exact.is_none() && cursor != self.read_end() {
                self.diagnostic(
                    &path,
                    cursor,
                    "repeat_records reached its record limit before end of storage",
                );
                FieldStatus::Invalid
            } else {
                FieldStatus::Complete
            }
        };
        self.completed_cursor = Some(cursor);
        packed_repeat_field(
            field,
            "repeat_records",
            path,
            offset,
            cursor - offset,
            children,
            status,
        )
    }
}
