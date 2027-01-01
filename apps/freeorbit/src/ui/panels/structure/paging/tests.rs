use super::*;
use crate::{document_tab::DocumentTab, tools::structure_pages::StructurePages};
use freeorbit_core::{Document, JobManager, MemorySource};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const TEMPLATE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../templates/paged-word-array.json"
));

fn tab() -> DocumentTab {
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(
        (0..8192).map(|n| n as u8).collect(),
    )));
    tab.structure
        .load_json_text(TEMPLATE, &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    tab
}

pub(super) fn begin(
    tab: &mut DocumentTab,
    tool: &mut StructurePages,
    jobs: &mut JobManager,
    path: &str,
    start: u64,
    size: usize,
) -> PageTarget {
    let generation = tab.structure.template_generation;
    let binding = array(tab.structure.analysis().unwrap(), path)
        .unwrap()
        .binding();
    let (request, array) = tab
        .structure
        .array_page_request(&tab.document, path, generation, binding, start, size)
        .unwrap();
    let (target, previous) = tool
        .submit(
            jobs,
            tab.document.snapshot(),
            tab.job_owner(),
            request,
            array,
        )
        .unwrap();
    if let Some(previous) = previous {
        tab.structure.array_page_replaced(&previous);
    }
    tab.structure.array_page_started(target.clone());
    target
}

pub(super) fn finish(
    tool: &mut StructurePages,
    jobs: &mut JobManager,
    current: bool,
) -> PageCompletion {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        for event in jobs.poll() {
            if tool.accepts(&event)
                && let Some(completion) = tool.handle_event(event, current)
            {
                return completion;
            }
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn real_worker_loads_tail_ranges_and_replaces_pages_without_accumulation() {
    let mut tab = tab();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    assert!(
        tab.structure.analysis().unwrap().fields[0]
            .children
            .is_empty()
    );
    begin(&mut tab, &mut tool, &mut jobs, "words", 4092, 16);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let analysis = tab.structure.analysis().unwrap();
    assert_eq!(analysis.fields[0].children.len(), 4);
    assert_eq!(
        (
            analysis.fields[0].children[0].offset,
            analysis.fields[0].children[0].size
        ),
        (8184, 2)
    );
    assert_eq!(analysis.fields[0].children[0].path, "words[4092]");
    assert_eq!(tab.structure.pages.loaded["words"].next, None);
    begin(&mut tab, &mut tool, &mut jobs, "words", 0, 8);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children.len(),
        8
    );
    assert_eq!(tab.structure.pages.loaded["words"].next, Some(8));
    assert!(!tab.document.can_undo());
}

#[test]
fn loaded_scalar_edit_is_one_undo_and_keeps_the_reload_anchor() {
    let mut tab = tab();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "words", 200, 8);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let field = tab.structure.analysis().unwrap().fields[0].children[0].children[0].clone();
    let before = tab.document.read(field.offset, 2).unwrap();
    tab.write_structure_scalar(&field.path, field.offset, field.dtype.unwrap(), "300")
        .unwrap();
    assert_eq!(tab.document.read(400, 2).unwrap(), [44, 1]);
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert!(
        tab.structure.analysis().unwrap().fields[0]
            .children
            .is_empty()
    );
    assert_eq!(tab.structure.pages.index, "200");
    assert!(!tab.structure.collapsed.contains("words"));
    begin(&mut tab, &mut tool, &mut jobs, "words", 200, 8);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children[0].children[0].value,
        "300"
    );
    tab.document.undo().unwrap();
    assert_eq!(tab.document.read(field.offset, 2).unwrap(), before);
    assert!(!tab.document.can_undo());
}

#[test]
fn nested_bit_text_stays_separate_from_one_undo_bit_edits() {
    let mut tab = DocumentTab::untitled(1);
    let data = [
        1, b'A', b'b', 0, b'!', 0xfd, 0xff, 0, 0, 0xc0, 0x3f, 0x23, 0xaa, 2, b'C', b'd', 0, b'?',
        0, 4, 0xbf, 0, 0, 0, 0x1c, 0x6a, 3, b'E', b'f', 0, b'?', 0xff, 0xfb, 0x40, 0x20, 0, 0,
        0x20, 0x87,
    ];
    tab.document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
    let template = freeorbit_core::import_bt_template(
        include_str!("../../../../../../../examples/bt-import/member-text.bt"),
        "Member text",
        freeorbit_core::ByteOrder::Little,
    )
    .unwrap();
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "layout.rows", 1, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let row = &tab.structure.analysis().unwrap().fields[0].children[1].children[0];
    assert_eq!(row.value, "Ef/-5/2.50/002");
    let leaf = row.children[1].children[3].children[0].children[1].clone();
    assert_eq!(leaf.value, "2");
    let before = tab.document.read(leaf.offset, 2).unwrap();
    tab.write_structure_bit_slice(&leaf.path, leaf.offset, leaf.bit_slice.unwrap(), "5")
        .unwrap();
    assert_eq!(tab.document.read(37, 2).unwrap(), [0x21, 0x47]);
    tab.structure.ensure_analysis(&tab.document).unwrap();
    begin(&mut tab, &mut tool, &mut jobs, "layout.rows", 1, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let row = &tab.structure.analysis().unwrap().fields[0].children[1].children[0];
    assert_eq!(row.value, "Ef/-5/2.50/005");
    assert_eq!(row.children[1].children[3].value, "04:05:07");
    tab.document.undo().unwrap();
    assert_eq!(tab.document.read(37, 2).unwrap(), before);
    assert!(!tab.document.can_undo());
}

#[test]
fn changed_document_or_template_rejects_even_a_finished_page() {
    for change_template in [false, true] {
        let mut tab = tab();
        let mut tool = StructurePages::default();
        let mut jobs = JobManager::new(1, 8);
        begin(&mut tab, &mut tool, &mut jobs, "words", 4, 8);
        let completed = finish(&mut tool, &mut jobs, true);
        if change_template {
            tab.structure
                .load_json_text(TEMPLATE, &tab.document)
                .unwrap();
        } else {
            tab.document.overwrite(0, &[1]).unwrap();
        }
        tab.structure.complete_array_page(completed, &tab.document);
        tab.structure.ensure_analysis(&tab.document).unwrap();
        assert!(
            tab.structure.analysis().unwrap().fields[0]
                .children
                .is_empty()
        );
        assert!(tab.structure.pages.loaded.is_empty());
    }
}

#[test]
fn uniform_record_pixel_pages_edit_the_selected_row_and_undo_once() {
    let mut tab = DocumentTab::untitled(1);
    let data = [
        2, 0, 2, 0, 2, 1, 35, 69, 2, 103, 137, 3, 171, 205, 4, 239, 1, 239, 190,
    ];
    tab.document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
    let template = freeorbit_core::import_bt_template(
        include_str!("../../../../../../../examples/bt-import/uniform-records.bt"),
        "Uniform rows",
        freeorbit_core::ByteOrder::Little,
    )
    .unwrap();
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let path = "layout.rows[1].bt-if-0.default.pixels";
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "layout.rows", 1, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    begin(&mut tab, &mut tool, &mut jobs, path, 1, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    fn pixel(tab: &DocumentTab) -> &freeorbit_core::StructureField {
        find_by_path(
            &tab.structure.analysis().unwrap().fields,
            "layout.rows[1].bt-if-0.default.pixels[1]",
        )
        .unwrap()
    }
    assert_eq!(pixel(&tab).value, "04:01EF");
    let leaf = pixel(&tab).children[1].clone();
    assert_eq!((leaf.offset, leaf.size), (15, 2));
    tab.write_structure_scalar(&leaf.path, leaf.offset, leaf.dtype.unwrap(), "4660")
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    begin(&mut tab, &mut tool, &mut jobs, "layout.rows", 1, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    begin(&mut tab, &mut tool, &mut jobs, path, 1, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(pixel(&tab).value, "04:1234");
    let mut expected = data;
    expected[15..17].copy_from_slice(&[0x34, 0x12]);
    assert_eq!(tab.document.read(0, data.len()).unwrap(), expected);
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children[2].offset,
        17
    );
    tab.document.undo().unwrap();
    assert_eq!(tab.document.read(0, data.len()).unwrap(), data);
    assert!(!tab.document.can_undo());
}

#[test]
fn same_revision_document_swap_invalidates_the_cached_binding() {
    let mut tab = tab();
    let old = tab.structure.analysis().unwrap().paged_arrays["words"].binding;
    tab.document = Document::new(Arc::new(MemorySource::new(vec![0; 8192])));
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_ne!(
        tab.structure.analysis().unwrap().paged_arrays["words"].binding,
        old
    );
    assert!(
        tab.structure
            .array_page_request(
                &tab.document,
                "words",
                tab.structure.template_generation,
                old,
                0,
                8
            )
            .is_err()
    );
}

#[test]
fn computed_counts_reflow_pages_after_header_edit_and_one_undo() {
    let data = [
        0, 3, 0, 2, 160, 1, 35, 69, 2, 103, 137, 3, 171, 205, 4, 239, 1, 170, 187, 204, 221, 127,
    ];
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(data.to_vec())));
    let template = freeorbit_core::import_bt_template(
        include_str!("../../../../../../../examples/bt-import/computed-counts.bt"),
        "Computed counts",
        freeorbit_core::ByteOrder::Little,
    )
    .unwrap();
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "layout.pixels", 3, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children[1].children[0].value,
        "04:01EF"
    );
    let width = tab.structure.analysis().unwrap().fields[0].children[0].children[0].clone();
    tab.write_structure_scalar(&width.path, width.offset, width.dtype.unwrap(), "2")
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let analysis = tab.structure.analysis().unwrap();
    assert_eq!(analysis.paged_arrays["layout.pixels"].count, 3);
    assert_eq!(analysis.paged_arrays["layout.remaining"].offset, 14);
    assert_eq!(analysis.paged_arrays["layout.remaining"].count, 7);
    assert_eq!(analysis.fields[0].children[3].offset, 21);
    assert!(analysis.fields[0].children[1].children.is_empty());
    begin(&mut tab, &mut tool, &mut jobs, "layout.pixels", 2, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children[1].children[0].value,
        "03:CDAB"
    );
    let mut expected = data;
    expected[1] = 2;
    assert_eq!(tab.document.read(0, data.len()).unwrap(), expected);
    tab.document.undo().unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.pixels"].count,
        4
    );
    assert_eq!(tab.document.read(0, data.len()).unwrap(), data);
    assert!(!tab.document.can_undo());
}

#[test]
fn superseded_request_cannot_overwrite_the_newer_page() {
    let mut tab = tab();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "words", 0, 8);
    begin(&mut tab, &mut tool, &mut jobs, "words", 100, 8);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(tab.structure.pages.loaded["words"].start, 100);
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children[0].offset,
        200
    );
}

#[test]
fn page_cache_evicts_old_loaded_children_but_retains_every_declaration() {
    let mut tab = tab();
    let mut template: freeorbit_core::TemplateDocument = serde_json::from_str(TEMPLATE).unwrap();
    let mut field = template.fields.remove(0);
    let freeorbit_core::TemplateFieldKind::PagedArray { count, .. } = &mut field.kind else {
        panic!()
    };
    *count = 4;
    template.fields = (0..9)
        .map(|index| {
            let mut field = field.clone();
            field.id = format!("words{index}");
            field.at = index * 8;
            field
        })
        .collect();
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    for index in 0..9 {
        begin(
            &mut tab,
            &mut tool,
            &mut jobs,
            &format!("words{index}"),
            0,
            2,
        );
        tab.structure
            .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    }
    assert_eq!(tab.structure.pages.loaded.len(), 8);
    let analysis = tab.structure.analysis().unwrap();
    assert_eq!(analysis.paged_arrays.len(), 9);
    assert!(analysis.fields[0].children.is_empty());
    assert_eq!(
        analysis
            .fields
            .iter()
            .map(|field| field.children.len())
            .sum::<usize>(),
        16
    );
}

#[test]
fn indexed_path_reveal_expands_real_array_ancestors_not_similar_names() {
    let mut state = StructurePanelState {
        collapsed: ["words", "words[70]", "word", "words[7]"]
            .map(String::from)
            .into(),
        ..Default::default()
    };
    state.reveal_path("words[70].value[0]");
    assert!(!state.collapsed.contains("words"));
    assert!(!state.collapsed.contains("words[70]"));
    assert!(state.collapsed.contains("word"));
    assert!(state.collapsed.contains("words[7]"));
}

#[test]
fn real_font_pager_stays_bounded_in_both_languages_while_scrolling_long_content() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    let mut tab = tab();
    let context = egui::Context::default();
    crate::ui::theme::configure(&context);
    for lang in [Language::English, Language::SimplifiedChinese] {
        for width in [180.0, 240.0, 520.0] {
            for frame in 0..4 {
                tab.structure.pages.index = u64::MAX.to_string();
                tab.structure.pages.error =
                    Some("A long page read diagnostic. ".repeat(frame * 12));
                let output = context.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(640.0, 600.0),
                        )),
                        events: vec![
                            egui::Event::PointerMoved(egui::pos2(width * 0.5, 30.0)),
                            egui::Event::MouseWheel {
                                unit: egui::MouseWheelUnit::Point,
                                delta: egui::vec2(0.0, -120.0),
                                modifiers: egui::Modifiers::NONE,
                                phase: egui::TouchPhase::Move,
                            },
                        ],
                        ..Default::default()
                    },
                    |ui| {
                        crate::ui::i18n::set_language(ui.ctx(), lang);
                        ui.scope_builder(
                            egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                                ui.cursor().min,
                                egui::vec2(width, 240.0),
                            )),
                            |ui| {
                                ui.set_width(width);
                                super::controls(ui, &mut tab.structure);
                                assert!(
                                    ui.min_rect().width() <= width + 0.1,
                                    "{lang:?}, {width}: {:?}",
                                    ui.min_rect()
                                );
                                assert!(ui.min_rect().height() <= 180.1);
                            },
                        );
                    },
                );
                output.drop_without_applying_deltas();
            }
        }
    }
}

#[test]
fn named_scalar_labels_are_display_only_in_both_editors() {
    let mut tab = tab();
    let mut template: freeorbit_core::TemplateDocument = serde_json::from_str(TEMPLATE).unwrap();
    template.types.insert(
        "Flags".into(),
        freeorbit_core::NamedTypeDefinition::Flags {
            storage: "u16le".into(),
            members: BTreeMap::from([("Read".into(), "1".into())]),
        },
    );
    let freeorbit_core::NamedTypeDefinition::Record { fields } =
        template.types.get_mut("Word").unwrap()
    else {
        panic!()
    };
    fields[0].type_name = "Flags".into();
    tab.document.overwrite(0, &[1, 0]).unwrap();
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "words", 0, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let field: super::super::model::FieldInfo =
        (&tab.structure.analysis().unwrap().fields[0].children[0].children[0]).into();
    assert!(field.value.contains("Flags.Read"));
    tab.structure.begin_scalar_edit(field.clone());
    assert_eq!(tab.structure.scalar_edit.as_ref().unwrap().value, "1");
    tab.structure.begin_inline_edit(field);
    assert_eq!(tab.structure.inline_edit.as_ref().unwrap().value, "1");
}

#[test]
fn collapsing_an_array_during_a_read_preserves_the_users_view_intent() {
    let mut tab = tab();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "words", 0, 8);
    tab.structure.collapsed.insert("words".into());
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert!(tab.structure.collapsed.contains("words"));
    assert_eq!(tab.structure.pages.loaded["words"].len, 8);
    assert!(tab.structure.scroll_to_path.is_none());
}

pub(super) fn click_pager_button(
    context: &eframe::egui::Context,
    state: &mut StructurePanelState,
    label: &str,
) -> Option<Action> {
    use eframe::egui;
    let frame = |state: &mut StructurePanelState, events| {
        let mut action = None;
        let output = context.run_ui(
            egui::RawInput {
                events,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(520.0, 500.0),
                )),
                ..Default::default()
            },
            |ui| action = super::controls(ui, state),
        );
        (action, output)
    };
    let (_, output) = frame(state, Vec::new());
    let position = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::epaint::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing visible pager button {label}"));
    output.drop_without_applying_deltas();
    let mut released = None;
    for pressed in [true, false] {
        let (action, output) = frame(
            state,
            vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        if !pressed {
            released = action;
        }
        output.drop_without_applying_deltas();
    }
    released
}

#[test]
fn real_pointer_buttons_emit_exact_next_and_last_requests() {
    use eframe::egui;
    let mut tab = tab();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "words", 0, 8);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let context = egui::Context::default();
    crate::ui::theme::configure(&context);
    crate::ui::i18n::set_language(&context, crate::ui::i18n::Language::English);
    assert!(matches!(
        click_pager_button(&context, &mut tab.structure, "›"),
        Some(Action::LoadArrayPage {
            start: 8,
            page_size: 8,
            ..
        })
    ));
    assert!(click_pager_button(&context, &mut tab.structure, "Pages…").is_none());
    assert!(matches!(
        click_pager_button(&context, &mut tab.structure, "Last"),
        Some(Action::LoadArrayPage {
            start: 4088,
            page_size: 8,
            ..
        })
    ));
}

#[test]
fn last_page_fits_complex_elements_before_calculating_the_unloaded_tail() {
    use eframe::egui;
    let mut tab = tab();
    tab.document = Document::new(Arc::new(MemorySource::new(vec![0; 10_000])));
    let mut template: freeorbit_core::TemplateDocument = serde_json::from_str(TEMPLATE).unwrap();
    let freeorbit_core::TemplateFieldKind::PagedArray { count, .. } = &mut template.fields[0].kind
    else {
        panic!()
    };
    *count = 100;
    template.types.insert(
        "Word".into(),
        freeorbit_core::NamedTypeDefinition::Record {
            fields: (0..100)
                .map(|index| freeorbit_core::NamedTypeField::new(format!("field{index}"), "u8"))
                .collect(),
        },
    );
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let context = egui::Context::default();
    crate::ui::theme::configure(&context);
    crate::ui::i18n::set_language(&context, crate::ui::i18n::Language::English);
    click_pager_button(&context, &mut tab.structure, "Pages…");
    assert!(matches!(
        click_pager_button(&context, &mut tab.structure, "Last"),
        Some(Action::LoadArrayPage {
            start: 98,
            page_size: 2,
            ..
        })
    ));
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "words", 98, 2);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(tab.structure.pages.loaded["words"].next, None);
    assert_eq!(
        tab.structure.analysis().unwrap().fields[0].children[0].offset,
        9800
    );
}

#[test]
fn compact_reveal_keeps_the_selected_name_and_value_above_the_clip_edge() {
    use eframe::egui;
    let mut tab = tab();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "words", 0, 16);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    tab.structure.selected_path = Some("words[0].value[0]".into());
    tab.structure.reveal_path("words[0].value[0]");
    let context = egui::Context::default();
    crate::ui::theme::configure(&context);
    let library = super::super::library::TemplateLibraryScan {
        entries: vec![],
        diagnostics: vec![],
    };
    for frame in 0..5 {
        let output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(180.0, 400.0),
                )),
                ..Default::default()
            },
            |ui| {
                super::super::view::panel(ui, &mut tab.structure, &tab.document, 0, &library);
            },
        );
        if frame == 4 {
            // 0x0100 is the first little-endian value in this fixture.
            let text = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Text(text) if text.galley.text() == "256" => {
                        Some((shape.clip_rect, text))
                    }
                    _ => None,
                })
                .next()
                .expect("selected value was painted");
            assert!(
                text.1.pos.y >= text.0.top() - 0.5,
                "selected value is clipped: {:?} {:?}",
                text.1.pos,
                text.0
            );
            assert!(text.1.pos.y + text.1.galley.size().y <= text.0.bottom() + 0.5);
            let name = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::epaint::Shape::Text(text) if text.galley.text() == "value" => {
                        Some((shape.clip_rect, text))
                    }
                    _ => None,
                })
                .expect("selected name was painted");
            assert!(
                name.1.pos.y >= name.0.top() - 0.5,
                "selected name is clipped: {:?} {:?}",
                name.1.pos,
                name.0
            );
            assert!(name.1.pos.y + name.1.galley.size().y <= name.0.bottom() + 0.5);
        }
        output.drop_without_applying_deltas();
    }
}
