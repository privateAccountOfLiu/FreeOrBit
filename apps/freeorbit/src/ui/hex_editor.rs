use super::{
    controls as widgets,
    hex_layout::{HexLayout, HexVisibleData, bytes_per_row_for_width, step_row_width},
    i18n::{Language, localized},
    theme,
};
use crate::{document_tab::DocumentTab, persistence::RowWidthPolicy};
use eframe::egui::{self, FontId, Stroke};
use std::path::PathBuf;

mod canvas;
mod interaction;
#[cfg(test)]
mod tests;
use canvas::{CanvasView, canvas};

// Keep a full eight-byte row visible on a 480 pt workbench.
const BYTE_FONT_SIZE: f32 = 13.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HexContextAction {
    Cut,
    CopyHex,
    CopyAscii,
    Paste,
    Export,
    Convert,
    AddBookmark,
    Disassemble,
}
pub(crate) enum HexAction {
    Open(super::empty_workspace::OpenAction),
    Context(HexContextAction),
}
pub(crate) fn show(
    ui: &mut egui::Ui,
    tab: &mut DocumentTab,
    language: Language,
    row_width_policy: RowWidthPolicy,
    row_width_override: &mut Option<u64>,
    recent_files: &[PathBuf],
) -> Option<HexAction> {
    let mut action = None;
    let context = ui.ctx().clone();
    let context = &context;
    crate::ui::i18n::set_language(context, language);
    let colors = theme::colors(context);
    {
        let work_rect = ui.available_rect_before_wrap();
        let frame = egui::Frame::new()
            .fill(colors.surface)
            .stroke(Stroke::new(1.0_f32, colors.border))
            .corner_radius(4)
            .inner_margin(egui::Margin::same(4));
        let content_rect = work_rect - frame.total_margin();
        ui.painter().add(frame.paint(content_rect));
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("hex_work_surface", tab.view.id))
                .max_rect(content_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        ui.set_clip_rect(content_rect.intersect(ui.clip_rect()));
        if tab.document.is_empty() {
            return super::empty_workspace::show(&mut ui, language, recent_files)
                .map(HexAction::Open);
        }
        let font = FontId::monospace(BYTE_FONT_SIZE);
        let (char_width, text_height) =
            ui.fonts_mut(|fonts| (fonts.glyph_width(&font, '0'), fonts.row_height(&font)));
        let available_width = (ui.available_width() - 22.0).max(1.0);
        let bytes_per_row = match row_width_policy {
            RowWidthPolicy::Adaptive => bytes_per_row_for_width(char_width, available_width),
            RowWidthPolicy::Bytes8 => 8,
            RowWidthPolicy::Bytes16 => 16,
            RowWidthPolicy::Bytes32 => 32,
        };
        let bytes_per_row = row_width_override.unwrap_or(bytes_per_row);
        let previous_bytes_per_row = tab.view.bytes_per_row;
        if previous_bytes_per_row != bytes_per_row {
            let top_offset = tab.view.first_row.saturating_mul(previous_bytes_per_row);
            tab.view.first_row = top_offset / bytes_per_row;
        }
        tab.view.bytes_per_row = bytes_per_row;
        let layout = HexLayout::new(char_width, text_height, bytes_per_row, available_width);
        let overflow = layout.width > available_width + 0.5;
        let scroll_height = if overflow { 16.0 } else { 0.0 };
        let available_height =
            (ui.available_height() - layout.header_height - scroll_height).max(layout.row_height);
        let visible_rows = (available_height / layout.row_height).floor().max(1.0) as u64;
        tab.visible_rows = visible_rows;
        let total_rows = tab.document.len().div_ceil(bytes_per_row).max(1);
        let max_first = total_rows.saturating_sub(visible_rows);
        tab.view.first_row = tab.view.first_row.min(max_first);
        let reveal = tab.reveal_cursor || previous_bytes_per_row != bytes_per_row;
        tab.reveal_cursor_if_requested(visible_rows);
        tab.view.first_row = tab.view.first_row.min(max_first);
        let scroll = ui.input(|input| input.smooth_scroll_delta.y);
        let zooming = ui.input(|input| input.modifiers.command);
        if scroll != 0.0 && ui.rect_contains_pointer(ui.max_rect()) {
            if zooming {
                // Ctrl+wheel steps the row width through fixed gears.
                let current = tab.view.bytes_per_row;
                (*row_width_override) = Some(step_row_width(current, scroll > 0.0));
            } else {
                let lines = (scroll.abs() / 18.0).ceil() as u64;
                let first = tab.view.first_row;
                tab.view.first_row = if scroll < 0.0 {
                    (first + lines).min(max_first)
                } else {
                    first.saturating_sub(lines)
                };
                tab.reveal_cursor = false;
            }
        }
        let first_row = tab.view.first_row;
        let visible_offset = first_row * bytes_per_row;
        let (visible_data, availability) = tab
            .document
            .read_with_availability(visible_offset, (visible_rows * bytes_per_row) as usize)
            .unwrap_or_default();
        let body_height = visible_rows as f32 * layout.row_height;
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
        ui.horizontal_top(|ui| {
            let render = |ui: &mut egui::Ui| {
                let origin = ui.cursor().min;
                if overflow && reveal {
                    let column = (tab.view.cursor % bytes_per_row) as usize;
                    let cell = egui::Rect::from_min_size(
                        origin + egui::vec2(layout.hex_byte_x(column), 0.0),
                        egui::vec2(layout.hex_stride, layout.header_height),
                    );
                    ui.scroll_to_rect(cell, None);
                }
                action = canvas(
                    ui,
                    tab,
                    language,
                    CanvasView {
                        layout,
                        font: &font,
                        first_row,
                        visible_rows,
                        visible: HexVisibleData {
                            bytes: &visible_data,
                            available: &availability,
                        },
                    },
                )
                .map(HexAction::Context);
                row_width_button(ui, origin, layout, language, row_width_override);
            };
            if overflow {
                egui::ScrollArea::horizontal()
                    .id_salt("hex_columns")
                    .min_scrolled_width(1.0)
                    .max_width(available_width)
                    .auto_shrink([false, true])
                    .show(ui, render);
            } else {
                ui.allocate_ui_with_layout(
                    egui::vec2(available_width, layout.header_height + body_height),
                    egui::Layout::top_down(egui::Align::Min),
                    render,
                );
            }
            ui.vertical(|ui| {
                ui.add_space(layout.header_height);
                if let Some(row) = widgets::scrollbar(
                    ui,
                    widgets::ScrollbarModel {
                        current: tab.view.first_row,
                        max_first,
                        visible_rows,
                        total_rows,
                        bytes_per_row,
                    },
                    body_height,
                    localized(language, "Hex editor rows", "十六进制编辑器行"),
                ) {
                    tab.view.first_row = row;
                    tab.reveal_cursor = false;
                }
            });
        });
    }
    action
}

fn row_width_button(
    ui: &mut egui::Ui,
    origin: egui::Pos2,
    layout: HexLayout,
    language: Language,
    row_width_override: &mut Option<u64>,
) {
    let rect = egui::Rect::from_min_size(
        origin + egui::vec2(layout.hex_x - layout.char_width - 59.0, 1.0),
        egui::vec2(55.0, layout.header_height - 2.0),
    );
    let label = egui::RichText::new(format!("{} B", layout.bytes_per_row))
        .monospace()
        .size(12.0);
    let mut header = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    header.spacing_mut().interact_size = egui::vec2(20.0, 20.0);
    header.spacing_mut().button_padding = egui::vec2(3.0, 1.0);
    let response = header
        .put(rect, egui::Button::new(label).corner_radius(4))
        .on_hover_text(localized(
            language,
            "Bytes per row · Click for 8 / 16 / 32 · Right-click to reset · Ctrl+Wheel to zoom",
            "每行字节数 · 左键切换 8 / 16 / 32 · 右键重置 · Ctrl+滚轮缩放",
        ));
    if response.clicked() {
        *row_width_override = Some(match layout.bytes_per_row {
            8 => 16,
            16 => 32,
            _ => 8,
        });
    } else if response.secondary_clicked() {
        *row_width_override = None;
    }
}
