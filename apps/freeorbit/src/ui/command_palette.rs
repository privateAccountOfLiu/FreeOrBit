use super::{controls as widgets, i18n::Language, theme};
use crate::{
    command_registry::{AppCommand, command_matches},
    ui::i18n::localized,
};
use eframe::egui::{self, FontId, RichText, Sense, Stroke, Vec2};

#[derive(Debug, Default)]
pub(crate) struct CommandPalette {
    open: bool,
    query: String,
    selected: usize,
    scroll_to_selection: bool,
    needs_focus: bool,
}

impl CommandPalette {
    pub(crate) fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.scroll_to_selection = true;
        self.needs_focus = true;
    }

    pub(crate) fn toggle(&mut self) {
        if self.open {
            self.open = false;
        } else {
            self.open();
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn show(
        &mut self,
        context: &egui::Context,
        language: Language,
        availability: &[(AppCommand, Option<&'static str>)],
    ) -> Option<AppCommand> {
        if !self.open {
            return None;
        }

        let matches_before_input = command_matches(&self.query, language);
        if matches_before_input.is_empty() {
            if self.selected != 0 {
                self.selected = 0;
                self.scroll_to_selection = true;
            }
        } else if context.input(|input| input.key_pressed(egui::Key::ArrowDown)) {
            self.selected = (self.selected + 1).min(matches_before_input.len() - 1);
            self.scroll_to_selection = true;
        } else if context.input(|input| input.key_pressed(egui::Key::ArrowUp)) {
            self.selected = self.selected.saturating_sub(1);
            self.scroll_to_selection = true;
        }

        let run_selected = context.input(|input| input.key_pressed(egui::Key::Enter));
        let escape = context.input(|input| input.key_pressed(egui::Key::Escape));
        let mut visible = self.open && !escape;
        let mut selected_command = run_selected
            .then(|| matches_before_input.get(self.selected).copied())
            .flatten();
        let colors = theme::colors(context);

        widgets::dialog_window(
            context,
            localized(language, "Command Palette", "命令面板"),
            &mut visible,
            Vec2::new(640.0, 520.0),
        )
        .id(egui::Id::new("command_palette"))
        // Keep the search field and keyboard hints fixed. Only the result list scrolls.
        .hscroll(false)
        .vscroll(false)
        .show(context, |ui| {
            if ui.available_height() >= 320.0 {
                widgets::dialog_header(
                    ui,
                    localized(language, "Run a Command", "运行命令"),
                    localized(
                        language,
                        "Search every common action without leaving the keyboard.",
                        "无需离开键盘即可搜索并执行常用操作。",
                    ),
                );
            }
            let query = ui.add(
                widgets::text_input(&mut self.query)
                    .hint_text(localized(
                        language,
                        "Type a command, tool, or workflow…",
                        "输入命令、工具或工作流…",
                    ))
                    .desired_width(f32::INFINITY),
            );
            if self.needs_focus {
                query.request_focus();
                self.needs_focus = false;
            }
            if query.changed() {
                self.selected = 0;
                self.scroll_to_selection = true;
            }
            ui.add_space(8.0);

            let matches = command_matches(&self.query, language);
            let clamped_selection = self.selected.min(matches.len().saturating_sub(1));
            if clamped_selection != self.selected {
                self.selected = clamped_selection;
                self.scroll_to_selection = true;
            }
            let scroll_to_selection = self.scroll_to_selection;
            if matches.is_empty() {
                widgets::info_banner(
                    ui,
                    localized(language, "No Matching Commands", "没有匹配的命令"),
                    localized(
                        language,
                        "Try a feature name such as process, compare, layout, or script.",
                        "可以尝试输入进程、比较、布局或脚本等功能名称。",
                    ),
                );
            } else {
                let result_height = command_palette_result_height(ui.available_height());
                widgets::list_scroll(ui, "command_palette_results", result_height, |ui| {
                    for (index, command) in matches.iter().copied().enumerate() {
                        let disabled_reason = disabled_reason(availability, command);
                        let response = command_palette_row(
                            ui,
                            command,
                            language,
                            index == self.selected,
                            disabled_reason.is_none(),
                            colors,
                        );
                        let response = if let Some(reason) = disabled_reason {
                            response.on_hover_text(reason)
                        } else {
                            response
                        };
                        if scroll_to_selection && index == self.selected {
                            response
                                .scroll_to_me_animation(None, egui::style::ScrollAnimation::none());
                        }
                        if response.clicked() && disabled_reason.is_none() {
                            selected_command = Some(command);
                        }
                    }
                });
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(localized(
                        language,
                        "↑↓ Navigate   Enter Run   Esc Close",
                        "↑↓ 导航   Enter 运行   Esc 关闭",
                    ))
                    .small()
                    .color(colors.text_secondary),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            matches.len(),
                            localized(language, "commands", "条命令")
                        ))
                        .small()
                        .color(colors.text_secondary),
                    );
                });
            });
        });

        self.scroll_to_selection = false;
        self.open = visible;
        if selected_command.is_some() {
            self.open = false;
        }
        selected_command
    }
}

fn disabled_reason(
    availability: &[(AppCommand, Option<&'static str>)],
    command: AppCommand,
) -> Option<&'static str> {
    availability
        .iter()
        .find_map(|(candidate, reason)| (*candidate == command).then_some(*reason))
        .flatten()
}

fn command_palette_result_height(remaining: f32) -> f32 {
    // One footer row, its top margin and item spacing.
    (remaining - 54.0).max(48.0)
}

fn command_palette_row(
    ui: &mut egui::Ui,
    command: AppCommand,
    language: Language,
    selected: bool,
    enabled: bool,
    colors: theme::Colors,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), sense);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, command.title(language))
    });
    let fill = if selected {
        colors.accent_soft
    } else if response.hovered() && enabled {
        colors.surface_alt
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter().rect(
        rect,
        4.0,
        fill,
        Stroke::new(
            1.0,
            if selected || response.has_focus() {
                colors.accent
            } else {
                egui::Color32::TRANSPARENT
            },
        ),
        egui::StrokeKind::Inside,
    );
    let text_color = if enabled {
        colors.text
    } else {
        colors.text_secondary.gamma_multiply(0.65)
    };
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.top() + 9.0),
        egui::Align2::LEFT_TOP,
        command.title(language),
        FontId::proportional(14.0),
        text_color,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.bottom() - 8.0),
        egui::Align2::LEFT_BOTTOM,
        localized_command_category(language, command.category()),
        FontId::proportional(11.0),
        colors.text_secondary,
    );
    if !command.shortcut().is_empty() {
        ui.painter().text(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            command.shortcut(),
            FontId::monospace(11.0),
            colors.text_secondary,
        );
    }
    response
}

fn localized_command_category(language: Language, category: &'static str) -> &'static str {
    match (language, category) {
        (Language::SimplifiedChinese, "File") => "文件",
        (Language::SimplifiedChinese, "Edit") => "编辑",
        (Language::SimplifiedChinese, "Search") => "搜索",
        (Language::SimplifiedChinese, "Tools") => "工具",
        (Language::SimplifiedChinese, "View") => "视图",
        (Language::SimplifiedChinese, "Help") => "帮助",
        _ => category,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_height_reserves_footer_after_measuring_the_search_field() {
        assert_eq!(command_palette_result_height(95.0), 48.0);
        assert_eq!(command_palette_result_height(230.0), 176.0);
        assert_eq!(command_palette_result_height(350.0), 296.0);
    }

    #[test]
    fn unavailable_command_reason_is_resolved_by_identity() {
        let availability = [
            (AppCommand::Undo, Some("nothing to undo")),
            (AppCommand::OpenFile, None),
        ];
        assert_eq!(
            disabled_reason(&availability, AppCommand::Undo),
            Some("nothing to undo")
        );
        assert_eq!(disabled_reason(&availability, AppCommand::OpenFile), None);
    }
}
