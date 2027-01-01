use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui;
use freeorbit_windows::{
    AssociationStatus, PRESET_EXTENSIONS, apply_association_changes, is_open_with_registered,
    query_association, register_open_with, unregister_open_with,
};

#[derive(Debug)]
pub(crate) struct WindowsIntegration {
    open_with_registered: bool,
    associations_open: bool,
    rows: Vec<(String, Result<AssociationStatus, String>)>,
    column_widths: Vec<f32>,
    debug_confirmation_open: bool,
}

impl Default for WindowsIntegration {
    fn default() -> Self {
        Self {
            open_with_registered: is_open_with_registered(),
            associations_open: false,
            rows: Vec::new(),
            column_widths: Vec::new(),
            debug_confirmation_open: false,
        }
    }
}

impl WindowsIntegration {
    pub(crate) fn open_with_registered(&self) -> bool {
        self.open_with_registered
    }

    pub(crate) fn open_associations(&mut self) {
        self.refresh_rows();
        self.associations_open = true;
    }

    pub(crate) fn preview_associations(&mut self, rows: Vec<(String, AssociationStatus)>) {
        self.rows = rows
            .into_iter()
            .map(|(name, status)| (name, Ok(status)))
            .collect();
        self.associations_open = true;
    }

    pub(crate) fn request_debug_privilege(&mut self) {
        self.debug_confirmation_open = true;
    }

    pub(crate) fn toggle_open_with(&mut self, language: Language) -> Result<String, String> {
        if self.open_with_registered {
            unregister_open_with().map_err(|error| error.to_string())?;
        } else {
            let executable = std::env::current_exe().map_err(|error| error.to_string())?;
            register_open_with(&executable).map_err(|error| error.to_string())?;
        }
        self.open_with_registered = is_open_with_registered();
        Ok(if self.open_with_registered {
            localized(
                language,
                "Added 'Open with FreeOrBit' to Explorer",
                "已在右键菜单添加“用 FreeOrBit 打开”",
            )
            .to_owned()
        } else {
            localized(
                language,
                "Removed 'Open with FreeOrBit' from Explorer",
                "已移除右键菜单中的“用 FreeOrBit 打开”",
            )
            .to_owned()
        })
    }

    pub(crate) fn apply_associations(&mut self, changes: &[(String, bool)]) -> Result<(), String> {
        let executable = std::env::current_exe().map_err(|error| error.to_string())?;
        let result = apply_association_changes(changes, &executable);
        // Earlier rows can have succeeded even when a later registration failed.
        self.refresh_rows();
        result.map_err(|error| error.to_string())
    }

    fn changes(&self, enabled: bool) -> Vec<(String, bool)> {
        self.rows
            .iter()
            .filter_map(|(ext, status)| {
                let checked = status.as_ref().ok()? == &AssociationStatus::Ours;
                (checked != enabled).then(|| (ext.clone(), enabled))
            })
            .collect()
    }

    pub(crate) fn show_associations(
        &mut self,
        context: &egui::Context,
        language: Language,
    ) -> Vec<(String, bool)> {
        if !self.associations_open {
            return Vec::new();
        }
        let mut open = true;
        let mut toggles = Vec::new();
        widgets::dialog_window(
            context,
            localized(language, "File Associations", "文件关联"),
            &mut open,
            egui::vec2(520.0, 480.0),
        )
        .id(egui::Id::new("file_association_dialog"))
        .hscroll(false).vscroll(false)
        .show(context, |ui| {
            let detail = localized(
                language,
                "Changes apply immediately to your account. Windows default app settings take precedence.",
                "更改立即生效，仅影响当前账户。Windows 的默认应用设置优先。",
            );
            let text = egui::RichText::new(detail).size(12.).color(theme::colors(context).text_secondary);
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(4.);
            let mut refresh = false;
            ui.horizontal_wrapped(|ui| {
                for (enabled,label) in [
                    (true,localized(language,"Select all","全选")),
                    (false,localized(language,"Clear all","全部取消")),
                ] {
                    let changes = self.changes(enabled);
                    if ui.add_enabled(!changes.is_empty(),widgets::button(label)).clicked() {
                        toggles = changes;
                    }
                }
                refresh = ui.add(widgets::button(localized(language,"Refresh","刷新"))).clicked();
                let count=self.rows.iter()
                    .filter(|(_,s)|matches!(s,Ok(AssociationStatus::Ours))).count();
                let summary=format!("{count} / {}", self.rows.len());
                ui.label(egui::RichText::new(summary).monospace().size(12.));
            });
            if refresh { self.refresh_rows(); }
            ui.add_space(4.);
            ui.spacing_mut().scroll = widgets::vertical_scroll_style();
            ui.spacing_mut().item_spacing.y = 0.;
            let table = widgets::tree_grid::TableLayout::show_header(
                ui,
                &association_columns(language),
                &mut self.column_widths,
                [egui::Align::Min, egui::Align::Min, egui::Align::Center],
            );
            let height = ui.available_height().max(1.);
            widgets::list_scroll(ui,"file_associations",height,|ui| {
                ui.spacing_mut().item_spacing.y=0.;
                for (index, (ext,status)) in self.rows.iter().enumerate(){
                    if association_row(ui, &table, index, ext, status, language) {
                        toggles.push((ext.clone(), !matches!(status,Ok(AssociationStatus::Ours))));
                    }
                }
            });
        });
        self.associations_open = open;
        toggles
    }

    pub(crate) fn show_debug_confirmation(
        &mut self,
        context: &egui::Context,
        language: Language,
    ) -> bool {
        if !self.debug_confirmation_open {
            return false;
        }
        let mut open = true;
        let mut enable = false;
        let mut cancel = false;
        let colors = theme::colors(context);
        widgets::dialog_window(
            context,
            crate::ui::i18n::localized(
                language,
                "Enable SeDebugPrivilege",
                "启用 SeDebugPrivilege",
            ),
            &mut open,
            egui::vec2(560.0, 420.0),
        )
        .show(context, |ui| {
            widgets::dialog_header(
                ui,
                crate::ui::i18n::localized(
                    language,
                    "Allow broader process inspection",
                    "允许检查更多进程",
                ),
                crate::ui::i18n::localized(
                    language,
                    "Enable this Windows privilege for the current FreeOrBit run only.",
                    "仅在本次 FreeOrBit 运行期间启用此 Windows 权限。",
                ),
            );
            widgets::card(ui, |ui| {
                widgets::section_header(
                    ui,
                    crate::ui::i18n::localized(
                        language,
                        "EXPLICIT DEBUG CAPABILITY",
                        "显式调试能力",
                    ),
                );
                ui.label(
                    egui::RichText::new(crate::ui::i18n::text(
                        ui.ctx(),
                        "This widens which Windows processes the current FreeOrBit instance may inspect.",
                    ))
                    .strong()
                    .color(colors.warning),
                );
                ui.label(crate::ui::i18n::text(
                    ui.ctx(),
                    "It does not acquire target handles now, does not persist across restart, and does not bypass controlled-write confirmation, race checks, verification or audit.",
                ));
                ui.label(crate::ui::i18n::text(
                    ui.ctx(),
                    "Administrator tokens may still lack this privilege; Windows will report that explicitly.",
                ));
            });
            widgets::action_bar(ui, |ui| {
                if ui
                    .add(widgets::primary_action_button(
                        ui,
                        crate::ui::i18n::text(ui.ctx(), "Enable for this run"),
                    ))
                    .clicked()
                {
                    enable = true;
                }
                if ui
                    .add(widgets::secondary_action_button(
                        ui,
                        crate::ui::i18n::text(ui.ctx(), "Cancel"),
                    ))
                    .clicked()
                {
                    cancel = true;
                }
            });
        });
        if enable || cancel {
            open = false;
        }
        self.debug_confirmation_open = open;
        enable
    }

    fn refresh_rows(&mut self) {
        self.rows = PRESET_EXTENSIONS
            .iter()
            .map(|ext| {
                let status = query_association(ext).map_err(|error| error.to_string());
                ((*ext).to_owned(), status)
            })
            .collect();
    }
}

fn association_row(
    ui: &mut egui::Ui,
    table: &widgets::tree_grid::TableLayout<3>,
    index: usize,
    ext: &str,
    status: &Result<AssociationStatus, String>,
    language: Language,
) -> bool {
    let colors = theme::colors(ui.ctx());
    let checked = matches!(status, Ok(AssociationStatus::Ours));
    let (label, ink) = match status {
        Ok(s) => (
            association_status_text(language, s),
            if checked {
                colors.accent
            } else {
                colors.text_secondary
            },
        ),
        Err(_) => (
            localized(language, "Read failed", "读取失败").to_owned(),
            colors.error,
        ),
    };
    let response = widgets::tree_grid::begin_row_with_id(
        ui,
        ui.make_persistent_id(("association", ext)),
        table.width,
        30.,
        false,
        index % 2 == 1,
        colors,
    );
    let row = response.rect;
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, status.is_ok(), checked, ext)
    });
    table.paint(
        ui.painter(),
        row,
        0,
        ext,
        egui::FontId::monospace(13.),
        colors.text,
    );
    table.paint(
        ui.painter(),
        row,
        1,
        &label,
        egui::FontId::proportional(12.),
        ink,
    );
    if let Err(error) = status {
        response.on_hover_text(error);
        return false;
    }
    let center = egui::pos2(
        row.left() + table.offsets[2] + table.widths[2] * 0.5,
        row.center().y,
    );
    widgets::paint_checkbox(
        ui,
        egui::Rect::from_center_size(center, egui::Vec2::splat(16.)),
        checked,
        &response,
    );
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{ext} · {label}"))
        .clicked()
}

fn association_columns(language: Language) -> [widgets::tree_grid::ColumnSpec; 3] {
    let titles = if language == Language::SimplifiedChinese {
        ["扩展名", "注册的处理程序", "关联"]
    } else {
        ["Extension", "Registered handler", "Use"]
    };
    [
        widgets::tree_grid::ColumnSpec {
            title: titles[0],
            default_width: 110.0,
            min_width: 76.0,
            flex: false,
        },
        widgets::tree_grid::ColumnSpec {
            title: titles[1],
            default_width: 220.0,
            min_width: 120.0,
            flex: true,
        },
        widgets::tree_grid::ColumnSpec {
            title: titles[2],
            default_width: 72.0,
            min_width: 56.0,
            flex: false,
        },
    ]
}

fn association_status_text(language: Language, status: &AssociationStatus) -> String {
    match status {
        AssociationStatus::Ours => {
            crate::ui::i18n::localized(language, "opens with FreeOrBit", "已关联 FreeOrBit")
                .to_owned()
        }
        AssociationStatus::Other(program) => program.clone(),
        AssociationStatus::Free => {
            crate::ui::i18n::localized(language, "unassociated", "未关联").to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_skips_unreadable_and_unchanged_rows() {
        let panel = WindowsIntegration {
            rows: vec![
                (".bin".into(), Ok(AssociationStatus::Ours)),
                (".hex".into(), Ok(AssociationStatus::Other("Viewer".into()))),
                (".dat".into(), Err("read denied".into())),
            ],
            ..Default::default()
        };
        assert_eq!(panel.changes(true), [(".hex".into(), true)]);
        assert_eq!(panel.changes(false), [(".bin".into(), false)]);
    }

    #[test]
    fn association_status_text_is_localized_without_shell_state() {
        assert_eq!(
            association_status_text(Language::English, &AssociationStatus::Ours),
            "opens with FreeOrBit"
        );
        assert!(
            association_status_text(
                Language::SimplifiedChinese,
                &AssociationStatus::Other("Legacy.Viewer".to_owned())
            )
            .contains("Legacy.Viewer")
        );
    }

    #[test]
    fn association_columns_keep_the_handler_column_flexible() {
        let columns = association_columns(Language::English);
        assert!(!columns[0].flex);
        assert!(columns[1].flex);
        assert!(!columns[2].flex);
    }
}
