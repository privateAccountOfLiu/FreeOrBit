use eframe::egui::{self, Align2, FontId, Sense, Stroke};
use freeorbit_core::OrfScalarType;

use crate::ui::{i18n::Language, theme};

pub(crate) fn orf_scalar_type_name(kind: OrfScalarType) -> &'static str {
    match kind {
        OrfScalarType::I8 => "i8",
        OrfScalarType::U8 => "u8",
        OrfScalarType::I16Le => "i16le",
        OrfScalarType::U16Le => "u16le",
        OrfScalarType::I32Le => "i32le",
        OrfScalarType::U32Le => "u32le",
        OrfScalarType::I64Le => "i64le",
        OrfScalarType::U64Le => "u64le",
        OrfScalarType::F32Le => "f32le",
        OrfScalarType::F64Le => "f64le",
    }
}

pub(crate) fn parse_optional_float(text: &str) -> Option<f64> {
    text.trim().parse().ok()
}

pub(crate) fn parse_number_token(text: &str, is_float: bool) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if is_float || text.contains('.') || text.contains(['e', 'E']) {
        return text.parse().ok();
    }
    let (negative, unsigned) = text
        .strip_prefix('-')
        .map_or((false, text), |rest| (true, rest));
    let unsigned = unsigned.strip_prefix('+').unwrap_or(unsigned);
    let (radix, digits) = if let Some(digits) = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
    {
        (16, digits)
    } else if let Some(digits) = unsigned
        .strip_prefix("0o")
        .or_else(|| unsigned.strip_prefix("0O"))
    {
        (8, digits)
    } else if let Some(digits) = unsigned
        .strip_prefix("0b")
        .or_else(|| unsigned.strip_prefix("0B"))
    {
        (2, digits)
    } else {
        (10, unsigned)
    };
    let value = u128::from_str_radix(digits, radix).ok()? as f64;
    Some(if negative { -value } else { value })
}

pub(crate) fn parse_exclude_ranges(text: &str, is_float: bool) -> Vec<(f64, f64)> {
    let normalized = text.replace([',', ';'], "\n");
    normalized
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let pair = ["..", "~", "\u{2014}", "\u{2013}"]
                .into_iter()
                .find_map(|separator| line.split_once(separator))
                .or_else(|| {
                    let parts = line.split_whitespace().collect::<Vec<_>>();
                    if parts.len() == 2 {
                        Some((parts[0], parts[1]))
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    let index = line.rfind('-')?;
                    (index > 0).then_some((&line[..index], &line[index + 1..]))
                })?;
            let mut low = parse_number_token(pair.0, is_float)?;
            let mut high = parse_number_token(pair.1, is_float)?;
            if low > high {
                std::mem::swap(&mut low, &mut high);
            }
            Some((low, high))
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OffsetBin {
    low: u64,
    high: u64,
    count: usize,
}

pub(crate) fn build_offset_bins(offsets: &[u64]) -> Vec<OffsetBin> {
    let Some((&low, &last)) = offsets.iter().min().zip(offsets.iter().max()) else {
        return Vec::new();
    };
    let span = last - low + 1;
    let count = offsets.len();
    let bins = (count as f64).sqrt().floor().max(1.0) as u64;
    let bins = bins.min(32).min(span.max(1));
    let mut counts = vec![0_usize; bins as usize];
    for &offset in offsets {
        let index = (((offset - low) as u128 * bins as u128) / span as u128).min((bins - 1) as u128)
            as usize;
        counts[index] += 1;
    }
    (0..bins)
        .map(|index| OffsetBin {
            low: low + index * span / bins,
            high: if index == bins - 1 {
                last + 1
            } else {
                low + (index + 1) * span / bins
            },
            count: counts[index as usize],
        })
        .collect()
}

pub(crate) fn orf_offset_chart(ui: &mut egui::Ui, bins: &[OffsetBin], language: Language) {
    let colors = theme::colors(ui.ctx());
    if bins.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(match language {
                Language::English => "Run a scan to show the distribution",
                Language::SimplifiedChinese => "\u{8FD0}\u{884C}\u{626B}\u{63CF}\u{540E}\u{663E}\u{793A}\u{504F}\u{79FB}\u{5206}\u{5E03}",
            });
        });
        return;
    }
    const MIN_CHART_HEIGHT: f32 = 68.0;
    const RIGHT_PADDING: f32 = 12.0;

    let available_height = ui.available_height().max(0.0);
    if available_height < MIN_CHART_HEIGHT {
        ui.centered_and_justified(|ui| {
            ui.label(match language {
                Language::English => "More vertical space is needed to show the distribution",
                Language::SimplifiedChinese => "\u{9700}\u{8981}\u{66F4}\u{591A}\u{5782}\u{76F4}\u{7A7A}\u{95F4}\u{624D}\u{80FD}\u{663E}\u{793A}\u{504F}\u{79FB}\u{5206}\u{5E03}",
            });
        });
        return;
    }

    let compact = available_height < 140.0;
    let left_padding = if compact { 34.0 } else { 44.0 };
    let top_padding = if compact { 8.0 } else { 14.0 };
    let bottom_padding = if compact { 24.0 } else { 32.0 };

    let chart_width = ui.available_width().max(left_padding + RIGHT_PADDING + 1.0);
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(chart_width, available_height), Sense::hover());
    let painter = ui
        .painter_at(rect)
        .with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.rect_filled(rect, 2.0, colors.canvas());
    let plot = egui::Rect::from_min_max(
        egui::pos2(rect.left() + left_padding, rect.top() + top_padding),
        egui::pos2(rect.right() - RIGHT_PADDING, rect.bottom() - bottom_padding),
    );
    let maximum = bins.iter().map(|bin| bin.count).max().unwrap_or(1).max(1) as f32;
    let axis_color = colors.text_secondary;
    let grid_color = colors.border;
    let tick_font = FontId::proportional(10.0);

    let tick_count = if compact { 2 } else { 4 };
    for tick in 0..=tick_count {
        let fraction = tick as f32 / tick_count as f32;
        let y = plot.bottom() - plot.height() * fraction;
        painter.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            Stroke::new(if tick == 0 { 1.0_f32 } else { 0.75_f32 }, grid_color),
        );
        painter.text(
            egui::pos2(plot.left() - 7.0, y),
            Align2::RIGHT_CENTER,
            format!("{:.0}", maximum * fraction),
            tick_font.clone(),
            axis_color,
        );
    }
    painter.line_segment(
        [plot.left_bottom(), plot.left_top()],
        Stroke::new(1.0_f32, axis_color),
    );
    painter.line_segment(
        [plot.left_bottom(), plot.right_bottom()],
        Stroke::new(1.0_f32, axis_color),
    );

    let cell_width = plot.width() / bins.len() as f32;
    let mut points = Vec::with_capacity(bins.len());
    for (index, bin) in bins.iter().enumerate() {
        let center = plot.left() + (index as f32 + 0.5) * cell_width;
        let height = plot.height() * bin.count as f32 / maximum;
        let bar = egui::Rect::from_min_max(
            egui::pos2(center - cell_width * 0.34, plot.bottom() - height),
            egui::pos2(center + cell_width * 0.34, plot.bottom()),
        );
        if height > 1.0 {
            painter.rect_filled(bar, 1.0, colors.action_fill().gamma_multiply(0.78));
        }
        points.push(egui::pos2(center, plot.bottom() - height));

        let visible_labels = (plot.width() / 52.0).floor().max(1.0) as usize;
        let label_stride = bins.len().div_ceil(visible_labels).max(1);
        let is_last = index + 1 == bins.len();
        let too_close_to_last = !is_last && bins.len() - 1 - index < label_stride;
        if (index % label_stride == 0 && !too_close_to_last) || is_last {
            painter.text(
                egui::pos2(center, plot.bottom() + 8.0),
                Align2::CENTER_TOP,
                format!("{:X}", bin.low),
                tick_font.clone(),
                axis_color,
            );
        }
    }
    if points.len() > 1 {
        painter.line(points.clone(), Stroke::new(2.0_f32, colors.success));
    }
    for point in points {
        painter.circle_filled(point, 2.5, colors.success);
    }
    if let Some(pointer) = response.hover_pos()
        && plot.contains(pointer)
    {
        let index = ((pointer.x - plot.left()) / cell_width).floor() as usize;
        if let Some(bin) = bins.get(index) {
            response.on_hover_text(format!(
                "[0x{:X}, 0x{:X}) {} {}",
                bin.low,
                bin.high,
                match language {
                    Language::English => "\u{B7} Frequency",
                    Language::SimplifiedChinese => "\u{B7} \u{9891}\u{6B21}",
                },
                bin.count
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{OffsetBin, build_offset_bins, parse_exclude_ranges};

    #[test]
    fn offset_binning_uses_sqrt_cap_span_and_half_open_intervals() {
        assert!(build_offset_bins(&[]).is_empty());
        assert_eq!(
            build_offset_bins(&[7, 7, 7]),
            vec![OffsetBin {
                low: 7,
                high: 8,
                count: 3,
            }]
        );
        assert_eq!(
            build_offset_bins(&[10, 11, 14, 19]),
            vec![
                OffsetBin {
                    low: 10,
                    high: 15,
                    count: 3,
                },
                OffsetBin {
                    low: 15,
                    high: 20,
                    count: 1,
                },
            ]
        );
        assert_eq!(build_offset_bins(&(0..2_000).collect::<Vec<_>>()).len(), 32);
    }

    #[test]
    fn exclusion_parser_matches_original_delimiters_and_numbers() {
        let ranges = parse_exclude_ranges(
            "10..5, -5-10; 0x10 0x20\n1e2~2e2\n0b10\u{2014}0o10\ninvalid",
            false,
        );
        assert_eq!(
            ranges,
            vec![
                (5.0, 10.0),
                (-5.0, 10.0),
                (16.0, 32.0),
                (100.0, 200.0),
                (2.0, 8.0),
            ]
        );
        assert_eq!(
            parse_exclude_ranges("-2.5\u{2013}-1.25", true),
            vec![(-2.5, -1.25)]
        );
    }
}
