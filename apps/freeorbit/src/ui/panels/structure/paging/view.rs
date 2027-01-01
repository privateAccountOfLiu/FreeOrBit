//! Compact page navigation; advanced settings float above the tree.
use super::*;
use crate::ui::{
    controls as widgets,
    i18n::{language, localized},
    theme,
};
use eframe::egui;

pub(in crate::ui::panels::structure) fn controls(
    ui: &mut egui::Ui,
    state: &mut StructurePanelState,
) -> Option<Action> {
    array_paths(state.analysis()?).next()?;
    let remaining = ui
        .available_height()
        .min((ui.clip_rect().bottom() - ui.cursor().top()).max(1.0));
    widgets::bounded_panel_scroll(
        ui,
        "structure_array_pager",
        (remaining * 0.45).clamp(1.0, 180.0),
        |ui| contents(ui, state),
    )
}

fn contents(ui: &mut egui::Ui, state: &mut StructurePanelState) -> Option<Action> {
    let analysis = state.analysis()?;
    let path = state
        .pages
        .selected
        .as_ref()
        .filter(|path| array(analysis, path).is_some())
        .cloned()
        .or_else(|| array_paths(analysis).next().cloned())?;
    let array = array(analysis, &path)?;
    let count = array.count();
    let carries_state =
        matches!(&array, PageArray::Layout(array) if array.definition.carry.is_some());
    let resolves_extent = find_by_path(&analysis.fields, &path)
        .is_some_and(|field| field.status == freeorbit_core::FieldStatus::Deferred);
    let name = find_by_path(&analysis.fields, &path)
        .map(|field| field.name.clone())
        .unwrap_or_else(|| path.clone());
    state.pages.selected = Some(path.clone());
    let lang = language(ui.ctx());
    let loaded = state.pages.loaded.get(&path);
    let next = loaded.and_then(|page| page.next);
    let previous = loaded
        .filter(|page| page.start > 0)
        .and_then(|page| match &array {
            PageArray::Packed(_) | PageArray::Record(_) => {
                Some(page.start.saturating_sub(page.page_size as u64))
            }
            PageArray::Layout(_) => page.history.last().copied(),
        });
    let caption = loaded.map_or_else(
        || format!("{} · {}", localized(lang, "Not loaded", "未加载"), count),
        |page| {
            format!(
                "{}..{} / {}",
                page.start,
                page.start + page.len as u64,
                count
            )
        },
    );
    let caption_hint = format!(
        "{name} · {} {}. {}",
        count,
        localized(lang, "items", "项"),
        localized(
            lang,
            "Loaded index range; the end is exclusive.",
            "已加载索引范围，末端索引不包含在内。"
        )
    );
    let pending = state.pages.pending.is_some();
    let mut load = None;
    let mut last_requested = false;
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::Label::new(caption).wrap()).on_hover_text(caption_hint);
        for (glyph, label, target) in [
            ("‹", localized(lang,"Previous page","上一页"), previous),
            ("›", localized(lang,"Next page","下一页"), next),
        ] {
            let enabled = !pending && target.is_some();
            let response = ui.add_enabled(enabled, widgets::compact_button(glyph)).on_hover_text(label);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
            if response.clicked() { load = target; }
        }
        let options = ui.add(widgets::compact_button(localized(lang,"Pages…","分页…")));
        let open_id = options.id.with("array_page_options");
        let mut open = ui.ctx().data(|data| data.get_temp::<bool>(open_id).unwrap_or(false));
        if options.clicked() { open = !open; }
        let width = (ui.ctx().content_rect().width() - 24.0).clamp(1.0,360.0);
        egui::Popup::from_response(&options).open_bool(&mut open)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).width(width)
            .show(|ui| {
                ui.set_width((width-16.0).max(1.0));
                let height = (ui.ctx().content_rect().height()*0.55).clamp(60.0,360.0);
                widgets::bounded_panel_scroll(ui,"array_page_options_body",height,|ui| {
                    ui.add(egui::Label::new(format!("{name} · {} {}",count,localized(lang,"items","项"))).wrap());
                    if carries_state {
                        ui.add(egui::Label::new(localized(lang,
                            "Records carry state. A seek rebuilds it from an earlier checkpoint.",
                            "记录间传递状态；跳转会从先前的检查点恢复并续算。")).wrap());
                    }
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled(!pending && count>0,widgets::compact_button(localized(lang,"First","首页"))).clicked() {load=Some(0);}
                        if ui.add_enabled(!pending && count>0,widgets::compact_button(localized(lang,"Last","末页"))).clicked() {
                            last_requested=true;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(localized(lang,"Index","索引"));
                        let input_width=ui.available_width().clamp(32.0,180.0);
                        ui.add(widgets::text_input(&mut state.pages.index).char_limit(24).desired_width(input_width));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(localized(lang,"Items/page","每页项数"));
                        ui.add_enabled(!pending,egui::DragValue::new(&mut state.pages.page_size).range(1..=MAX_PACKED_ARRAY_PAGE_ITEMS));
                        let index=parse_index(&state.pages.index).filter(|index|*index<=count);
                        if ui.add_enabled(!pending && index.is_some(),widgets::compact_button(localized(lang,"Load","加载"))).clicked() {load=index;}
                    });
                    if let Some(error)=&state.pages.error {
                        ui.add(egui::Label::new(egui::RichText::new(error).color(theme::colors(ui.ctx()).error)).wrap());
                    }
                    ui.add(egui::Label::new(egui::RichText::new(localized(lang,
                        "Filtering searches loaded pages only. Select another array in the tree to switch.",
                        "筛选仅查找已加载页；点击树中的其他数组可切换。")).small()).wrap());
                });
            });
        if last_requested {
            let fitted = match &array {
                PageArray::Packed(array) => state.fitted_array_page_size(&array.element,state.pages.page_size),
                PageArray::Layout(_) => Ok(state.pages.page_size),
                PageArray::Record(array) => Ok(state.pages.page_size.min((freeorbit_core::MAX_TEMPLATE_ARRAY_PAGE_NODES
                    / array.descriptor.nodes_per_item.max(1)) as usize).max(1)),
            };
            match fitted {
                Ok(size)=>{state.pages.page_size=size;load=Some((count-1)/size as u64*size as u64);}
                Err(error)=>state.pages.error=Some(error),
            }
        }
        if resolves_extent && state.pages.seeking.is_none()
            && ui.add_enabled(!pending, widgets::compact_button(localized(lang, "Resolve layout", "解析后续字段")))
                .on_hover_text(localized(lang,
                    "Index the remaining records to locate dependent fields.",
                    "索引剩余记录，确定依赖字段的位置。"))
                .clicked()
        {
            load = Some(count);
        }
        if load.is_some() { open=false; }
        ui.ctx().data_mut(|data|data.insert_temp(open_id,open));
        if pending { ui.spinner(); }
    });
    if let Some(seek) = state
        .pages
        .seeking
        .as_ref()
        .filter(|seek| seek.path == path)
    {
        if let Some(position) = seek.position {
            let total = seek.start.max(1);
            let fraction = (position.index.min(total) as f64 / total as f64) as f32;
            ui.add(
                egui::ProgressBar::new(fraction)
                    .desired_width(ui.available_width())
                    .show_percentage(),
            );
        }
        let mut pause = false;
        ui.horizontal_wrapped(|ui| {
            let progress = seek.position.map_or_else(
                || localized(lang, "Preparing index…", "正在准备索引…").to_owned(),
                |position| {
                    format!(
                        "{} {} / {} · @ 0x{:X}",
                        localized(lang, "Indexed", "已索引"),
                        position.index,
                        count,
                        position.offset
                    )
                },
            );
            ui.add(egui::Label::new(progress).wrap());
            if state.pages.paused {
                if ui
                    .add(widgets::compact_button(localized(lang, "Resume", "继续")))
                    .clicked()
                {
                    load = Some(seek.start);
                }
            } else if ui
                .add(widgets::compact_button(localized(lang, "Pause", "暂停")))
                .clicked()
            {
                pause = true;
            }
        });
        if pause {
            return Some(Action::PauseArrayPage {
                destination: state.page_destination,
                generation: state.template_generation,
            });
        }
        if load.is_none() && !pending && !state.pages.paused {
            load = Some(seek.start);
            state.pages.page_size = seek.page_size;
        }
    }
    if state.pages.error.is_some() {
        ui.add(
            egui::Label::new(
                egui::RichText::new(localized(
                    lang,
                    "Page read failed; see Pages…",
                    "读取失败；请查看“分页…”",
                ))
                .color(theme::colors(ui.ctx()).error),
            )
            .wrap(),
        );
    }
    if load.is_none()
        && !pending
        && state.pages.error.is_none()
        && count > 0
        && state.pages.seeking.is_none()
        && !state.collapsed.contains(&path)
        && !state.pages.loaded.contains_key(&path)
    {
        load = parse_index(&state.pages.index).filter(|index| *index < count);
    }
    state.array_action(&path, load?, state.pages.page_size)
}

fn parse_index(text: &str) -> Option<u64> {
    let text = text.trim();
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        u64::from_str_radix(hex, 16).ok()
    } else {
        text.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn page_indexes_never_round_through_floating_point() {
        for text in ["18446744073709551615", "0xFFFFFFFFFFFFFFFF"] {
            assert_eq!(parse_index(text), Some(u64::MAX));
        }
        for text in ["18446744073709551616", "-1", "1.5", "0x10000000000000000"] {
            assert_eq!(parse_index(text), None);
        }
    }
}
