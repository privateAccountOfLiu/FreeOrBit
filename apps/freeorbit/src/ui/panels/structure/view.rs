use eframe::egui::{self, RichText};
use freeorbit_core::{Document, deepest_field_at};

use crate::ui::controls::tree_grid::{self, ColumnSort};
use crate::ui::{controls as widgets, theme};

use super::edit::scalar_edit_window;
use super::header;
use super::library::TemplateLibraryScan;
use super::model::{Action, InlineEditState, StructurePanelState};
use super::template_editor;
use super::tree::{
    COLUMN_NAME, COLUMN_OFFSET, COLUMN_SIZE, FieldRowContext, RowEvent, push_visible,
    render_compact_field_row, render_field_row,
};

fn write_action(edit: &InlineEditState) -> Action {
    if let Some(range) = edit.field.bit_slice {
        Action::WriteBitSlice {
            path: edit.field.path.clone(),
            offset: edit.field.offset,
            range,
            value: edit.value.clone(),
        }
    } else if let Some(dtype) = edit.field.dtype {
        Action::WriteScalar {
            path: edit.field.path.clone(),
            offset: edit.field.offset,
            dtype,
            value: edit.value.clone(),
        }
    } else {
        Action::WriteBytes {
            path: edit.field.path.clone(),
            offset: edit.field.offset,
            size: edit.field.size,
            display: edit
                .field
                .display
                .expect("bytes edit requires display mode"),
            value: edit.value.clone(),
        }
    }
}

pub(crate) fn panel(
    ui: &mut egui::Ui,
    state: &mut StructurePanelState,
    document: &Document,
    cursor: u64,
    library: &TemplateLibraryScan,
) -> Option<Action> {
    let colors = theme::colors(ui.ctx());
    let analysis_error = state.ensure_analysis(document).err();
    let mut action = header::show(ui, state, library);
    if let Some(error) = analysis_error {
        ui.add(egui::Label::new(RichText::new(error).color(colors.error)).wrap());
        template_editor::show(ui.ctx(), state, document, &mut action);
        return action;
    }
    let filter = state.filter.trim().to_lowercase();
    if let Some(page_action) = super::paging::controls(ui, state)
        && action.is_none()
    {
        action = Some(page_action);
    }

    // --- 010-style tree grid ---
    const COLUMN_SPECS: [tree_grid::ColumnSpec; 5] = [
        tree_grid::ColumnSpec {
            title: "Name",
            default_width: 220.0,
            min_width: 140.0,
            flex: true,
        },
        tree_grid::ColumnSpec {
            title: "Value",
            default_width: 260.0,
            min_width: 120.0,
            flex: true,
        },
        tree_grid::ColumnSpec {
            title: "Type",
            default_width: 110.0,
            min_width: 72.0,
            flex: false,
        },
        tree_grid::ColumnSpec {
            title: "Offset",
            default_width: 150.0,
            min_width: 120.0,
            flex: false,
        },
        tree_grid::ColumnSpec {
            title: "Size",
            default_width: 80.0,
            min_width: 56.0,
            flex: false,
        },
    ];
    tree_grid::ensure_widths(&COLUMN_SPECS, &mut state.column_widths);
    let compact = ui.available_width() < 600.0;
    let table_width = if compact {
        ui.available_width()
    } else {
        ui.available_width().max(760.0)
    };
    let available = (table_width - ui.spacing().scroll.allocated_width()).max(240.0);
    let widths = tree_grid::resolve_widths(&COLUMN_SPECS, &state.column_widths, available);
    let mut collapsed = std::mem::take(&mut state.collapsed);
    let mut inline_edit = state.inline_edit.take();
    // Background completion can arrive during a sizing pass. Repeat the short
    // reveal through scrollbar/wrap settlement, never as sticky cursor-follow.
    if ui.input(|input| {
        input
            .events
            .iter()
            .any(|event| matches!(event, egui::Event::MouseWheel { .. }))
    }) {
        state.scroll_to_path = None;
    }
    let scroll_to = state.scroll_to_path.clone();
    if scroll_to.is_some() {
        state.reveal_frames = state.reveal_frames.saturating_sub(1);
        if state.reveal_frames == 0 || !compact {
            state.scroll_to_path = None;
        }
        ui.ctx().request_repaint();
    }
    let mut events: Vec<RowEvent> = Vec::new();
    if compact {
        header::compact_sort(ui, &mut state.sort);
    } else {
        widgets::fixed_table_header_scroll(ui, "structure_fields_table", table_width, |ui| {
            if let Some(clicked) = tree_grid::header(
                ui,
                &COLUMN_SPECS,
                &mut state.column_widths,
                &widths,
                state.sort,
            ) {
                match clicked {
                    COLUMN_NAME | COLUMN_SIZE => {
                        state.sort = match state.sort {
                            Some(sort) if sort.column == clicked && sort.ascending => {
                                Some(ColumnSort {
                                    column: clicked,
                                    ascending: false,
                                })
                            }
                            Some(sort) if sort.column == clicked => None,
                            _ => Some(ColumnSort {
                                column: clicked,
                                ascending: true,
                            }),
                        }
                    }
                    COLUMN_OFFSET => state.sort = None,
                    _ => {}
                }
            }
        });
    }
    ui.separator();
    let offsets = tree_grid::column_offsets(&widths);
    let mut render_rows = |ui: &mut egui::Ui| {
        let analysis = state.analysis().expect("analysis cache was populated");
        let active_path = deepest_field_at(&analysis.fields, cursor).map(|(_, path)| path);
        let mut rows = Vec::new();
        push_visible(
            &analysis.fields,
            0,
            &collapsed,
            state.sort,
            &filter,
            &mut rows,
            (
                &analysis.paged_arrays,
                &analysis.layout_arrays,
                &analysis.record_arrays,
            ),
        );
        if rows.is_empty() && !filter.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(crate::ui::i18n::text(ui.ctx(), "No matching fields"))
                        .color(colors.text_secondary),
                )
                .wrap(),
            );
        }
        let mut row_context = FieldRowContext {
            offsets: &offsets,
            widths: &widths,
            active_path,
            selected_path: state.selected_path.as_deref(),
            inline_edit: &mut inline_edit,
            events: &mut events,
            colors,
            scroll_to: scroll_to.as_deref(),
        };
        let mut target = None;
        for (index, row) in rows.iter().enumerate() {
            if compact {
                let rect = render_compact_field_row(ui, row, index % 2 == 1, &mut row_context);
                if scroll_to.as_deref() == Some(row.field.path.as_str()) {
                    target = Some(rect);
                }
            } else {
                render_field_row(ui, row, index % 2 == 1, &mut row_context);
            }
        }
        target
    };
    if compact {
        let mut output = egui::ScrollArea::vertical()
            .id_salt("structure_fields_compact")
            // A dock can itself live inside a ScrollArea, whose content UI has
            // infinite available height. Keep this list inside the visible dock.
            .max_height(
                ui.available_height()
                    .min((ui.clip_rect().bottom() - ui.cursor().top()).max(1.0)),
            )
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, viewport| (render_rows(ui), viewport.min.y));
        if let (Some(target), rendered_offset) = output.inner {
            // Use this viewport's measured coordinates, not egui's global
            // scroll target. Dock/scrollbar sizing passes can otherwise apply
            // a relative request twice and move past the selected field.
            let desired = (rendered_offset + target.top() - output.inner_rect.top()).clamp(
                0.0,
                (output.content_size.y - output.inner_rect.height()).max(0.0),
            );
            if (desired - output.state.offset.y).abs() > 0.5 {
                output.state.offset.y = desired;
                output.state.store(ui.ctx(), output.id);
                ui.ctx().request_repaint();
            }
        }
    } else {
        widgets::table_body_scroll(ui, "structure_fields_table", table_width, render_rows);
    }
    for event in events.drain(..) {
        match event {
            RowEvent::Toggle(path) => {
                state.select_array(&path);
                if !collapsed.remove(&path) {
                    collapsed.insert(path);
                } else if let Some(array) = state
                    .analysis()
                    .and_then(|analysis| analysis.paged_arrays.get(&path))
                    && array.count > 0
                    && !state.pages.loaded.contains_key(&path)
                    && state.pages.pending.is_none()
                {
                    action = state.array_action(&path, 0, state.pages.page_size);
                }
            }
            RowEvent::ExpandSubtree(path) => {
                let prefix = format!("{path}.");
                collapsed.retain(|item| item != &path && !item.starts_with(&prefix));
            }
            RowEvent::Navigate { path, offset, size } => {
                state.select_array(&path);
                action = Some(Action::NavigateRange { path, offset, size });
            }
            RowEvent::BeginInline(field) => state.begin_inline_edit(field),
            RowEvent::BeginDialog(field) => action = Some(Action::EditScalar(field)),
            RowEvent::CommitInline => {
                if let Some(edit) = &inline_edit {
                    action = Some(write_action(edit));
                }
            }
            RowEvent::CancelInline => inline_edit = None,
        }
    }
    // A BeginInline event replaced the taken inline edit; sync it back.
    if let Some(edit) = state.inline_edit.take() {
        inline_edit = Some(edit);
    }
    state.collapsed = collapsed;
    state.inline_edit = inline_edit;
    scalar_edit_window(ui.ctx(), state, &mut action);
    template_editor::show(ui.ctx(), state, document, &mut action);
    action
}
