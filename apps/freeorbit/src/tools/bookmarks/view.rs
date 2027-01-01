use super::*;
use crate::ui::{
    controls as widgets,
    i18n::{Language, localized},
    theme,
};
use eframe::egui::{self, FontId, RichText, Vec2};

impl BookmarksTool {
    pub(crate) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        language: Language,
        mut view: BookmarkView<'_>,
    ) -> Option<BookmarkAction> {
        self.bind(view.session);
        let mut action = None;
        let colors = theme::colors(ui.ctx());

        widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::form_label(ui, localized(language, "Name", "名称"));
                let add_width = 54.0;
                let input_width = (ui.available_width() - add_width - 8.0).max(60.0);
                let name_response = ui.add(
                    widgets::text_input(&mut self.name)
                        .hint_text(localized(language, "Bookmark name…", "书签名称…"))
                        .desired_width(input_width),
                );
                let submit_enter = name_response.lost_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if ui
                    .add(widgets::compact_button(localized(language, "Add", "添加")))
                    .on_hover_text(localized(language, "Add at cursor", "在光标处添加"))
                    .clicked()
                    || submit_enter
                {
                    let cursor = view.cursor;
                    let name = if self.name.trim().is_empty() {
                        match language {
                            Language::English => format!("Bookmark {cursor:X}"),
                            Language::SimplifiedChinese => format!("书签 {cursor:X}"),
                        }
                    } else {
                        self.name.trim().to_owned()
                    };
                    self.add(&mut view, name);
                    self.name.clear();
                }
            });
            ui.horizontal(|ui| {
                widgets::form_label(ui, localized(language, "Filter", "筛选"));
                let has_filter = !self.filter.is_empty();
                let reserve = if has_filter { 56.0 } else { 0.0 };
                let input_width = (ui.available_width() - reserve).max(60.0);
                ui.add(
                    widgets::text_input(&mut self.filter)
                        .hint_text(localized(language, "Name or offset…", "名称或偏移量…"))
                        .desired_width(input_width),
                );
                if has_filter
                    && ui
                        .add(widgets::compact_button(localized(
                            language, "Clear", "清除",
                        )))
                        .clicked()
                {
                    self.filter.clear();
                }
            });
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(widgets::compact_button(localized(
                        language,
                        "Import…",
                        "导入…",
                    )))
                    .clicked()
                {
                    action = Some(BookmarkAction::Import);
                }
                if ui
                    .add(widgets::compact_button(localized(
                        language,
                        "Export…",
                        "导出…",
                    )))
                    .clicked()
                {
                    action = Some(BookmarkAction::Export);
                }
                let selected_count = self.selected.len();
                if ui
                    .add_enabled(
                        selected_count == 1,
                        widgets::compact_button(localized(language, "Edit…", "编辑…")),
                    )
                    .clicked()
                {
                    self.start_edit(view.bookmarks, self.selected[0]);
                }
                if ui
                    .add_enabled(
                        selected_count > 0,
                        widgets::compact_button(localized(language, "Delete Selected", "删除所选")),
                    )
                    .clicked()
                {
                    view.bookmarks
                        .retain(|b| !self.selected.contains(&b.offset));
                    self.clear_selection();
                }
            });
        });
        ui.add_space(8.0);

        let filter = self.filter.trim().to_lowercase();
        let bookmarks = view
            .bookmarks
            .iter()
            .enumerate()
            .filter(|(_, bookmark)| bookmark_matches(bookmark, &filter))
            .map(|(index, bookmark)| (index, bookmark.name.clone(), bookmark.offset))
            .collect::<Vec<_>>();
        if bookmarks.is_empty() {
            ui.label(
                RichText::new(if view.bookmarks.is_empty() {
                    localized(
                        language,
                        "No bookmarks in this document.",
                        "当前文档没有书签。",
                    )
                } else {
                    localized(
                        language,
                        "No bookmarks match this filter.",
                        "没有符合当前筛选条件的书签。",
                    )
                })
                .small()
                .color(colors.text_secondary),
            );
            return action;
        }

        let specs = if language == Language::SimplifiedChinese {
            [
                widgets::tree_grid::ColumnSpec {
                    title: "",
                    default_width: 28.0,
                    min_width: 24.0,
                    flex: false,
                },
                widgets::tree_grid::ColumnSpec {
                    title: "名称",
                    default_width: 130.0,
                    min_width: 74.0,
                    flex: true,
                },
                widgets::tree_grid::ColumnSpec {
                    title: "偏移量",
                    default_width: 116.0,
                    min_width: 78.0,
                    flex: false,
                },
            ]
        } else {
            [
                widgets::tree_grid::ColumnSpec {
                    title: "",
                    default_width: 28.0,
                    min_width: 24.0,
                    flex: false,
                },
                widgets::tree_grid::ColumnSpec {
                    title: "Name",
                    default_width: 130.0,
                    min_width: 74.0,
                    flex: true,
                },
                widgets::tree_grid::ColumnSpec {
                    title: "Offset",
                    default_width: 116.0,
                    min_width: 78.0,
                    flex: false,
                },
            ]
        };
        let table = widgets::tree_grid::TableLayout::show_header(
            ui,
            &specs,
            &mut self.column_widths,
            [egui::Align::Center, egui::Align::Min, egui::Align::Max],
        );

        let mut jump = None;
        let offsets = table.address_column(ui, 2, 8);
        let mut selection_changes = Vec::new();
        egui::ScrollArea::vertical()
            .id_salt(("bookmarks_table", view.session))
            .auto_shrink([false, false])
            .show_rows(
                ui,
                widgets::tree_grid::ROW_HEIGHT,
                bookmarks.len(),
                |ui, row_range| {
                    for row_index in row_range {
                        let (_index, name, offset) = &bookmarks[row_index];
                        let response = widgets::tree_grid::begin_row(
                            ui,
                            table.width.max(ui.available_width()),
                            widgets::tree_grid::ROW_HEIGHT,
                            self.selected.contains(offset),
                            row_index % 2 == 1,
                            colors,
                        );
                        let row = response.rect;
                        let activated = response.clicked()
                            || (response.has_focus()
                                && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                        if activated {
                            jump = Some(*offset);
                        }
                        if response.secondary_clicked() {
                            ui.ctx().copy_text(format!("0x{offset:X}"));
                        }
                        response.on_hover_text(format!(
                            "{name}\n0x{offset:X}\n{}",
                            localized(
                                language,
                                "Click to jump · Right-click to copy offset",
                                "点击跳转 · 右键复制偏移量"
                            )
                        ));
                        let check_rect = egui::Rect::from_min_size(
                            egui::pos2(row.left() + table.offsets[0], row.top()),
                            egui::vec2(table.widths[0], row.height()),
                        );
                        let mut selected = self.selected.contains(offset);
                        ui.scope_builder(egui::UiBuilder::new().max_rect(check_rect), |cell_ui| {
                            cell_ui.with_layout(
                                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                                |cell_ui| {
                                    let checkbox = widgets::checkbox(cell_ui, &mut selected, "");
                                    checkbox.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::WidgetType::Checkbox,
                                            true,
                                            localized(language, "Select bookmark", "选择书签"),
                                        )
                                    });
                                    if checkbox.changed() {
                                        selection_changes.push((*offset, selected));
                                    }
                                },
                            );
                        });
                        table.paint(
                            ui.painter(),
                            row,
                            1,
                            name,
                            FontId::proportional(12.0),
                            colors.text,
                        );
                        table.paint(
                            ui.painter(),
                            row,
                            2,
                            &offsets.format(*offset),
                            FontId::monospace(11.0),
                            colors.text_secondary,
                        );
                    }
                },
            );
        for (index, selected) in selection_changes {
            if selected {
                self.selected.push(index);
                self.selected.sort_unstable();
                self.selected.dedup();
            } else {
                self.selected.retain(|item| *item != index);
            }
        }
        if let Some(offset) = jump {
            action = Some(BookmarkAction::Navigate(offset));
        }
        action
    }

    pub(crate) fn dialogs(
        &mut self,
        context: &egui::Context,
        language: Language,
        mut view: BookmarkView<'_>,
    ) {
        self.bind(view.session);
        if let Some(original) = self.editing.clone() {
            let mut open = true;
            widgets::fixed_footer_dialog_window(
                context,
                localized(language, "Edit Bookmark", "编辑书签"),
                &mut open,
                Vec2::new(440.0, 380.0),
            )
            .id(egui::Id::new("bookmark_edit_dialog_v2"))
            .show(context, |ui| {
                widgets::dialog_body_scroll(ui, "bookmark_edit_dialog_body", 56.0, |ui| {
                    widgets::dialog_header(
                        ui,
                        localized(language, "Edit bookmark", "编辑书签"),
                        localized(
                            language,
                            "Update the destination offset and the label shown in Explorer.",
                            "更新目标偏移量以及资源管理器中显示的名称。",
                        ),
                    );
                    widgets::card(ui, |ui| {
                        widgets::form_label(ui, crate::ui::i18n::text(ui.ctx(), "Offset"));
                        ui.add(widgets::text_input(&mut self.edit_offset));
                        widgets::form_label(ui, crate::ui::i18n::text(ui.ctx(), "Name"));
                        ui.add(widgets::text_input(&mut self.edit_name));
                    });
                });
                widgets::action_bar(ui, |ui| {
                    if ui
                        .add(widgets::primary_action_button(
                            ui,
                            crate::ui::i18n::text(ui.ctx(), "Save"),
                        ))
                        .clicked()
                    {
                        self.message = self.apply_edit(&mut view).err();
                    }
                    if ui
                        .add(widgets::secondary_action_button(
                            ui,
                            crate::ui::i18n::text(ui.ctx(), "Cancel"),
                        ))
                        .clicked()
                    {
                        self.editing = None;
                    }
                });
            });
            if !open && self.editing == Some(original) {
                self.editing = None;
            }
        }

        if let Some(bookmarks) = &self.pending {
            let count = bookmarks.len();
            widgets::fixed_footer_modal_window(
                context,
                localized(language, "Import Bookmarks", "导入书签"),
                Vec2::new(500.0, 360.0),
            )
            .id(egui::Id::new("bookmark_import_dialog_v2"))
            .show(context, |ui| {
                widgets::dialog_body_scroll(ui, "bookmark_import_dialog_body", 56.0, |ui| {
                    widgets::dialog_header(
                        ui,
                        localized(language, "Import bookmarks", "导入书签"),
                        &format!("{count} valid bookmarks are ready to import."),
                    );
                    widgets::info_banner(
                        ui,
                        crate::ui::i18n::text(ui.ctx(), "Choose how to combine bookmarks"),
                        crate::ui::i18n::text(ui.ctx(), "Merge preserves existing offsets. Replace discards the current bookmark list."),
                    );
                });
                widgets::action_bar(ui, |ui| {
                    if ui
                        .add(widgets::primary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Merge")))
                        .clicked()
                    {
                        self.apply_import(&mut view, true);
                    }
                    if ui
                        .add(widgets::destructive_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Replace")))
                        .clicked()
                    {
                        self.apply_import(&mut view, false);
                    }
                    if ui
                        .add(widgets::secondary_action_button(ui, crate::ui::i18n::text(ui.ctx(), "Cancel")))
                        .clicked()
                    {
                        self.pending = None;
                    }
                });
            });
        }
    }
}
