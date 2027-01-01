//! Sequential execution has a stream position distinct from its observed range.
//! Restoring a saved position must not erase a far-away field's byte envelope.
use super::*;
impl Parser<'_> {
    pub(super) fn parse_sequence(
        &mut self,
        field: &TemplateField,
        fields: &[TemplateField],
        offset: u64,
        path: String,
        depth: u32,
        observed: &mut Option<FieldBinding>,
    ) -> StructureField {
        self.scalar_scopes.push(BTreeMap::new());
        let mut cursor = offset;
        let (mut low, mut high) = (offset, offset);
        let mut children = Vec::new();
        let mut stopped = false;
        for child in fields {
            let parsed = self.parse_field(child, cursor, &path, depth + 1);
            let moved = self.completed_cursor.take();
            match parsed {
                Some(parsed) => {
                    let end = parsed.offset.checked_add(parsed.size);
                    low = low.min(parsed.offset);
                    if let Some(end) = end {
                        high = high.max(end);
                    }
                    let complete = parsed.status == FieldStatus::Complete;
                    children.push(parsed);
                    let Some(next) = moved.or(end) else {
                        self.diagnostic(&path, cursor, "sequence cursor overflow");
                        stopped = true;
                        break;
                    };
                    cursor = next;
                    if !complete {
                        stopped = true;
                        break;
                    }
                }
                None if moved.is_some() && !self.result_exhausted && !self.stopped() => {
                    cursor = moved.expect("completed statement");
                }
                None if self.nodes >= self.limits.max_nodes
                    || self.result_exhausted
                    || self.stopped() =>
                {
                    stopped = true;
                    break;
                }
                None => {
                    if let Some(next) = moved {
                        cursor = next;
                    }
                }
            }
            low = low.min(cursor);
            high = high.max(cursor);
            if self.loop_flow.is_some() {
                break;
            }
        }
        let scope = self.scalar_scopes.pop().expect("sequence scope");
        self.completed_cursor = Some(cursor);
        let mut record = StructureField {
            name: field.name.clone(),
            r#type: "sequence".into(),
            description: field.description.clone(),
            value: String::new(),
            offset: low,
            size: high - low,
            children,
            path,
            dtype: None,
            display: None,
            display_value: None,
            bit_slice: None,
            status: FieldStatus::Complete,
        };
        record.status = if stopped && aggregate_status(&record.children) == FieldStatus::Complete {
            FieldStatus::Invalid
        } else {
            aggregate_status(&record.children)
        };
        self.apply_presentation(field, &scope, &mut record);
        *observed = Some(FieldBinding::Members(scope));
        record
    }
}
