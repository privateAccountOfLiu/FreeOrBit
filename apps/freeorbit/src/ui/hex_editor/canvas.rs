use super::{
    HexContextAction,
    interaction::{
        PointerAction, apply_pointer, structure_field_contains, structure_field_tooltip,
    },
};
use crate::{
    document_tab::DocumentTab,
    ui::{
        hex_layout::{HexLayout, HexVisibleData, canvas_byte_at_point},
        i18n::{Language, localized},
        theme,
    },
};
use eframe::egui::{self, FontId, Sense, Stroke, Vec2};

pub(super) struct CanvasView<'a> {
    pub(super) layout: HexLayout,
    pub(super) font: &'a FontId,
    pub(super) first_row: u64,
    pub(super) visible_rows: u64,
    pub(super) visible: HexVisibleData<'a>,
}
pub(super) fn canvas(
    ui: &mut egui::Ui,
    tab: &mut DocumentTab,
    language: Language,
    view: CanvasView<'_>,
) -> Option<HexContextAction> {
    let CanvasView {
        layout,
        font,
        first_row,
        visible_rows,
        visible,
    } = view;
    let colors = theme::colors(ui.ctx());
    let height = layout.header_height + visible_rows as f32 * layout.row_height;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(layout.width, height), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let active_structure_field = tab
        .structure
        .active_field_info(&tab.document, tab.view.cursor);
    let pointer_target = response
        .hover_pos()
        .or_else(|| response.interact_pointer_pos())
        .and_then(|pointer| {
            canvas_byte_at_point(
                pointer,
                rect,
                layout,
                first_row,
                visible_rows,
                tab.document.len(),
            )
        });
    let cursor_row = tab.view.cursor / layout.bytes_per_row.max(1);
    let cursor_col = (tab.view.cursor % layout.bytes_per_row.max(1)) as usize;
    let origin = rect.left_top();
    let body_top = rect.top() + layout.header_height;
    painter.rect_filled(rect, 0.0, colors.canvas());
    painter.rect_filled(
        egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), body_top)),
        0.0,
        colors.surface_alt,
    );
    painter.text(
        origin + egui::vec2(layout.address_x, 3.0),
        egui::Align2::LEFT_TOP,
        localized(language, "ADDRESS", "地址"),
        font.clone(),
        colors.text_secondary,
    );
    for column in 0..layout.bytes_per_row as usize {
        let is_active_col = column == cursor_col && tab.view.cursor < tab.document.len();
        if is_active_col {
            let col_rect = egui::Rect::from_min_size(
                egui::pos2(
                    rect.left() + layout.hex_byte_x(column) + 1.0,
                    rect.top() + 2.0,
                ),
                egui::vec2(
                    (layout.hex_stride - 2.0).max(1.0),
                    layout.header_height - 5.0,
                ),
            );
            painter.rect_filled(col_rect, 3.0, colors.accent_soft);
        }
        painter.text(
            origin + egui::vec2(layout.hex_glyph_x(column), 3.0),
            egui::Align2::LEFT_TOP,
            format!("{column:02X}"),
            font.clone(),
            if is_active_col {
                colors.accent
            } else {
                colors.text_secondary
            },
        );
    }
    painter.text(
        origin + egui::vec2(layout.ascii_x, 3.0),
        egui::Align2::LEFT_TOP,
        "ASCII",
        font.clone(),
        colors.text_secondary,
    );
    painter.line_segment(
        [
            egui::pos2(rect.left(), body_top - 1.0),
            egui::pos2(rect.right(), body_top - 1.0),
        ],
        Stroke::new(1.0_f32, colors.border_strong),
    );

    for visible_row in 0..visible_rows as usize {
        let row_offset = visible_row * layout.bytes_per_row as usize;
        if row_offset >= visible.bytes.len() && (visible_row > 0 || !visible.bytes.is_empty()) {
            break;
        }
        let row_end = (row_offset + layout.bytes_per_row as usize).min(visible.bytes.len());
        let row_data = &visible.bytes[row_offset..row_end];
        let y = body_top + visible_row as f32 * layout.row_height;
        let row_rect = egui::Rect::from_min_size(
            egui::pos2(rect.left(), y),
            egui::vec2(layout.width, layout.row_height),
        );
        let absolute_row = first_row + visible_row as u64;
        let is_cursor_row = absolute_row == cursor_row && tab.view.cursor < tab.document.len();
        if is_cursor_row {
            painter.rect_filled(row_rect, 0.0, colors.accent_soft.gamma_multiply(0.30));
            painter.rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left(), y + 1.0),
                    egui::vec2(2.5, (layout.row_height - 2.0).max(1.0)),
                ),
                1.0,
                colors.accent,
            );
        } else if visible_row % 2 == 1 {
            painter.rect_filled(row_rect, 0.0, colors.surface_alt.gamma_multiply(0.4));
        }
        let absolute_offset = absolute_row * layout.bytes_per_row;
        let display_address = tab.display_address(absolute_offset);
        painter.text(
            egui::pos2(rect.left() + layout.address_x, y + 3.0),
            egui::Align2::LEFT_TOP,
            format!("{display_address:016X}"),
            font.clone(),
            if is_cursor_row {
                colors.accent
            } else {
                colors.text_secondary
            },
        );
        for (column, byte) in row_data.iter().copied().enumerate() {
            let byte_offset = absolute_offset + column as u64;
            let byte_available = visible
                .available
                .get(row_offset + column)
                .copied()
                .unwrap_or(false);
            let hex_cell_x = rect.left() + layout.hex_byte_x(column);
            let ascii_cell_x = rect.left() + layout.ascii_byte_x(column);
            let hex_x = rect.left() + layout.hex_glyph_x(column);
            let ascii_x = rect.left() + layout.ascii_glyph_x(column);
            let selected = byte_available && tab.is_selected(byte_offset);
            let matched = tab.search_results.binary_search(&byte_offset).is_ok();
            let structured = active_structure_field
                .as_ref()
                .is_some_and(|field| structure_field_contains(field, byte_offset));
            let highlight = if selected {
                Some(colors.accent_soft)
            } else if matched {
                Some(colors.match_highlight)
            } else if structured {
                Some(colors.structure_highlight)
            } else {
                None
            };
            if let Some(color) = highlight {
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(hex_cell_x, y),
                        egui::vec2(layout.hex_stride, layout.row_height),
                    ),
                    2.0,
                    color,
                );
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(ascii_cell_x, y),
                        egui::vec2(layout.ascii_stride, layout.row_height),
                    ),
                    2.0,
                    color,
                );
            }
            if pointer_target == Some(byte_offset) && tab.view.cursor != byte_offset {
                let hover_stroke = Stroke::new(1.0_f32, colors.border_strong);
                painter.rect_stroke(
                    egui::Rect::from_min_size(
                        egui::pos2(hex_cell_x + 1.0, y + 1.0),
                        egui::vec2((layout.hex_stride - 2.0).max(1.0), layout.row_height - 2.0),
                    ),
                    2.0,
                    hover_stroke,
                    egui::StrokeKind::Inside,
                );
                painter.rect_stroke(
                    egui::Rect::from_min_size(
                        egui::pos2(ascii_cell_x + 0.5, y + 1.0),
                        egui::vec2(
                            (layout.ascii_stride - 1.0).max(1.0),
                            layout.row_height - 2.0,
                        ),
                    ),
                    2.0,
                    hover_stroke,
                    egui::StrokeKind::Inside,
                );
            }
            let unavailable_color = colors.text_secondary.gamma_multiply(0.62);
            painter.text(
                egui::pos2(hex_x, y + 3.0),
                egui::Align2::LEFT_TOP,
                if byte_available {
                    format!("{byte:02X}")
                } else {
                    "??".to_owned()
                },
                font.clone(),
                if byte_available {
                    colors.text
                } else {
                    unavailable_color
                },
            );
            painter.text(
                egui::pos2(ascii_x, y + 3.0),
                egui::Align2::LEFT_TOP,
                if !byte_available {
                    "·".to_owned()
                } else if byte.is_ascii_graphic() || byte == b' ' {
                    char::from(byte).to_string()
                } else {
                    ".".to_owned()
                },
                font.clone(),
                if !byte_available {
                    unavailable_color
                } else {
                    colors.ascii_text
                },
            );
            if tab.view.cursor == byte_offset {
                let cursor_color = colors.accent;
                painter.rect_stroke(
                    egui::Rect::from_min_size(
                        egui::pos2(hex_cell_x + 1.0, y + 1.0),
                        egui::vec2((layout.hex_stride - 2.0).max(1.0), layout.row_height - 2.0),
                    ),
                    2.0,
                    Stroke::new(2.0_f32, cursor_color),
                    egui::StrokeKind::Inside,
                );
                painter.rect_stroke(
                    egui::Rect::from_min_size(
                        egui::pos2(ascii_cell_x + 1.0, y + 1.0),
                        egui::vec2(
                            (layout.ascii_stride - 2.0).max(1.0),
                            layout.row_height - 2.0,
                        ),
                    ),
                    2.0,
                    Stroke::new(1.5_f32, cursor_color),
                    egui::StrokeKind::Inside,
                );
                if tab.pending_nibble.is_some() {
                    painter.line_segment(
                        [
                            egui::pos2(hex_x + layout.char_width, y + 3.0),
                            egui::pos2(hex_x + layout.char_width, y + layout.row_height - 3.0),
                        ],
                        Stroke::new(2.0_f32, colors.warning),
                    );
                }
            }
        }
    }
    painter.line_segment(
        [
            egui::pos2(rect.left() + layout.hex_x - layout.char_width, rect.top()),
            egui::pos2(
                rect.left() + layout.hex_x - layout.char_width,
                rect.bottom(),
            ),
        ],
        Stroke::new(1.0_f32, colors.border),
    );
    painter.line_segment(
        [
            egui::pos2(rect.left() + layout.ascii_x - layout.char_width, rect.top()),
            egui::pos2(
                rect.left() + layout.ascii_x - layout.char_width,
                rect.bottom(),
            ),
        ],
        Stroke::new(1.0_f32, colors.border),
    );

    let interact_target = response.interact_pointer_pos().and_then(|pointer| {
        canvas_byte_at_point(
            pointer,
            rect,
            layout,
            first_row,
            visible_rows,
            tab.document.len(),
        )
    });
    let hover_field = pointer_target.and_then(|offset| tab.structure.field_info_at(offset));
    if let Some(field) = hover_field {
        response
            .clone()
            .on_hover_text(structure_field_tooltip(&field));
    }
    let context_target = interact_target;
    let mut context_action = None;
    if !response.secondary_clicked()
        || response
            .interact_pointer_pos()
            .is_some_and(|p| p.y >= body_top)
    {
        response.context_menu(|ui| {
            if ui
                .add_enabled(
                    tab.can_resize(),
                    egui::Button::new(localized(language, "Cut", "剪切")).shortcut_text("Ctrl+X"),
                )
                .clicked()
            {
                context_action = Some(HexContextAction::Cut);
                ui.close();
            }
            if ui
                .add(
                    egui::Button::new(localized(language, "Copy Hex", "复制十六进制"))
                        .shortcut_text("Ctrl+C"),
                )
                .clicked()
            {
                context_action = Some(HexContextAction::CopyHex);
                ui.close();
            }
            if ui
                .button(crate::ui::i18n::text(ui.ctx(), "Copy ASCII"))
                .clicked()
            {
                context_action = Some(HexContextAction::CopyAscii);
                ui.close();
            }
            if ui
                .add(
                    egui::Button::new(localized(language, "Paste", "粘贴")).shortcut_text("Ctrl+V"),
                )
                .clicked()
            {
                context_action = Some(HexContextAction::Paste);
                ui.close();
            }
            ui.separator();
            if ui
                .button(crate::ui::i18n::text(ui.ctx(), "Export selection…"))
                .clicked()
            {
                context_action = Some(HexContextAction::Export);
                ui.close();
            }
            if ui
                .button(crate::ui::i18n::text(ui.ctx(), "Convert selection…"))
                .clicked()
            {
                context_action = Some(HexContextAction::Convert);
                ui.close();
            }
            ui.separator();
            if ui
                .button(crate::ui::i18n::text(ui.ctx(), "Add bookmark"))
                .clicked()
            {
                context_action = Some(HexContextAction::AddBookmark);
                ui.close();
            }
            if ui
                .button(crate::ui::i18n::text(ui.ctx(), "Disassemble here"))
                .clicked()
            {
                context_action = Some(HexContextAction::Disassemble);
                ui.close();
            }
        });
    }
    if response.secondary_clicked()
        && let Some(target) = context_target
    {
        apply_pointer(tab, PointerAction::Context(target));
    }
    if response.drag_started() {
        let press_target = ui
            .input(|input| input.pointer.press_origin())
            .and_then(|pointer| {
                canvas_byte_at_point(
                    pointer,
                    rect,
                    layout,
                    first_row,
                    visible_rows,
                    tab.document.len(),
                )
            });
        if let Some(target) = press_target {
            apply_pointer(tab, PointerAction::StartDrag(target));
        }
    } else if response.dragged() && tab.dragging_selection {
        if let Some(target) = interact_target {
            apply_pointer(tab, PointerAction::Drag(target));
        }
    } else if response.triple_clicked()
        && let Some(target) = interact_target
    {
        apply_pointer(tab, PointerAction::Row(target));
    } else if response.clicked()
        && let Some(target) = interact_target
    {
        let shift = ui.input(|input| input.modifiers.shift);
        apply_pointer(tab, PointerAction::Click(target, shift));
    }
    if response.drag_stopped() {
        apply_pointer(tab, PointerAction::EndDrag);
    }
    context_action
}
