use super::{controls as widgets, i18n::Language};
use crate::{command_registry::AppCommand, ui::i18n::localized};
use eframe::egui::{self, RichText};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchMode {
    #[default]
    Hex,
    Ascii,
}

#[derive(Debug, Default)]
pub(crate) struct NavigationState {
    pub(crate) goto_text: String,
    pub(crate) goto_focus_pending: bool,
    pub(crate) goto_history: Vec<String>,
    pub(crate) search_text: String,
    pub(crate) search_mode: SearchMode,
    pub(crate) replace_text: String,
    pub(crate) show_replace: bool,
}

impl NavigationState {
    pub(crate) fn with_goto_history(goto_history: Vec<String>) -> Self {
        Self {
            goto_history,
            ..Self::default()
        }
    }

    pub(crate) fn request_goto_focus(&mut self) {
        self.goto_focus_pending = true;
    }

    pub(crate) fn open_replace(&mut self) {
        self.show_replace = true;
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ToolbarCapabilities {
    pub(crate) export_only: bool,
    pub(crate) can_undo: bool,
    pub(crate) can_redo: bool,
    pub(crate) has_search_results: bool,
    pub(crate) search_result_count: usize,
    pub(crate) active_search_result: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolbarAction {
    Command(AppCommand),
    GoTo,
    Search,
    OpenCommandPalette,
}

pub(crate) fn toolbar(
    ui: &mut egui::Ui,
    language: Language,
    state: &mut NavigationState,
    capabilities: ToolbarCapabilities,
) -> Option<ToolbarAction> {
    use widgets::{Icon, tool_button};
    let mut action = None;
    ui.horizontal(|ui| {
        let width = ui.available_width();
        let compact = width < 710.0;
        ui.spacing_mut().item_spacing.x = 3.0;
        let command = |ui: &mut egui::Ui, icon, cmd: AppCommand, enabled: bool| {
            let label = if cmd == AppCommand::Save && capabilities.export_only {
                localized(language, "Export source copy", "导出源副本")
            } else {
                cmd.title(language)
            };
            let hint = if cmd.shortcut().is_empty() {
                label.to_owned()
            } else {
                format!("{label}  {}", cmd.shortcut())
            };
            ui.add_enabled_ui(enabled, |ui| tool_button(ui, icon, &hint, false))
                .inner
                .clicked()
        };
        for (icon, cmd) in [
            (Icon::New, AppCommand::NewDocument),
            (Icon::Open, AppCommand::OpenFile),
            (Icon::Save, AppCommand::Save),
        ] {
            if command(ui, icon, cmd, true) {
                action = Some(ToolbarAction::Command(cmd));
            }
        }
        ui.separator();
        if !compact {
            for (icon, cmd, enabled) in [
                (Icon::Undo, AppCommand::Undo, capabilities.can_undo),
                (Icon::Redo, AppCommand::Redo, capabilities.can_redo),
            ] {
                if command(ui, icon, cmd, enabled) {
                    action = Some(ToolbarAction::Command(cmd));
                }
            }
            ui.separator();
        }
        let field = if compact {
            ((width - 231.0) * 0.5).clamp(54., 233.)
        } else {
            ((width - 522.0) * 0.46).clamp(84., 240.)
        };
        let address = ui.add(
            widgets::text_input(&mut state.goto_text)
                .id_salt("goto_address_field")
                .desired_width(field)
                .hint_text(if field < 130.0 {
                    localized(language, "Go to…", "转到…")
                } else {
                    localized(language, "Go to address…", "转到地址…")
                }),
        );
        if state.goto_focus_pending {
            state.goto_focus_pending = false;
            address.request_focus();
        }
        if command(ui, Icon::GoTo, AppCommand::GoToAddress, true)
            || address.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
        {
            action = Some(ToolbarAction::GoTo);
        }
        if !compact {
            let history = ui
                .add_enabled_ui(!state.goto_history.is_empty(), |ui| {
                    tool_button(
                        ui,
                        Icon::History,
                        localized(language, "Address history", "地址历史"),
                        false,
                    )
                })
                .inner;
            egui::Popup::menu(&history).width(202.0).show(|ui| {
                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .show(ui, |ui| {
                        for item in &state.goto_history {
                            if ui
                                .add(egui::Button::new(item).truncate())
                                .on_hover_text(item)
                                .clicked()
                            {
                                state.goto_text.clone_from(item);
                                action = Some(ToolbarAction::GoTo);
                                ui.close();
                            }
                        }
                    });
            });
            // Keep the search group flush with the panel controls on wide screens.
            // Reserve space for the match index only when there is room for it.
            let remaining = ui.available_width() - (field * 1.12 + 261.);
            let badge = if capabilities.search_result_count > 0 && remaining >= 108. {
                108.
            } else {
                0.
            };
            if remaining > badge {
                ui.add_space(remaining - badge);
            }
            ui.separator();
            let hex = super::i18n::text(ui.ctx(), "Hex");
            let mode = match state.search_mode {
                SearchMode::Hex => hex,
                SearchMode::Ascii => "ASCII",
            };
            widgets::combo(
                ui,
                "search_mode",
                localized(language, "Search mode", "搜索模式"),
                &mut state.search_mode,
                mode,
                &[(SearchMode::Hex, hex), (SearchMode::Ascii, "ASCII")],
                96.0,
            );
        }
        let search = ui.add(
            widgets::text_input(&mut state.search_text)
                .id_salt("search_text_field")
                .desired_width(if compact { field } else { field * 1.12 })
                .hint_text(if compact {
                    match state.search_mode {
                        SearchMode::Hex => localized(language, "Find hex…", "查找字节…"),
                        SearchMode::Ascii => localized(language, "Find ASCII…", "查找文本…"),
                    }
                } else {
                    localized(language, "Find bytes or text…", "查找字节或文本…")
                }),
        );
        if tool_button(
            ui,
            Icon::Search,
            localized(language, "Search document", "搜索文档"),
            false,
        )
        .clicked()
            || search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
        {
            action = Some(ToolbarAction::Search);
        }
        if compact {
            let more = tool_button(
                ui,
                Icon::More,
                localized(language, "More toolbar commands", "更多工具栏命令"),
                false,
            );
            egui::Popup::menu(&more).show(|ui| {
                egui::ScrollArea::vertical()
                    .max_height((ui.ctx().content_rect().height() - 108.0).clamp(110.0, 500.0))
                    .show(ui, |ui| {
                        ui.set_min_width(175.0);
                        overflow_menu(ui, language, state, capabilities, &mut action);
                    });
            });
        } else {
            if capabilities.search_result_count > 0 && ui.available_width() > 207.0 {
                let count = capabilities.search_result_count;
                let badge = capabilities
                    .active_search_result
                    .map_or_else(|| count.to_string(), |i| format!("{}/{count}", i + 1));
                ui.label(
                    RichText::new(badge)
                        .monospace()
                        .small()
                        .color(super::theme::colors(ui.ctx()).accent),
                )
                .on_hover_text(localized(
                    language,
                    "Active match / total search results",
                    "当前匹配项 / 搜索结果总数",
                ));
            }
            for (icon, cmd) in [
                (Icon::Previous, AppCommand::PreviousResult),
                (Icon::Next, AppCommand::NextResult),
            ] {
                if command(ui, icon, cmd, capabilities.has_search_results) {
                    action = Some(ToolbarAction::Command(cmd));
                }
            }
            ui.separator();
            if command(ui, Icon::Compare, AppCommand::CompareFiles, true) {
                action = Some(ToolbarAction::Command(AppCommand::CompareFiles));
            }
        }
    });
    action
}

fn overflow_menu(
    ui: &mut egui::Ui,
    language: Language,
    state: &mut NavigationState,
    capabilities: ToolbarCapabilities,
    action: &mut Option<ToolbarAction>,
) {
    command_menu_item(
        ui,
        capabilities.can_undo,
        localized(language, "Undo", "撤销"),
        AppCommand::Undo,
        action,
    );
    command_menu_item(
        ui,
        capabilities.can_redo,
        localized(language, "Redo", "重做"),
        AppCommand::Redo,
        action,
    );
    if !state.goto_history.is_empty() {
        ui.menu_button(
            localized(language, "Address History", "地址历史"),
            |ui| {
                for address in state.goto_history.clone() {
                    if ui.button(&address).clicked() {
                        state.goto_text = address;
                        *action = Some(ToolbarAction::GoTo);
                        ui.close();
                    }
                }
            },
        );
    }
    ui.separator();
    ui.label(
        RichText::new(localized(language, "Search Mode", "搜索模式"))
            .small()
            .color(super::theme::colors(ui.ctx()).text_secondary),
    );
    ui.selectable_value(
        &mut state.search_mode,
        SearchMode::Hex,
        super::i18n::text(ui.ctx(), "Hex"),
    );
    ui.selectable_value(&mut state.search_mode, SearchMode::Ascii, "ASCII");
    ui.separator();
    command_menu_item(
        ui,
        capabilities.has_search_results,
        localized(language, "Previous Result", "上一个结果"),
        AppCommand::PreviousResult,
        action,
    );
    command_menu_item(
        ui,
        capabilities.has_search_results,
        localized(language, "Next Result", "下一个结果"),
        AppCommand::NextResult,
        action,
    );
    command_menu_item(
        ui,
        true,
        localized(language, "Find & Replace…", "查找和替换…"),
        AppCommand::FindReplace,
        action,
    );
    command_menu_item(
        ui,
        true,
        localized(language, "Compare Files…", "比较文件…"),
        AppCommand::CompareFiles,
        action,
    );
    ui.separator();
    if ui
        .add(
            egui::Button::new(localized(language, "Command Palette…", "命令面板…"))
                .shortcut_text("Ctrl+Shift+P"),
        )
        .clicked()
    {
        *action = Some(ToolbarAction::OpenCommandPalette);
        ui.close();
    }
}

fn command_menu_item(
    ui: &mut egui::Ui,
    enabled: bool,
    label: &'static str,
    command: AppCommand,
    action: &mut Option<ToolbarAction>,
) {
    if ui
        .add_enabled(
            enabled,
            egui::Button::new(label).shortcut_text(command.shortcut()),
        )
        .clicked()
    {
        *action = Some(ToolbarAction::Command(command));
        ui.close();
    }
}

pub(crate) fn parse_replacement(mode: SearchMode, text: &str) -> Result<Vec<u8>, String> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    match mode {
        SearchMode::Ascii => {
            if let Some((index, _)) = text
                .char_indices()
                .find(|(_, character)| !character.is_ascii())
            {
                Err(format!(
                    "ASCII replacement contains a non-ASCII character at byte {index}"
                ))
            } else {
                Ok(text.as_bytes().to_vec())
            }
        }
        SearchMode::Hex => {
            let compact: String = text
                .chars()
                .filter(|character| !character.is_ascii_whitespace())
                .collect();
            if !compact.len().is_multiple_of(2) {
                return Err("Hex replacement must contain complete bytes".to_owned());
            }
            if let Some(character) = compact
                .chars()
                .find(|character| !character.is_ascii_hexdigit())
            {
                return Err(format!(
                    "Hex replacement contains invalid character '{character}'"
                ));
            }
            (0..compact.len())
                .step_by(2)
                .map(|index| {
                    u8::from_str_radix(&compact[index..index + 2], 16)
                        .map_err(|error| error.to_string())
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_parser_follows_explicit_mode() {
        assert_eq!(parse_replacement(SearchMode::Ascii, "AB").unwrap(), b"AB");
        assert_eq!(parse_replacement(SearchMode::Hex, "AB").unwrap(), [0xAB]);
        assert!(parse_replacement(SearchMode::Hex, "").unwrap().is_empty());
        assert!(parse_replacement(SearchMode::Hex, "A").is_err());
        assert!(parse_replacement(SearchMode::Ascii, "\u{4E2D}").is_err());
    }
}
