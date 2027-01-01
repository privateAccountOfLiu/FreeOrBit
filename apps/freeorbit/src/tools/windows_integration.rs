use crate::ui::{controls as widgets, i18n::Language, theme};
use eframe::egui;
use freeorbit_windows::{
    AssociationStatus, PRESET_EXTENSIONS, is_open_with_registered, query_association,
    refresh_shell_associations, register_association, register_open_with,
    remove_shared_registration, unregister_association, unregister_open_with,
};

#[derive(Debug)]
pub(crate) struct WindowsIntegration {
    open_with_registered: bool,
    associations_open: bool,
    rows: Vec<(String, AssociationStatus)>,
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
        self.rows = rows;
        self.associations_open = true;
    }

    pub(crate) fn request_debug_privilege(&mut self) {
        self.debug_confirmation_open = true;
    }

    pub(crate) fn toggle_open_with(&mut self) -> Result<String, String> {
        if self.open_with_registered {
            unregister_open_with().map_err(|error| error.to_string())?;
        } else {
            let executable = std::env::current_exe().map_err(|error| error.to_string())?;
            register_open_with(&executable).map_err(|error| error.to_string())?;
        }
        self.open_with_registered = is_open_with_registered();
        Ok(if self.open_with_registered {
            "Explorer 'Open with FreeOrBit' registered for the current user".to_owned()
        } else {
            "Explorer 'Open with FreeOrBit' removed".to_owned()
        })
    }

    pub(crate) fn set_association(&mut self, ext: &str, enabled: bool) -> Result<(), String> {
        if enabled {
            let executable = std::env::current_exe().map_err(|error| error.to_string())?;
            register_association(ext, &executable).map_err(|error| error.to_string())?;
        } else {
            unregister_association(ext).map_err(|error| error.to_string())?;
            if self.rows.iter().all(|(candidate, _)| {
                candidate == ext
                    || query_association(candidate).ok() != Some(AssociationStatus::Ours)
            }) {
                let _ = remove_shared_registration();
            }
        }
        refresh_shell_associations();
        self.refresh_rows();
        Ok(())
    }

    pub(crate) fn show_associations(
        &mut self,
        context: &egui::Context,
        language: Language,
    ) -> Vec<(String, bool)> {
        if !self.associations_open {
            return Vec::new();
        }
        let mut open = self.associations_open;
        let mut toggles = Vec::new();
        widgets::dialog_window(
            context,
            crate::ui::i18n::localized(language, "Windows Integration", "Windows 集成"),
            &mut open,
            egui::vec2(520.0, 480.0),
        )
        .show(context, |ui| {
            widgets::dialog_header(
                ui,
                crate::ui::i18n::localized(language, "File Associations", "文件关联"),
                crate::ui::i18n::localized(
                    language,
                    "Checked extensions open with FreeOrBit on double-click. Per-user only; existing handlers are backed up and restored on uncheck.",
                    "勾选的扩展名将双击默认用 FreeOrBit 打开。仅当前用户；取消勾选时恢复原有关联。",
                ),
            );
            ui.add_space(8.0);
            widgets::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add(widgets::secondary_action_button(
                            ui,
                            crate::ui::i18n::localized(language, "Select all", "全选"),
                        ))
                        .clicked()
                    {
                        toggles.extend(self.rows.iter().map(|(ext, _)| (ext.clone(), true)));
                    }
                    if ui
                        .add(widgets::secondary_action_button(
                            ui,
                            crate::ui::i18n::localized(language, "Clear all", "全部取消"),
                        ))
                        .clicked()
                    {
                        toggles.extend(self.rows.iter().map(|(ext, _)| (ext.clone(), false)));
                    }
                });
                ui.add_space(8.0);
                let specs = association_columns(language);
                let table = widgets::tree_grid::TableLayout::show_header(
                    ui,
                    &specs,
                    &mut self.column_widths,
                    [egui::Align::Min, egui::Align::Min, egui::Align::Center],
                );
                egui::ScrollArea::vertical()
                    .id_salt("file_associations")
                    .auto_shrink([false, false])
                    .max_height(280.0)
                    .show(ui, |ui| {
                        let colors = theme::colors(ui.ctx());
                        for (index, (ext, status)) in self.rows.iter().enumerate() {
                            let status_text = association_status_text(language, status);
                            let row_response = widgets::tree_grid::begin_row(
                                ui,
                                table.width,
                                30.0,
                                false,
                                index % 2 == 1,
                                colors,
                            );
                            let row = row_response.rect;
                            table.paint(
                                ui.painter(), row, 0, ext,
                                egui::FontId::monospace(12.0), colors.text,
                            );
                            table.paint(
                                ui.painter(), row, 1, &status_text,
                                egui::FontId::proportional(12.0), colors.text_secondary,
                            );
                            let use_cell = egui::Rect::from_min_size(
                                egui::pos2(row.left() + table.offsets[2], row.top()),
                                egui::vec2(table.widths[2], row.height()),
                            );
                            let mut checked = *status == AssociationStatus::Ours;
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(use_cell.shrink2(egui::vec2(2.0, 1.0))),
                                |cell_ui| {
                                    cell_ui.with_layout(
                                        egui::Layout::centered_and_justified(
                                            egui::Direction::LeftToRight,
                                        ),
                                        |cell_ui| {
                                            if widgets::checkbox(cell_ui, &mut checked, "").changed()
                                            {
                                                toggles.push((ext.clone(), checked));
                                            }
                                        },
                                    );
                                },
                            );
                        }
                    });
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
                let status = query_association(ext).unwrap_or(AssociationStatus::Free);
                ((*ext).to_owned(), status)
            })
            .collect();
    }
}

fn association_columns(language: Language) -> [widgets::tree_grid::ColumnSpec; 3] {
    let titles = if language == Language::SimplifiedChinese {
        ["扩展名", "当前处理程序", "使用"]
    } else {
        ["Extension", "Current handler", "Use"]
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
        AssociationStatus::Other(program) => format!(
            "{}: {program}",
            crate::ui::i18n::localized(language, "owned by", "被占用")
        ),
        AssociationStatus::Free => {
            crate::ui::i18n::localized(language, "unassociated", "未关联").to_owned()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
