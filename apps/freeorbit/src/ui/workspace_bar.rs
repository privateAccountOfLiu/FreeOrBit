//! The document switcher and workspace commands share one bounded row.
use super::{
    controls::{Icon, tool_button},
    dock::{DockTab, LayoutMode},
    document_tabs::{self, TabAction, TabView},
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, RichText};

pub(crate) struct WorkspaceBar<'a> {
    pub language: Language,
    pub tabs: &'a [TabView<'a>],
    pub active: usize,
    pub single: Option<DockTab>,
    pub visible: &'a [DockTab],
    pub mode: LayoutMode,
    pub source: &'a str,
    pub size: &'a str,
    pub read_only: bool,
    pub scanning: bool,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Action {
    Document(TabAction),
    Panel(DockTab),
    Layout(LayoutMode),
}

pub(crate) fn show(ui: &mut egui::Ui, view: WorkspaceBar<'_>) -> Option<Action> {
    let mut action = None;
    let lang = view.language;
    let colors = theme::colors(ui.ctx());
    ui.horizontal(|ui| {
        let single = view.single;
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.spacing_mut().button_padding = egui::vec2(7.0, 3.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let switcher =
                single.map_or(localized(lang, "Panels", "面板"), |tab| tab.title(lang));
            egui::ComboBox::from_id_salt("workspace_panels")
                .selected_text(switcher)
                .width(66.0)
                .height((ui.ctx().content_rect().height() - 152.0).clamp(100.0, 460.0))
                .show_ui(ui, |ui| {
                    ui.set_min_width(176.0);
                    for (mode, title) in [
                        (
                            LayoutMode::Auto,
                            localized(lang, "Automatic layout", "自动布局"),
                        ),
                        (
                            LayoutMode::Split,
                            localized(lang, "Split panes", "分栏布局"),
                        ),
                        (
                            LayoutMode::Focus,
                            localized(lang, "Single panel", "单面板布局"),
                        ),
                    ] {
                        if ui.selectable_label(view.mode == mode, title).clicked() {
                            action = Some(Action::Layout(mode));
                            ui.close();
                        }
                    }
                    ui.separator();
                    for tab in
                        std::iter::once(DockTab::Documents).chain(DockTab::ALL.iter().copied())
                    {
                        if ui
                            .selectable_label(view.visible.contains(&tab), tab.title(lang))
                            .clicked()
                        {
                            action = Some(Action::Panel(tab));
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(localized(lang, "Switch panels or layout", "切换面板或布局"));
            if ui.available_width() >= 375.0 {
                for (tab, icon) in [
                    (DockTab::Checksum, Icon::Hash),
                    (DockTab::Inspector, Icon::Inspector),
                    (DockTab::Structure, Icon::Structure),
                    (DockTab::Documents, Icon::Hex),
                ] {
                    let hint = if tab == DockTab::Documents {
                        localized(lang, "Hex editor", "十六进制编辑器")
                    } else {
                        tab.title(lang)
                    };
                    if tool_button(ui, icon, hint, view.visible.contains(&tab)).clicked() {
                        action = Some(Action::Panel(tab));
                    }
                }
            }
            if view.scanning && ui.available_width() > 320.0 {
                ui.add(egui::Spinner::new().size(15.0))
                    .on_hover_text(localized(lang, "Analyzing…", "正在分析…"));
            }
            if view.read_only && ui.available_width() > 330.0 {
                ui.label(
                    RichText::new(localized(lang, "Read-only source", "只读数据源"))
                        .small()
                        .color(colors.warning),
                );
            }
            if !view.size.is_empty() && ui.available_width() >= 465.0 {
                ui.label(
                    RichText::new(view.size)
                        .monospace()
                        .size(12.0)
                        .color(colors.text_secondary),
                );
                ui.label(
                    RichText::new(view.source)
                        .size(12.0)
                        .color(colors.text_secondary),
                );
                ui.separator();
            }
            let width = ui.available_width().max(1.0);
            ui.allocate_ui_with_layout(
                egui::vec2(width, 34.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    if let Some(tab) = document_tabs::show(ui, lang, view.tabs, view.active) {
                        action = Some(Action::Document(tab));
                    }
                },
            );
        });
    });
    action
}
