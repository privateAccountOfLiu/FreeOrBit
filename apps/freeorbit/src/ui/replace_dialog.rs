use super::{
    controls as widgets,
    i18n::{Language, localized},
    navigation::{NavigationState, SearchMode},
    theme,
};
use eframe::egui::{self, RichText, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReplaceAction {
    FindNext,
    ReplaceCurrent,
    ReplaceAll,
}

pub(crate) fn show(
    context: &egui::Context,
    language: Language,
    state: &mut NavigationState,
) -> Option<ReplaceAction> {
    if !state.show_replace {
        return None;
    }
    let mut open = state.show_replace;
    let mut action = None;
    widgets::dialog_window(
        context,
        localized(language, "Find and Replace", "查找和替换"),
        &mut open,
        Vec2::new(460.0, 430.0),
    )
    .show(context, |ui| {
        widgets::dialog_header(
            ui,
            localized(language, "Find and replace", "查找和替换"),
            localized(
                language,
                "Replace one result or every non-overlapping match in the active document.",
                "替换当前结果，或替换活动文档中的所有非重叠匹配项。",
            ),
        );
        widgets::card(ui, |ui| {
            egui::Grid::new("replace_grid")
                .num_columns(2)
                .spacing([12.0, 10.0])
                .show(ui, |ui| {
                    widgets::form_label(ui, localized(language, "Find", "查找"));
                    ui.add(widgets::text_input(&mut state.search_text).desired_width(300.0));
                    ui.end_row();
                    widgets::form_label(ui, localized(language, "Replace with", "替换为"));
                    ui.add(widgets::text_input(&mut state.replace_text).desired_width(300.0));
                    ui.end_row();
                    widgets::form_label(ui, localized(language, "Mode", "模式"));
                    let mode_text = match state.search_mode {
                        SearchMode::Hex => super::i18n::text(ui.ctx(), "Hex bytes"),
                        SearchMode::Ascii => super::i18n::text(ui.ctx(), "ASCII text"),
                    };
                    widgets::combo(
                        ui,
                        "replace_mode",
                        localized(language, "Replacement mode", "替换模式"),
                        &mut state.search_mode,
                        mode_text,
                        &[
                            (SearchMode::Hex, super::i18n::text(ui.ctx(), "Hex bytes")),
                            (SearchMode::Ascii, super::i18n::text(ui.ctx(), "ASCII text")),
                        ],
                        140.0,
                    );
                    ui.end_row();
                });
            ui.add_space(8.0);
            ui.label(
                RichText::new(super::i18n::text(
                    ui.ctx(),
                    "Hex replacement accepts bytes such as 90 FF; an empty value deletes matches.",
                ))
                .small()
                .color(theme::colors(context).text_secondary),
            );
        });
        widgets::action_bar(ui, |ui| {
            if ui
                .add(widgets::primary_action_button(
                    ui,
                    super::i18n::text(ui.ctx(), "Replace all"),
                ))
                .clicked()
            {
                action = Some(ReplaceAction::ReplaceAll);
            }
            if ui
                .add(widgets::secondary_action_button(
                    ui,
                    super::i18n::text(ui.ctx(), "Replace current"),
                ))
                .clicked()
            {
                action = Some(ReplaceAction::ReplaceCurrent);
            }
            if ui
                .add(widgets::secondary_action_button(
                    ui,
                    super::i18n::text(ui.ctx(), "Find next"),
                ))
                .clicked()
            {
                action = Some(ReplaceAction::FindNext);
            }
        });
    });
    state.show_replace = open;
    action
}
