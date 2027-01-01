use std::collections::HashSet;
use std::sync::Arc;

use freeorbit_core::{
    BytesDisplay, Document, FieldStatus, MemorySource, StructureField, TEMPLATE_VALUE_PREVIEW_BYTES,
};

use crate::ui::controls::tree_grid::ColumnSort;

use super::tree::{COLUMN_NAME, can_edit_structure_field, push_visible};
use super::*;

fn document(data: Vec<u8>) -> Document {
    Document::new(Arc::new(MemorySource::new(data)))
}

#[test]
fn async_draft_results_are_source_bound_and_do_not_install_a_template() {
    let document = document(vec![7]);
    let mut state = StructurePanelState::default();
    state.begin_template_edit();
    let source = state.template_draft_source().unwrap().to_owned();
    let template = freeorbit_core::load_template_json(&source).unwrap();
    let analysis =
        freeorbit_core::parse_document_with_template(&document, &template, Default::default());
    state.template_preview_pending();
    state.accept_template_preview(
        "different draft",
        &document,
        Ok(crate::tools::template_workspace::TemplatePreview {
            template: template.clone(),
            analysis: analysis.clone(),
        }),
    );
    assert!(state.template_editor.as_ref().unwrap().preview.is_none());
    state.accept_template_preview(
        &source,
        &document,
        Ok(crate::tools::template_workspace::TemplatePreview { template, analysis }),
    );
    assert!(state.template.is_none());
    assert!(state.template_editor.as_ref().unwrap().preview.is_some());
    assert!(
        state
            .template_editor
            .as_ref()
            .unwrap()
            .preview_version
            .unwrap()
            .matches(&document)
    );
    state.accept_template_preview(&source, &document, Err("cancelled".into()));
    let editor = state.template_editor.as_ref().unwrap();
    assert_eq!(editor.error.as_deref(), Some("cancelled"));
    assert!(editor.preview.is_none());
    assert!(!document.can_undo());
}

#[test]
fn template_editor_starts_with_a_valid_generic_draft_and_preserves_loaded_templates() {
    let document = document(vec![0xAB; 8]);
    let mut state = StructurePanelState::default();
    state.begin_template_edit();
    let draft = state.template_editor.as_ref().unwrap().source.clone();
    assert!(freeorbit_core::load_template_json(&draft).is_ok());
    assert!(draft.contains("custom.template"));
    let compiled = freeorbit_core::load_template_json(&draft).unwrap();
    state.install_template(compiled, &document, None);
    assert!(state.template_editor.is_none());
    assert_eq!(state.template_name.as_deref(), Some("New template"));
    assert!(state.template_path.is_none());

    let existing = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/example-header.json"
    ));
    state.load_json_text(existing, &document).unwrap();
    state.begin_template_edit();
    let draft = &state.template_editor.as_ref().unwrap().source;
    assert!(draft.contains("example.header"));
    assert_eq!(
        freeorbit_core::load_template_json(draft)
            .unwrap()
            .document()
            .id,
        "example.header"
    );
}

#[test]
fn template_editor_save_is_atomic_and_invalid_json_keeps_the_current_template() {
    let document = document(vec![0xAB; 8]);
    let mut state = StructurePanelState::default();
    state.begin_template_edit();
    let source = state.template_editor.as_ref().unwrap().source.clone();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("new-template.json");
    state.save_json_text(&path, &source, &document).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
    assert_eq!(state.template_path.as_deref(), Some(path.as_path()));
    assert!(state.template_editor.is_none());

    state.begin_template_edit();
    assert!(state.save_json_text(&path, "{broken", &document).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
    assert_eq!(
        state.template.as_ref().unwrap().document().id,
        "custom.template"
    );
    assert!(state.template_editor.is_some());
    assert!(
        state
            .save_json_text(&directory.path().join("wrong.txt"), &source, &document)
            .is_err()
    );

    let replacement = source.replace("New template", "Renamed template");
    state
        .save_json_text(&path, &replacement, &document)
        .unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), replacement);
    assert_eq!(state.template_name.as_deref(), Some("Renamed template"));
}

#[test]
fn template_preview_reports_document_errors_without_replacing_the_active_template() {
    let document = document(vec![0xAB; 8]);
    let mut state = StructurePanelState::default();
    let active = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/example-header.json"
    ));
    state.load_json_text(active, &document).unwrap();
    let alternate = freeorbit_core::load_template_json(
        r#"{"schema_version":1,"id":"preview.other","name":"Other","fields":[{"id":"payload","name":"Payload","at":0,"kind":{"type":"bytes","length":16,"display":"hex"}}]}"#,
    )
    .unwrap();
    let preview = super::template_editor::preview_template(&document, &alternate);
    assert_eq!(preview.status, FieldStatus::Truncated);
    assert!(!preview.diagnostics.is_empty());
    assert_eq!(
        state.template.as_ref().unwrap().document().id,
        "example.header"
    );

    let large = freeorbit_core::load_template_json(
        r#"{"schema_version":1,"id":"preview.large","name":"Large","fields":[{"id":"payload","name":"Payload","at":0,"kind":{"type":"bytes","length":300000,"display":"hex"}}]}"#,
    )
    .unwrap();
    let bounded = super::template_editor::preview_template(&document, &large);
    assert_eq!(bounded.status, FieldStatus::Invalid);
    assert!(
        bounded
            .diagnostics
            .iter()
            .any(|item| item.message.contains("max_field_bytes"))
    );
}

#[test]
fn template_preview_is_invalidated_by_edits_and_same_revision_document_replacement() {
    let mut current = document(vec![0xAB; 8]);
    let mut state = StructurePanelState::default();
    state.begin_template_edit();
    let template =
        freeorbit_core::load_template_json(&state.template_editor.as_ref().unwrap().source)
            .unwrap();
    let editor = state.template_editor.as_mut().unwrap();
    editor.preview = Some(Box::new(super::template_editor::preview_state(
        crate::tools::template_workspace::TemplatePreview {
            template: template.clone(),
            analysis: super::template_editor::preview_template(&current, &template),
        },
        &current,
    )));
    editor.preview_version = Some(super::model::PreviewDocumentVersion::capture(&current));
    assert!(!editor.invalidate_stale_preview(&current));

    current.overwrite(0, &[0xCD]).unwrap();
    assert!(editor.invalidate_stale_preview(&current));
    assert!(editor.preview.is_none());

    let original = document(vec![0xAB; 8]);
    let replacement = document(vec![0xAB; 8]);
    editor.preview = Some(Box::new(super::template_editor::preview_state(
        crate::tools::template_workspace::TemplatePreview {
            template: template.clone(),
            analysis: super::template_editor::preview_template(&original, &template),
        },
        &original,
    )));
    editor.preview_version = Some(super::model::PreviewDocumentVersion::capture(&original));
    assert!(editor.invalidate_stale_preview(&replacement));
}

fn field(path: &str, name: &str, size: u64, children: Vec<StructureField>) -> StructureField {
    StructureField {
        name: name.to_owned(),
        r#type: "u8".to_owned(),
        description: None,
        value: "0".to_owned(),
        offset: 0,
        size,
        children,
        path: path.to_owned(),
        status: FieldStatus::Complete,
        dtype: None,
        display: None,
        display_value: None,
        bit_slice: None,
    }
}

fn sample_tree() -> Vec<StructureField> {
    vec![
        field(
            "header",
            "Header",
            16,
            vec![
                field("header.magic", "Magic", 4, vec![]),
                field("header.count", "Count", 2, vec![]),
            ],
        ),
        field("body", "Body", 8, vec![]),
    ]
}

#[test]
fn compact_structure_panel_keeps_long_values_inside_a_narrow_dock() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/scaled-layout.json"
    ));
    let mut bytes = vec![0xAB; 64];
    bytes[0] = 16;
    bytes[1] = 1;
    bytes[8] = 0;
    let document = document(bytes);
    let mut state = StructurePanelState::default();
    state.load_json_text(source, &document).unwrap();
    let library = TemplateLibraryScan {
        entries: Vec::new(),
        diagnostics: Vec::new(),
    };
    let context = eframe::egui::Context::default();
    let output = context.run_ui(
        eframe::egui::RawInput {
            screen_rect: Some(eframe::egui::Rect::from_min_size(
                eframe::egui::Pos2::ZERO,
                eframe::egui::vec2(400.0, 700.0),
            )),
            ..Default::default()
        },
        |ui| {
            ui.scope_builder(
                eframe::egui::UiBuilder::new().max_rect(eframe::egui::Rect::from_min_size(
                    ui.cursor().min,
                    eframe::egui::vec2(340.0, 600.0),
                )),
                |ui| {
                    ui.set_width(340.0);
                    panel(ui, &mut state, &document, 0, &library);
                    assert!(ui.min_rect().width() <= 340.1, "{:?}", ui.min_rect());
                },
            );
        },
    );
    output.drop_without_applying_deltas();
}

#[test]
fn complete_long_flag_annotations_wrap_inside_the_structure_dock() {
    use eframe::egui;
    let members: std::collections::BTreeMap<_, _> = (0..64)
        .map(|bit| {
            (
                format!("Bit{bit}_{}", "x".repeat(110)),
                (1_u64 << bit).to_string(),
            )
        })
        .collect();
    let source = serde_json::json!({"schema_version":1,"id":"long_flags","name":"Long flags",
        "types":{"F":{"kind":"flags","storage":"u64le","members":members}},
        "fields":[{"id":"flags","name":"Flags","at":0,"kind":{"type":"named","name":"F"}}]})
    .to_string();
    let document = document(u64::MAX.to_le_bytes().to_vec());
    let mut state = StructurePanelState::default();
    state.load_json_text(&source, &document).unwrap();
    let library = TemplateLibraryScan {
        entries: Vec::new(),
        diagnostics: Vec::new(),
    };
    let context = egui::Context::default();
    let mut width = 0_f32;
    for _ in 0..4 {
        context
            .run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 700.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    ui.scope_builder(
                        egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(
                            ui.cursor().min,
                            egui::vec2(340.0, 600.0),
                        )),
                        |ui| {
                            ui.set_width(340.0);
                            panel(ui, &mut state, &document, 0, &library);
                            width = width.max(ui.min_rect().width());
                        },
                    );
                },
            )
            .drop_without_applying_deltas();
    }
    assert!(
        width <= 340.1,
        "long flag annotations widened the panel to {width}"
    );
}

#[test]
fn visible_rows_default_expands_everything_in_tree_order() {
    let tree = sample_tree();
    let mut rows = Vec::new();
    push_visible(
        &tree,
        0,
        &HashSet::new(),
        None,
        "",
        &mut rows,
        (
            &Default::default(),
            &Default::default(),
            &Default::default(),
        ),
    );
    let paths: Vec<&str> = rows.iter().map(|row| row.field.path.as_str()).collect();
    assert_eq!(paths, ["header", "header.magic", "header.count", "body"]);
    assert_eq!(rows[1].depth, 1);
}

#[test]
fn collapsed_node_hides_its_subtree() {
    let tree = sample_tree();
    let collapsed = HashSet::from(["header".to_owned()]);
    let mut rows = Vec::new();
    push_visible(
        &tree,
        0,
        &collapsed,
        None,
        "",
        &mut rows,
        (
            &Default::default(),
            &Default::default(),
            &Default::default(),
        ),
    );
    let paths: Vec<&str> = rows.iter().map(|row| row.field.path.as_str()).collect();
    assert_eq!(paths, ["header", "body"]);
    assert!(!rows[0].open);
}

#[test]
fn filter_keeps_matching_ancestors_and_expands_the_path() {
    let tree = sample_tree();
    let mut rows = Vec::new();
    push_visible(
        &tree,
        0,
        &HashSet::new(),
        None,
        "count",
        &mut rows,
        (
            &Default::default(),
            &Default::default(),
            &Default::default(),
        ),
    );
    let paths: Vec<&str> = rows.iter().map(|row| row.field.path.as_str()).collect();
    assert_eq!(paths, ["header", "header.count"]);
    assert!(rows[0].open);
}

#[test]
fn sibling_sort_reorders_brothers_but_keeps_subtrees_attached() {
    let tree = sample_tree();
    let sort = Some(ColumnSort {
        column: COLUMN_NAME,
        ascending: true,
    });
    let mut rows = Vec::new();
    push_visible(
        &tree,
        0,
        &HashSet::new(),
        sort,
        "",
        &mut rows,
        (
            &Default::default(),
            &Default::default(),
            &Default::default(),
        ),
    );
    let paths: Vec<&str> = rows.iter().map(|row| row.field.path.as_str()).collect();
    assert_eq!(paths, ["body", "header", "header.count", "header.magic"]);
    let descending = Some(ColumnSort {
        column: COLUMN_NAME,
        ascending: false,
    });
    let mut rows = Vec::new();
    push_visible(
        &tree,
        0,
        &HashSet::new(),
        descending,
        "",
        &mut rows,
        (
            &Default::default(),
            &Default::default(),
            &Default::default(),
        ),
    );
    let paths: Vec<&str> = rows.iter().map(|row| row.field.path.as_str()).collect();
    assert_eq!(paths, ["header", "header.magic", "header.count", "body"]);
}

#[test]
fn reveal_path_expands_ancestors_and_marks_scroll_target() {
    let mut state = StructurePanelState {
        collapsed: HashSet::from(["header".to_owned(), "header.sub".to_owned()]),
        ..StructurePanelState::default()
    };
    state.reveal_path("header.sub.leaf");
    assert!(state.collapsed.is_empty());
    assert_eq!(state.scroll_to_path.as_deref(), Some("header.sub.leaf"));
}

#[test]
fn edit_success_clears_both_dialog_and_inline_editors() {
    let mut state = StructurePanelState::default();
    let info = FieldInfo::from(&field("root.value", "Value", 2, vec![]));
    state.begin_inline_edit(info.clone());
    state.begin_scalar_edit(info);
    state.scalar_edit_succeeded("root.value".to_owned());
    assert!(state.inline_edit.is_none());
    assert!(state.scalar_edit.is_none());
    assert_eq!(state.selected_path.as_deref(), Some("root.value"));
}

#[test]
fn cache_reparses_after_document_revision() {
    let mut document = document(b"MZ\0\0".to_vec());
    let mut state = StructurePanelState::default();
    state.ensure_analysis(&document).unwrap();
    let revision = state.cached_revision;

    document.overwrite(0, b"NO").unwrap();
    state.ensure_analysis(&document).unwrap();

    assert_ne!(state.cached_revision, revision);
    assert_eq!(
        state.analysis().unwrap().format,
        freeorbit_core::StructureFormat::Unknown
    );
}

#[test]
fn script_results_are_read_only_and_do_not_replace_json_template() {
    let mut document = document(vec![0xAB; 8]);
    let mut state = StructurePanelState::default();
    let template = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/example-header.json"
    ));
    state.load_json_text(template, &document).unwrap();
    let template_id = state.template.as_ref().unwrap().document().id.clone();
    state.set_script_results(
        &[
            freeorbit_core::ScriptResult {
                name: "Header".into(),
                value: freeorbit_core::ScriptResultValue::Bytes { hex: "ABCD".into() },
                range: Some(freeorbit_core::ScriptResultRange { offset: 2, size: 2 }),
            },
            freeorbit_core::ScriptResult {
                name: "No range".into(),
                value: freeorbit_core::ScriptResultValue::Unsigned { value: 7 },
                range: None,
            },
            freeorbit_core::ScriptResult {
                name: "Invalid range".into(),
                value: freeorbit_core::ScriptResultValue::Unsigned { value: 7 },
                range: Some(freeorbit_core::ScriptResultRange { offset: 7, size: 2 }),
            },
        ],
        &document,
    );

    assert!(state.show_script_results);
    assert_eq!(state.analysis().unwrap().fields.len(), 1);
    let field = &state.analysis().unwrap().fields[0];
    assert_eq!(field.offset, 2);
    assert!(!can_edit_structure_field(field));
    assert_eq!(state.deepest_at(2).unwrap().1, "script.result[0]");
    assert_eq!(state.template.as_ref().unwrap().document().id, template_id);

    state.switch_to_script_results(false);
    state.ensure_analysis(&document).unwrap();
    assert_eq!(
        state.analysis().unwrap().template.as_ref().unwrap().id,
        template_id
    );
    state.switch_to_script_results(true);
    document.overwrite(0, &[0]).unwrap();
    assert!(state.active_field_info(&document, 2).is_none());
    state.ensure_analysis(&document).unwrap();
    assert!(!state.show_script_results);
    assert!(state.script_analysis.is_none());
    assert_eq!(state.template.as_ref().unwrap().document().id, template_id);
}

#[test]
fn loads_finds_and_clears_external_template() {
    let path =
        std::env::temp_dir().join(format!("freeorbit-structure-{}.json", std::process::id()));
    let json = r#"{"schema_version":1,"id":"test","name":"Test","matchers":[],"fields":[{"id":"root","name":"Root","at":0,"kind":{"type":"struct","fields":[{"id":"value","name":"Value","at":1,"kind":{"type":"scalar","dtype":"u16le"}}]}}]}"#;
    std::fs::write(&path, json).unwrap();
    let document = document(vec![0, 1, 2]);
    let mut state = StructurePanelState::default();

    state.load_json_file(&path, &document).unwrap();
    state.ensure_analysis(&document).unwrap();
    assert_eq!(state.deepest_at(1).unwrap().1, "root.value");
    assert_eq!(
        state.analysis().unwrap().template.as_ref().unwrap().id,
        "test"
    );

    state.clear();
    state.ensure_analysis(&document).unwrap();
    assert!(state.template.is_none());
    assert!(state.analysis().unwrap().template.is_none());
    let _ = std::fs::remove_file(path);
}

#[test]
fn generated_nested_script_fields_are_read_only_fresh_and_independent_of_json() {
    let mut document = document(vec![1; 8]);
    let mut state = StructurePanelState::default();
    state
        .load_json_text(
            include_str!("../../../../../../templates/example-header.json"),
            &document,
        )
        .unwrap();
    let template_id = state.template.as_ref().unwrap().document().id.clone();
    let execution = freeorbit_core::execute_script(
        &document,
        "struct root\nstruct nested\nfield value u8\nendstruct\nendstruct",
        0,
        freeorbit_core::ScriptLimits::default(),
        None,
    )
    .unwrap();
    state.set_script_analysis(&execution.results, &execution.structure, &document);
    let root = &state.analysis().unwrap().fields[0];
    let leaf = &root.children[0].children[0];
    assert_eq!(leaf.name, "value");
    assert!(!can_edit_structure_field(leaf));
    assert_eq!(state.deepest_at(0).unwrap().1, leaf.path);
    assert_eq!(state.template.as_ref().unwrap().document().id, template_id);
    document.overwrite(0, &[2]).unwrap();
    state.ensure_analysis(&document).unwrap();
    assert!(!state.show_script_results);
    assert!(state.script_analysis.is_none());
}

#[test]
fn variable_payload_reparses_actual_size_after_header_edit() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../templates/variable-payload.json");
    let mut bytes = vec![0; 32];
    bytes[..2].copy_from_slice(&3_u16.to_le_bytes());
    bytes[2..4].copy_from_slice(&20_u16.to_le_bytes());
    bytes[20..23].copy_from_slice(b"ABC");
    let mut document = document(bytes);
    let mut state = StructurePanelState::default();
    state.load_json_file(&path, &document).unwrap();
    state.ensure_analysis(&document).unwrap();
    let field = state.field_info_at(21).unwrap();
    assert_eq!((field.offset, field.size), (20, 3));

    document.overwrite(0, &2_u16.to_le_bytes()).unwrap();
    state.ensure_analysis(&document).unwrap();
    let field = state.field_info_at(21).unwrap();
    assert_eq!((field.offset, field.size), (20, 2));
    assert!(state.field_info_at(22).is_none());
}

#[test]
fn bitfield_text_template_shows_editable_storage_and_slices() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/bitfield-header.json"
    ));
    let document = document(vec![0x0B, 0x0A]);
    let mut state = StructurePanelState::default();
    state.load_json_text(source, &document).unwrap();
    let analysis = state.ensure_analysis(&document).unwrap();
    let parent = &analysis.fields[0];
    assert!(can_edit_structure_field(parent));
    assert_eq!(parent.children[1].value, "5");
    assert!(can_edit_structure_field(&parent.children[1]));
    assert_eq!(state.field_info_at(0).unwrap().path, "flags");
    assert!(state.template_path.is_none());
}

#[test]
fn text_template_loader_rejects_oversize_input_without_replacing_active_template() {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/bitfield-header.json"
    ));
    let document = document(vec![0x0B, 0x0A]);
    let mut state = StructurePanelState::default();
    state.load_json_text(source, &document).unwrap();
    let name = state.template_name.clone();

    let oversized = " ".repeat(super::library::MAX_TEMPLATE_BYTES as usize + 1);
    assert!(state.load_json_text(&oversized, &document).is_err());
    assert_eq!(state.template_name, name);
    assert_eq!(
        state.ensure_analysis(&document).unwrap().fields[0].value,
        "2571"
    );
}

#[test]
fn template_file_reader_caps_actual_bytes_and_preserves_loaded_state_on_error() {
    let path = std::env::temp_dir().join(format!(
        "freeorbit-template-read-limit-{}.json",
        std::process::id()
    ));
    let valid = r#"{"schema_version":1,"id":"limited","name":"Limited","fields":[]}"#;
    let exact = format!(
        "{valid}{}",
        " ".repeat(super::library::MAX_TEMPLATE_BYTES as usize - valid.len())
    );
    std::fs::write(&path, &exact).unwrap();
    assert_eq!(
        super::library::read_template_file(&path).unwrap().len(),
        exact.len()
    );
    let document = document(vec![0]);
    let mut state = StructurePanelState::default();
    state.load_json_file(&path, &document).unwrap();
    assert_eq!(state.template_name.as_deref(), Some("Limited"));

    std::fs::write(&path, format!("{exact} ")).unwrap();
    let error = super::library::read_template_file(&path).unwrap_err();
    assert!(error.to_string().contains("1 MiB"));
    assert!(state.load_json_file(&path, &document).is_err());
    assert_eq!(state.template_name.as_deref(), Some("Limited"));

    std::fs::write(&path, [0xFF]).unwrap();
    assert_eq!(
        super::library::read_template_file(&path)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidData
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn large_template_byte_values_are_navigation_only_in_structure_panel() {
    let mut bytes = field(
        "payload",
        "Payload",
        TEMPLATE_VALUE_PREVIEW_BYTES as u64,
        vec![],
    );
    bytes.display = Some(BytesDisplay::Hex);
    assert!(can_edit_structure_field(&bytes));
    bytes.size += 1;
    assert!(!can_edit_structure_field(&bytes));
}

#[test]
fn active_field_prefers_explicit_tree_selection() {
    let path = std::env::temp_dir().join(format!(
        "freeorbit-structure-active-{}.json",
        std::process::id()
    ));
    let json = r#"{"schema_version":1,"id":"active","name":"Active","matchers":[],"fields":[{"id":"first","name":"First","at":0,"kind":{"type":"scalar","dtype":"u8"}},{"id":"second","name":"Second","at":1,"kind":{"type":"scalar","dtype":"u8"}}]}"#;
    std::fs::write(&path, json).unwrap();
    let document = document(vec![1, 2]);
    let mut state = StructurePanelState::default();
    state.load_json_file(&path, &document).unwrap();
    state.ensure_analysis(&document).unwrap();
    assert_eq!(state.active_field_info(&document, 0).unwrap().path, "first");
    state.selected_path = Some("second".to_owned());
    assert_eq!(
        state.active_field_info(&document, 0).unwrap().path,
        "second"
    );
    assert_eq!(state.field_info_at(1).unwrap().name, "Second");
    let _ = std::fs::remove_file(path);
}

#[test]
fn template_directory_scan_is_sorted_validated_and_non_recursive() {
    let directory = std::env::temp_dir().join(format!(
        "freeorbit-template-directory-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("nested")).unwrap();
    let valid = |id: &str, name: &str| {
        format!(r#"{{"schema_version":1,"id":"{id}","name":"{name}","matchers":[],"fields":[]}}"#)
    };
    std::fs::write(directory.join("b.json"), valid("b", "Bravo")).unwrap();
    std::fs::write(directory.join("a.json"), valid("a", "Alpha")).unwrap();
    std::fs::write(directory.join("bad.json"), "not json").unwrap();
    std::fs::write(
        directory.join("nested").join("hidden.json"),
        valid("h", "Hidden"),
    )
    .unwrap();
    let scan = scan_template_directories(std::slice::from_ref(&directory));
    assert_eq!(
        scan.entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect::<Vec<_>>(),
        ["Alpha", "Bravo"]
    );
    assert_eq!(scan.diagnostics.len(), 1);
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn template_library_auto_match_ignores_matcherless_templates() {
    let directory =
        std::env::temp_dir().join(format!("freeorbit-template-auto-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let matcherless = r#"{"schema_version":1,"id":"a","name":"A","matchers":[],"fields":[]}"#;
    let matching = r#"{"schema_version":1,"id":"b","name":"B","matchers":[{"type":"magic","offset":0,"hex":"4D5A"}],"fields":[]}"#;
    std::fs::write(directory.join("a.json"), matcherless).unwrap();
    std::fs::write(directory.join("b.json"), matching).unwrap();
    let scan = scan_template_directories(std::slice::from_ref(&directory));
    let document = document(b"MZ payload".to_vec());
    let mut state = StructurePanelState::default();
    assert_eq!(
        state
            .auto_load_matching(&scan.entries, &document)
            .unwrap()
            .file_name()
            .unwrap(),
        "b.json"
    );
    assert_eq!(state.template_name.as_deref(), Some("B"));
    std::fs::remove_dir_all(directory).unwrap();
}
