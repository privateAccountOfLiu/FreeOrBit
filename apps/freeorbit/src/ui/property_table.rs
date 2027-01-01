use eframe::egui;

use super::{controls as widgets, theme};

/// Property sections already sit in a scrolling panel, so they use the
/// full content width. The value header and short values share a right edge.
pub(crate) fn property_header(
    ui: &mut egui::Ui,
    specs: &[widgets::tree_grid::ColumnSpec; 2],
    stored: &mut Vec<f32>,
) -> Vec<f32> {
    widgets::tree_grid::ensure_widths(specs, stored);
    let widths = widgets::tree_grid::resolve_widths(specs, stored, ui.available_width());
    widgets::tree_grid::aligned_header(
        ui,
        specs,
        stored,
        &widths,
        None,
        &[egui::Align::Min, egui::Align::Max],
    );
    widths
}

pub(crate) fn inspector_table_row(
    ui: &mut egui::Ui,
    widths: &[f32],
    row_index: usize,
    label: &str,
    value: &str,
    clickable: bool,
) -> egui::Response {
    let colors = theme::colors(ui.ctx());
    let table_width = widths.iter().sum::<f32>()
        + widgets::tree_grid::COLUMN_GAP * widths.len().saturating_sub(1) as f32;
    // Both columns participate in row measurement. Character-count estimates
    // miss fallback glyph widths and can clip a wrapped label or the last line.
    let cells: Vec<_> = widths
        .iter()
        .zip([(label, colors.text_secondary), (value, colors.text)])
        .map(|(width, (text, color))| (layout_cell(ui, text, *width, color), *width, color))
        .collect();
    let single_line = cells.iter().all(|(galley, _, _)| galley.rows.len() <= 1);
    let row_height = cells
        .iter()
        .map(|(galley, _, _)| galley.size().y + 8.0)
        .fold(widgets::tree_grid::ROW_HEIGHT, f32::max);
    let response = widgets::tree_grid::begin_row(
        ui,
        table_width,
        row_height,
        false,
        row_index % 2 == 1,
        colors,
    );
    if response.secondary_clicked() {
        ui.ctx().copy_text(value.to_owned());
    }
    let mut x = response.rect.left();
    for (index, (galley, width, color)) in cells.into_iter().enumerate() {
        let cell = egui::Rect::from_min_size(
            egui::pos2(x, response.rect.top()),
            egui::vec2(width, response.rect.height()),
        );
        // Top alignment keeps a short label next to the first value line, even
        // for long diagnostics and hashes. Painting cannot expand the parent.
        let right_align = index == 1 && galley.rows.len() == 1;
        let text_x = if right_align {
            (cell.right() - 2. - galley.size().x).max(cell.left() + 2.)
        } else {
            cell.left() + 2.
        };
        let text_y = if single_line {
            cell.center().y - galley.size().y * 0.5
        } else {
            cell.top() + 4.
        };
        let position = egui::pos2(text_x, text_y);
        ui.painter()
            .with_clip_rect(cell)
            .galley(position, galley, color);
        x += width + widgets::tree_grid::COLUMN_GAP;
    }
    ui.painter().hline(
        response.rect.x_range(),
        response.rect.bottom(),
        egui::Stroke::new(0.6, colors.border),
    );
    if clickable && response.hovered() {
        ui.painter().rect_stroke(
            response.rect,
            0.0,
            egui::Stroke::new(1.0, colors.border),
            egui::StrokeKind::Inside,
        );
    }
    response
}

fn layout_cell(
    ui: &mut egui::Ui,
    text: &str,
    width: f32,
    color: egui::Color32,
) -> std::sync::Arc<egui::Galley> {
    ui.fonts_mut(|fonts| {
        fonts.layout(
            text.to_owned(),
            egui::FontId::monospace(12.0),
            color,
            (width - 4.0).max(1.0),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_fonts(add_contents: impl FnMut(&mut egui::Ui)) {
        // egui::__run_test_ui intentionally installs empty fonts; geometry
        // regressions need the real font metrics used by the application.
        egui::Context::default()
            .run_ui(Default::default(), add_contents)
            .drop_without_applying_deltas();
    }

    #[test]
    fn checksum_digest_wraps_without_whitespace() {
        with_fonts(|ui| {
            let digest = "0123456789abcdef".repeat(4);
            let galley = layout_cell(ui, &digest, 136.0, egui::Color32::WHITE);
            assert!(galley.rows.len() > 1);
            assert_eq!(galley.job.text, digest);
            assert!(!galley.elided);
            assert!(galley.size().x <= 132.5);
        });
    }

    #[test]
    fn wrapping_prefers_words_and_preserves_explicit_newlines() {
        with_fonts(|ui| {
            let text = "Little endian\n64-bit";
            let galley = layout_cell(ui, text, 70.0, egui::Color32::WHITE);
            assert_eq!(galley.rows.len(), 3);
            assert_eq!(galley.job.text, text);
            assert!(!galley.elided);
        });
    }

    #[test]
    fn long_labels_determine_row_height_too() {
        with_fonts(|ui| {
            let label = "Addressing and source generation";
            let expected = layout_cell(ui, label, 48.0, egui::Color32::WHITE);
            let row = inspector_table_row(ui, &[48.0, 136.0], 0, label, "64-bit", false);
            assert_eq!(row.rect.width(), 192.0);
            assert_eq!(row.rect.height(), expected.size().y + 8.0);
            assert!(expected.rows.len() > 1);
        });
    }

    #[test]
    fn empty_and_single_column_rows_are_safe() {
        with_fonts(|ui| {
            assert_eq!(
                inspector_table_row(ui, &[], 0, "", "", false).rect.width(),
                0.0
            );
            let row = inspector_table_row(ui, &[60.0], 1, "Byte order", "unused", false);
            assert_eq!(row.rect.width(), 60.0);
            assert!(row.rect.height() > widgets::tree_grid::ROW_HEIGHT);
        });
    }

    #[test]
    fn bilingual_fallback_glyphs_fit_both_measured_cells_without_expanding_the_panel() {
        let context = egui::Context::default();
        theme::configure(&context);
        for width in [96.0, 140.0, 220.0] {
            for (label, value) in [
                ("Addressing and byte order", "Little endian\n64-bit"),
                ("寻址方式与字节顺序", "小端字节序\n64 位地址"),
            ] {
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(640.0, 1600.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        ui.set_width(width);
                        inspector_table_row(
                            ui,
                            &[(width - 8.0) * 0.45, (width - 8.0) * 0.55],
                            0,
                            label,
                            value,
                            false,
                        );
                        assert!(ui.min_rect().width() <= width + 0.01);
                    },
                );
                let texts: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::epaint::Shape::Text(text) => Some((shape.clip_rect, text)),
                        _ => None,
                    })
                    .collect();
                for original in [label, value] {
                    let (clip, text) = texts
                        .iter()
                        .find(|(_, text)| text.galley.text() == original)
                        .expect("cell paints the complete original text");
                    let bounds = egui::Rect::from_min_size(text.pos, text.galley.size());
                    assert!(
                        clip.expand(0.6).contains_rect(bounds),
                        "{original}: {bounds:?} outside {clip:?}"
                    );
                    assert!(!text.galley.elided);
                }
                output.drop_without_applying_deltas();
            }
        }
    }

    #[test]
    fn right_click_copies_original_value_without_visual_wrap_breaks() {
        let context = egui::Context::default();
        let value = "0123456789abcdef".repeat(4);
        let mut position = egui::Pos2::ZERO;
        for pressed in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput::default();
            if let Some(pressed) = pressed {
                input.events.push(egui::Event::PointerMoved(position));
                input.events.push(egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let output = context.run_ui(input, |ui| {
                position = inspector_table_row(ui, &[48.0, 100.0], 0, "SHA256", &value, true)
                    .rect
                    .center();
            });
            if pressed == Some(false) {
                assert!(output.platform_output.commands.iter().any(|command| {
                    matches!(command, egui::OutputCommand::CopyText(text) if text == &value)
                }));
            }
            output.drop_without_applying_deltas();
        }
    }
}
