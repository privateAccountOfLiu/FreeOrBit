use crate::{document_tab::DocumentTab, ui::panels::structure::FieldInfo as StructureFieldInfo};

pub(super) fn structure_field_contains(field: &StructureFieldInfo, offset: u64) -> bool {
    field.size > 0 && offset >= field.offset && offset < field.offset.saturating_add(field.size)
}

pub(super) enum PointerAction {
    Context(u64),
    StartDrag(u64),
    Drag(u64),
    Row(u64),
    Click(u64, bool),
    EndDrag,
}
pub(super) fn apply_pointer(tab: &mut DocumentTab, action: PointerAction) {
    let target = match action {
        PointerAction::Context(target)
        | PointerAction::StartDrag(target)
        | PointerAction::Drag(target)
        | PointerAction::Row(target)
        | PointerAction::Click(target, _) => target,
        PointerAction::EndDrag => {
            tab.dragging_selection = false;
            if tab.view.selection_anchor == Some(tab.view.cursor) {
                tab.view.selection_anchor = None;
            }
            return;
        }
    };
    if target >= tab.document.len() {
        return;
    }
    match action {
        PointerAction::Context(_) => {
            if !tab.is_selected(target) {
                tab.view.cursor = target;
                tab.view.selection_anchor = None;
            }
            tab.pending_nibble = None;
        }
        PointerAction::StartDrag(_) => {
            tab.view.cursor = target;
            tab.view.selection_anchor = None;
            tab.dragging_selection = true;
            tab.pending_nibble = None;
        }
        PointerAction::Drag(_) => {
            if tab.dragging_selection {
                tab.select_to(target);
            }
        }
        PointerAction::Row(_) => {
            let width = tab.view.bytes_per_row.max(1);
            let start = target - target % width;
            let end = start.saturating_add(width).min(tab.document.len());
            tab.view.selection_anchor = Some(start);
            tab.view.cursor = end - 1;
            tab.pending_nibble = None;
        }
        PointerAction::Click(_, shift) => {
            if shift {
                tab.view.selection_anchor.get_or_insert(tab.view.cursor);
            } else {
                tab.view.selection_anchor = None;
            }
            tab.view.cursor = target;
            tab.pending_nibble = None;
        }
        PointerAction::EndDrag => unreachable!(),
    }
}

pub(super) fn structure_field_tooltip(field: &StructureFieldInfo) -> String {
    let value = if field.value.is_empty() {
        String::new()
    } else {
        let mut value: String = field.value.chars().take(120).collect();
        if field.value.chars().count() > 120 {
            value.push('…');
        }
        format!("\nValue: {value}")
    };
    format!(
        "{}\n{} ({})\nRange: 0x{:X}-0x{:X} | {} bytes\nStatus: {:?}{}",
        field.path,
        field.name,
        field.r#type,
        field.offset,
        field.offset.saturating_add(field.size),
        field.size,
        field.status,
        value
    )
}
