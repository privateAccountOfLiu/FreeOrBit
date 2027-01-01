use eframe::egui::{self, Sense, Stroke, Vec2};

/// Row-window state the scrollbar renders and edits.
pub struct ScrollbarModel {
    pub current: u64,
    pub max_first: u64,
    pub visible_rows: u64,
    pub total_rows: u64,
    pub bytes_per_row: u64,
}

pub fn scrollbar(
    ui: &mut egui::Ui,
    model: ScrollbarModel,
    height: f32,
    accessible_label: &str,
) -> Option<u64> {
    let ScrollbarModel {
        current,
        max_first,
        visible_rows,
        total_rows,
        bytes_per_row,
    } = model;
    let height = if height.is_finite() {
        height.max(0.0)
    } else {
        0.0
    };
    let colors = crate::ui::theme::colors(ui.ctx());
    let current = current.min(max_first);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(14.0, height), Sense::click_and_drag());
    response.widget_info(|| {
        egui::WidgetInfo::slider(ui.is_enabled(), current as f64, accessible_label)
    });
    let painter = ui.painter_at(rect);
    if max_first == 0 || height <= 0.0 {
        return None;
    }
    // Keep a generous hit target, but avoid an outlined trough competing
    // with the editor's byte columns.
    painter.rect_filled(rect, 7.0, colors.surface_alt);
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(1.0),
            6.0,
            Stroke::new(1.5_f32, ui.visuals().selection.stroke.color),
            egui::StrokeKind::Inside,
        );
    }
    let thumb_height = scrollbar_thumb_height(height, visible_rows, total_rows);
    let travel = (height - thumb_height).max(0.0);
    let thumb_top = rect.top() + (f64::from(travel) * current as f64 / max_first as f64) as f32;
    let thumb = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 2.0, thumb_top),
        egui::vec2(rect.width() - 4.0, thumb_height),
    );
    painter.rect_filled(
        thumb,
        5.0,
        if response.dragged() || response.hovered() || response.has_focus() {
            colors.accent
        } else {
            colors.text_secondary
        },
    );
    let anchor_id = response.id.with("grab_offset");
    // Capture at press time (before drag threshold) so grabbing either end
    // of a long thumb does not jump to its center.
    if response.is_pointer_button_down_on()
        && ui.input(|input| input.pointer.any_pressed())
        && let Some(pointer) = response.interact_pointer_pos()
    {
        response.request_focus();
        let anchor = if thumb.contains(pointer) {
            pointer.y - thumb.top()
        } else {
            thumb_height / 2.0
        };
        ui.ctx()
            .data_mut(|data| data.insert_temp(anchor_id, anchor));
    }
    if response.drag_stopped() {
        ui.ctx().data_mut(|data| data.remove::<f32>(anchor_id));
    }
    if response.has_focus()
        && let Some(key) = ui.input_mut(|input| {
            [
                egui::Key::Home,
                egui::Key::End,
                egui::Key::PageUp,
                egui::Key::PageDown,
                egui::Key::ArrowUp,
                egui::Key::ArrowLeft,
                egui::Key::ArrowDown,
                egui::Key::ArrowRight,
            ]
            .into_iter()
            .find(|key| input.consume_key(egui::Modifiers::NONE, *key))
        })
    {
        return Some(scrollbar_keyboard_target(
            current,
            max_first,
            visible_rows,
            key,
        ));
    }
    if response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let anchor = ui
                .ctx()
                .data(|data| data.get_temp::<f32>(anchor_id))
                .unwrap_or(thumb_height / 2.0);
            let row =
                scrollbar_drag_target(pointer.y - rect.top(), anchor, travel, current, max_first);
            // Live target-offset preview while dragging.
            ui.ctx().debug_painter().text(
                egui::pos2(rect.left() - 8.0, pointer.y),
                egui::Align2::RIGHT_CENTER,
                format!("0x{:X}", row.saturating_mul(bytes_per_row)),
                egui::FontId::monospace(12.0),
                ui.visuals().strong_text_color(),
            );
            return Some(row);
        }
    } else if response.clicked()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        if pointer.y < thumb.top() {
            return Some(current.saturating_sub(visible_rows));
        }
        if pointer.y > thumb.bottom() {
            return Some(current.saturating_add(visible_rows).min(max_first));
        }
    }
    None
}

fn scrollbar_drag_target(
    pointer: f32,
    anchor: f32,
    travel: f32,
    current: u64,
    max_first: u64,
) -> u64 {
    if travel <= 0.0 || !travel.is_finite() {
        return current.min(max_first);
    }
    let ratio = ((f64::from(pointer) - f64::from(anchor)) / f64::from(travel)).clamp(0.0, 1.0);
    (ratio * max_first as f64).round() as u64
}

fn scrollbar_thumb_height(height: f32, visible_rows: u64, total_rows: u64) -> f32 {
    let height = if height.is_finite() {
        height.max(0.0)
    } else {
        0.0
    };
    if height == 0.0 {
        return 0.0;
    }
    let visible_fraction = visible_rows.min(total_rows) as f32 / total_rows.max(1) as f32;
    let minimum = 28.0_f32.min(height);
    (height * visible_fraction).clamp(minimum, height)
}

fn scrollbar_keyboard_target(
    current: u64,
    max_first: u64,
    visible_rows: u64,
    key: egui::Key,
) -> u64 {
    match key {
        egui::Key::Home => 0,
        egui::Key::End => max_first,
        egui::Key::PageUp => current.saturating_sub(visible_rows),
        egui::Key::PageDown => current.saturating_add(visible_rows).min(max_first),
        egui::Key::ArrowUp | egui::Key::ArrowLeft => current.saturating_sub(1),
        egui::Key::ArrowDown | egui::Key::ArrowRight => current.saturating_add(1).min(max_first),
        _ => current,
    }
}

#[cfg(test)]
mod tests {
    use super::{ScrollbarModel, scrollbar, scrollbar_keyboard_target, scrollbar_thumb_height};
    use eframe::egui::{self, Key};

    #[test]
    fn short_tracks_never_invert_thumb_bounds() {
        for height in [0.0, 1.0, 4.100_002_3, 20.875, 22.406_25, 28.0, 120.0] {
            let thumb = scrollbar_thumb_height(height, 1, 100);
            assert!(thumb.is_finite());
            assert!((0.0..=height).contains(&thumb));
            if height > 0.0 {
                assert_eq!(thumb, 28.0_f32.min(height));
            }
        }
    }

    #[test]
    fn scrollbar_renders_in_a_collapsed_compare_panel() {
        egui::__run_test_ui(|ui| {
            let result = scrollbar(
                ui,
                ScrollbarModel {
                    current: 0,
                    max_first: 99,
                    visible_rows: 1,
                    total_rows: 100,
                    bytes_per_row: 16,
                },
                1.0,
                "Compare rows",
            );
            assert_eq!(result, None);
        });
    }

    #[test]
    fn keyboard_navigation_is_bounded_and_page_aware() {
        assert_eq!(scrollbar_keyboard_target(50, 100, 20, Key::Home), 0);
        assert_eq!(scrollbar_keyboard_target(50, 100, 20, Key::End), 100);
        assert_eq!(scrollbar_keyboard_target(10, 100, 20, Key::PageUp), 0);
        assert_eq!(scrollbar_keyboard_target(90, 100, 20, Key::PageDown), 100);
        assert_eq!(scrollbar_keyboard_target(0, 100, 20, Key::ArrowUp), 0);
        assert_eq!(scrollbar_keyboard_target(100, 100, 20, Key::ArrowDown), 100);
    }

    #[test]
    fn dragging_preserves_grab_offset_and_bounds() {
        use super::scrollbar_drag_target;
        assert_eq!(scrollbar_drag_target(55.0, 5.0, 100.0, 50, 100), 50);
        assert_eq!(scrollbar_drag_target(75.0, 25.0, 100.0, 50, 100), 50);
        assert_eq!(scrollbar_drag_target(-5.0, 25.0, 100.0, 50, 100), 0);
        assert_eq!(scrollbar_drag_target(200.0, 25.0, 100.0, 50, 100), 100);
        assert_eq!(scrollbar_drag_target(5.0, 2.0, 0.0, 50, 100), 50);
        assert_eq!(
            scrollbar_drag_target(100.0, 0.0, 100.0, 0, u64::MAX),
            u64::MAX
        );
    }
}
