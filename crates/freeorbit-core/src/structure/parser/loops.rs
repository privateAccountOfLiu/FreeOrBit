//! Bounded ordered execution, including computation-only loops at a fixed cursor.
use super::*;
#[derive(Clone, Copy)]
pub(super) enum LoopFlow {
    Break,
    Continue,
}
impl Parser<'_> {
    pub(super) fn parse_loop(
        &mut self,
        field: &TemplateField,
        offset: u64,
        path: String,
        depth: u32,
    ) -> StructureField {
        let outer_flow = self.loop_flow.take();
        self.loop_depth += 1;
        let result = self.parse_loop_inner(field, offset, path, depth);
        self.loop_depth -= 1;
        self.loop_flow = outer_flow;
        result
    }
    fn parse_loop_inner(
        &mut self,
        field: &TemplateField,
        offset: u64,
        path: String,
        depth: u32,
    ) -> StructureField {
        let TemplateFieldKind::Loop {
            condition,
            max_iterations,
            item,
            step,
            post_test,
        } = field.kind.layout()
        else {
            unreachable!()
        };
        if self.geometry {
            self.diagnostic(
                &path,
                offset,
                "loops require ordered execution, not uniform stride probing",
            );
            return invalid_field(field, path, offset);
        }
        let mut cursor = offset;
        let mut children = Vec::new();
        let (mut low, mut high) = (offset, offset);
        let limit = (*max_iterations).min(self.limits.max_repeat);
        let mut iterations = 0;
        let status = 'execute: loop {
            if self.stopped() || self.result_exhausted {
                break FieldStatus::Invalid;
            }
            if !post_test || iterations != 0 {
                if self.nodes >= self.limits.max_nodes {
                    self.diagnostic(&path, cursor, "loop condition exceeds max_nodes");
                    break FieldStatus::Invalid;
                }
                self.nodes += 1; // every evaluated condition, including termination
                self.expression_cursor = cursor;
                match self.read_signed_value(cursor, condition, &path, "loop condition") {
                    Ok(0) => break FieldStatus::Complete,
                    Ok(_) => {}
                    Err(status) => break status,
                }
            }
            if iterations >= limit {
                self.diagnostic(
                    &path,
                    cursor,
                    "loop iteration limit reached while condition remains true",
                );
                break FieldStatus::Invalid;
            }
            let iteration_path = format!("{path}[{iterations}]");
            for (part, part_path, publish) in
                std::iter::once((item.as_ref(), iteration_path.clone(), true)).chain(
                    step.as_deref()
                        .map(|s| (s, format!("{iteration_path}.step"), false)),
                )
            {
                let parsed =
                    self.parse_field_at_path(part, cursor, &path, depth + 1, part_path, &mut None);
                let moved = self.completed_cursor.take();
                let Some(mut node) = parsed else {
                    self.diagnostic(&path, cursor, "loop body or step could not be completed");
                    break 'execute FieldStatus::Invalid;
                };
                let next = moved.or_else(|| node.offset.checked_add(node.size));
                low = low.min(node.offset);
                high = high.max(node.offset.saturating_add(node.size));
                let status = node.status;
                if publish {
                    node.name = format!("[{iterations}] {}", node.name);
                    children.push(node);
                }
                if status != FieldStatus::Complete {
                    break 'execute status;
                }
                let Some(next) = next else {
                    self.diagnostic(&path, cursor, "loop cursor overflow");
                    break 'execute FieldStatus::Invalid;
                };
                cursor = next;
                low = low.min(cursor);
                high = high.max(cursor);
                if matches!(self.loop_flow.take(), Some(LoopFlow::Break)) {
                    iterations += 1;
                    break 'execute FieldStatus::Complete;
                }
            }
            iterations += 1;
        };
        self.completed_cursor = Some(cursor);
        let mut result =
            packed_repeat_field(field, "loop", path, low, high - low, children, status);
        result.value = format!("{iterations} iterations");
        result
    }
}
