use eframe::egui;

#[derive(Debug, Clone, Copy)]
pub(crate) struct HexLayout {
    pub(crate) char_width: f32,
    pub(crate) row_height: f32,
    pub(crate) header_height: f32,
    pub(crate) address_x: f32,
    pub(crate) hex_x: f32,
    pub(crate) hex_stride: f32,
    pub(crate) ascii_x: f32,
    pub(crate) ascii_stride: f32,
    pub(crate) width: f32,
    pub(crate) bytes_per_row: u64,
}

pub(crate) struct HexVisibleData<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) available: &'a [bool],
}

impl HexLayout {
    pub(crate) fn new(
        char_width: f32,
        text_height: f32,
        bytes_per_row: u64,
        available_width: f32,
    ) -> Self {
        let char_width = char_width.max(7.0);
        let row_height = (text_height + 6.0).max(22.0);
        let header_height = row_height + 3.0;
        let address_x = char_width;
        let hex_x = address_x + char_width * 18.0;
        let minimum_width = Self::minimum_width(char_width, bytes_per_row);
        let extra = (available_width - minimum_width).max(0.0);
        let hex_stride = char_width * 3.0 + extra * 0.8 / bytes_per_row as f32;
        let ascii_stride = char_width + extra * 0.2 / bytes_per_row as f32;
        let ascii_x = hex_x + hex_stride * bytes_per_row as f32 + char_width * 2.0;
        let width = ascii_x + ascii_stride * bytes_per_row as f32 + char_width;
        Self {
            char_width,
            row_height,
            header_height,
            address_x,
            hex_x,
            hex_stride,
            ascii_x,
            ascii_stride,
            width,
            bytes_per_row,
        }
    }

    pub(crate) fn minimum_width(char_width: f32, bytes_per_row: u64) -> f32 {
        char_width.max(7.0) * (22.0 + 4.0 * bytes_per_row as f32)
    }

    pub(crate) fn hex_byte_x(self, column: usize) -> f32 {
        self.hex_x + column as f32 * self.hex_stride
    }

    pub(crate) fn hex_glyph_x(self, column: usize) -> f32 {
        self.hex_byte_x(column) + (self.hex_stride - self.char_width * 2.0) * 0.5
    }

    pub(crate) fn ascii_byte_x(self, column: usize) -> f32 {
        self.ascii_x + column as f32 * self.ascii_stride
    }

    pub(crate) fn ascii_glyph_x(self, column: usize) -> f32 {
        self.ascii_byte_x(column) + (self.ascii_stride - self.char_width) * 0.5
    }
}

/// Fixed row-width gears for Ctrl+wheel zooming.
const ROW_WIDTH_GEARS: [u64; 6] = [8, 16, 24, 32, 48, 64];

/// Steps to the next row-width gear. `up` narrows the row (bigger bytes).
pub(crate) fn step_row_width(current: u64, up: bool) -> u64 {
    if up {
        ROW_WIDTH_GEARS
            .iter()
            .rev()
            .copied()
            .find(|gear| *gear < current)
            .unwrap_or(ROW_WIDTH_GEARS[0])
    } else {
        ROW_WIDTH_GEARS
            .iter()
            .copied()
            .find(|gear| *gear > current)
            .unwrap_or(ROW_WIDTH_GEARS[ROW_WIDTH_GEARS.len() - 1])
    }
}

pub(crate) fn bytes_per_row_for_width(char_width: f32, available_width: f32) -> u64 {
    if HexLayout::minimum_width(char_width, 32) <= available_width {
        32
    } else if HexLayout::minimum_width(char_width, 16) <= available_width {
        16
    } else {
        8
    }
}

pub(crate) fn canvas_byte_at_point(
    pointer: egui::Pos2,
    rect: egui::Rect,
    layout: HexLayout,
    first_row: u64,
    visible_rows: u64,
    document_len: u64,
) -> Option<u64> {
    if document_len == 0
        || pointer.y < rect.top() + layout.header_height
        || pointer.y >= rect.bottom()
    {
        return None;
    }
    let visible_row = ((pointer.y - rect.top() - layout.header_height) / layout.row_height)
        .floor()
        .clamp(0.0, visible_rows.saturating_sub(1) as f32) as u64;
    let local_x = pointer.x - rect.left();
    let column = if (layout.hex_x..layout.hex_x + layout.hex_stride * layout.bytes_per_row as f32)
        .contains(&local_x)
    {
        ((local_x - layout.hex_x) / layout.hex_stride).floor() as u64
    } else if (layout.ascii_x..layout.ascii_x + layout.ascii_stride * layout.bytes_per_row as f32)
        .contains(&local_x)
    {
        ((local_x - layout.ascii_x) / layout.ascii_stride).floor() as u64
    } else {
        return None;
    };
    let offset = (first_row + visible_row) * layout.bytes_per_row + column;
    if offset < document_len {
        Some(offset)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_width_gears_step_monotonically() {
        assert_eq!(step_row_width(16, false), 24);
        assert_eq!(step_row_width(16, true), 8);
        assert_eq!(step_row_width(8, true), 8);
        assert_eq!(step_row_width(64, false), 64);
        assert_eq!(step_row_width(20, false), 24);
        assert_eq!(step_row_width(20, true), 16);
    }

    #[test]
    fn hit_testing_separates_hex_ascii_and_gaps() {
        let width = HexLayout::minimum_width(8.0, 16);
        let layout = HexLayout::new(8.0, 16.0, 16, width);
        let rect = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(layout.width, layout.header_height + layout.row_height * 3.0),
        );
        let y = layout.header_height + layout.row_height * 1.5;
        assert_eq!(
            canvas_byte_at_point(
                egui::pos2(layout.hex_byte_x(3) + 2.0, y),
                rect,
                layout,
                10,
                3,
                300,
            ),
            Some(179)
        );
        assert_eq!(
            canvas_byte_at_point(
                egui::pos2(layout.ascii_byte_x(7) + 2.0, y),
                rect,
                layout,
                10,
                3,
                300,
            ),
            Some(183)
        );
        assert_eq!(
            canvas_byte_at_point(egui::pos2(layout.hex_x - 4.0, y), rect, layout, 10, 3, 300,),
            None
        );
    }

    #[test]
    fn hit_testing_moves_across_visible_rows() {
        let width = HexLayout::minimum_width(8.0, 16);
        let layout = HexLayout::new(8.0, 16.0, 16, width);
        let rect = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(layout.width, layout.header_height + layout.row_height * 4.0),
        );
        let x = layout.hex_byte_x(5) + 2.0;
        let first = canvas_byte_at_point(
            egui::pos2(x, layout.header_height + 2.0),
            rect,
            layout,
            20,
            4,
            1000,
        );
        let fourth = canvas_byte_at_point(
            egui::pos2(x, layout.header_height + layout.row_height * 3.0 + 2.0),
            rect,
            layout,
            20,
            4,
            1000,
        );
        assert_eq!(first, Some(325));
        assert_eq!(fourth, Some(373));
    }

    #[test]
    fn row_width_uses_eight_sixteen_or_thirty_two() {
        let threshold_16 = HexLayout::minimum_width(8.0, 16);
        let threshold_32 = HexLayout::minimum_width(8.0, 32);
        assert_eq!(bytes_per_row_for_width(8.0, threshold_16 - 0.1), 8);
        assert_eq!(bytes_per_row_for_width(8.0, threshold_16), 16);
        assert_eq!(bytes_per_row_for_width(8.0, threshold_32 - 0.1), 16);
        assert_eq!(bytes_per_row_for_width(8.0, threshold_32), 32);
        assert_eq!(bytes_per_row_for_width(8.0, threshold_32 + 500.0), 32);
        assert_eq!(bytes_per_row_for_width(8.0, 1.0), 8);
    }

    #[test]
    fn layout_distributes_extra_width_across_hex_and_ascii_columns() {
        let minimum = HexLayout::minimum_width(8.0, 16);
        let compact = HexLayout::new(8.0, 16.0, 16, minimum);
        let expanded = HexLayout::new(8.0, 16.0, 16, minimum + 320.0);

        assert!((compact.width - minimum).abs() < 0.01);
        assert!((expanded.width - (minimum + 320.0)).abs() < 0.01);
        assert!(expanded.hex_stride > compact.hex_stride);
        assert!(expanded.ascii_stride > compact.ascii_stride);
        assert!(
            expanded.hex_stride - compact.hex_stride > expanded.ascii_stride - compact.ascii_stride
        );
        assert!(expanded.hex_glyph_x(0) > expanded.hex_byte_x(0));
        assert!(expanded.ascii_glyph_x(0) > expanded.ascii_byte_x(0));
        assert!(
            (expanded.hex_glyph_x(0)
                - expanded.hex_byte_x(0)
                - (expanded.hex_stride - expanded.char_width * 2.0) * 0.5)
                .abs()
                < 0.01
        );

        let rect = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(expanded.width, expanded.header_height + expanded.row_height),
        );
        let y = expanded.header_height + expanded.row_height * 0.5;
        assert_eq!(
            canvas_byte_at_point(
                egui::pos2(expanded.ascii_byte_x(15) + 1.0, y),
                rect,
                expanded,
                0,
                1,
                16,
            ),
            Some(15)
        );
    }
}
