use super::{controls as widgets, i18n::Language};
use eframe::egui;
use freeorbit_core::SessionId;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub(crate) struct TabView<'a> {
    pub(crate) session_id: SessionId,
    pub(crate) name: std::borrow::Cow<'a, str>,
    pub(crate) dirty: bool,
    pub(crate) path: Option<&'a Path>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TabAction {
    Activate(SessionId),
    Close(SessionId),
    CloseOthers(SessionId),
    CopyPath(PathBuf),
    RevealPath(PathBuf),
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    language: Language,
    tabs: &[TabView<'_>],
    active_tab: usize,
) -> Option<TabAction> {
    let mut action = None;
    let active = tabs.get(active_tab).map(|tab| tab.session_id);
    let id = ui.make_persistent_id("last_visible_session");
    let reveal = ui.data_mut(|data| {
        let changed = data.get_temp::<Option<SessionId>>(id) != Some(active);
        data.insert_temp(id, active);
        changed
    });
    ui.horizontal(|ui| {
        if tabs.len() > 1 {
            ui.menu_button(
                format!(
                    "{} ({})",
                    super::i18n::localized(language, "Tabs", "标签页"),
                    tabs.len()
                ),
                |ui| {
                    ui.set_min_width(260.0);
                    ui.set_max_width(320.0);
                    egui::ScrollArea::vertical()
                        .max_height(330.0)
                        .show(ui, |ui| {
                            for (index, tab) in tabs.iter().enumerate() {
                                let label = if tab.dirty {
                                    format!("{}  •", tab.name)
                                } else {
                                    tab.name.to_string()
                                };
                                if ui
                                    .add_sized(
                                        [ui.available_width(), 28.0],
                                        egui::Button::selectable(index == active_tab, label)
                                            .truncate(),
                                    )
                                    .on_hover_text(tab.name.as_ref())
                                    .clicked()
                                {
                                    action = Some(TabAction::Activate(tab.session_id));
                                    ui.close();
                                }
                            }
                        });
                },
            )
            .response
            .on_hover_text(super::i18n::localized(
                language,
                "Show all open tabs",
                "显示全部已打开的标签页",
            ));
            ui.separator();
        }
        egui::ScrollArea::horizontal()
            .id_salt("document_tabs")
            .min_scrolled_width(1.0)
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (index, tab) in tabs.iter().enumerate() {
                        let response = widgets::document_tab(
                            ui,
                            ("document_tab", tab.session_id),
                            &tab.name,
                            index == active_tab,
                            tab.dirty,
                        );
                        if reveal && index == active_tab {
                            response.response.scroll_to_me(None);
                        }
                        response.response.context_menu(|ui| {
                            if ui.button(super::i18n::text(ui.ctx(), "Close")).clicked() {
                                action = Some(TabAction::Close(tab.session_id));
                                ui.close();
                            }
                            if ui
                                .button(super::i18n::text(ui.ctx(), "Close Others"))
                                .clicked()
                            {
                                action = Some(TabAction::CloseOthers(tab.session_id));
                                ui.close();
                            }
                            if let Some(path) = tab.path {
                                if ui
                                    .button(super::i18n::text(ui.ctx(), "Copy Path"))
                                    .clicked()
                                {
                                    action = Some(TabAction::CopyPath(path.to_path_buf()));
                                    ui.close();
                                }
                                if ui
                                    .button(super::i18n::text(ui.ctx(), "Reveal in Explorer"))
                                    .clicked()
                                {
                                    action = Some(TabAction::RevealPath(path.to_path_buf()));
                                    ui.close();
                                }
                            } else {
                                for label in ["Copy Path", "Reveal in Explorer"] {
                                    ui.add_enabled(
                                        false,
                                        egui::Button::new(super::i18n::translate(language, label)),
                                    );
                                }
                            }
                        });
                        if response.activate {
                            action = Some(TabAction::Activate(tab.session_id));
                        }
                        if response.close {
                            action = Some(TabAction::Close(tab.session_id));
                        }
                    }
                    if tabs.is_empty() {
                        widgets::empty_tab_hint(
                            ui,
                            super::i18n::localized(
                                language,
                                "Open a file to begin",
                                "打开文件以开始",
                            ),
                        );
                    }
                });
            });
    });
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_identity_is_independent_of_position() {
        let first = SessionId::new();
        let second = SessionId::new();
        let tabs = [
            TabView {
                session_id: first,
                name: "a".into(),
                dirty: false,
                path: None,
            },
            TabView {
                session_id: second,
                name: "b".into(),
                dirty: true,
                path: None,
            },
        ];
        assert_ne!(tabs[0].session_id, tabs[1].session_id);
        assert_eq!(tabs[1].name, "b");
    }
}
