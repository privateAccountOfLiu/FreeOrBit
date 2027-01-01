//! Bounded structure toolbar, source summary, options and sorting.
//! Secondary content floats above the tree rather than consuming its viewport.

use eframe::egui::{self, RichText};

use crate::ui::controls::tree_grid::ColumnSort;
use crate::ui::{controls as widgets, i18n};

use super::{
    diagnostics,
    library::TemplateLibraryScan,
    model::{Action, StructurePanelState},
    tree::{COLUMN_NAME, COLUMN_SIZE},
};

pub(super) fn show(
    ui: &mut egui::Ui,
    state: &mut StructurePanelState,
    library: &TemplateLibraryScan,
) -> Option<Action> {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        contents(ui, state, library)
    })
    .inner
}

fn toolbar_button(
    ui: &mut egui::Ui,
    narrow: bool,
    icon: widgets::Icon,
    label: &str,
    tooltip: &str,
) -> egui::Response {
    if narrow {
        widgets::icon_button(ui, icon, "", tooltip)
    } else {
        ui.add(widgets::compact_button(label))
            .on_hover_text(tooltip)
    }
}

fn contents(
    ui: &mut egui::Ui,
    state: &mut StructurePanelState,
    library: &TemplateLibraryScan,
) -> Option<Action> {
    let mut action = None;
    let language = i18n::language(ui.ctx());
    let narrow = ui.available_width() < 300.0;
    if state.script_analysis.is_some() {
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(
                    !state.show_script_results,
                    i18n::localized(language, "Template", "模板"),
                )
                .clicked()
            {
                state.switch_to_script_results(false);
            }
            if ui
                .selectable_label(
                    state.show_script_results,
                    i18n::localized(language, "Script", "脚本"),
                )
                .clicked()
            {
                state.switch_to_script_results(true);
            }
        });
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if toolbar_button(
            ui,
            narrow,
            widgets::Icon::Open,
            i18n::localized(language, "Load template…", "加载模板…"),
            i18n::localized(
                language,
                "Load JSON or preview a supported .bt declaration template",
                "加载 JSON，或预览受支持的 .bt 声明模板",
            ),
        )
        .clicked()
        {
            action = Some(Action::LoadTemplate);
        }
        if toolbar_button(
            ui,
            narrow,
            widgets::Icon::Edit,
            i18n::localized(language, "Edit JSON…", "编辑 JSON…"),
            i18n::localized(language, "Edit JSON…", "编辑 JSON…"),
        )
        .clicked()
        {
            state.begin_template_edit();
        }
        if toolbar_button(
            ui,
            narrow,
            widgets::Icon::Locate,
            i18n::text(ui.ctx(), "Locate"),
            i18n::text(ui.ctx(), "Locate the deepest field at the cursor (Ctrl+J)"),
        )
        .clicked()
        {
            action = Some(Action::FocusField);
        }
        let more = toolbar_button(
            ui,
            narrow,
            widgets::Icon::More,
            i18n::localized(language, "More…", "更多…"),
            i18n::localized(
                language,
                "Template library, folders, source details and diagnostics",
                "模板库、目录、来源详情和诊断",
            ),
        );
        // The shared combo uses egui's single memory popup slot. Keep this
        // containing panel's state separate so opening its combo cannot close it.
        let open_id = more.id.with("structure_options_open");
        let mut open = ui
            .ctx()
            .data(|data| data.get_temp::<bool>(open_id).unwrap_or(false));
        if more.clicked() {
            open = !open
        }
        let width = ui.clip_rect().width().clamp(1.0, 320.0);
        egui::Popup::from_response(&more)
            .open_bool(&mut open)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .width(width)
            .show(|ui| {
                ui.set_width((width - 16.0).max(1.0));
                let height = (ui.ctx().content_rect().height() * 0.5).clamp(60.0, 360.0);
                egui::ScrollArea::vertical()
                    .id_salt("structure_options_scroll")
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        options(ui, state, library, &mut action);
                    });
            });
        if action.is_some() {
            open = false
        }
        ui.ctx().data_mut(|data| data.insert_temp(open_id, open));
    });
    // Names are never elided or allowed to grow the panel. Unusually long names
    // have their own bounded, vertically scrollable summary.
    egui::ScrollArea::vertical()
        .id_salt("structure_source_summary")
        .max_height(42.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let title = if state.show_script_results {
                i18n::localized(language, "Script results (read-only)", "脚本结果（只读）")
                    .to_owned()
            } else if let Some(name) = &state.template_name {
                name.clone()
            } else {
                state.analysis().map_or_else(
                    || i18n::text(ui.ctx(), "Built-in detection").to_owned(),
                    |analysis| format!("{:?}", analysis.format),
                )
            };
            ui.add(egui::Label::new(RichText::new(title).strong()).wrap());
        });
    diagnostics::summary(ui, state, library);
    filter(ui, state);
    action
}

fn options(
    ui: &mut egui::Ui,
    state: &mut StructurePanelState,
    library: &TemplateLibraryScan,
    action: &mut Option<Action>,
) {
    let language = i18n::language(ui.ctx());
    ui.label(RichText::new(i18n::localized(language, "Template options", "模板选项")).strong());
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(widgets::compact_button(i18n::text(ui.ctx(), "Add folder…")))
            .clicked()
        {
            *action = Some(Action::AddTemplateDirectory);
        }
        if ui
            .add_enabled(
                state.template.is_some(),
                widgets::compact_button(i18n::text(ui.ctx(), "Clear")),
            )
            .clicked()
        {
            *action = Some(Action::Clear);
        }
    });
    if !library.entries.is_empty() {
        let items: Vec<_> = library
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| (index, entry.name.as_str()))
            .collect();
        let mut selected = usize::MAX;
        let width = ui.available_width().clamp(1.0, 280.0);
        if widgets::combo(
            ui,
            "structure_template_library",
            "Template library",
            &mut selected,
            "Template library…",
            &items,
            width,
        ) && let Some(entry) = library.entries.get(selected)
        {
            *action = Some(Action::LoadLibraryTemplate(entry.path.clone()));
        }
    }
    ui.separator();
    if state.show_script_results {
        ui.add(
            egui::Label::new(i18n::localized(
                language,
                "Published fields from the last completed script (read-only)",
                "上次完成的脚本发布的字段（只读）",
            ))
            .wrap(),
        );
    } else if let Some(template) = state
        .analysis()
        .and_then(|analysis| analysis.template.as_ref())
    {
        ui.add(
            egui::Label::new(format!(
                "{} ({}, {} {})",
                template.name,
                template.id,
                i18n::text(ui.ctx(), "schema"),
                template.schema_version
            ))
            .wrap(),
        );
    } else {
        ui.add(egui::Label::new(i18n::text(ui.ctx(), "Built-in detection")).wrap());
    }
    if let Some(path) = &state.template_path {
        ui.add(egui::Label::new(path.display().to_string()).wrap());
    }
    diagnostics::details(ui, state, library);
}

fn filter(ui: &mut egui::Ui, state: &mut StructurePanelState) {
    let language = i18n::language(ui.ctx());
    ui.horizontal(|ui| {
        // Reserve the clear control even before typing: appearing in the same
        // frame as the first character must not increase this row's width.
        let clear_width = 24.0 + ui.spacing().item_spacing.x;
        let width = (ui.available_width() - clear_width).max(1.0);
        ui.add_sized(
            [width, 30.0],
            widgets::text_input(&mut state.filter)
                .min_size(egui::vec2(0.0, 0.0))
                .desired_width(width)
                .hint_text(i18n::text(
                    ui.ctx(),
                    "Filter fields, paths, types, or values…",
                )),
        )
        .on_hover_text(i18n::text(ui.ctx(), "Filter"));
        if ui
            .add_enabled_ui(!state.filter.is_empty(), |ui| {
                // Theme button padding can otherwise exceed the reserved 24 px.
                ui.spacing_mut().button_padding.x = 0.0;
                ui.add_sized([24.0, 30.0], egui::Button::new("×"))
            })
            .inner
            .on_hover_text(i18n::localized(language, "Clear filter", "清除筛选"))
            .clicked()
        {
            state.filter.clear();
        }
    });
}

pub(super) fn compact_sort(ui: &mut egui::Ui, sort: &mut Option<ColumnSort>) {
    let language = i18n::language(ui.ctx());
    let name = i18n::localized(language, "Name", "名称");
    let size = i18n::localized(language, "Size", "大小");
    let labels = [
        i18n::localized(language, "Original order", "原始顺序").to_owned(),
        format!("{name} ↑"),
        format!("{name} ↓"),
        format!("{size} ↑"),
        format!("{size} ↓"),
    ];
    let orders = [
        None,
        Some(ColumnSort {
            column: COLUMN_NAME,
            ascending: true,
        }),
        Some(ColumnSort {
            column: COLUMN_NAME,
            ascending: false,
        }),
        Some(ColumnSort {
            column: COLUMN_SIZE,
            ascending: true,
        }),
        Some(ColumnSort {
            column: COLUMN_SIZE,
            ascending: false,
        }),
    ];
    let mut selected = orders.iter().position(|order| order == sort).unwrap_or(0);
    let selected_label = &labels[selected];
    let items: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| (index, label.as_str()))
        .collect();
    if widgets::combo(
        ui,
        "structure_sort",
        i18n::localized(language, "Sort fields", "字段排序"),
        &mut selected,
        selected_label,
        &items,
        ui.available_width().max(1.0),
    ) {
        *sort = orders[selected];
    }
}

#[cfg(test)]
mod tests;
