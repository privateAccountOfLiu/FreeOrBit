use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use freeorbit_core::{SessionId, format_bytes};

use super::{controls as widgets, i18n::Language, theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DocumentKind {
    Memory,
    File,
    Process,
    Device,
}

impl DocumentKind {
    fn icon(self) -> widgets::Icon {
        match self {
            Self::Memory => widgets::Icon::New,
            Self::File => widgets::Icon::Document,
            Self::Process => widgets::Icon::Analysis,
            Self::Device => widgets::Icon::Save,
        }
    }
}

pub(crate) struct DocumentView<'a> {
    pub(crate) session_id: SessionId,
    pub(crate) name: std::borrow::Cow<'a, str>,
    pub(crate) path: Option<&'a Path>,
    pub(crate) len: u64,
    pub(crate) dirty: bool,
    pub(crate) kind: DocumentKind,
    pub(crate) active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExplorerAction {
    Activate(SessionId),
    Close(SessionId),
    OpenRecent(PathBuf),
    RemoveRecent(PathBuf),
    Missing(PathBuf),
}

fn group_title(ui: &mut egui::Ui, title: &str, count: usize, icon: widgets::Icon) {
    let colors = theme::colors(ui.ctx());
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 29.), egui::Sense::hover());
    ui.painter().hline(
        r.x_range(),
        r.bottom(),
        egui::Stroke::new(1., colors.border),
    );
    widgets::paint_icon(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(r.left() + 13., r.center().y),
            egui::vec2(16., 16.),
        ),
        icon,
        colors.text_secondary,
    );
    widgets::tree_grid::paint_cell(
        ui.painter(),
        r,
        r.left() + 24.,
        (r.width() - 66.).max(1.),
        title,
        egui::FontId::proportional(13.),
        colors.text_secondary,
    );
    ui.painter().text(
        egui::pos2(r.right() - 7., r.center().y),
        egui::Align2::RIGHT_CENTER,
        count,
        egui::FontId::monospace(11.),
        colors.text_secondary,
    );
}

fn file_lines(
    ui: &egui::Ui,
    bounds: egui::Rect,
    path: Option<&Path>,
    icon: widgets::Icon,
    color: egui::Color32,
) -> egui::Rect {
    let mut first = bounds;
    if let Some(path) = path {
        first.max.y = first.top() + 22.;
        let mut second = bounds;
        second.min.y = first.bottom() - 3.;
        let folder = path.parent().unwrap_or(path).to_string_lossy();
        let width = (second.width() - 32.).max(1.);
        let folder = folder.strip_prefix(r"\\?\").unwrap_or(&folder);
        let label = widgets::tree_grid::elide_middle(folder, (width / 6.4) as usize);
        widgets::tree_grid::paint_cell(
            ui.painter(),
            second,
            second.left() + 24.,
            width,
            &label,
            egui::FontId::monospace(11.),
            theme::colors(ui.ctx()).text_secondary,
        );
    }
    widgets::paint_icon(
        ui.painter(),
        egui::Rect::from_center_size(
            egui::pos2(first.left() + 13., first.center().y),
            egui::vec2(16., 16.),
        ),
        icon,
        color,
    );
    first
}

pub(crate) fn show(
    ui: &mut egui::Ui,
    language: Language,
    documents: &[DocumentView<'_>],
    recent_files: &[PathBuf],
) -> Option<ExplorerAction> {
    let colors = theme::colors(ui.ctx());
    let mut action = None;
    widgets::panel_scroll(ui, "explorer", |ui| {
        ui.spacing_mut().item_spacing.y = 2.;
        group_title(
            ui,
            super::i18n::localized(language, "Open documents", "已打开文档"),
            documents.len(),
            widgets::Icon::Open,
        );
        for document in documents {
            let response = widgets::tree_grid::begin_row(
                ui,
                ui.available_width(),
                if document.path.is_some() { 40. } else { 28. },
                document.active,
                false,
                colors,
            );
            let rect = file_lines(
                ui,
                response.rect,
                document.path,
                document.kind.icon(),
                if document.active {
                    colors.accent
                } else {
                    colors.text_secondary
                },
            );
            let body = egui::FontId::proportional(13.);
            let small = egui::FontId::monospace(11.);
            let mut right = rect.right() - 8.0;
            if response.hovered() && !document.active {
                let close_rect = egui::Rect::from_center_size(
                    egui::pos2(right - 8.0, rect.center().y),
                    egui::vec2(16.0, 16.0),
                );
                let close = ui.interact(
                    close_rect,
                    ui.id().with(("explorer_close", document.session_id)),
                    egui::Sense::click(),
                );
                ui.painter().text(
                    close_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "×",
                    egui::FontId::proportional(12.0),
                    if close.hovered() {
                        colors.error
                    } else {
                        colors.text_secondary
                    },
                );
                if close.clicked() {
                    action = Some(ExplorerAction::Close(document.session_id));
                }
                right -= 20.0;
            }
            let size = format_bytes(document.len);
            let size_width = ui.fonts_mut(|fonts| {
                fonts
                    .layout_no_wrap(size.clone(), small.clone(), colors.text_secondary)
                    .size()
                    .x
            });
            ui.painter().text(
                egui::pos2(right, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                size,
                small.clone(),
                colors.text_secondary,
            );
            right -= size_width + 8.0;
            if document.kind == DocumentKind::Process {
                ui.painter().text(
                    egui::pos2(right, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "LIVE",
                    egui::FontId::proportional(10.0),
                    colors.success,
                );
                right -= 36.0;
            }
            if document.dirty {
                ui.painter().text(
                    egui::pos2(right, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "●",
                    small,
                    colors.warning,
                );
                right -= 14.0;
            }
            let name_width = (right - rect.left() - 26.0).max(1.0);
            let display_name =
                widgets::elide_to_width(ui, &document.name, name_width, body.clone(), colors.text);
            widgets::tree_grid::paint_cell(
                ui.painter(),
                rect,
                rect.left() + 26.0,
                name_width,
                &display_name,
                body,
                colors.text,
            );
            if let Some(path) = document.path {
                response.clone().on_hover_text(path.display().to_string());
            }
            if response.clicked() && action.is_none() {
                action = Some(ExplorerAction::Activate(document.session_id));
            }
        }

        ui.add_space(8.);
        group_title(
            ui,
            super::i18n::localized(language, "Recent files", "最近文件"),
            recent_files.len(),
            widgets::Icon::History,
        );
        if recent_files.is_empty() {
            ui.label(
                RichText::new(super::i18n::localized(
                    language,
                    "Files you open will appear here.",
                    "打开过的文件会显示在这里。",
                ))
                .small()
                .color(colors.text_secondary),
            );
        }
        for path in recent_files {
            recent_row(ui, path, colors, language, &mut action);
        }
    });
    action
}

fn recent_row(
    ui: &mut egui::Ui,
    path: &Path,
    colors: theme::Colors,
    language: Language,
    action: &mut Option<ExplorerAction>,
) {
    let exists = path.exists();
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let response =
        widgets::tree_grid::begin_row(ui, ui.available_width(), 40.0, false, false, colors);
    let rect = file_lines(
        ui,
        response.rect,
        Some(path),
        widgets::Icon::Document,
        if exists {
            colors.text_secondary
        } else {
            colors.warning
        },
    );
    let text_color = if exists {
        colors.text
    } else {
        colors.text_secondary
    };
    widgets::tree_grid::paint_cell(
        ui.painter(),
        rect,
        rect.left() + 24.,
        (rect.width() - 47.).max(1.),
        &widgets::tree_grid::elide_middle(&name, 48),
        egui::FontId::proportional(13.),
        text_color,
    );
    if response.hovered() {
        let remove_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 14.0, rect.center().y),
            egui::vec2(16.0, 16.0),
        );
        let remove = ui.interact(
            remove_rect,
            ui.id().with(("recent_remove", path)),
            egui::Sense::click(),
        );
        ui.painter().text(
            remove_rect.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            egui::FontId::proportional(12.0),
            if remove.hovered() {
                colors.error
            } else {
                colors.text_secondary
            },
        );
        if remove.clicked() {
            *action = Some(ExplorerAction::RemoveRecent(path.to_path_buf()));
        }
    }
    let tooltip = if exists {
        path.display().to_string()
    } else {
        format!(
            "{}\n{}",
            path.display(),
            super::i18n::localized(language, "File no longer exists", "文件已不存在")
        )
    };
    let response = response.on_hover_text(tooltip);
    if response.clicked() && action.is_none() {
        *action = Some(if exists {
            ExplorerAction::OpenRecent(path.to_path_buf())
        } else {
            ExplorerAction::Missing(path.to_path_buf())
        });
    }
}
