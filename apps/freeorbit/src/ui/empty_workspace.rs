use super::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, RichText, Sense};
use std::path::PathBuf;
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum OpenAction {
    File,
    Process,
    Disk,
    Recent(PathBuf),
}
pub(crate) fn show(
    ui: &mut egui::Ui,
    language: Language,
    recent_files: &[PathBuf],
) -> Option<OpenAction> {
    let colors = theme::colors(ui.ctx());
    let mut action = None;
    let available_rect = ui.available_rect_before_wrap();
    let empty_layout = empty_workspace_layout(available_rect.height());
    let content_size = egui::vec2(
        (available_rect.width() - 32.0).clamp(1.0, 520.0),
        available_rect.height().clamp(1.0, 420.0),
    );
    let content_rect = egui::Rect::from_center_size(available_rect.center(), content_size);
    let mut empty_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("empty_workspace")
            .max_rect(content_rect)
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    empty_ui.set_clip_rect(content_rect.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical()
                    .id_salt("empty_workspace_scroll")
                    .auto_shrink([false, false])
                    .show(&mut empty_ui, |empty_ui| {
                empty_ui.add_space(empty_layout.top_space);
                if empty_layout.glyph_size > 0.0 {
                    widgets::brand_icon(empty_ui, empty_layout.glyph_size);
                    empty_ui.add_space(empty_layout.glyph_title_gap);
                }
                empty_ui.add(
                    egui::Label::new(
                        RichText::new(localized(
                            language,
                            "Open a Binary to Start Exploring",
                            "打开二进制文件以开始分析",
                        ))
                        .size(empty_layout.title_size)
                        .variation(b"wght",600.)
                        .strong()
                        .color(colors.text),
                    )
                    .wrap()
                    .halign(egui::Align::Center),
                );
                if empty_layout.show_description {
                    empty_ui.add_space(empty_layout.title_description_gap);
                    empty_ui.add(
                            egui::Label::new(
                                RichText::new(localized(
                                    language,
                                    "Inspect files, process memory, or a read-only disk slice in one workspace.",
                                    "在同一工作区中分析文件、进程内存或只读磁盘切片。",
                                ))
                                .size(empty_layout.description_size)
                                .color(colors.text_secondary),
                            )
                            .wrap()
                            .halign(egui::Align::Center),
                        );
                }
                empty_ui.add_space(empty_layout.actions_gap);
                let open_file = localized(language, "Open File", "打开文件");
                let open_process = localized(language, "Open Process", "打开进程");
                let open_disk = localized(language, "Open Disk", "打开磁盘");
                let action_widths = [
                    widgets::dialog_action_button_width(empty_ui, open_file),
                    widgets::dialog_action_button_width(empty_ui, open_process),
                    widgets::dialog_action_button_width(empty_ui, open_disk),
                ];
                let rects = action_rects(content_rect, empty_ui.cursor().top(), empty_layout.actions_height, &action_widths, empty_ui.spacing().item_spacing.x);
                if let Some(bounds) = rects.iter().copied().reduce(|a, b| a.union(b)) {
                    empty_ui.allocate_rect(bounds, Sense::hover());
                }
                for (index, (rect, label)) in rects.iter().zip([open_file, open_process, open_disk]).enumerate() {
                    let mut button_ui = empty_ui.new_child(egui::UiBuilder::new()
                        .id_salt(("empty_workspace_action", index)).max_rect(*rect)
                        .layout(egui::Layout::top_down(egui::Align::Center)));
                    button_ui.set_clip_rect(rect.intersect(empty_ui.clip_rect()));
                    let button = if index == 0 { widgets::primary_action_button(&button_ui, label) }
                        else { widgets::secondary_action_button(&button_ui, label) };
                    if button_ui.add_sized(rect.size(), button.wrap()).clicked() {
                        action = Some(match index { 0 => OpenAction::File, 1 => OpenAction::Process, _ => OpenAction::Disk });
                    }
                }
                let recents = &recent_files[..recent_files.len().min(8)];
                if !recents.is_empty() && empty_layout.show_description {
                    empty_ui.add_space(18.0);
                    empty_ui.label(
                        RichText::new(localized(language, "Recent files", "最近文件"))
                            .small()
                            .color(colors.text_secondary),
                    );
                    empty_ui.add_space(4.0);
                    for path in recents {
                        let name = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        if empty_ui
                            .add(egui::Button::new(RichText::new(name).small().color(colors.accent)).wrap())
                            .on_hover_text(path.display().to_string())
                            .clicked()
                        {
                            action = Some(OpenAction::Recent(path.clone()));
                        }
                    }
                }
                });

    action
}

fn action_rects(
    content: egui::Rect,
    top: f32,
    height: f32,
    widths: &[f32],
    gap: f32,
) -> Vec<egui::Rect> {
    let available = content.width().max(1.0);
    let widths: Vec<f32> = widths
        .iter()
        .map(|width| width.clamp(1.0, available))
        .collect();
    let mut rects = Vec::with_capacity(widths.len());
    let mut first = 0;
    let mut y = top;
    while first < widths.len() {
        let mut end = first + 1;
        let mut total = widths[first];
        while end < widths.len() && total + gap + widths[end] <= available {
            total += gap + widths[end];
            end += 1;
        }
        let mut x = content.center().x - total * 0.5;
        for width in &widths[first..end] {
            rects.push(egui::Rect::from_min_size(
                egui::pos2(x, y),
                egui::vec2(*width, height),
            ));
            x += width + gap;
        }
        y += height + gap;
        first = end;
    }
    rects
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct EmptyWorkspaceLayout {
    top_space: f32,
    glyph_size: f32,
    glyph_title_gap: f32,
    title_size: f32,
    show_description: bool,
    title_description_gap: f32,
    description_size: f32,
    actions_gap: f32,
    actions_height: f32,
}

fn empty_workspace_layout(available_height: f32) -> EmptyWorkspaceLayout {
    if available_height >= 260.0 {
        EmptyWorkspaceLayout {
            top_space: 10.0,
            glyph_size: 64.0,
            glyph_title_gap: 14.0,
            title_size: 22.0,
            show_description: true,
            title_description_gap: 7.0,
            description_size: 14.0,
            actions_gap: 20.0,
            actions_height: 38.0,
        }
    } else if available_height >= 150.0 {
        EmptyWorkspaceLayout {
            top_space: 0.0,
            glyph_size: 42.0,
            glyph_title_gap: 6.0,
            title_size: 18.0,
            show_description: true,
            title_description_gap: 3.0,
            description_size: 12.0,
            actions_gap: 8.0,
            actions_height: 34.0,
        }
    } else {
        EmptyWorkspaceLayout {
            top_space: 0.0,
            glyph_size: 0.0,
            glyph_title_gap: 0.0,
            title_size: 16.0,
            show_description: false,
            title_description_gap: 0.0,
            description_size: 0.0,
            actions_gap: 6.0,
            actions_height: 34.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_rows_are_centered_and_reserve_three_rows_when_needed() {
        for width in [520.0, 240.0, 120.0, 60.0] {
            let content =
                egui::Rect::from_min_size(egui::pos2(50.0, 0.0), egui::vec2(width, 300.0));
            let rects = action_rects(content, 10.0, 34.0, &[100.0, 100.0, 100.0], 8.0);
            assert_eq!(rects.len(), 3);
            for rect in &rects {
                assert!(rect.left() >= content.left());
                assert!(rect.right() <= content.right());
            }
            let mut first = 0;
            while first < rects.len() {
                let end = (first + 1..rects.len())
                    .find(|index| rects[*index].top() != rects[first].top())
                    .unwrap_or(rects.len());
                assert!(
                    (rects[first].union(rects[end - 1]).center().x - content.center().x).abs()
                        < 0.01
                );
                first = end;
            }
            if width <= 120.0 {
                assert_eq!(rects[2].bottom(), 10.0 + 3.0 * 34.0 + 2.0 * 8.0);
            }
        }
    }

    #[test]
    fn empty_workspace_keeps_actions_in_short_viewports() {
        let spacious = empty_workspace_layout(320.0);
        assert_eq!(spacious.glyph_size, 64.0);
        assert!(spacious.show_description);

        let compact = empty_workspace_layout(210.0);
        assert_eq!(compact.glyph_size, 42.0);
        assert!(compact.show_description);
        assert!(compact.actions_gap < spacious.actions_gap);

        let minimum = empty_workspace_layout(120.0);
        assert_eq!(minimum.glyph_size, 0.0);
        assert!(!minimum.show_description);
        assert!(minimum.actions_height > 0.0);
    }
}
