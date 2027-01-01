use eframe::egui::{self, Color32, FontId, RichText, Sense, Stroke, Vec2};
use freeorbit_core::{ByteView, DifferenceKind, DifferenceRange, DocumentSnapshot};

use crate::ui::theme;

/// Both files use the same stride and address width, including when only one
/// side extends beyond 4 GiB. Drop ASCII before losing any byte columns.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CompareColumns {
    pub bytes: usize,
    pub panel_width: f32,
    pub advance: f32,
    pub address_digits: usize,
    pub ascii: bool,
}

impl CompareColumns {
    pub fn fit(ui: &egui::Ui, panel_width: f32, max_len: u64) -> Self {
        let advance = ui
            .fonts_mut(|f| f.glyph_width(&FontId::monospace(12.), '0'))
            .max(6.);
        let address_digits = format!("{:08X}", max_len.saturating_sub(1)).len();
        let panel_width = panel_width.max((address_digits + 6) as f32 * advance);
        let slots = (panel_width / advance).floor() as usize;
        let available = slots.saturating_sub(address_digits + 2);
        let bytes = [16, 8, 4, 2]
            .into_iter()
            .find(|n| 3 * n <= available)
            .unwrap_or(1);
        Self {
            bytes,
            panel_width,
            advance,
            address_digits,
            ascii: available > bytes * 3 + bytes.max(5),
        }
    }
}

pub(crate) struct ComparePanel<'a> {
    pub(crate) side: &'a str,
    pub(crate) name: &'a str,
    pub(crate) document: Option<&'a DocumentSnapshot>,
    pub(crate) ranges: &'a [DifferenceRange],
    pub(crate) left_side: bool,
    pub(crate) first_row: u64,
    pub(crate) visible_rows: u64,
    pub(crate) columns: CompareColumns,
    pub(crate) highlight_equal: bool,
}

pub(crate) fn compare_hex_panel(ui: &mut egui::Ui, panel: ComparePanel<'_>) {
    let colors = theme::colors(ui.ctx());
    let side_color = if panel.left_side {
        colors.accent
    } else {
        colors.warning
    };
    let columns = panel.columns;
    let bytes = columns.bytes;
    let size = Vec2::new(columns.panel_width, ui.available_height());
    ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(columns.panel_width);
        ui.spacing_mut().item_spacing.y = 3.;
        let title = format!("{} · {}", panel.side, panel.name);
        ui.add(egui::Label::new(RichText::new(&title).strong().color(side_color)).truncate())
            .on_hover_text(title);
        let Some(document) = panel.document else {
            ui.label(crate::ui::i18n::text(ui.ctx(), "No data"));
            return;
        };
        let font = FontId::monospace(12.0);
        let char_width = columns.advance;
        let row_height = 19.0;
        let hex_x = char_width * (columns.address_digits + 2) as f32;
        let hex_stride = char_width * 3.0;
        let ascii_x = hex_x + hex_stride * bytes as f32;
        let canvas_height = 23.0 + panel.visible_rows as f32 * row_height;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(columns.panel_width, canvas_height),
            Sense::hover(),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, colors.canvas());
        painter.rect_filled(
            egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.top() + 23.0)),
            0.0,
            colors.surface_alt,
        );
        painter.text(
            egui::pos2(rect.left() + 3., rect.top() + 3.),
            egui::Align2::LEFT_TOP,
            crate::ui::i18n::text(ui.ctx(), "Offset"),
            FontId::proportional(12.),
            colors.text_secondary,
        );
        for column in 0..bytes {
            painter.text(
                egui::pos2(
                    rect.left() + hex_x + column as f32 * hex_stride,
                    rect.top() + 3.0,
                ),
                egui::Align2::LEFT_TOP,
                format!("{column:02X}"),
                font.clone(),
                colors.text_secondary,
            );
        }
        if columns.ascii {
            painter.text(
                egui::pos2(rect.left() + ascii_x, rect.top() + 3.0),
                egui::Align2::LEFT_TOP,
                "ASCII",
                font.clone(),
                colors.text_secondary,
            );
        }
        let start = panel.first_row * bytes as u64;
        let data = document
            .read(start, panel.visible_rows as usize * bytes)
            .unwrap_or_default();
        for row in 0..panel.visible_rows as usize {
            let row_start = row * bytes;
            if row_start >= data.len() {
                break;
            }
            let row_end = (row_start + bytes).min(data.len());
            let y = rect.top() + 23.0 + row as f32 * row_height;
            let absolute = start + row_start as u64;
            painter.text(
                egui::pos2(rect.left() + 3.0, y + 2.0),
                egui::Align2::LEFT_TOP,
                format!("{absolute:0width$X}", width = columns.address_digits),
                font.clone(),
                colors.text_secondary,
            );
            for (column, byte) in data[row_start..row_end].iter().copied().enumerate() {
                let offset = absolute + column as u64;
                let kind = difference_kind_at(panel.ranges, offset, panel.left_side);
                let color = match kind {
                    DifferenceKind::Equal if panel.highlight_equal => {
                        colors.success.gamma_multiply(0.24)
                    }
                    DifferenceKind::Equal => Color32::TRANSPARENT,
                    _ => side_color.gamma_multiply(0.23),
                };
                let text_color = if kind == DifferenceKind::Equal {
                    colors.text
                } else {
                    side_color
                };
                let hx = rect.left() + hex_x + column as f32 * hex_stride;
                let ax = rect.left() + ascii_x + column as f32 * char_width;
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(hx - 1.0, y),
                        egui::vec2(char_width * 2.2, row_height),
                    ),
                    0.0,
                    color,
                );
                if columns.ascii {
                    painter.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(ax, y),
                            egui::vec2(char_width, row_height),
                        ),
                        0.0,
                        color,
                    );
                }
                painter.text(
                    egui::pos2(hx, y + 2.0),
                    egui::Align2::LEFT_TOP,
                    format!("{byte:02X}"),
                    font.clone(),
                    text_color,
                );
                if columns.ascii {
                    painter.text(
                        egui::pos2(ax, y + 2.0),
                        egui::Align2::LEFT_TOP,
                        if byte.is_ascii_graphic() || byte == b' ' {
                            char::from(byte).to_string()
                        } else {
                            ".".to_owned()
                        },
                        font.clone(),
                        colors.text,
                    );
                }
            }
        }
    });
}

pub(crate) fn difference_kind_at(
    ranges: &[DifferenceRange],
    offset: u64,
    left_side: bool,
) -> DifferenceKind {
    ranges
        .iter()
        .find(|range| {
            let target = if left_side { &range.left } else { &range.right };
            target.start <= offset && offset < target.end
        })
        .map_or(DifferenceKind::Modified, |range| range.kind)
}

pub(crate) fn compare_dot_plot(
    ui: &mut egui::Ui,
    points: &[(u16, u16)],
    size: (u16, u16),
    available: Vec2,
) -> Option<(u16, u16)> {
    let colors = theme::colors(ui.ctx());
    let (width, height) = (size.0 as usize, size.1 as usize);
    if width == 0 || height == 0 {
        ui.centered_and_justified(|ui| ui.label(crate::ui::i18n::text(ui.ctx(), "No data")));
        return None;
    }
    let available = Vec2::new(available.x.max(0.0), available.y.max(0.0));
    if available.x == 0.0 || available.y == 0.0 {
        return None;
    }

    // Each axis represents a separate file, so each uses the full plot extent.
    let (rect, response) = ui.allocate_exact_size(available, Sense::hover());
    let plot_size = rect.size();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 1., colors.canvas());
    for i in 1..8 {
        let t = i as f32 / 8.;
        let grid = Stroke::new(0.6, colors.border);
        painter.hline(rect.x_range(), rect.top() + rect.height() * t, grid);
        painter.vline(rect.left() + rect.width() * t, rect.y_range(), grid);
    }
    let pixel_w = plot_size.x / width as f32;
    let pixel_h = plot_size.y / height as f32;
    // Samples arrive in row order. Coalesce consecutive matches on dense rows.
    let mut samples = points.iter().copied().peekable();
    while let Some((x, y)) = samples.next() {
        let mut end = x + 1;
        while samples.next_if_eq(&(end, y)).is_some() {
            end += 1;
        }
        painter.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(
                    rect.left() + x as f32 * pixel_w,
                    rect.top() + y as f32 * pixel_h,
                ),
                egui::vec2((pixel_w * f32::from(end - x)).max(1.0), pixel_h.max(1.0)),
            ),
            0.0,
            colors.action_fill(),
        );
    }
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0_f32, colors.border_strong),
        egui::StrokeKind::Inside,
    );
    let pos = response.hover_pos().filter(|p| rect.contains(*p))?;
    let crosshair = Stroke::new(1., colors.warning);
    painter.hline(rect.x_range(), pos.y, crosshair);
    painter.vline(pos.x, rect.y_range(), crosshair);
    Some((
        (((pos.x - rect.left()) / pixel_w) as u16).min(size.0 - 1),
        (((pos.y - rect.top()) / pixel_h) as u16).min(size.1 - 1),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangular_matrix_hover_uses_each_axis_and_stays_in_bounds() {
        let ctx = egui::Context::default();
        let draw = |pos| {
            let mut hovered = None;
            ctx.run_ui(
                egui::RawInput {
                    events: vec![egui::Event::PointerMoved(pos)],
                    ..Default::default()
                },
                |ui| {
                    hovered = compare_dot_plot(
                        ui,
                        &[(0, 0), (1, 0), (2, 0), (3, 1)],
                        (4, 2),
                        egui::vec2(600., 120.),
                    );
                },
            )
            .drop_without_applying_deltas();
            hovered
        };
        draw(egui::pos2(2., 2.));
        assert_eq!(draw(egui::pos2(2., 2.)), Some((0, 0)));
        assert_eq!(draw(egui::pos2(320., 31.)), Some((2, 0)));
        assert_eq!(draw(egui::pos2(599., 119.)), Some((3, 1)));
        assert_eq!(draw(egui::pos2(600., 140.)), None);
    }
}
