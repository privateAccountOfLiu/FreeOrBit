use eframe::egui::{self, RichText, Stroke};

use super::{
    metrics::{
        BODY_TEXT_SIZE, CARD_RADIUS, CONTENT_BLOCK_SPACING, DIALOG_ACTION_HEIGHT, LABEL_TEXT_SIZE,
        RELATED_CONTROL_SPACING, WINDOW_RADIUS,
    },
    palette::palette,
};

#[derive(Clone, Copy)]
enum BannerKind {
    Information,
    Warning,
}

fn window_frame(context: &egui::Context) -> egui::Frame {
    let style = context.global_style();
    let visuals = &style.visuals;
    egui::Frame::new()
        .fill(visuals.window_fill)
        .stroke(Stroke::new(
            0.75_f32,
            visuals.widgets.inactive.bg_stroke.color,
        ))
        .corner_radius(WINDOW_RADIUS)
        .inner_margin(egui::Margin::same(12))
        .shadow(visuals.window_shadow)
}

fn dialog_viewport_max_size(context: &egui::Context) -> egui::Vec2 {
    let viewport = context.content_rect().size();
    // The normal minimums are preferences, not permission to extend beyond a
    // small viewport (for example after OS scaling or window restoration).
    let available_width = (viewport.x - 24.0).max(1.0).min(viewport.x.max(1.0));
    let available_height = (viewport.y - 24.0).max(1.0).min(viewport.y.max(1.0));
    egui::vec2(
        (viewport.x - 96.0).max(360.0).min(available_width),
        // Reserve enough room for the native title bar, frame, and visible
        // breathing space above and below the complete window.
        (viewport.y - 192.0).max(280.0).min(available_height),
    )
}

fn dialog_max_size(context: &egui::Context, preferred: egui::Vec2) -> egui::Vec2 {
    let viewport = dialog_viewport_max_size(context);
    egui::vec2(preferred.x.min(viewport.x), preferred.y.min(viewport.y))
}

/// Builds a floating tool window whose default size is controlled by the
/// application, never by its contents. Users can widen or heighten the window
/// within the viewport, and long content scrolls inside the window.
pub fn dialog_window<'open>(
    context: &egui::Context,
    title: impl Into<egui::WidgetText>,
    open: &'open mut bool,
    preferred: egui::Vec2,
) -> egui::Window<'open> {
    modal_window(context, title, preferred).open(open)
}

/// Builds a size-stable dialog whose body owns scrolling while its action bar
/// remains visible at the bottom. Pair this with [`dialog_body_scroll`].
pub fn fixed_footer_dialog_window<'open>(
    context: &egui::Context,
    title: impl Into<egui::WidgetText>,
    open: &'open mut bool,
    preferred: egui::Vec2,
) -> egui::Window<'open> {
    let size = dialog_max_size(context, preferred);
    dialog_window(context, title, open, preferred)
        .fixed_size(size)
        .hscroll(false)
        .vscroll(false)
}

/// Modal counterpart to [`fixed_footer_dialog_window`].
pub fn fixed_footer_modal_window(
    context: &egui::Context,
    title: impl Into<egui::WidgetText>,
    preferred: egui::Vec2,
) -> egui::Window<'static> {
    let size = dialog_max_size(context, preferred);
    modal_window(context, title, preferred)
        .fixed_size(size)
        .hscroll(false)
        .vscroll(false)
}

pub fn modal_window(
    context: &egui::Context,
    title: impl Into<egui::WidgetText>,
    preferred: egui::Vec2,
) -> egui::Window<'static> {
    let maximum = dialog_max_size(context, preferred);
    let viewport_max = dialog_viewport_max_size(context);
    let width = preferred.x.min(maximum.x);
    let height = preferred.y.min(maximum.y);
    egui::Window::new(title)
        .collapsible(false)
        .default_pos(context.content_rect().center() - egui::vec2(width, height) * 0.5)
        .default_size([width, height])
        .min_size([width, 280.0_f32.min(height)])
        .max_size([viewport_max.x, viewport_max.y])
        .resizable(true)
        // Keep wide child content in an inner horizontal viewport instead of
        // letting its intrinsic width change the window's footprint.
        .hscroll(true)
        .vscroll(true)
        .frame(window_frame(context))
}

/// A fixed-size, single-line table cell. Text is vertically centered and
/// clipped at the cell edge so virtualized rows keep a stable height.
pub fn table_cell(
    ui: &mut egui::Ui,
    text: impl Into<egui::WidgetText>,
    size: egui::Vec2,
    alignment: egui::Align,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let galley = text.into().into_galley(
        ui,
        Some(egui::TextWrapMode::Truncate),
        (rect.width() - 4.0).max(0.0),
        egui::TextStyle::Body,
    );
    let x = match alignment {
        egui::Align::Min => rect.left() + 2.0,
        egui::Align::Center => rect.center().x - galley.size().x * 0.5,
        egui::Align::Max => rect.right() - galley.size().x - 2.0,
    };
    let position = egui::pos2(x, rect.center().y - galley.size().y * 0.5);
    ui.painter()
        .with_clip_rect(rect)
        .galley(position, galley, ui.visuals().text_color());
    response
}

/// Header counterpart to [`table_cell`], using the same explicit alignment.
pub fn table_header_cell(
    ui: &mut egui::Ui,
    text: &str,
    size: egui::Vec2,
    alignment: egui::Align,
) -> egui::Response {
    table_cell(
        ui,
        RichText::new(text)
            .size(12.)
            .variation(b"wght", 500.)
            .strong(),
        size,
        alignment,
    )
}

pub fn card_frame(ui: &egui::Ui) -> egui::Frame {
    let colors = crate::ui::theme::colors(ui.ctx());
    egui::Frame::new()
        .fill(colors.surface)
        .stroke(Stroke::new(1.0_f32, colors.border))
        .corner_radius(CARD_RADIUS)
        .inner_margin(egui::Margin::same(8))
}

/// A content group spanning its parent column, including empty states.
pub fn card<R>(
    ui: &mut egui::Ui,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let frame = card_frame(ui);
    let width = (ui.available_width() - frame.total_margin().sum().x).max(0.0);
    frame.show(ui, |ui| {
        ui.set_width(width);
        add_contents(ui)
    })
}

/// An app-owned title row for resizable tool windows. The unused title space
/// stays draggable and each window gets a scoped close button.
pub(crate) fn tool_heading(ui: &mut egui::Ui, icon: super::Icon, title: &str) -> bool {
    let colors = crate::ui::theme::colors(ui.ctx());
    let close = ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(19., 26.), egui::Sense::hover());
        super::paint_icon(ui.painter(), rect, icon, colors.accent);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let close = super::icon_button(
                ui,
                super::Icon::Close,
                "",
                crate::ui::i18n::text(ui.ctx(), "Close"),
            )
            .clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .size(14.)
                            .variation(b"wght", 600.)
                            .strong(),
                    )
                    .truncate(),
                )
                .on_hover_text(title);
            });
            close
        })
        .inner
    });
    ui.painter().hline(
        ui.max_rect().x_range(),
        close.response.rect.bottom(),
        Stroke::new(1., colors.border),
    );
    close.inner
}

pub fn section_header(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.label(
        RichText::new(text)
            .size(14.)
            .variation(b"wght", 600.)
            .strong()
            .color(palette(ui).text),
    )
}

pub fn dialog_header(ui: &mut egui::Ui, title: &str, description: &str) {
    let palette = palette(ui);
    ui.label(
        RichText::new(title)
            .size(18.)
            .variation(b"wght", 600.)
            .strong()
            .color(palette.text),
    );
    ui.add_space(3.0);
    ui.add(
        egui::Label::new(
            RichText::new(description)
                .size(LABEL_TEXT_SIZE)
                .color(ui.visuals().weak_text_color()),
        )
        .wrap()
        .halign(egui::Align::Min),
    );
    ui.add_space(CONTENT_BLOCK_SPACING);
}

pub fn info_banner(ui: &mut egui::Ui, title: &str, description: &str) {
    banner(ui, BannerKind::Information, title, description);
}

pub fn danger_banner(ui: &mut egui::Ui, title: &str, description: &str) {
    banner(ui, BannerKind::Warning, title, description);
}

fn banner(ui: &mut egui::Ui, kind: BannerKind, title: &str, description: &str) {
    let colors = crate::ui::theme::colors(ui.ctx());
    let (fill, border) = match kind {
        BannerKind::Information => (ui.visuals().faint_bg_color, colors.border),
        BannerKind::Warning if ui.visuals().dark_mode => {
            (egui::Color32::from_rgb(58, 35, 28), colors.warning)
        }
        BannerKind::Warning => (egui::Color32::from_rgb(255, 244, 238), colors.warning),
    };
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CARD_RADIUS)
        .inner_margin(egui::Margin::symmetric(12, 10));
    let width = (ui.available_width() - frame.total_margin().sum().x).max(1.0);
    frame.show(ui, |ui| {
        ui.set_width(width);
        ui.horizontal_top(|ui| {
            let (icon_rect, _) =
                ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            paint_banner_icon(ui, icon_rect, kind, &colors);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(BODY_TEXT_SIZE)
                        .strong()
                        .color(colors.text),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(description)
                            .size(LABEL_TEXT_SIZE)
                            .color(colors.text_secondary),
                    )
                    .wrap()
                    .halign(egui::Align::Min),
                );
            });
        });
    });
}

fn paint_banner_icon(
    ui: &egui::Ui,
    rect: egui::Rect,
    kind: BannerKind,
    colors: &crate::ui::theme::Colors,
) {
    let center = rect.center();
    let color = match kind {
        BannerKind::Information => colors.accent,
        BannerKind::Warning => colors.warning,
    };
    match kind {
        BannerKind::Information => {
            ui.painter()
                .circle_stroke(center, 6.5, Stroke::new(1.5_f32, color));
            ui.painter().line_segment(
                [
                    center + egui::vec2(0.0, -1.0),
                    center + egui::vec2(0.0, 4.0),
                ],
                Stroke::new(1.5_f32, color),
            );
            ui.painter()
                .circle_filled(center + egui::vec2(0.0, -4.0), 1.0, color);
        }
        BannerKind::Warning => {
            ui.painter().add(egui::Shape::closed_line(
                vec![
                    center + egui::vec2(0.0, -7.0),
                    center + egui::vec2(7.0, 6.0),
                    center + egui::vec2(-7.0, 6.0),
                ],
                Stroke::new(1.5_f32, color),
            ));
            ui.painter().line_segment(
                [
                    center + egui::vec2(0.0, -2.0),
                    center + egui::vec2(0.0, 2.0),
                ],
                Stroke::new(1.4_f32, color),
            );
            ui.painter()
                .circle_filled(center + egui::vec2(0.0, 4.2), 0.9, color);
        }
    }
}

pub fn form_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.label(
        RichText::new(text)
            .size(LABEL_TEXT_SIZE)
            .variation(b"wght", 500.),
    )
}

/// Places dialog actions at the trailing edge. The closure uses a
/// right-to-left layout, so add the preferred/default action first and the
/// Cancel action last; this produces the conventional macOS visual order.
/// Actions wrap onto another row when the viewport is narrow; they must never
/// impose an intrinsic row width on the parent window.
pub fn action_bar<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.add_space(CONTENT_BLOCK_SPACING);
    ui.separator();
    ui.add_space(RELATED_CONTROL_SPACING);
    // A horizontal row must start at one row's height. Using all remaining
    // footer height centers the first row in that space and pushes wrapped
    // rows below the window, even though the body reserved enough room.
    let row_size = egui::vec2(
        ui.available_width(),
        ui.spacing().interact_size.y.max(DIALOG_ACTION_HEIGHT),
    );
    ui.allocate_ui_with_layout(
        row_size,
        egui::Layout::right_to_left(egui::Align::Center).with_main_wrap(true),
        add_contents,
    )
    .inner
}

fn with_subtle_scroll_visuals<R>(
    ui: &mut egui::Ui,
    run_scroll: impl FnOnce(&mut egui::Ui, egui::style::Widgets, egui::Color32) -> R,
) -> R {
    let colors = crate::ui::theme::colors(ui.ctx());
    ui.scope(|ui| {
        ui.style_mut().spacing.scroll = vertical_scroll_style();
        let saved_widgets = ui.visuals().widgets.clone();
        let saved_extreme_bg = ui.visuals().extreme_bg_color;
        let visuals = ui.visuals_mut();
        visuals.extreme_bg_color = colors.surface_alt;
        visuals.widgets.inactive.fg_stroke.color = colors.border_strong;
        visuals.widgets.hovered.fg_stroke.color = colors.text_secondary;
        visuals.widgets.active.fg_stroke.color = colors.text_secondary;
        run_scroll(ui, saved_widgets, saved_extreme_bg)
    })
    .inner
}

fn restore_content_visuals(
    ui: &mut egui::Ui,
    saved_widgets: egui::style::Widgets,
    saved_extreme_bg: egui::Color32,
) {
    let visuals = ui.visuals_mut();
    visuals.widgets = saved_widgets;
    visuals.extreme_bg_color = saved_extreme_bg;
}

/// Gives a dialog one predictable vertical scrolling owner and reserves space
/// for a footer rendered immediately afterward.
pub fn dialog_body_scroll<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    footer_height: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let scroll_style = vertical_scroll_style();
    // `available_height` can describe the window's resizable maximum during
    // the sizing pass. The clipped max rect is the height actually visible to
    // the user, so using it avoids stretching compact dialogs to the viewport.
    let visible_rect = ui.max_rect().intersect(ui.clip_rect());
    let viewport_width = (visible_rect.right() - ui.cursor().left()).max(1.0);
    let visible_height = (visible_rect.bottom() - ui.cursor().top()).max(0.0);
    // A preferred minimum must not force the footer below a small viewport.
    let body_height = (visible_height - footer_height).max(1.0);
    let content_width = (viewport_width - scroll_style.allocated_width()).max(1.0);
    with_subtle_scroll_visuals(ui, |ui, saved_widgets, saved_extreme_bg| {
        egui::ScrollArea::vertical()
            .id_salt(id_salt)
            .max_width(viewport_width)
            .max_height(body_height)
            .min_scrolled_height(body_height)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                restore_content_visuals(ui, saved_widgets, saved_extreme_bg);
                bounded_scroll_body(ui, content_width, "bounded_dialog_body", add_contents)
            })
            .inner
    })
}

/// Keeps side-panel content at the viewport width while allowing the complete
/// panel body to scroll vertically. Long labels may wrap or truncate, but can
/// never increase the parent panel width.
pub fn panel_scroll<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    bounded_panel_scroll(ui, id_salt, f32::INFINITY, add_contents)
}

/// A height-limited section using the same hard width boundary as all panels.
pub fn bounded_panel_scroll<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    max_height: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let scroll_style = vertical_scroll_style();
    let viewport_width = ui.available_width();
    let content_width = (viewport_width - scroll_style.allocated_width()).max(1.0);
    with_subtle_scroll_visuals(ui, |ui, saved_widgets, saved_extreme_bg| {
        egui::ScrollArea::vertical()
            .id_salt(id_salt)
            .max_width(viewport_width)
            .max_height(max_height)
            .auto_shrink([false, max_height.is_finite()])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                restore_content_visuals(ui, saved_widgets, saved_extreme_bg);
                bounded_scroll_body(ui, content_width, "bounded_panel_body", add_contents)
            })
            .inner
    })
}

/// Width is a hard parent boundary, not a content-derived layout preference.
/// Child overflow never changes a dialog or panel's reported width. Height
/// remains content-derived so vertical scrolling retains every observed row.
fn bounded_scroll_body<R>(
    ui: &mut egui::Ui,
    width: f32,
    salt: &'static str,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(width, ui.available_height()));
    let mut body = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(salt)
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    body.set_clip_rect(ui.clip_rect().intersect(egui::Rect::from_x_y_ranges(
        rect.x_range(),
        ui.clip_rect().y_range(),
    )));
    body.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
    let result = add_contents(&mut body);
    ui.allocate_space(egui::vec2(width, body.min_size().y));
    result
}

/// A bounded list viewport with a persistent solid scrollbar. Use this for
/// result lists that sit inside an otherwise non-scrolling dialog so wheel and
/// pointer scrolling always operate on the same viewport.
pub fn list_scroll<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    max_height: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    with_subtle_scroll_visuals(ui, |ui, saved_widgets, saved_extreme_bg| {
        egui::ScrollArea::vertical()
            .id_salt(id_salt)
            .max_height(max_height)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                restore_content_visuals(ui, saved_widgets, saved_extreme_bg);
                add_contents(ui)
            })
            .inner
    })
}

fn table_horizontal_offset(ui: &egui::Ui, base_id: egui::Id) -> f32 {
    ui.ctx()
        .data_mut(|data| data.get_persisted::<f32>(base_id.with("horizontal_offset")))
        .unwrap_or(0.0)
}

/// Renders a fixed table header at the horizontal offset last reported by
/// [`table_body_scroll`]. Call the two helpers sequentially with the same ID.
pub fn fixed_table_header_scroll<H>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    content_width: f32,
    add_header: impl FnOnce(&mut egui::Ui) -> H,
) -> H {
    let viewport_width = ui.available_width();
    let base_id = ui.make_persistent_id(id_salt);
    let horizontal_offset = table_horizontal_offset(ui, base_id);
    ui.scope(|ui| {
        ui.style_mut().spacing.scroll = vertical_scroll_style();
        egui::ScrollArea::horizontal()
            .id_salt(base_id.with("header"))
            .max_width(viewport_width)
            .horizontal_scroll_offset(horizontal_offset)
            .auto_shrink([false, true])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.set_width(content_width.max(viewport_width));
                add_header(ui)
            })
            .inner
    })
    .inner
}

/// Scroll a virtualized table in both axes with a stationary header. The
/// vertical handle stays at the viewport edge even when columns extend beyond it.
pub(crate) fn virtual_table_body<R>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    content_width: f32,
    row_height: f32,
    row_count: usize,
    rows: impl FnOnce(&mut egui::Ui, std::ops::Range<usize>) -> R,
) -> R {
    let base_id = ui.make_persistent_id(id_salt);
    let horizontal_offset = table_horizontal_offset(ui, base_id);
    with_subtle_scroll_visuals(ui, |ui, saved, background| {
        let body = egui::ScrollArea::both()
            .id_salt(base_id.with("body"))
            .max_width(ui.available_width())
            .min_scrolled_height(row_height)
            .horizontal_scroll_offset(horizontal_offset)
            .auto_shrink([false, false])
            .show_rows(ui, row_height, row_count, |ui, range| {
                restore_content_visuals(ui, saved, background);
                ui.set_width(content_width);
                rows(ui, range)
            });
        sync_table_offset(ui, base_id, horizontal_offset, body.state.offset.x);
        body.inner
    })
}

fn sync_table_offset(ui: &egui::Ui, id: egui::Id, previous: f32, next: f32) {
    ui.ctx()
        .data_mut(|data| data.insert_persisted(id.with("horizontal_offset"), next));
    if (next - previous).abs() > 0.1 {
        ui.ctx().request_repaint();
    }
}

/// Renders a table body with viewport-edge scrollbars and stores its
/// horizontal offset for the corresponding fixed header.
pub fn table_body_scroll<B>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    content_width: f32,
    add_body: impl FnOnce(&mut egui::Ui) -> B,
) -> B {
    let viewport_width = ui.available_width();
    let base_id = ui.make_persistent_id(id_salt);
    let horizontal_offset = table_horizontal_offset(ui, base_id);
    with_subtle_scroll_visuals(ui, |ui, saved_widgets, saved_extreme_bg| {
        let body = egui::ScrollArea::both()
            .id_salt(base_id.with("body"))
            .max_width(viewport_width)
            .horizontal_scroll_offset(horizontal_offset)
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                restore_content_visuals(ui, saved_widgets, saved_extreme_bg);
                ui.set_width(content_width.max(viewport_width));
                add_body(ui)
            });
        sync_table_offset(ui, base_id, horizontal_offset, body.state.offset.x);
        body.inner
    })
}

pub fn vertical_scroll_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        // Button surfaces are white in the light theme. Scroll handles must
        // use the contrasting foreground instead of inheriting that fill.
        foreground_color: true,
        bar_width: 8.0,
        handle_min_length: 32.0,
        dormant_background_opacity: 0.12,
        active_background_opacity: 0.24,
        interact_background_opacity: 0.36,
        dormant_handle_opacity: 0.32,
        active_handle_opacity: 0.58,
        interact_handle_opacity: 0.82,

        ..egui::style::ScrollStyle::solid()
    }
}

pub fn fixed_card<R>(
    parent: &mut egui::Ui,
    outer_rect: egui::Rect,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let frame = card_frame(parent);
    let content_rect = outer_rect - frame.total_margin();
    parent.painter().add(frame.paint(content_rect));

    let mut child = parent.new_child(
        egui::UiBuilder::new()
            .id_salt(id_salt)
            .max_rect(content_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(outer_rect.intersect(parent.clip_rect()));
    add_contents(&mut child)
}

#[cfg(test)]
mod tests {
    use super::{
        action_bar, card, dialog_body_scroll, dialog_max_size, dialog_window, fixed_card,
        fixed_footer_dialog_window, fixed_table_header_scroll, list_scroll, panel_scroll,
        table_body_scroll,
    };

    #[test]
    fn solid_scroll_handles_remain_visible_on_light_control_surfaces() {
        let style = super::vertical_scroll_style();
        assert!(!style.floating);
        assert!(style.foreground_color);
    }

    #[test]
    fn cards_align_at_the_same_width_independent_of_content_length() {
        // Real fonts are required to exercise wrapping; egui's quick test
        // helper installs an empty font set.
        let context = egui::Context::default();
        let output = context.run_ui(Default::default(), |ui| {
            ui.set_width(240.0);
            let short = card(ui, |ui| {
                ui.label("Value");
            });
            let long = card(ui, |ui| {
                ui.label("Long descriptive text ".repeat(20));
            });
            assert!((short.response.rect.width() - 240.0).abs() < 0.1);
            assert!((long.response.rect.width() - 240.0).abs() < 0.1);
            assert!(long.response.rect.height() > short.response.rect.height());
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn action_bar_places_the_first_action_on_the_trailing_edge() {
        egui::__run_test_ui(|ui| {
            ui.set_width(360.0);
            let mut preferred_x = 0.0;
            let mut cancel_x = 0.0;
            action_bar(ui, |ui| {
                preferred_x = ui.button("Save").rect.center().x;
                cancel_x = ui.button("Cancel").rect.center().x;
            });
            assert!(preferred_x > cancel_x);
        });
    }

    #[test]
    fn action_bar_wraps_many_actions_without_widening_the_parent() {
        egui::__run_test_ui(|ui| {
            ui.set_width(240.0);
            let mut rects = Vec::new();
            action_bar(ui, |ui| {
                for label in ["Stop", "Continue", "Out", "Over", "Into"] {
                    rects.push(
                        ui.add(crate::ui::controls::secondary_action_button(ui, label))
                            .rect,
                    );
                }
            });
            assert!(ui.min_rect().width() <= 240.1);
            assert!(
                rects.last().unwrap().top() > rects[0].top(),
                "actions did not wrap"
            );
            for rect in rects {
                assert!(
                    rect.left() >= ui.max_rect().left()
                        && rect.right() <= ui.max_rect().right() + 0.1
                );
            }
        });
    }

    #[test]
    fn dialog_size_keeps_a_viewport_margin() {
        let context = egui::Context::default();
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1024.0, 640.0),
                )),
                ..Default::default()
            },
            |_ui| {
                let size = dialog_max_size(&context, egui::vec2(2_000.0, 2_000.0));
                assert_eq!(size, egui::vec2(928.0, 448.0));
            },
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn dialog_maximum_never_exceeds_a_small_viewport() {
        for viewport in [
            egui::vec2(240.0, 180.0),
            egui::vec2(320.0, 240.0),
            egui::vec2(420.0, 320.0),
        ] {
            let context = egui::Context::default();
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, viewport)),
                    ..Default::default()
                },
                |_ui| {
                    let size = dialog_max_size(&context, egui::vec2(900.0, 900.0));
                    assert!(size.x <= viewport.x - 24.0);
                    assert!(size.y <= viewport.y - 24.0);
                    let mut open = true;
                    let mut action_rect = egui::Rect::NOTHING;
                    let window = fixed_footer_dialog_window(
                        &context,
                        "Long content",
                        &mut open,
                        egui::vec2(900.0, 900.0),
                    )
                    .show(&context, |ui| {
                        dialog_body_scroll(ui, "small_viewport_body", 64.0, |ui| {
                            for _ in 0..100 {
                                ui.label("Long paragraph ".repeat(20));
                            }
                        });
                        action_bar(ui, |ui| {
                            action_rect = ui.button("OK").rect;
                        });
                    })
                    .expect("dialog should be visible");
                    assert!(window.response.rect.width() <= viewport.x + 0.1);
                    assert!(window.response.rect.height() <= viewport.y + 0.1);
                    assert!(window.response.rect.contains_rect(action_rect));
                },
            );
            output.drop_without_applying_deltas();
        }
    }

    #[test]
    fn dialog_window_has_a_content_independent_width() {
        let context = egui::Context::default();
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1024.0, 640.0),
                )),
                ..Default::default()
            },
            |_ui| {
                let mut short_open = true;
                let short = dialog_window(
                    &context,
                    "Short content",
                    &mut short_open,
                    egui::vec2(780.0, 540.0),
                )
                .show(&context, |ui| {
                    ui.label("short");
                })
                .expect("short window should be visible");
                let mut long_open = true;
                let long = dialog_window(
                    &context,
                    "Long content",
                    &mut long_open,
                    egui::vec2(780.0, 540.0),
                )
                .show(&context, |ui| {
                    ui.label("x".repeat(10_000));
                })
                .expect("long window should be visible");
                assert!((short.response.rect.width() - long.response.rect.width()).abs() < 0.1);
                assert!(long.response.rect.width() < 900.0);
            },
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn fixed_card_content_cannot_expand_parent_layout() {
        egui::__run_test_ui(|ui| {
            let before = ui.min_rect();
            let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(240.0, 120.0));
            fixed_card(ui, rect, "fixed_card_test", |child| {
                child.allocate_space(egui::vec2(2_000.0, 2_000.0));
            });
            assert_eq!(ui.min_rect(), before);
        });
    }

    #[test]
    fn scrolling_panel_content_cannot_expand_its_viewport() {
        egui::__run_test_ui(|ui| {
            let mut body_width = 0.0;
            let panel = ui.allocate_ui_with_layout(
                egui::vec2(240.0, 200.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(240.0);
                    panel_scroll(ui, "panel_width_test", |ui| {
                        body_width = ui.max_rect().width();
                        ui.label("x".repeat(10_000));
                        // Unlike a wrapping label, tables/custom widgets can
                        // ignore the width hint. They must not widen the panel.
                        ui.allocate_space(egui::vec2(2_000.0, 400.0));
                    });
                },
            );
            assert!(
                panel.response.rect.width() <= 240.1,
                "panel used {} pixels",
                panel.response.rect.width()
            );
            assert!(
                body_width >= 220.0,
                "short content shrank the panel body to {body_width} pixels"
            );
        });
    }

    #[test]
    fn panel_width_stays_stable_across_content_changes_and_scrolling() {
        let context = egui::Context::default();
        for (frame, length) in [8, 10_000, 32, 20_000, 8].into_iter().enumerate() {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(640.0, 360.0),
                )),
                ..Default::default()
            };
            input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(80.0, 80.0)));
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -80.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            });
            context
                .run_ui(input, |root| {
                    let mut ui = root.new_child(
                        egui::UiBuilder::new()
                            .id_salt("test_panel")
                            .max_rect(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(240.0, 200.0),
                            ))
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    panel_scroll(&mut ui, "changing_panel", |body| {
                        assert!(body.available_width() <= 240.0);
                        let label = body.label("x".repeat(length));
                        assert!(label.rect.width() <= 240.0);
                        if frame == 1 {
                            body.allocate_space(egui::vec2(2_000.0, 500.0));
                        }
                    });
                    assert!(ui.min_rect().width() <= 240.1);
                })
                .drop_without_applying_deltas();
        }
    }

    #[test]
    fn bounded_list_scroll_keeps_the_requested_height() {
        egui::__run_test_ui(|ui| {
            ui.set_width(320.0);
            let before = ui.cursor().top();
            list_scroll(ui, "bounded_list_test", 120.0, |ui| {
                for index in 0..40 {
                    ui.label(format!("Row {index}"));
                }
            });
            let used = ui.cursor().top() - before;
            assert!((120.0..=124.0).contains(&used), "list used {used} pixels");
        });
    }

    #[test]
    fn dialog_body_scroll_reserves_room_for_a_footer() {
        egui::__run_test_ui(|ui| {
            let body = ui.allocate_ui_with_layout(
                egui::vec2(360.0, 260.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_height(260.0);
                    let before = ui.cursor().top();
                    dialog_body_scroll(ui, "dialog_body_test", 56.0, |ui| {
                        for index in 0..40 {
                            ui.label(format!("Row {index}"));
                        }
                    });
                    ui.cursor().top() - before
                },
            );
            assert!(
                (204.0..=208.0).contains(&body.inner),
                "dialog body used {} pixels",
                body.inner
            );
        });
    }

    #[test]
    fn virtual_rows_and_header_follow_the_same_horizontal_scroll() {
        let context = egui::Context::default();
        let draw = |events| {
            let mut header = egui::Pos2::ZERO;
            let mut body = egui::Pos2::ZERO;
            let mut start = 0;
            let output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(320., 180.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| {
                    fixed_table_header_scroll(ui, "virtual_map", 760., |ui| {
                        header = ui.allocate_space(egui::vec2(760., 24.)).1.min;
                    });
                    super::virtual_table_body(ui, "virtual_map", 760., 26., 10000, |ui, range| {
                        start = range.start;
                        body = ui.cursor().min;
                        assert!(range.len() < 20);
                        for _ in range {
                            ui.allocate_space(egui::vec2(760., 26.));
                        }
                    });
                    assert!(ui.min_rect().width() <= 321.);
                },
            );
            output.drop_without_applying_deltas();
            (header, body, start)
        };
        let (before, _, _) = draw(vec![]);
        draw(vec![egui::Event::PointerMoved(egui::pos2(160., 85.))]);
        let wheel = |delta| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta,
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        draw(vec![wheel(egui::vec2(-160., 0.))]);
        for _ in 0..25 {
            draw(vec![]);
        }
        draw(vec![wheel(egui::vec2(0., -300.))]);
        for _ in 0..25 {
            draw(vec![]);
        }
        let (header, body, start) = draw(vec![]);
        assert!(
            header.x < before.x - 50. && start > 0,
            "{header:?} {body:?} {start}"
        );
        assert!((header.x - body.x).abs() < 1.);
        assert_eq!(header.y, before.y);
    }

    #[test]
    fn fixed_header_table_cannot_expand_a_narrow_panel() {
        egui::__run_test_ui(|ui| {
            let panel = ui.allocate_ui_with_layout(
                egui::vec2(240.0, 180.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(240.0);
                    let header = fixed_table_header_scroll(ui, "wide_table_test", 720.0, |ui| {
                        ui.max_rect().width()
                    });
                    ui.separator();
                    let body = table_body_scroll(ui, "wide_table_test", 720.0, |ui| {
                        let width = ui.max_rect().width();
                        ui.allocate_space(egui::vec2(720.0, 320.0));
                        width
                    });
                    (header, body)
                },
            );
            assert!(panel.response.rect.width() <= 240.1);
            assert!(panel.inner.0 >= 720.0);
            assert!(panel.inner.1 >= 720.0);
        });
    }

    #[test]
    fn dialog_body_intrinsic_overflow_cannot_widen_the_parent() {
        egui::__run_test_ui(|ui| {
            let panel = ui.allocate_ui_with_layout(
                egui::vec2(240.0, 260.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(240.0);
                    ui.set_height(260.0);
                    dialog_body_scroll(ui, "intrinsic_dialog_body", 56.0, |ui| {
                        ui.allocate_space(egui::vec2(1200.0, 600.0));
                    });
                },
            );
            assert!(
                panel.response.rect.width() <= 240.1,
                "{:?}",
                panel.response.rect
            );
        });
    }
}
