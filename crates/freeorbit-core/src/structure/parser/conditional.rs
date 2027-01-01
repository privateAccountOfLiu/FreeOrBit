use super::*;
impl Parser<'_> {
    pub(super) fn parse_conditional(
        &mut self,
        field: &TemplateField,
        base: u64,
        offset: u64,
        path: String,
        depth: u32,
    ) -> StructureField {
        let TemplateFieldKind::Conditional {
            condition,
            then,
            otherwise,
        } = field.kind.layout()
        else {
            unreachable!()
        };
        let selected = match self.read_signed_value(base, condition, &path, "if condition") {
            Ok(value) => value != 0,
            Err(status) => {
                let mut node = invalid_field(field, path, offset);
                node.status = status;
                return node;
            }
        };
        let branch = if selected {
            Some(then.as_ref())
        } else {
            otherwise.as_deref()
        };
        let mut children = Vec::new();
        let mut cursor = offset;
        let mut status = FieldStatus::Complete;
        if let Some(branch) = branch {
            let branch_path = format!("{path}.{}", branch.id);
            match self.parse_field_at_path(branch, offset, &path, depth + 1, branch_path, &mut None)
            {
                Some(node) => {
                    cursor = self
                        .completed_cursor
                        .take()
                        .or_else(|| node.offset.checked_add(node.size))
                        .unwrap_or(offset);
                    status = node.status;
                    children.push(node);
                }
                None => {
                    self.diagnostic(&path, offset, "if branch could not be completed");
                    status = FieldStatus::Invalid;
                }
            }
        }
        self.completed_cursor = Some(cursor);
        let mut result = packed_repeat_field(
            field,
            "if",
            path,
            offset,
            cursor.saturating_sub(offset),
            children,
            status,
        );
        result.value = selected.to_string();
        result
    }
}
