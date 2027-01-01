//! Tree-grid primitives: column width model, header with drag-resize and
//! sort affordances, full-width row allocation with zebra/hover/selected
//! painting, cell text painting with clipping, disclosure triangles.

use eframe::egui::{self, Color32, FontId, Pos2, Rect, Sense, Stroke};

use crate::ui::theme::{self, Colors};

pub const ROW_HEIGHT: f32 = 22.0;
pub const HEADER_HEIGHT: f32 = 24.0;
pub const COLUMN_GAP: f32 = 8.0;

#[derive(Debug, Clone)]
pub struct CellStyle {
    pub font: FontId,
    pub color: Color32,
    pub alignment: egui::Align,
}

#[derive(Debug, Clone, Copy)]
pub struct ColumnSpec {
    pub title: &'static str,
    pub default_width: f32,
    pub min_width: f32,
    pub flex: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnSort {
    pub column: usize,
    pub ascending: bool,
}

/// Seeds `stored` from the spec defaults; preserves user-adjusted widths.
pub fn ensure_widths(specs: &[ColumnSpec], stored: &mut Vec<f32>) {
    if stored.len() != specs.len() {
        *stored = specs.iter().map(|spec| spec.default_width).collect();
    }
}

/// Final column widths for `available` px. Fixed columns keep their stored
/// width; flex columns share what remains. Narrow containers scale all
/// columns down proportionally with a soft floor of half the minimum.
pub fn resolve_widths(specs: &[ColumnSpec], stored: &[f32], available: f32) -> Vec<f32> {
    let gaps = COLUMN_GAP * specs.len().saturating_sub(1) as f32;
    let fixed: f32 = specs
        .iter()
        .zip(stored)
        .filter(|(spec, _)| !spec.flex)
        .map(|(_, width)| *width)
        .sum();
    let flex_stored: f32 = specs
        .iter()
        .zip(stored)
        .filter(|(spec, _)| spec.flex)
        .map(|(_, width)| *width)
        .sum();
    let flex_min: f32 = specs
        .iter()
        .filter(|spec| spec.flex)
        .map(|spec| spec.min_width)
        .sum();
    let mut widths = stored.to_vec();
    if fixed + flex_min + gaps >= available {
        let total: f32 = widths.iter().sum();
        let scale = ((available - gaps) / total.max(1.0)).max(0.0);
        for (width, spec) in widths.iter_mut().zip(specs) {
            *width = (*width * scale).max(spec.min_width * 0.5);
        }
    } else if flex_stored > 0.0 {
        let extra = available - gaps - fixed - flex_stored;
        for (width, spec) in widths.iter_mut().zip(specs) {
            if spec.flex {
                *width += extra * (*width / flex_stored);
            }
        }
    }
    // Never let a narrow parent grow to fit the table. Soft minimums above
    // are useful for readability, but the parent width is the hard bound.
    let budget = (available - gaps).max(0.0);
    let total = widths.iter().sum::<f32>();
    if total > budget && total > f32::EPSILON {
        let scale = budget / total;
        for width in &mut widths {
            *width *= scale;
        }
    }
    widths
}

/// One geometry for the sticky header and virtualized body. Reserve the same
/// scrollbar gutter even when filtering briefly leaves fewer rows.
pub(crate) struct TableLayout<const N: usize> {
    pub widths: Vec<f32>,
    pub offsets: Vec<f32>,
    pub width: f32,
    pub alignments: [egui::Align; N],
}

impl<const N: usize> TableLayout<N> {
    pub fn show_header(
        ui: &mut egui::Ui,
        specs: &[ColumnSpec; N],
        stored: &mut Vec<f32>,
        alignments: [egui::Align; N],
    ) -> Self {
        ensure_widths(specs, stored);
        let available = body_width(ui);
        let widths = resolve_widths(specs, stored, available);
        let offsets = column_offsets(&widths);
        let width = widths.iter().sum::<f32>() + COLUMN_GAP * N.saturating_sub(1) as f32;
        aligned_header(ui, specs, stored, &widths, None, &alignments);
        Self {
            widths,
            offsets,
            width,
            alignments,
        }
    }

    /// Measure once per column, outside the virtualized row loop.
    pub fn address_column(&self, ui: &egui::Ui, column: usize, digits: usize) -> AddressColumn {
        AddressColumn::measured(ui, self.widths[column], digits)
    }

    pub fn paint(
        &self,
        painter: &egui::Painter,
        row: Rect,
        column: usize,
        text: &str,
        font: FontId,
        color: Color32,
    ) {
        paint_cell_aligned(
            painter,
            row,
            row.left() + self.offsets[column],
            self.widths[column],
            text,
            CellStyle {
                font,
                color,
                alignment: self.alignments[column],
            },
        );
    }
}

/// Prefer full-width hex, then omit padding, then preserve the low digits.
pub(crate) struct AddressColumn {
    capacity: usize,
    digits: usize,
}

impl AddressColumn {
    pub(crate) fn measured(ui: &egui::Ui, width: f32, digits: usize) -> Self {
        let advance = ui.fonts_mut(|fonts| fonts.glyph_width(&FontId::monospace(11.), '0'));
        Self {
            capacity: ((width - 6.) / advance.max(1.)).floor() as usize,
            digits,
        }
    }

    pub fn format(&self, address: u64) -> String {
        let digits = self.digits.min(self.capacity.saturating_sub(2));
        let hex = format!("0x{address:0digits$X}");
        if hex.len() <= self.capacity {
            return hex;
        }
        if self.capacity < 6 {
            let start = hex.len().saturating_sub(self.capacity.saturating_sub(1));
            return format!("…{}", &hex[start..]);
        }
        elide_middle(&hex, self.capacity)
    }
}

pub(crate) fn body_width(ui: &egui::Ui) -> f32 {
    (ui.available_width() - ui.spacing().scroll.allocated_width()).max(1.0)
}

/// Relative x offset of each column, columns separated by `COLUMN_GAP`.
pub fn column_offsets(widths: &[f32]) -> Vec<f32> {
    let mut offsets = Vec::with_capacity(widths.len());
    let mut x = 0.0;
    for width in widths {
        offsets.push(x);
        x += width + COLUMN_GAP;
    }
    offsets
}

/// Header row: click a column title to (toggle) sort, drag the grip between
/// columns to resize. Returns the clicked column index.
pub fn header(
    ui: &mut egui::Ui,
    specs: &[ColumnSpec],
    stored: &mut [f32],
    resolved: &[f32],
    sort: Option<ColumnSort>,
) -> Option<usize> {
    aligned_header(ui, specs, stored, resolved, sort, &[])
}

pub(crate) fn aligned_header(
    ui: &mut egui::Ui,
    specs: &[ColumnSpec],
    stored: &mut [f32],
    resolved: &[f32],
    sort: Option<ColumnSort>,
    alignments: &[egui::Align],
) -> Option<usize> {
    let colors = theme::colors(ui.ctx());
    let total = resolved.iter().sum::<f32>() + COLUMN_GAP * resolved.len().saturating_sub(1) as f32;
    let (rect, header_response) = ui.allocate_exact_size(
        egui::vec2(total.max(ui.available_width()), HEADER_HEIGHT),
        Sense::hover(),
    );
    // Derive all child interaction IDs from this header's auto-generated
    // response ID. A panel can contain several independent tables, so the
    // parent Ui ID alone is not specific enough and triggers duplicate IDs.
    let header_id = header_response.id;
    ui.painter().rect_filled(rect, 0.0, colors.surface_alt);
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(0.75_f32, colors.border),
    );
    let offsets = column_offsets(resolved);
    let mut clicked = None;
    for (index, spec) in specs.iter().enumerate() {
        let x = rect.left() + offsets[index];
        let cell = Rect::from_min_size(
            egui::pos2(x, rect.top()),
            egui::vec2(resolved[index], HEADER_HEIGHT),
        );
        let title = crate::ui::i18n::text(ui.ctx(), spec.title);
        let label = match sort {
            Some(sort) if sort.column == index => {
                format!("{} {}", title, if sort.ascending { "▲" } else { "▼" })
            }
            _ => title.to_owned(),
        };
        let response = ui.interact(
            cell,
            header_id.with(("tree_grid_header", index)),
            if sort.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        if response.clicked() {
            clicked = Some(index);
        }
        let color = if sort.is_some() && response.hovered() {
            colors.accent
        } else {
            colors.text_secondary
        };
        paint_cell_aligned(
            ui.painter(),
            rect,
            x,
            resolved[index],
            &label,
            CellStyle {
                font: FontId::proportional(12.0),
                color,
                alignment: alignments.get(index).copied().unwrap_or(egui::Align::Min),
            },
        );
        if !title.is_empty() {
            response.on_hover_text(title);
        }
        if index + 1 < specs.len() {
            let grip = Rect::from_center_size(
                egui::pos2(cell.right() + COLUMN_GAP / 2.0, rect.center().y),
                egui::vec2(6.0, HEADER_HEIGHT),
            );
            let grip_response = ui.interact(
                grip,
                header_id.with(("tree_grid_grip", index)),
                Sense::drag(),
            );
            if grip_response.hovered() || grip_response.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                ui.painter().line_segment(
                    [grip.center_top(), grip.center_bottom()],
                    Stroke::new(1.0_f32, colors.border_strong),
                );
            }
            if grip_response.dragged() {
                let delta = grip_response.drag_delta().x;
                stored[index] = (stored[index] + delta).clamp(spec.min_width, 640.0);
            }
        }
    }
    clicked
}

/// Allocates a full-width row rect and paints zebra / hover / selected
/// fills. The returned response covers the whole row, including column gaps
/// and any trailing empty space. Callers pass the desired width, typically
/// `table_width.max(ui.available_width())`.
pub fn begin_row(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    selected: bool,
    zebra: bool,
    colors: Colors,
) -> egui::Response {
    let (_, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    paint_row_response(ui, &response, selected, zebra, colors);
    response
}

/// Allocates a full-width row with an explicit interaction ID. Use this for
/// virtualized tables that move keyboard focus between rows rendered in
/// different frames.
pub fn begin_row_with_id(
    ui: &mut egui::Ui,
    id: egui::Id,
    width: f32,
    height: f32,
    selected: bool,
    zebra: bool,
    colors: Colors,
) -> egui::Response {
    let (_, rect) = ui.allocate_space(egui::vec2(width, height));
    let response = ui.interact(rect, id, Sense::click());
    paint_row_response(ui, &response, selected, zebra, colors);
    response
}

fn paint_row_response(
    ui: &egui::Ui,
    response: &egui::Response,
    selected: bool,
    zebra: bool,
    colors: Colors,
) {
    let rect = response.rect;
    let fill = if selected {
        colors.accent_soft
    } else if response.hovered() {
        colors.hover
    } else if zebra {
        colors.layer
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 0.0, fill);
    }
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, egui::vec2(2.0, rect.height())),
            0.0,
            colors.accent,
        );
    }
    if !selected && !response.hovered() {
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            Stroke::new(0.5, colors.border.gamma_multiply(0.65)),
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            3.0,
            Stroke::new(1.5_f32, colors.accent),
            egui::StrokeKind::Inside,
        );
    }
}

/// Paints clipped, vertically centered cell text. `x` is absolute.
pub fn paint_cell(
    painter: &egui::Painter,
    row: Rect,
    x: f32,
    width: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    paint_cell_aligned(
        painter,
        row,
        x,
        width,
        text,
        CellStyle {
            font,
            color,
            alignment: egui::Align::Min,
        },
    );
}

/// Paints clipped, vertically centered cell text with explicit horizontal
/// alignment. Numeric columns can align to the trailing edge while labels
/// remain leading-aligned.
pub fn paint_cell_aligned(
    painter: &egui::Painter,
    row: Rect,
    x: f32,
    width: f32,
    text: &str,
    style: CellStyle,
) {
    // Both families share a CJK fallback. Keep ASCII offsets monospaced
    // even when the rest of the cell contains a Chinese path.
    let cell = Rect::from_min_max(
        egui::pos2(x, row.top()),
        egui::pos2(x + width.max(0.0), row.bottom()),
    );
    let inner = cell.shrink2(egui::vec2(2.0, 0.0));
    if inner.width() <= 0.0 || !painter.clip_rect().intersects(inner) {
        return;
    }
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(style.font.clone(), style.color),
    );
    if style.font.family == egui::FontFamily::Proportional {
        job.sections[0].format.coords.push(b"wght", 500.);
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(inner.width());
    job.break_on_newline = false;
    let galley = painter.layout_job(job);
    let x = style
        .alignment
        .align_size_within_range(galley.size().x, inner.x_range())
        .min;
    let pos = egui::pos2(x, inner.center().y - galley.size().y * 0.5);
    painter
        .with_clip_rect(inner)
        .galley(pos, galley, style.color);
}

/// Small disclosure triangle for expandable tree rows.
pub fn paint_disclosure(painter: &egui::Painter, center: Pos2, open: bool, color: Color32) {
    let r = 4.0;
    let points = if open {
        vec![
            center + egui::vec2(-r, -r * 0.6),
            center + egui::vec2(r, -r * 0.6),
            center + egui::vec2(0.0, r),
        ]
    } else {
        vec![
            center + egui::vec2(-r * 0.6, -r),
            center + egui::vec2(-r * 0.6, r),
            center + egui::vec2(r, 0.0),
        ]
    };
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

/// Middle-elides `text` to at most `max_chars` characters.
pub fn elide_middle(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars || max_chars < 4 {
        return text.to_owned();
    }
    let head_len = (max_chars - 1) / 2;
    let tail_len = max_chars - 1 - head_len;
    let head: String = text.chars().take(head_len).collect();
    let tail: String = text.chars().skip(count - tail_len).collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPECS: [ColumnSpec; 3] = [
        ColumnSpec {
            title: "Name",
            default_width: 200.0,
            min_width: 140.0,
            flex: true,
        },
        ColumnSpec {
            title: "Value",
            default_width: 240.0,
            min_width: 120.0,
            flex: true,
        },
        ColumnSpec {
            title: "Offset",
            default_width: 150.0,
            min_width: 120.0,
            flex: false,
        },
    ];

    #[test]
    fn ensure_widths_seeds_defaults_once() {
        let mut stored = Vec::new();
        ensure_widths(&SPECS, &mut stored);
        assert_eq!(stored, vec![200.0, 240.0, 150.0]);
        stored[0] = 333.0;
        ensure_widths(&SPECS, &mut stored);
        assert_eq!(stored[0], 333.0, "user widths must survive");
    }

    #[test]
    fn resolve_distributes_extra_to_flex_columns() {
        let stored = vec![200.0, 240.0, 150.0];
        let widths = resolve_widths(&SPECS, &stored, 800.0);
        assert_eq!(widths[2], 150.0, "fixed column keeps stored width");
        let total: f32 = widths.iter().sum::<f32>() + COLUMN_GAP * 2.0;
        assert!(
            (total - 800.0).abs() < 0.5,
            "columns fill the available width"
        );
    }

    #[test]
    fn resolve_shrinks_proportionally_when_narrow() {
        let stored = vec![200.0, 240.0, 150.0];
        let widths = resolve_widths(&SPECS, &stored, 320.0);
        let total: f32 = widths.iter().sum::<f32>() + COLUMN_GAP * 2.0;
        assert!(total <= 320.0 + 0.5);
        assert!(widths[2] >= SPECS[2].min_width * 0.5);
    }

    #[test]
    fn resolve_never_overflows_an_extremely_narrow_parent() {
        let stored = vec![200.0, 240.0, 150.0];
        let widths = resolve_widths(&SPECS, &stored, 80.0);
        let total: f32 = widths.iter().sum::<f32>() + COLUMN_GAP * 2.0;
        assert!(total <= 80.0 + 0.5);
    }

    #[test]
    fn column_offsets_include_gaps() {
        assert_eq!(
            column_offsets(&[100.0, 50.0, 80.0]),
            vec![0.0, 108.0, 166.0]
        );
    }

    #[test]
    fn elide_middle_keeps_both_ends() {
        assert_eq!(elide_middle("short", 10), "short");
        let elided = elide_middle("a-very-long-field-value-that-overflows", 12);
        assert!(elided.chars().count() <= 12);
        assert!(elided.starts_with("a-ver"));
        assert!(elided.ends_with("flows"));
        assert!(elided.contains('…'));
    }

    #[test]
    fn chinese_paths_keep_the_same_monospace_offset_as_latin_paths() {
        let ctx = egui::Context::default();
        crate::ui::theme::configure(&ctx);
        let output = ctx.run_ui(Default::default(), |ui| {
            for text in ["0x40 示例.exe", "0x40 sample.exe"] {
                let (row, _) = ui.allocate_exact_size(egui::vec2(240., 28.), Sense::hover());
                paint_cell(
                    ui.painter(),
                    row,
                    row.left(),
                    240.,
                    text,
                    FontId::monospace(13.),
                    Color32::WHITE,
                );
            }
        });
        let offsets: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::epaint::Shape::Text(t) if t.galley.text().starts_with("0x40 ") => {
                    let glyphs = &t.galley.rows[0].glyphs;
                    Some(
                        glyphs
                            .iter()
                            .take(5)
                            .map(|g| (g.pos.x, g.advance_width))
                            .collect::<Vec<_>>(),
                    )
                }
                _ => None,
            })
            .collect();
        assert_eq!(offsets.len(), 2);
        assert_eq!(offsets[0].len(), 5);
        assert_eq!(offsets[0], offsets[1]);
        output.drop_without_applying_deltas();
    }

    #[test]
    fn narrow_addresses_keep_the_distinguishing_low_digits() {
        let cell = |capacity| AddressColumn {
            capacity,
            digits: 16,
        };
        assert_eq!(cell(18).format(0x123), "0x0000000000000123");
        assert_eq!(cell(7).format(0x123), "0x00123");
        assert_eq!(cell(9).format(0x123456789abcdef), "0x12…CDEF");
        assert_eq!(cell(4).format(0x123456), "…456");
    }

    #[test]
    fn header_and_body_share_text_anchors_even_after_shrinking() {
        use egui::Align::{Center, Max, Min};
        for width in [355., 920.] {
            let context = egui::Context::default();
            crate::ui::theme::configure(&context);
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 200.))),
                    ..Default::default()
                },
                |ui| {
                    let table =
                        TableLayout::show_header(ui, &SPECS, &mut vec![], [Min, Center, Max]);
                    let (row, _) =
                        ui.allocate_exact_size(egui::vec2(table.width, 28.), Sense::hover());
                    for (index, text) in ["sample", "x64", "4100"].into_iter().enumerate() {
                        table.paint(
                            ui.painter(),
                            row,
                            index,
                            text,
                            FontId::monospace(13.),
                            Color32::WHITE,
                        );
                    }
                },
            );
            let rect = |name: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Text(t) if t.galley.text() == name => {
                            Some(Rect::from_min_size(t.pos, t.galley.size()))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("missing {name}"))
            };
            assert!((rect("Name").left() - rect("sample").left()).abs() <= 1.);
            assert!((rect("Value").center().x - rect("x64").center().x).abs() <= 1.);
            assert!((rect("Offset").right() - rect("4100").right()).abs() <= 1.);
            output.drop_without_applying_deltas();
        }
    }

    #[test]
    fn begin_row_allocates_the_full_requested_width() {
        egui::__run_test_ui(|ui| {
            let response = begin_row(
                ui,
                480.0,
                26.0,
                false,
                false,
                crate::ui::theme::Colors::light(),
            );
            assert_eq!(response.rect.width(), 480.0);
            assert_eq!(response.rect.height(), 26.0);
        });
    }
}
