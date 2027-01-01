use std::collections::HashSet;

use eframe::egui::{self, RichText};
use freeorbit_core::{FieldStatus, StructureField, TEMPLATE_VALUE_PREVIEW_BYTES, format_bytes};

use crate::ui::controls::tree_grid::{self, ColumnSort};
use crate::ui::{controls as widgets, theme};

use super::edit::edit_hint;
use super::model::{FieldInfo, InlineEditState};

pub(crate) const COLUMN_NAME: usize = 0;
pub(crate) const COLUMN_OFFSET: usize = 3;
pub(crate) const COLUMN_SIZE: usize = 4;

pub(super) struct VisibleRow<'a> {
    pub(super) field: &'a StructureField,
    pub(super) depth: usize,
    pub(super) open: bool,
    pub(super) expandable: bool,
}

type ArrayCatalogs<'a> = (
    &'a std::collections::BTreeMap<String, freeorbit_core::PackedArrayDescriptor>,
    &'a std::collections::BTreeMap<String, freeorbit_core::LayoutArrayDeclaration>,
    &'a std::collections::BTreeMap<String, freeorbit_core::TemplateArrayDeclaration>,
);

fn sorted_children(fields: &[StructureField], sort: Option<ColumnSort>) -> Vec<&StructureField> {
    let mut refs: Vec<&StructureField> = fields.iter().collect();
    if let Some(sort) = sort {
        match sort.column {
            COLUMN_NAME => refs.sort_by(|left, right| {
                let order = left.name.to_lowercase().cmp(&right.name.to_lowercase());
                if sort.ascending {
                    order
                } else {
                    order.reverse()
                }
            }),
            COLUMN_SIZE => refs.sort_by(|left, right| {
                let order = left.size.cmp(&right.size);
                if sort.ascending {
                    order
                } else {
                    order.reverse()
                }
            }),
            _ => {}
        }
    }
    refs
}

pub(super) fn push_visible<'a>(
    fields: &'a [StructureField],
    depth: usize,
    collapsed: &HashSet<String>,
    sort: Option<ColumnSort>,
    filter: &str,
    out: &mut Vec<VisibleRow<'a>>,
    arrays: ArrayCatalogs<'_>,
) {
    for field in sorted_children(fields, sort) {
        let field_matches = filter.is_empty() || matches_filter(field, filter);
        let child_matches = !filter.is_empty() && has_matching_descendant(field, filter);
        if !field_matches && !child_matches {
            continue;
        }
        let expandable = !field.children.is_empty()
            || arrays
                .0
                .get(&field.path)
                .is_some_and(|array| array.count > 0)
            || arrays
                .1
                .get(&field.path)
                .is_some_and(|array| array.definition.count > 0);
        let expandable = expandable
            || arrays
                .2
                .get(&field.path)
                .is_some_and(|array| array.descriptor.count > 0);
        let open = expandable
            && if filter.is_empty() {
                !collapsed.contains(&field.path)
            } else {
                child_matches || (field_matches && !collapsed.contains(&field.path))
            };
        out.push(VisibleRow {
            field,
            depth,
            open,
            expandable,
        });
        if open {
            push_visible(
                &field.children,
                depth + 1,
                collapsed,
                sort,
                filter,
                out,
                arrays,
            );
        }
    }
}

fn matches_filter(field: &StructureField, filter: &str) -> bool {
    field.name.to_lowercase().contains(filter)
        || field.path.to_lowercase().contains(filter)
        || field.r#type.to_lowercase().contains(filter)
        || field.value.to_lowercase().contains(filter)
        || field.display_text().to_lowercase().contains(filter)
}

fn has_matching_descendant(field: &StructureField, filter: &str) -> bool {
    field
        .children
        .iter()
        .any(|child| matches_filter(child, filter) || has_matching_descendant(child, filter))
}

pub(super) enum RowEvent {
    Toggle(String),
    ExpandSubtree(String),
    Navigate {
        path: String,
        offset: u64,
        size: u64,
    },
    BeginInline(FieldInfo),
    BeginDialog(FieldInfo),
    CommitInline,
    CancelInline,
}

pub(super) struct FieldRowContext<'a> {
    pub(super) offsets: &'a [f32],
    pub(super) widths: &'a [f32],
    pub(super) active_path: Option<&'a str>,
    pub(super) selected_path: Option<&'a str>,
    pub(super) inline_edit: &'a mut Option<InlineEditState>,
    pub(super) events: &'a mut Vec<RowEvent>,
    pub(super) colors: theme::Colors,
    pub(super) scroll_to: Option<&'a str>,
}

pub(super) fn render_field_row(
    ui: &mut egui::Ui,
    row: &VisibleRow<'_>,
    zebra: bool,
    context: &mut FieldRowContext<'_>,
) {
    let offsets = context.offsets;
    let widths = context.widths;
    let active_path = context.active_path;
    let selected_path = context.selected_path;
    let colors = context.colors;
    let scroll_to = context.scroll_to;
    let inline_edit = &mut *context.inline_edit;
    let events = &mut *context.events;
    let field = row.field;
    let table_width =
        widths.iter().sum::<f32>() + tree_grid::COLUMN_GAP * widths.len().saturating_sub(1) as f32;
    let selected =
        active_path == Some(field.path.as_str()) || selected_path == Some(field.path.as_str());
    let response = tree_grid::begin_row(
        ui,
        table_width.max(ui.available_width()),
        tree_grid::ROW_HEIGHT,
        selected,
        zebra,
        colors,
    );
    let rect = response.rect;
    if scroll_to == Some(field.path.as_str()) {
        response.scroll_to_me(Some(egui::Align::Center));
    }
    let status_color = match field.status {
        FieldStatus::Complete => colors.text,
        FieldStatus::Deferred => colors.accent,
        FieldStatus::Truncated => colors.warning,
        FieldStatus::Invalid => colors.error,
    };
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let body = egui::TextStyle::Body.resolve(ui.style());
    let left = rect.left();

    // Name cell: indent + disclosure triangle + name.
    let indent = 6.0 + row.depth as f32 * 14.0;
    let name_text_x = left + offsets[COLUMN_NAME] + indent + 14.0;
    if row.expandable {
        let tri_center = egui::pos2(left + offsets[COLUMN_NAME] + indent + 5.0, rect.center().y);
        let tri_rect = egui::Rect::from_center_size(tri_center, egui::vec2(14.0, 14.0));
        if ui
            .interact(
                tri_rect,
                ui.id().with(("tri", &field.path)),
                egui::Sense::click(),
            )
            .clicked()
        {
            events.push(RowEvent::Toggle(field.path.clone()));
        }
        tree_grid::paint_disclosure(ui.painter(), tri_center, row.open, colors.text_secondary);
    }
    let name_width = (widths[COLUMN_NAME] - indent - 14.0).max(8.0);
    tree_grid::paint_cell(
        ui.painter(),
        rect,
        name_text_x,
        name_width,
        &field.name,
        body.clone(),
        status_color,
    );

    // Value cell: inline editor when active, otherwise painted text.
    let value_x = left + offsets[1];
    let editing = inline_edit
        .as_ref()
        .is_some_and(|edit| edit.field.path == field.path);
    if editing {
        let cell = egui::Rect::from_min_max(
            egui::pos2(value_x + 2.0, rect.top() + 1.0),
            egui::pos2(value_x + widths[1] - 2.0, rect.bottom() - 1.0),
        );
        let edit = inline_edit.as_mut().expect("checked above");
        ui.scope_builder(egui::UiBuilder::new().max_rect(cell), |ui| {
            let editor = ui.add(
                widgets::text_input(&mut edit.value)
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace)
                    .hint_text(edit_hint(&edit.field)),
            );
            if edit.focus {
                editor.request_focus();
                edit.focus = false;
            }
            if editor.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                events.push(RowEvent::CommitInline);
            }
            if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                events.push(RowEvent::CancelInline);
            }
        });
        if edit.error.is_some() {
            ui.painter().line_segment(
                [cell.left_bottom(), cell.right_bottom()],
                egui::Stroke::new(1.0_f32, colors.error),
            );
        }
    } else {
        let value = tree_grid::elide_middle(field.display_text(), 64);
        tree_grid::paint_cell(
            ui.painter(),
            rect,
            value_x,
            widths[1],
            &value,
            mono.clone(),
            status_color,
        );
    }

    tree_grid::paint_cell(
        ui.painter(),
        rect,
        left + offsets[2],
        widths[2],
        &field.r#type,
        body.clone(),
        colors.text_secondary,
    );
    tree_grid::paint_cell(
        ui.painter(),
        rect,
        left + offsets[3],
        widths[3],
        &format!("0x{:X}", field.offset),
        mono,
        colors.text_secondary,
    );
    tree_grid::paint_cell(
        ui.painter(),
        rect,
        left + offsets[4],
        widths[4],
        &format_bytes(field.size),
        body,
        colors.text_secondary,
    );

    finish_row(
        ui,
        field,
        response,
        egui::Rect::from_min_size(
            egui::pos2(value_x, rect.top()),
            egui::vec2(widths[1], rect.height()),
        ),
        editing,
        events,
    );
}

/// A two-line-or-more row for narrow dock panels. The complete data remains
/// available in the shared hover/context menu, while the visible preview wraps.
pub(super) fn render_compact_field_row(
    ui: &mut egui::Ui,
    row: &VisibleRow<'_>,
    zebra: bool,
    context: &mut FieldRowContext<'_>,
) -> egui::Rect {
    let field = row.field;
    let colors = context.colors;
    let inline_edit = &mut *context.inline_edit;
    let events = &mut *context.events;
    let width = ui.available_width().max(1.0);
    let indent = (row.depth as f32 * 14.0).min((width * 0.4).max(0.0));
    let content_x = (8.0 + indent + 16.0).min((width - 16.0).max(0.0));
    let content_width = (width - content_x - 8.0).max(8.0);
    let body = egui::TextStyle::Body.resolve(ui.style());
    let mono = egui::TextStyle::Monospace.resolve(ui.style());
    let small = egui::FontId::proportional(11.0);
    let status_color = match field.status {
        FieldStatus::Complete => colors.text,
        FieldStatus::Deferred => colors.accent,
        FieldStatus::Truncated => colors.warning,
        FieldStatus::Invalid => colors.error,
    };
    let editing = inline_edit
        .as_ref()
        .is_some_and(|edit| edit.field.path == field.path);
    let visible_value = if field.display_text().is_empty() {
        "—".to_owned()
    } else {
        tree_grid::elide_middle(field.display_text(), 192)
    };
    let details = format!(
        "{} · 0x{:X} · {}",
        field.r#type,
        field.offset,
        format_bytes(field.size)
    );
    let name =
        ui.fonts_mut(|fonts| fonts.layout(field.name.clone(), body, status_color, content_width));
    let value =
        ui.fonts_mut(|fonts| fonts.layout(visible_value, mono, status_color, content_width));
    let details =
        ui.fonts_mut(|fonts| fonts.layout(details, small, colors.text_secondary, content_width));
    let value_height = if editing { 26.0 } else { value.size().y };
    let row_height = (6.0 + name.size().y + 4.0 + value_height + 4.0 + details.size().y + 6.0)
        .max(tree_grid::ROW_HEIGHT);
    let selected = context.active_path == Some(field.path.as_str())
        || context.selected_path == Some(field.path.as_str());
    let response = tree_grid::begin_row(ui, width, row_height, selected, zebra, colors);
    let rect = response.rect;
    let text_x = rect.left() + content_x;
    let name_top = rect.top() + 6.0;
    let value_top = name_top + name.size().y + 4.0;
    let details_top = value_top + value_height + 4.0;
    let painter = ui.painter().with_clip_rect(rect);
    painter.galley(egui::pos2(text_x, name_top), name.clone(), status_color);
    painter.galley(
        egui::pos2(text_x, details_top),
        details,
        colors.text_secondary,
    );
    if row.expandable {
        let center = egui::pos2(
            rect.left() + 8.0 + indent + 7.0,
            name_top + name.size().y / 2.0,
        );
        let triangle = egui::Rect::from_center_size(center, egui::vec2(14.0, 14.0));
        if ui
            .interact(
                triangle,
                ui.id().with(("compact_tri", &field.path)),
                egui::Sense::click(),
            )
            .clicked()
        {
            events.push(RowEvent::Toggle(field.path.clone()));
        }
        tree_grid::paint_disclosure(&painter, center, row.open, colors.text_secondary);
    }
    let value_cell = egui::Rect::from_min_size(
        egui::pos2(text_x, value_top),
        egui::vec2(content_width, value_height),
    );
    if editing {
        let edit = inline_edit.as_mut().expect("checked above");
        ui.scope_builder(egui::UiBuilder::new().max_rect(value_cell), |ui| {
            let editor = ui.add(
                widgets::text_input(&mut edit.value)
                    .desired_width(content_width)
                    .font(egui::TextStyle::Monospace)
                    .hint_text(edit_hint(&edit.field)),
            );
            if edit.focus {
                editor.request_focus();
                edit.focus = false;
            }
            if editor.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                events.push(RowEvent::CommitInline);
            }
            if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                events.push(RowEvent::CancelInline);
            }
        });
        if edit.error.is_some() {
            painter.line_segment(
                [value_cell.left_bottom(), value_cell.right_bottom()],
                egui::Stroke::new(1.0, colors.error),
            );
        }
    } else {
        painter.galley(egui::pos2(text_x, value_top), value, status_color);
    }
    finish_row(ui, field, response, value_cell, editing, events);
    rect
}

fn finish_row(
    ui: &mut egui::Ui,
    field: &StructureField,
    response: egui::Response,
    value_cell: egui::Rect,
    editing: bool,
    events: &mut Vec<RowEvent>,
) {
    // Interactions.
    let preview_only = field.display.is_some() && field.size > TEMPLATE_VALUE_PREVIEW_BYTES as u64;
    let editable = can_edit_structure_field(field) && !editing;
    let navigate = || RowEvent::Navigate {
        path: field.path.clone(),
        offset: field.offset,
        size: field.size,
    };
    if response.double_clicked() && editable {
        let in_value_column = response
            .interact_pointer_pos()
            .is_some_and(|pos| value_cell.contains(pos));
        if in_value_column {
            events.push(RowEvent::BeginInline(FieldInfo::from(field)));
        } else {
            events.push(navigate());
        }
    } else if response.clicked() {
        events.push(navigate());
    }
    let mut hover = format!(
        "{}\nOffset 0x{:X}\nSize {} bytes\nStatus {}",
        field.path,
        field.offset,
        field.size,
        status_text(field.status),
    );
    if let Some(description) = &field.description {
        hover.push_str("\n\n");
        hover.push_str(description);
    }
    if preview_only {
        hover.push('\n');
        hover.push_str(crate::ui::i18n::text(
            ui.ctx(),
            "Large byte fields show a preview; edit the full range in the hex editor.",
        ));
    }
    let response = response.on_hover_ui(|ui| {
        ui.set_max_width(340.0);
        ui.add(egui::Label::new(hover).wrap());
        if let Some(display) = &field.display_value {
            ui.separator();
            ui.label(RichText::new(crate::ui::i18n::text(ui.ctx(), "Display value")).strong());
            egui::ScrollArea::vertical()
                .id_salt("display_value")
                .max_height(96.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(320.0);
                    ui.add(egui::Label::new(RichText::new(display).monospace()).wrap());
                });
        }
        if !field.value.is_empty() {
            ui.separator();
            let label = if field.display_value.is_some() {
                "Raw value"
            } else {
                "Value"
            };
            ui.label(RichText::new(crate::ui::i18n::text(ui.ctx(), label)).strong());
            egui::ScrollArea::vertical()
                .max_height(144.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(320.0);
                    ui.add(egui::Label::new(RichText::new(&field.value).monospace()).wrap());
                });
        }
        if editable {
            ui.add(egui::Label::new("Double-click the Value cell to edit").wrap());
        }
    });
    response.context_menu(|ui| {
        if let Some(display) = &field.display_value
            && ui
                .button(crate::ui::i18n::text(ui.ctx(), "Copy display value"))
                .clicked()
        {
            ui.ctx().copy_text(display.clone());
            ui.close();
        }
        if ui
            .button(crate::ui::i18n::text(ui.ctx(), "Navigate to offset"))
            .clicked()
        {
            events.push(navigate());
            ui.close();
        }
        if editable
            && ui
                .button(crate::ui::i18n::text(ui.ctx(), "Edit value…"))
                .clicked()
        {
            events.push(RowEvent::BeginDialog(FieldInfo::from(field)));
            ui.close();
        }
        if ui
            .button(crate::ui::i18n::text(
                ui.ctx(),
                if preview_only {
                    "Copy preview"
                } else {
                    "Copy value"
                },
            ))
            .clicked()
        {
            ui.ctx().copy_text(field.value.clone());
            ui.close();
        }
        if ui
            .button(crate::ui::i18n::text(ui.ctx(), "Copy offset"))
            .clicked()
        {
            ui.ctx().copy_text(format!("0x{:X}", field.offset));
            ui.close();
        }
        if ui
            .button(crate::ui::i18n::text(ui.ctx(), "Copy path"))
            .clicked()
        {
            ui.ctx().copy_text(field.path.clone());
            ui.close();
        }
        if !field.children.is_empty() {
            if ui
                .button(crate::ui::i18n::text(ui.ctx(), "Expand subtree"))
                .clicked()
            {
                events.push(RowEvent::ExpandSubtree(field.path.clone()));
                ui.close();
            }
            if ui
                .button(crate::ui::i18n::text(ui.ctx(), "Collapse subtree"))
                .clicked()
            {
                events.push(RowEvent::Toggle(field.path.clone()));
                ui.close();
            }
        }
    });
}

pub(super) fn can_edit_structure_field(field: &StructureField) -> bool {
    (field.dtype.is_some() || field.display.is_some() || field.bit_slice.is_some())
        && field.status == FieldStatus::Complete
        && (field.display.is_none() || field.size <= TEMPLATE_VALUE_PREVIEW_BYTES as u64)
}

fn status_text(status: FieldStatus) -> &'static str {
    match status {
        FieldStatus::Complete => "OK",
        FieldStatus::Deferred => "PENDING",
        FieldStatus::Truncated => "TRUNCATED",
        FieldStatus::Invalid => "INVALID",
    }
}
