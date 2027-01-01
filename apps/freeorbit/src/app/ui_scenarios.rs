use super::FreeOrBitApp;
use crate::document_tab::{Bookmark, DocumentTab};
use crate::tools::{
    static_analysis::{MAX_STRING_RESULTS, StaticAnalysisPage},
    write_back::model::*,
};
use crate::ui::{
    dock,
    i18n::{Language, localized},
};
use eframe::egui;
use freeorbit_adb::AdbProcess;
use freeorbit_core::{
    Document, JobOwner, MemorySource, OrfMatch, OrfScalarType, ProcessMemorySource,
    StringExtractionOptions, analyze_static,
};
use freeorbit_frida::FridaProcess;
use freeorbit_windows::{AssociationStatus, ProcessInfo};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
mod bt_templates;
mod layout_pages;
mod script_views;

impl FreeOrBitApp {
    pub fn enable_smoke_test(&mut self) {
        self.persistence_coordinator.discard_settings_changes();
        self.smoke_test_frames = Some(0);
    }

    pub fn enable_ui_screenshot(&mut self, path: PathBuf) {
        self.persistence_coordinator.discard_settings_changes();
        self.ui_screenshot = Some((path, 0, false, Instant::now()));
    }

    pub fn enable_ui_scenario(&mut self, scenario: &str) {
        if let Some(scenario) = scenario.strip_prefix("zh-") {
            self.preferences.language = Language::SimplifiedChinese;
            self.enable_ui_scenario(scenario);
            return;
        }
        if self.enable_layout_page_scenario(scenario)
            || self.enable_script_view_scenario(scenario)
            || self.enable_bt_template_scenario(scenario)
        {
            return;
        }
        match scenario {
            "paged-array-preview" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(
                    (0..4096_u16)
                        .flat_map(|index| (index + 1000).to_le_bytes())
                        .collect(),
                )));
                tab.structure
                    .load_json_text(
                        include_str!("../../../../templates/example-header.json"),
                        &tab.document,
                    )
                    .expect("installed example");
                let source = include_str!("../../../../templates/paged-word-array.json").to_owned();
                tab.structure.begin_template_draft(source.clone());
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
                self.submit_template_preview(source, false);
            }
            "paged-array" | "paged-array-tail" => {
                let start = if scenario == "paged-array-tail" {
                    4092
                } else {
                    0
                };
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(
                    (0..4096_u16)
                        .flat_map(|index| (index + 1000).to_le_bytes())
                        .collect(),
                )));
                tab.structure
                    .load_json_text(
                        include_str!("../../../../templates/paged-word-array.json"),
                        &tab.document,
                    )
                    .unwrap();
                tab.structure.ensure_analysis(&tab.document).unwrap();
                let action = tab.structure.array_action("words", start, 16).unwrap();
                tab.structure.selected_path = Some(format!("words[{start}].value[0]"));
                tab.navigate_document_range(start * 2, 2);
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
                self.handle_structure_action(action);
            }
            "layout-script" | "layout-debugger" | "layout-structure" => {
                self.current_mut().document = Document::new(Arc::new(MemorySource::new(
                    b"\x02\x03One\x01\x64\x00\x03Two\x00".to_vec(),
                )));
                let library =
                    include_str!("../../../../examples/scripts/layouts/lib/records.fobscript");
                self.analysis_tools.script.set_source_bundle(
                    include_str!("../../../../examples/scripts/layouts/record-inspector.fobscript"),
                    std::collections::BTreeMap::from([(
                        "lib/records.fobscript".into(),
                        library.into(),
                    )]),
                );
                if scenario != "layout-structure" {
                    self.analysis_tools.script.open();
                }
                let action = if scenario == "layout-debugger" {
                    let line = library
                        .lines()
                        .position(|line| line == "field code u16le")
                        .unwrap()
                        + 1;
                    self.analysis_tools
                        .script
                        .set_debug_configuration(&format!("lib/records.fobscript:{line}"), false);
                    self.analysis_tools
                        .script
                        .set_watch_expression("$name_length + $version");
                    crate::tools::script::ScriptAction::Debug
                } else if scenario == "layout-structure" {
                    self.ui_structure_default_open = true;
                    self.reveal_panel(dock::DockTab::Structure);
                    crate::tools::script::ScriptAction::Run
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "dynamic-array-script" | "dynamic-array-debugger" => {
                self.current_mut().document = Document::new(Arc::new(MemorySource::new(vec![
                    2, 100, 0, 1, 10, 0, 200, 0, 3, 20, 0,
                ])));
                let source =
                    include_str!("../../../../examples/scripts/dynamic-record-array.fobscript");
                self.analysis_tools.script.set_source(source);
                self.analysis_tools.script.open();
                let action = if scenario == "dynamic-array-debugger" {
                    let line = source.lines().position(|line| line == "endstruct").unwrap() + 1;
                    self.analysis_tools
                        .script
                        .set_debug_configuration(&line.to_string(), false);
                    self.analysis_tools
                        .script
                        .set_watch_expression("$entries[1].payload.count");
                    crate::tools::script::ScriptAction::Debug
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "dynamic-array-template" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![
                    2, 100, 0, 1, 10, 0, 200, 0, 3, 20, 0,
                ])));
                tab.structure
                    .load_json_text(
                        include_str!("../../../../templates/dynamic-record-array.json"),
                        &tab.document,
                    )
                    .unwrap();
                tab.structure.selected_path = Some("entries[1].code".into());
                tab.structure.reveal_path("entries[1].code");
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "namespace-script" | "namespace-debugger" => {
                self.current_mut().document =
                    Document::new(Arc::new(MemorySource::new(vec![1, 2, 3])));
                let source = include_str!(
                    "../../../../examples/scripts/namespaces/record-inspector.fobscript"
                );
                let little =
                    include_str!("../../../../examples/scripts/namespaces/lib/little.fobscript");
                self.analysis_tools.script.set_source_bundle(
                    source,
                    std::collections::BTreeMap::from([
                        ("lib/little.fobscript".into(), little.into()),
                        (
                            "lib/big.fobscript".into(),
                            include_str!(
                                "../../../../examples/scripts/namespaces/lib/big.fobscript"
                            )
                            .into(),
                        ),
                        (
                            "lib/common.fobscript".into(),
                            include_str!(
                                "../../../../examples/scripts/namespaces/lib/common.fobscript"
                            )
                            .into(),
                        ),
                    ]),
                );
                self.analysis_tools.script.open();
                let action = if scenario == "namespace-debugger" {
                    let line = little
                        .lines()
                        .position(|line| line.starts_with("let header"))
                        .unwrap()
                        + 1;
                    self.analysis_tools
                        .script
                        .set_debug_configuration(&format!("lib/little.fobscript:{line}"), false);
                    self.analysis_tools
                        .script
                        .set_watch_expression("sizeof(\"Header\") + $Shared::Access.Read");
                    crate::tools::script::ScriptAction::Debug
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "namespace-template" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![1, 2, 3])));
                tab.structure
                    .load_json_text(
                        include_str!("../../../../templates/namespaced-record.json"),
                        &tab.document,
                    )
                    .unwrap();
                tab.structure.selected_path = Some("little.code".into());
                tab.structure.reveal_path("little.code");
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "named-union-script" | "named-union-debugger" => {
                self.current_mut().document = Document::new(Arc::new(MemorySource::new(vec![
                    0xAA, 1, 2, 3, 4, 0x12, 0x34,
                ])));
                let source =
                    include_str!("../../../../examples/scripts/named-union-record.fobscript");
                self.analysis_tools.script.set_source(source);
                self.analysis_tools.script.open();
                let action = if scenario == "named-union-debugger" {
                    let line = source
                        .lines()
                        .position(|line| line.starts_with("return {byte:"))
                        .expect("union example return")
                        + 1;
                    self.analysis_tools
                        .script
                        .set_debug_configuration(&line.to_string(), false);
                    self.analysis_tools.script.set_watch_expression(
                        "$packet.payload.byte + offsetof(\"Packet\",\"tail\")",
                    );
                    crate::tools::script::ScriptAction::Debug
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "named-union-template" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![
                    0xAA, 1, 2, 3, 4, 0x12, 0x34,
                ])));
                tab.structure
                    .load_json_text(
                        include_str!("../../../../templates/named-union-record.json"),
                        &tab.document,
                    )
                    .expect("valid named union template");
                tab.structure.selected_path = Some("packet.payload.bits".into());
                tab.structure.reveal_path("packet.payload.bits");
                tab.view.cursor = 1;
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "named-flags-script" | "named-flags-debugger" => {
                self.current_mut().document =
                    Document::new(Arc::new(MemorySource::new(vec![0x83, 0, 0x12, 0x34])));
                let source =
                    include_str!("../../../../examples/scripts/named-flags-record.fobscript");
                self.analysis_tools.script.set_source(source);
                self.analysis_tools.script.open();
                let action = if scenario == "named-flags-debugger" {
                    let line = source
                        .lines()
                        .position(|line| line.starts_with("return flag_info"))
                        .expect("flags return")
                        + 1;
                    self.analysis_tools
                        .script
                        .set_debug_configuration(&line.to_string(), false);
                    self.analysis_tools
                        .script
                        .set_watch_expression("flag_info(\"Access\",$access).unknown_bits");
                    crate::tools::script::ScriptAction::Debug
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "named-flags-template" => {
                let tab = self.current_mut();
                tab.document =
                    Document::new(Arc::new(MemorySource::new(vec![0x83, 0, 0x12, 0x34])));
                tab.structure
                    .load_json_text(
                        include_str!("../../../../templates/named-flags-record.json"),
                        &tab.document,
                    )
                    .expect("valid named flags template");
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "packed-types-script" | "packed-types-debugger" => {
                self.current_mut().document = Document::new(Arc::new(MemorySource::new(vec![
                    0x12, 0x34, 255, 0xAB, 0xCD, 1,
                ])));
                let source =
                    include_str!("../../../../examples/scripts/packed-types-record.fobscript");
                self.analysis_tools.script.set_source(source);
                self.analysis_tools.script.open();
                let action = if scenario == "packed-types-debugger" {
                    let line = source
                        .lines()
                        .position(|line| line.starts_with("return {count:"))
                        .expect("packed example return")
                        + 1;
                    self.analysis_tools
                        .script
                        .set_debug_configuration(&line.to_string(), false);
                    self.analysis_tools
                        .script
                        .set_watch_expression("$rows[1].id + sizeof(\"Packet\")");
                    crate::tools::script::ScriptAction::Debug
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "packed-types-template" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![
                    0x12, 0x34, 255, 0xAB, 0xCD, 1,
                ])));
                tab.structure
                    .load_json_text(
                        include_str!("../../../../templates/packed-types-record.json"),
                        &tab.document,
                    )
                    .expect("valid packed type template");
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "script-composites" | "script-composites-debugger" | "script-composites-paged" => {
                self.current_mut().document = Document::new(Arc::new(MemorySource::new(vec![
                    2, 0x34, 0x12, 0xfe, 0x78, 0x56, 5,
                ])));
                let source =
                    include_str!("../../../../examples/scripts/composite-records.fobscript");
                self.analysis_tools.script.set_source(source);
                self.analysis_tools.script.open();
                let action = if scenario == "script-composites-debugger" {
                    let line = source
                        .lines()
                        .position(|line| line.starts_with("return {total:"))
                        .expect("composite return")
                        + 1;
                    self.analysis_tools
                        .script
                        .set_debug_configuration(&line.to_string(), false);
                    self.analysis_tools
                        .script
                        .set_watch_expression("$data[1].count + $first.count");
                    crate::tools::script::ScriptAction::Debug
                } else {
                    if scenario == "script-composites-paged" {
                        self.analysis_tools.script.set_source("let entries []\nrepeat 96 index\nlet entries append($entries, $index)\nendrepeat\npublish_value entries $entries");
                    }
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "script-modules-sources" => {
                self.analysis_tools.script.open();
                let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../examples/scripts/modules/record-inspector.fobscript");
                let owner = self.current().job_owner();
                self.error = self
                    .analysis_tools
                    .script
                    .load_source(&mut self.jobs, owner, Some(path))
                    .err();
            }
            "script-modules" | "script-modules-debugger" => {
                self.current_mut().document =
                    Document::new(Arc::new(MemorySource::new(vec![255, 255, 0, 3])));
                let source =
                    include_str!("../../../../examples/scripts/modules/record-inspector.fobscript");
                let modules = std::collections::BTreeMap::from([
                    (
                        "lib/record.fobscript".into(),
                        include_str!("../../../../examples/scripts/modules/lib/record.fobscript")
                            .into(),
                    ),
                    (
                        "lib/types.fobscript".into(),
                        include_str!("../../../../examples/scripts/modules/lib/types.fobscript")
                            .into(),
                    ),
                ]);
                self.analysis_tools
                    .script
                    .set_source_bundle(source, modules);
                self.analysis_tools.script.open();
                let action = if scenario == "script-modules-debugger" {
                    self.analysis_tools
                        .script
                        .set_debug_configuration("lib/record.fobscript:13", false);
                    self.analysis_tools
                        .script
                        .set_watch_expression("$state - $RecordState.Error");
                    crate::tools::script::ScriptAction::Debug
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "named-types-template" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![255, 255, 0, 3])));
                tab.structure
                    .load_json_text(
                        include_str!("../../../../templates/named-types-record.json"),
                        &tab.document,
                    )
                    .expect("valid named scalar template");
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "named-types-script" | "named-types-debugger" => {
                self.current_mut().document =
                    Document::new(Arc::new(MemorySource::new(vec![255, 255, 0, 3])));
                let source =
                    include_str!("../../../../examples/scripts/named-types-record.fobscript");
                self.analysis_tools.script.set_source(source);
                self.analysis_tools.script.open();
                let action = if scenario == "named-types-debugger" {
                    let line = source
                        .lines()
                        .position(|line| line.starts_with("if_eq "))
                        .expect("example condition")
                        + 1;
                    self.analysis_tools
                        .script
                        .set_debug_configuration(&line.to_string(), false);
                    self.analysis_tools
                        .script
                        .set_watch_expression("$state - $ResultCode.Error");
                    crate::tools::script::ScriptAction::Debug
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "template-debugger" | "template-preview" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![
                    2, b'x', 0, 3, 0, b'y', 0, 4, 0,
                ])));
                let source = include_str!("../../../../templates/reusable-sequence.json");
                tab.structure
                    .load_json_text(source, &tab.document)
                    .expect("valid generic template scenario");
                tab.structure.begin_template_edit();
                let source = tab
                    .structure
                    .template_draft_source()
                    .expect("draft")
                    .to_owned();
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
                if scenario == "template-debugger" {
                    self.analysis_tools
                        .template_workspace
                        .set_debug_configuration("records[1].code", false);
                    self.submit_template_preview(source, true);
                } else {
                    self.submit_template_preview(source, false);
                }
            }
            "find" => self.navigation.open_replace(),
            "script" => self.analysis_tools.script.open(),
            "script-preview" => {
                self.current_mut().document =
                    Document::new(Arc::new(MemorySource::new(vec![0; 64])));
                self.analysis_tools.script.set_source("# Preview a generated record\nlet count 4\nrepeat $count index\n  write_u16le $index*4 $index+100\n  publish_scalar item $index*4 u16le\nendrepeat\nseek 16");
                self.analysis_tools.script.open();
                self.handle_script_action(crate::tools::script::ScriptAction::Preview);
            }
            "script-debugger" => {
                self.current_mut().document =
                    Document::new(Arc::new(MemorySource::new(vec![0; 64])));
                self.analysis_tools.script.set_source("# Inspect generated records\nlet count 4\nrepeat $count index\n  write_u16le $index*4 $index+100\n  publish_scalar item $index*4 u16le\nendrepeat\nseek 16");
                self.analysis_tools
                    .script
                    .set_debug_configuration("5", false);
                self.analysis_tools.script.open();
                self.handle_script_action(crate::tools::script::ScriptAction::Debug);
            }
            "script-functions" => {
                self.current_mut().document =
                    Document::new(Arc::new(MemorySource::new(vec![2, 100, 0, 200, 0])));
                self.analysis_tools.script.set_source(include_str!(
                    "../../../../examples/scripts/reusable-records.fobscript"
                ));
                self.analysis_tools
                    .script
                    .set_debug_configuration("6", false);
                self.analysis_tools.script.open();
                self.handle_script_action(crate::tools::script::ScriptAction::Debug);
            }
            "script-structure" | "script-structure-debugger" | "script-structure-panel" => {
                self.current_mut().document = Document::new(Arc::new(MemorySource::new(
                    b"\x02\x64\x00\x03One\xC8\x00\x03Two".to_vec(),
                )));
                self.analysis_tools.script.set_source(include_str!(
                    "../../../../examples/scripts/structured-records.fobscript"
                ));
                // The panel capture must expose the resulting dock, not cover
                // it with the script editor window used by the other scenarios.
                if scenario != "script-structure-panel" {
                    self.analysis_tools.script.open();
                }
                let action = if scenario == "script-structure-debugger" {
                    self.analysis_tools
                        .script
                        .set_debug_configuration("8", false);
                    crate::tools::script::ScriptAction::Debug
                } else if scenario == "script-structure-panel" {
                    self.ui_structure_default_open = true;
                    self.reveal_panel(dock::DockTab::Structure);
                    crate::tools::script::ScriptAction::Run
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "raw-device" => self.source_tools.raw_device_dialog.show_raw_device_dialog = true,
            "script-values" | "script-values-debugger" | "script-values-write" => {
                self.current_mut().document = Document::new(Arc::new(MemorySource::new(
                    b"\xFF\xCD\xCC\xCC\x3D\x03\xE7\x8C\xAB\0".to_vec(),
                )));
                let source = include_str!("../../../../examples/scripts/typed-record.fobscript");
                self.analysis_tools.script.set_source(source);
                self.analysis_tools.script.open();
                let action = if scenario == "script-values-debugger" {
                    let return_line = source
                        .lines()
                        .position(|line| line.starts_with("return "))
                        .expect("typed example has a return")
                        + 1;
                    self.analysis_tools
                        .script
                        .set_debug_configuration(&return_line.to_string(), false);
                    self.analysis_tools
                        .script
                        .set_watch_expression("$label + text($score)");
                    crate::tools::script::ScriptAction::Debug
                } else if scenario == "script-values-write" {
                    self.current_mut().document =
                        Document::new(Arc::new(MemorySource::new(vec![0; 32])));
                    self.analysis_tools.script.set_source("# Typed values, one Undo transaction\nlet label \"猫\"\nlet delta -2\nlet ratio 1.5\nwrite_value_utf8 0 ($label + \"!\")\nwrite_i16be 6 $delta\nwrite_f32le 8 $ratio\nlet preview read_bytes 0 12\npublish_value bytes_hex hex($preview)\nmessage_value $label + text($delta)");
                    crate::tools::script::ScriptAction::Preview
                } else {
                    crate::tools::script::ScriptAction::Preview
                };
                self.handle_script_action(action);
            }
            "about" => self.about_dialog.open(),
            "integration" => {
                self.windows_integration.preview_associations(vec![
                    (".bin".to_owned(), AssociationStatus::Ours),
                    (".hex".to_owned(), AssociationStatus::Free),
                    (
                        ".rom".to_owned(),
                        AssociationStatus::Other("Existing.BinaryViewer".to_owned()),
                    ),
                    (".img".to_owned(), AssociationStatus::Ours),
                    (".dat".to_owned(), AssociationStatus::Free),
                ]);
            }
            "debug-privilege" => self.windows_integration.request_debug_privilege(),
            "save-confirm" => {
                let _ = self.current_mut().document.insert(0, &[0x4D, 0x5A]);
                let session = self.current().session_id;
                self.session_dialogs.request_close(session);
            }
            "reload-confirm" => {
                let _ = self.current_mut().document.insert(0, &[0x4D, 0x5A]);
                let session = self.current().session_id;
                self.session_dialogs.request_reload(session);
            }
            "bookmark-edit" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![0; 4096])));
                tab.bookmarks.push(Bookmark {
                    name: "PE optional header".to_owned(),
                    offset: 0xB0,
                });
                let bookmark = self.current().bookmarks[0].clone();
                self.analysis_tools
                    .bookmarks
                    .preview_edit(self.current().session_id, bookmark);
            }
            "bookmark-import" => {
                self.analysis_tools.bookmarks.preview_import(
                    self.current().session_id,
                    vec![
                        Bookmark {
                            name: "DOS header".to_owned(),
                            offset: 0,
                        },
                        Bookmark {
                            name: "PE signature".to_owned(),
                            offset: 0x80,
                        },
                        Bookmark {
                            name: "Optional header".to_owned(),
                            offset: 0x98,
                        },
                    ],
                );
            }
            "process-write" => {
                let tab = self.current();
                self.source_tools
                    .write_back
                    .preview_process(ProcessWritePlan {
                        session_id: tab.session_id,
                        revision: tab.document.revision(),
                        source_generation: tab.document.source_generation(),
                        pid: 4242,
                        ranges: vec![ProcessWriteRange {
                            address: 0x7FF6_1400_1000,
                            module: "sample.exe".to_owned(),
                            expected: vec![0x90; 16],
                            replacement: vec![0xCC; 16],
                        }],
                        acknowledged: false,
                        confirmation: String::new(),
                    });
            }
            "device-write" => {
                let tab = self.current();
                self.source_tools
                    .write_back
                    .preview_device(DeviceWritePlan {
                        session_id: tab.session_id,
                        revision: tab.document.revision(),
                        source_generation: tab.document.source_generation(),
                        path: r"\\.\PhysicalDrive2".to_owned(),
                        sector_size: 512,
                        ranges: vec![DeviceWriteRange {
                            offset: 0x20_000,
                            expected: vec![0; 512],
                            replacement: vec![0xFF; 512],
                        }],
                        lock_volume: true,
                        dismount_volume: false,
                        acknowledged: false,
                        confirmation: String::new(),
                    });
            }
            "structure-edit" => {
                self.current_mut().structure.enable_scalar_edit_preview();
                self.reveal_panel(dock::DockTab::Structure);
            }
            "adb" => self.integration_workbench.open(),
            "adb-tools" => {
                let packages = (0..128)
                    .map(|index| format!("com.example.application{index:03}"))
                    .collect();
                let processes = (0..128)
                    .map(|index| AdbProcess {
                        pid: 10_000 + index,
                        name: if index == 2 {
                            "com.example.a_very_long_android_process_name_that_must_truncate"
                                .to_owned()
                        } else {
                            format!("com.example.worker{index:03}")
                        },
                        user: Some("u0_a123".to_owned()),
                    })
                    .collect();
                self.integration_workbench.preview_adb(packages, processes);
            }
            "frida" => {
                let processes = (0..128)
                    .map(|index| FridaProcess {
                        pid: 20_000 + index,
                        name: if index == 2 {
                            "A very long Frida process name that must stay inside the table"
                                .to_owned()
                        } else {
                            format!("frida-process-{index:03}")
                        },
                    })
                    .collect();
                self.integration_workbench
                    .preview_frida("17.2.0".to_owned(), processes);
            }
            "open-process" => {
                self.source_tools.process_picker.show_process_picker = true;
                self.source_tools.process_picker.processes = (0..128)
                    .map(|index| ProcessInfo {
                        pid: 4_208 + index,
                        parent_pid: 1_024,
                        name: if index == 2 {
                            "示例应用.exe".to_owned()
                        } else if index == 1 {
                            "process-with-an-intentionally-long-name-for-width-regression.exe"
                                .to_owned()
                        } else {
                            format!("ordinary-process-{index:03}.exe")
                        },
                        image_path: Some(if index == 2 {
                            r"C:\Program Files\FreeOrBit Test\workers\示例应用.exe".to_owned()
                        } else if index == 1 {
                            r"C:\Users\Example\AppData\Local\Programs\A-Very-Long-Directory-Name-That-Must-Never-Resize-The-Dialog\Another-Long-Directory\process-with-an-intentionally-long-name-for-width-regression.exe"
                                .to_owned()
                        } else {
                            format!(
                                r"C:\Program Files\FreeOrBit Test\workers\ordinary-process-{index:03}.exe"
                            )
                        }),
                        architecture: (index != 3).then_some(freeorbit_windows::ProcessArchitecture::X86_64),
                    })
                    .collect();
                self.source_tools.process_picker.selected_process = Some(1);
            }
            "memory-map" => match ProcessMemorySource::open(std::process::id(), None) {
                Ok(source) => {
                    let pid = source.pid();
                    let source = Arc::new(source);
                    let tab = DocumentTab::from_process(
                        source.clone(),
                        format!("freeorbit.exe [{pid}] LIVE"),
                    );
                    self.source_tools
                        .memory_map
                        .bind_source((tab.session_id, tab.document.source_generation()), || {
                            source.modules().unwrap_or_default()
                        });
                    self.sessions.push(tab);
                    self.source_tools.memory_map.show_memory_map = true;
                    self.source_tools.memory_map.selected_memory_region =
                        source.memory_regions().iter().position(|r| r.readable());
                }
                Err(error) => self.error = Some(format!("Memory map capture: {error}")),
            },
            "numeric-search" => self
                .analysis_tools
                .numeric_search
                .enable_ui_preview(self.current().session_id),
            "strings" => {
                self.preferences.language = Language::SimplifiedChinese;
                let english = "FreeOrBit string extraction preview";
                let utf8 = "中文 UTF-8 字符串";
                let utf16 = "中文 UTF-16 字符串";
                let mut bytes = b"MZ\0".to_vec();
                bytes.extend_from_slice(english.as_bytes());
                bytes.push(0);
                bytes.extend_from_slice(utf8.as_bytes());
                bytes.push(0);
                for unit in utf16.encode_utf16() {
                    bytes.extend_from_slice(&unit.to_le_bytes());
                }
                bytes.extend_from_slice(&[0, 0]);
                let tab = self.current_mut();
                tab.document = Document::with_path(
                    Arc::new(MemorySource::new(bytes)),
                    PathBuf::from("strings-preview.exe"),
                );
                tab.name = "strings-preview.exe".to_owned();
                tab.view.cursor = tab.document.len();
                let report = analyze_static(
                    &tab.document,
                    StringExtractionOptions {
                        minimum_characters: 4,
                        maximum_results: MAX_STRING_RESULTS,
                        include_utf8: true,
                        include_utf16: true,
                        include_utf16_big_endian: true,
                        mode: Default::default(),
                        ranges: Vec::new(),
                        fallback_to_entire_view: true,
                    },
                    None,
                )
                .expect("static-analysis preview should be valid");
                tab.static_analysis.cache.accept_report(
                    report,
                    tab.document.revision(),
                    tab.document.source_generation(),
                );
                tab.static_analysis.page = StaticAnalysisPage::Strings;
                self.open_static_analysis();
            }
            scenario @ ("static-analysis"
            | "static-analysis-strings"
            | "static-analysis-utf16"
            | "static-analysis-narrow"
            | "static-analysis-scanning") => {
                if matches!(
                    scenario,
                    "static-analysis-narrow" | "static-analysis-scanning"
                ) {
                    self.preferences.language = Language::SimplifiedChinese;
                }
                if !self.current().document.is_empty() {
                    let report = analyze_static(
                        &self.current().document,
                        StringExtractionOptions {
                            minimum_characters: 5,
                            maximum_results: MAX_STRING_RESULTS,
                            include_utf8: true,
                            include_utf16: true,
                            include_utf16_big_endian: true,
                            mode: Default::default(),
                            ranges: Vec::new(),
                            fallback_to_entire_view: true,
                        },
                        None,
                    );
                    if let Ok(report) = report {
                        let tab = self.current_mut();
                        tab.static_analysis.cache.accept_report(
                            report,
                            tab.document.revision(),
                            tab.document.source_generation(),
                        );
                        tab.static_analysis.page = if matches!(
                            scenario,
                            "static-analysis-strings" | "static-analysis-utf16"
                        ) {
                            StaticAnalysisPage::Strings
                        } else {
                            StaticAnalysisPage::Overview
                        };
                        if scenario == "static-analysis-utf16" {
                            tab.static_analysis.filter = "encoding:utf16".to_owned();
                        }
                    }
                }
                self.open_static_analysis();
                if scenario == "static-analysis-scanning" {
                    self.current_mut().static_analysis.cache.begin_scan();
                }
            }
            "conversion" => self.analysis_tools.conversion.enable_ui_preview(),
            "analysis-workspace" => {
                self.enable_ui_scenario("static-analysis-strings");
                self.analysis_tools.hash.enable_ui_preview(
                    self.current().job_owner(),
                    self.current().document.snapshot(),
                );
                self.reveal_panel(dock::DockTab::Checksum);
                self.reveal_panel(dock::DockTab::StaticAnalysis);
            }
            "checksum" | "checksum-manual" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(b"abc".to_vec())));
                self.analysis_tools.hash.enable_ui_preview(
                    self.current().job_owner(),
                    self.current().document.snapshot(),
                );
                self.analysis_tools
                    .byte_operations
                    .enable_manual_preview(scenario == "checksum-manual");
                self.reveal_panel(dock::DockTab::Checksum);
            }
            "compare" => {
                let bytes = (0..4096_u32)
                    .map(|n| (n.wrapping_mul(0x9E3779B9) >> 24) as u8)
                    .collect::<Vec<_>>();
                let mut right_bytes = bytes.clone();
                let left = Document::new(Arc::new(MemorySource::new(bytes)));
                for offset in (16..4096).step_by(64) {
                    right_bytes[offset] ^= 0x55;
                }
                let right = Document::new(Arc::new(MemorySource::new(right_bytes)));
                self.analysis_tools
                    .compare
                    .preview(
                        "original.bin",
                        "modified.bin",
                        left.snapshot(),
                        right.snapshot(),
                    )
                    .expect("comparison preview");
                self.analysis_tools.disassembly.enable_ui_preview();
                self.panels.reset(dock::compare_preset());
            }
            "bookmarks" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![0; 8192])));
                tab.bookmarks = (0..96)
                    .map(|index| Bookmark {
                        name: if index == 2 {
                            "中文书签：带有很长的描述但不能撑宽侧边栏".to_owned()
                        } else {
                            format!("Bookmark {index:02}")
                        },
                        offset: index * 64,
                    })
                    .collect();
                self.reveal_panel(dock::DockTab::Bookmarks);
            }
            "search-results" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![0; 65_536])));
                tab.set_search_results((0..512).map(|index| index * 97).collect());
                tab.select_search_result(3);
                self.reveal_panel(dock::DockTab::SearchResults);
            }
            "disassembly" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![0x90; 4096])));
                self.analysis_tools.disassembly.enable_ui_preview();
                self.reveal_panel(dock::DockTab::Disassembly);
            }
            "orf-results" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![0; 8192])));
                let owner = JobOwner {
                    session_id: tab.session_id,
                    revision: tab.document.revision(),
                    source_generation: tab.document.source_generation(),
                };
                let results = (0_u64..512)
                    .map(|index| {
                        let bytes = (index as u32).to_le_bytes().to_vec();
                        OrfMatch {
                            phase: index as usize % 4,
                            offset: index * 7,
                            hex: bytes
                                .iter()
                                .map(|byte| format!("{byte:02X}"))
                                .collect::<Vec<_>>()
                                .join(" "),
                            value: freeorbit_core::OrfValue::Unsigned(index),
                            display: if index == 2 {
                                "123456789012345678901234567890".to_owned()
                            } else {
                                index.to_string()
                            },
                            bytes,
                        }
                    })
                    .collect();
                self.analysis_tools.orf.preview_results(
                    OrfScalarType::U32Le,
                    results,
                    owner,
                    &self.jobs,
                );
            }
            "tabs" => {
                for index in 1..10 {
                    self.new_document();
                    self.current_mut().name = if index == 4 {
                        "A-very-long-session-name-that-must-stay-inside-the-tab.bin".to_owned()
                    } else {
                        format!("analysis-session-{index:02}.bin")
                    };
                    if index % 3 == 0 {
                        let _ = self.current_mut().document.insert(0, &[index as u8]);
                    }
                }
                self.activate_tab(4);
            }
            "panels" => {
                self.current_mut().name =
                    "A-very-long-document-name-that-must-never-resize-the-explorer-panel.bin"
                        .to_owned();
                let bytes = (0_u8..=255).collect::<Vec<_>>();
                let _ = self.current_mut().document.insert(0, &bytes);
                self.current_mut().bookmarks = (0..80)
                    .map(|index| Bookmark {
                        name: format!(
                            "bookmark-with-a-long-descriptive-name-{index:02}-that-must-wrap"
                        ),
                        offset: index,
                    })
                    .collect();
                self.ui_structure_default_open = true;
            }
            "commands" => self.open_command_palette(),
            "task-preview" => {
                self.preview_activity = Some(freeorbit_core::JobActivity {
                    kind: freeorbit_core::JobKind::Digest,
                    progress: Some((68, 100)),
                });
            }
            "notification" => {
                self.error = Some(localized(
                    self.preferences.language,
                    "The selected operation could not be completed because the source path and diagnostic details are intentionally very long. This message must wrap without widening the application window, and the dismiss action must remain reachable.",
                    "所选操作无法完成，因为源路径和诊断详情被刻意设置得很长。这条消息必须自动换行，不能把应用窗口撑宽，并且关闭操作必须始终可用。",
                ).to_owned());
            }
            "structure" => {
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "template-json-editor" => {
                self.current_mut().structure.begin_template_edit();
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "bitfield-template" | "bitfield-edit" => {
                let tab = self.current_mut();
                tab.document = Document::new(Arc::new(MemorySource::new(vec![0x0B, 0x0A, 0, 0])));
                let source = include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../templates/bitfield-header.json"
                ));
                let _ = tab.structure.load_json_text(source, &tab.document);
                tab.structure.selected_path = Some("flags.mode".to_owned());
                if scenario == "bitfield-edit" {
                    let field = {
                        let analysis = tab.structure.ensure_analysis(&tab.document).unwrap();
                        crate::ui::panels::structure::FieldInfo::from(
                            &analysis.fields[0].children[1],
                        )
                    };
                    tab.structure.begin_scalar_edit(field);
                }
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "text-template" | "text-template-edit" => {
                let tab = self.current_mut();
                let mut bytes = b"TEXT".to_vec();
                bytes.extend_from_slice("你好".as_bytes());
                bytes.extend_from_slice(&[0x2B, 0x73, 0x21, 0x00]);
                tab.document = Document::new(Arc::new(MemorySource::new(bytes)));
                let source = include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../templates/text-header.json"
                ));
                let _ = tab.structure.load_json_text(source, &tab.document);
                tab.structure.selected_path = Some("utf8_title".to_owned());
                if scenario == "text-template-edit" {
                    let field = {
                        let analysis = tab.structure.ensure_analysis(&tab.document).unwrap();
                        crate::ui::panels::structure::FieldInfo::from(&analysis.fields[1])
                    };
                    tab.structure.begin_scalar_edit(field);
                }
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "scaled-template" => {
                let tab = self.current_mut();
                let mut bytes = vec![0; 64];
                bytes[0] = 2;
                bytes[1] = 2;
                bytes[8] = 1;
                bytes[9] = 0xAA;
                bytes[11] = 0xBB;
                bytes[20..24].copy_from_slice(&[0x11, 0x22, 0x33, 0x44]);
                bytes[36..40].copy_from_slice(&0x1234_u32.to_le_bytes());
                tab.document = Document::new(Arc::new(MemorySource::new(bytes)));
                let source = include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../templates/scaled-layout.json"
                ));
                let _ = tab.structure.load_json_text(source, &tab.document);
                tab.structure.selected_path = Some("payload".to_owned());
                self.ui_structure_default_open = true;
                self.reveal_panel(dock::DockTab::Structure);
            }
            "explorer" => {
                for (name, dirty) in [
                    ("firmware-dump.bin", true),
                    ("notes.hex", false),
                    ("A-very-long-capture-file-name-that-must-elide.bin", true),
                ] {
                    self.new_document();
                    self.current_mut().name = name.to_owned();
                    if dirty {
                        let _ = self
                            .current_mut()
                            .document
                            .insert(0, &[0xDE, 0xAD, 0xBE, 0xEF]);
                    }
                }
                self.recents = super::recent_history::RecentHistory::from_files(vec![
                    PathBuf::from(r"C:\samples\firmware-dump.bin"),
                    PathBuf::from(r"C:\samples\a-missing-file-that-no-longer-exists.bin"),
                ]);
                self.activate_tab(1);
            }
            _ => {}
        }
    }

    pub(super) fn update_ui_screenshot(&mut self, context: &egui::Context) {
        let Some((path, frames, requested, first_frame)) = &mut self.ui_screenshot else {
            return;
        };
        let screenshot = context.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = screenshot {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let rgba = image
                .pixels
                .iter()
                .flat_map(|color| color.to_array())
                .collect::<Vec<_>>();
            if let Err(error) = image::save_buffer(
                path,
                &rgba,
                image.size[0] as u32,
                image.size[1] as u32,
                image::ColorType::Rgba8,
            ) {
                eprintln!("Failed to save UI screenshot: {error}");
            }
            // Screenshot scenarios intentionally include dirty documents to
            // exercise tab and panel states. They are isolated test sessions,
            // so closing must not open the interactive unsaved-changes dialog.
            self.allow_exit = true;
            context.send_viewport_cmd(egui::ViewportCommand::Close);
            self.ui_screenshot = None;
            return;
        }
        if *frames == 0 {
            *first_frame = Instant::now();
        }
        *frames = frames.saturating_add(1);
        // Optimized builds can paint six frames before the window fade-in
        // finishes. Capture settled UI, not a translucent animation frame.
        if *frames >= 6 && first_frame.elapsed() >= Duration::from_millis(500) && !*requested {
            *requested = true;
            context.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
        }
        context.request_repaint();
    }
}
