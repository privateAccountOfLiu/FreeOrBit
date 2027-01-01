use super::view::published_value_preview;
use super::*;
use freeorbit_core::{
    AddressSpace, Document, JobEvent, JobManager, MemorySource, ScriptEnvironment,
    ScriptPermissions, ScriptResultValue, SessionCapabilities, SessionId, SessionKind,
    SessionMetadata,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[test]
fn published_previews_bound_long_values_and_escape_text() {
    assert_eq!(
        published_value_preview(&ScriptResultValue::Text {
            value: "line\nbreak".into()
        }),
        "\"line\\nbreak\""
    );
    assert_eq!(
        published_value_preview(&ScriptResultValue::Bytes {
            hex: "AB".repeat(40)
        }),
        format!("{}… (40 bytes)", "AB".repeat(32))
    );
    assert!(
        published_value_preview(&ScriptResultValue::Text {
            value: "X".repeat(500)
        })
        .chars()
        .count()
            <= 121
    );
}

#[test]
fn generated_tree_preview_is_informational_until_apply_and_clears_when_stale() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source("struct root\nwrite 0 AA\nfield value u8\nendstruct");
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert_eq!(tool.generated_structure()[0].children[0].value, "170");
    assert_eq!(document.read(0, 1).unwrap(), [0]);
    assert!(!document.can_undo());
    tool.apply_preview(Some(&mut document)).unwrap();
    assert_eq!(tool.generated_structure()[0].size, 1);
    assert_eq!(document.read(0, 1).unwrap(), [170]);
    document.undo().unwrap();
    assert!(!document.can_undo());
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    tool.set_source("tell");
    assert!(tool.generated_structure().is_empty());
    assert!(tool.preview_owner().is_none());
}

#[test]
fn typed_values_survive_preview_apply_and_clear_when_invalidated() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source(
        "let label \"猫\"\nlet signed -2\nwrite_value_utf8 0 $label\npublish_value label $label",
    );
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert_eq!(
        tool.values["label"],
        freeorbit_core::ScriptValue::Text {
            value: "猫".into()
        }
    );
    assert!(tool.variables.is_empty());
    assert!(!document.can_undo());
    tool.apply_preview(Some(&mut document)).unwrap();
    assert_eq!(document.read(0, 3).unwrap(), "猫".as_bytes());
    assert_eq!(
        tool.values["signed"],
        freeorbit_core::ScriptValue::Signed { value: -2 }
    );
    document.undo().unwrap();
    assert!(!document.can_undo());
    let owner = JobOwner {
        revision: document.revision(),
        source_generation: document.source_generation(),
        ..owner
    };
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    tool.set_source("tell");
    assert!(tool.values.is_empty());
}

#[test]
fn typed_result_previews_are_escaped_and_show_the_value_kind() {
    let preview = published_value_preview(&ScriptResultValue::Value {
        value: freeorbit_core::ScriptValue::Text {
            value: "猫\n".repeat(500),
        },
    });
    assert!(preview.contains("\\n"));
    assert!(preview.ends_with("(text)"));
    assert!(preview.len() < 800);
    assert_eq!(
        published_value_preview(&ScriptResultValue::Value {
            value: freeorbit_core::ScriptValue::Signed { value: -2 }
        }),
        "-2 (i64)"
    );
}

#[test]
fn growing_typed_locals_and_wheel_scroll_do_not_expand_the_dialog() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    for language in [Language::English, Language::SimplifiedChinese] {
        let context = egui::Context::default();
        let mut tool = ScriptTool {
            visible: true,
            ..Default::default()
        };
        let viewport = egui::vec2(420.0, 460.0);
        let mut width = None;
        for frame in 0..12 {
            tool.values.insert(
                "label".into(),
                freeorbit_core::ScriptValue::Text {
                    value: "很长内容_".repeat((frame + 1) * 100),
                },
            );
            tool.published = vec![ScriptResult {
                name: "label".into(),
                range: None,
                value: ScriptResultValue::Value {
                    value: tool.values["label"].clone(),
                },
            }];
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, viewport)),
                ..Default::default()
            };
            input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(300.0, 300.0)));
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            });
            context
                .run_ui(input, |_| {
                    tool.show(&context, language, true);
                })
                .drop_without_applying_deltas();
            let rect = context
                .memory(|memory| memory.area_rect(egui::Id::new("script_workspace")))
                .unwrap();
            let initial = *width.get_or_insert(rect.width());
            assert!(
                rect.width() <= initial + 0.1,
                "frame {frame}: initial {initial}, rect {rect:?}"
            );
            assert!(
                rect.left() >= 0.0
                    && rect.right() <= viewport.x + 0.1
                    && rect.top() >= 0.0
                    && rect.bottom() <= viewport.y + 0.1
            );
        }
    }
}

#[test]
fn named_type_preview_metadata_is_observed_and_invalidated_with_its_source() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source("enum State i16be\nmember Error -1\nendenum\nwrite_typed State 0 $State.Error\npublish_scalar code 0 State");
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut document))
        .unwrap();
    assert_eq!(tool.types.len(), 1);
    assert_eq!(
        published_value_preview(&tool.published[0].value),
        "-1 (State.Error)"
    );
    assert!(!document.can_undo());
    assert!(tool.preview_owner().is_some());
    tool.set_source("let n 1");
    assert!(tool.types.is_empty());
    assert!(tool.published.is_empty());
    assert!(tool.preview_owner().is_none());
}

#[test]
fn open_named_catalog_long_members_and_wheel_scroll_do_not_expand_the_dialog() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    for language in [Language::English, Language::SimplifiedChinese] {
        let context = egui::Context::default();
        let mut tool = ScriptTool {
            visible: true,
            ..Default::default()
        };
        let viewport = egui::vec2(420.0, 460.0);
        let mut width = None;
        for frame in 0..12 {
            let name = format!("Enum{}", "LongName".repeat(frame + 1));
            let member = format!("Member{}", "LongMember".repeat(frame + 1));
            tool.types = std::collections::BTreeMap::from([(
                name.clone(),
                freeorbit_core::ScalarTypeDefinition::Enum {
                    storage: "u64be".into(),
                    members: std::collections::BTreeMap::from([(
                        member.clone(),
                        u64::MAX.to_string(),
                    )]),
                },
            )]);
            tool.published = vec![ScriptResult {
                name: "code".into(),
                range: None,
                value: ScriptResultValue::NamedScalar {
                    type_name: name.clone(),
                    dtype: freeorbit_core::ScalarType::U64be,
                    value: u64::MAX.to_string(),
                    member: Some(format!("{name}.{member}")),
                },
            }];
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, viewport)),
                ..Default::default()
            };
            input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(300.0, 300.0)));
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            });
            context
                .run_ui(input, |_| {
                    tool.show(&context, language, true);
                })
                .drop_without_applying_deltas();
            let rect = context
                .memory(|memory| memory.area_rect(egui::Id::new("script_workspace")))
                .unwrap();
            let initial = *width.get_or_insert(rect.width());
            assert!(
                rect.width() <= initial + 0.1,
                "named frame {frame}: initial {initial}, rect {rect:?}"
            );
            assert!(
                rect.left() >= 0.0
                    && rect.right() <= viewport.x + 0.1
                    && rect.top() >= 0.0
                    && rect.bottom() <= viewport.y + 0.1
            );
        }
    }
}

#[test]
fn long_generated_tree_values_and_wheel_scroll_never_widen_the_dialog() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    for language in [Language::English, Language::SimplifiedChinese] {
        let context = egui::Context::default();
        let mut tool = ScriptTool {
            visible: true,
            ..Default::default()
        };
        let document = Document::new(Arc::new(MemorySource::new(vec![b'A'; 500])));
        let execution = freeorbit_core::execute_script(
            &document,
            "struct root\nfield_utf8 label 500\nendstruct",
            0,
            freeorbit_core::ScriptLimits::default(),
            None,
        )
        .unwrap();
        tool.structure = execution.structure;
        let viewport = egui::vec2(420.0, 460.0);
        let mut initial_width = None;
        for frame in 0..12 {
            // Force progressively larger observed content while scrolling.
            tool.structure[0].children[0].value = "长内容_".repeat((frame + 1) * 100);
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, viewport)),
                ..Default::default()
            };
            input
                .events
                .push(egui::Event::PointerMoved(egui::pos2(300.0, 300.0)));
            input.events.push(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            });
            context
                .run_ui(input, |_| {
                    tool.show(&context, language, true);
                })
                .drop_without_applying_deltas();
            let rect = context
                .memory(|memory| memory.area_rect(egui::Id::new("script_workspace")))
                .unwrap();
            let width = *initial_width.get_or_insert(rect.width());
            assert!(
                rect.width() <= width + 0.1,
                "content widened window: {rect:?}"
            );
            assert!(
                rect.left() >= 0.0
                    && rect.right() <= viewport.x + 0.1
                    && rect.top() >= 0.0
                    && rect.bottom() <= viewport.y + 0.1,
                "window escaped viewport: {rect:?}"
            );
        }
    }
}

pub(super) fn setup() -> (ScriptTool, JobManager, Document, JobOwner) {
    let document = Document::new(Arc::new(MemorySource::new(vec![0; 8])));
    let owner = JobOwner {
        session_id: SessionId::new(),
        revision: document.revision(),
        source_generation: document.source_generation(),
    };
    (
        ScriptTool {
            source: "write 0 AA BB\nseek 2".into(),
            ..Default::default()
        },
        JobManager::new(1, 4),
        document,
        owner,
    )
}

pub(super) fn finish(jobs: &mut JobManager) -> JobEvent {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        for event in jobs.poll() {
            if event.is_terminal() {
                return event;
            }
        }
        assert!(Instant::now() < deadline, "script task did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
}

pub(super) fn environment(document: &Document, owner: JobOwner) -> ScriptEnvironment {
    ScriptEnvironment::capture(
        document,
        SessionMetadata {
            id: owner.session_id,
            kind: SessionKind::Untitled,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ.union(SessionCapabilities::EDIT_OVERLAY),
            display_name: "Test".into(),
            source_generation: owner.source_generation,
        },
        ScriptPermissions::DESKTOP,
    )
}

#[test]
fn independent_tool_commits_once_and_returns_cursor() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    assert_eq!(
        tool.handle_event(event, Some(&mut document)).unwrap(),
        Some(2)
    );
    assert_eq!(document.read(0, 2).unwrap(), [0xAA, 0xBB]);
    assert!(tool.job.is_none());
    assert!(tool.output.contains("2 bytes changed"));
    document.undo().unwrap();
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
    assert!(!document.can_undo());
}

#[test]
fn preview_retains_a_plan_without_editing_then_applies_once() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "let amount 2\nwrite 0 AA BB\npublish_scalar byte 0 u8\nseek 2".into();
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    assert_eq!(tool.handle_event(event, Some(&mut document)).unwrap(), None);
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
    assert!(!document.can_undo());
    assert_eq!(tool.preview_owner(), Some(owner));
    assert_eq!(tool.variables["amount"], 2);
    assert_eq!(
        tool.published[0].value,
        ScriptResultValue::Scalar {
            dtype: freeorbit_core::ScalarType::U8,
            value: "170".into()
        }
    );
    assert_eq!(
        tool.preview.as_ref().unwrap().execution.planned_edits()[0],
        (0, vec![0xAA, 0xBB])
    );

    assert_eq!(tool.apply_preview(Some(&mut document)).unwrap(), 2);
    assert_eq!(document.read(0, 2).unwrap(), [0xAA, 0xBB]);
    assert_eq!(tool.published_owner.unwrap().revision, document.revision());
    assert!(tool.preview_owner().is_none());
    assert!(tool.apply_preview(Some(&mut document)).is_err());
    document.undo().unwrap();
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
    assert!(!document.can_undo());
}

#[test]
fn changing_source_rejects_a_pending_or_in_flight_preview() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
    tool.source.push_str("\nmessage changed");
    assert!(tool.apply_preview(Some(&mut document)).is_err());
    assert!(tool.preview.is_none());
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);

    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    tool.source.push_str("\nmessage changed_again");
    let event = finish(&mut jobs);
    assert!(tool.handle_event(event, Some(&mut document)).is_err());
    assert!(tool.preview.is_none());
    assert!(!document.can_undo());
}

#[test]
fn changed_document_rejects_preview_and_preserves_the_user_edit() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
    document.overwrite(6, &[0x55]).unwrap();
    assert!(tool.apply_preview(Some(&mut document)).is_err());
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
    assert_eq!(document.read(6, 1).unwrap(), [0x55]);
    assert!(tool.preview.is_none());
    document.undo().unwrap();
    assert!(!document.can_undo());
}

#[test]
fn preview_cannot_apply_to_a_different_document_with_equal_revision() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
    let mut other = Document::new(Arc::new(MemorySource::new(vec![0; 8])));
    assert!(tool.preview_matches(&document));
    assert!(!tool.preview_matches(&other));
    assert!(tool.apply_preview(Some(&mut other)).is_err());
    assert!(!other.can_undo());
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
}

#[test]
fn preview_without_its_original_session_cannot_apply() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
    assert!(tool.apply_preview(None).is_err());
    assert!(tool.preview_owner().is_none());
    assert!(tool.published.is_empty());
    assert!(!document.can_undo());
}

#[test]
fn desktop_job_exposes_host_session_and_region_queries() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "session\nregion_count\nregion_at 0".into();
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
    assert!(tool.output.contains("\"display_name\":\"Test\""));
    assert!(tool.output.contains("\"count\":1"));
    assert!(tool.output.contains("\"start\":0"));
    assert!(!document.can_undo());
}

#[test]
fn desktop_job_keeps_published_results_separate_from_text_output() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "publish_text label \"Ready\"\npublish_bytes_next bytes 2".into();
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
    assert_eq!(tool.published.len(), 2);
    assert_eq!(
        tool.published[0].value,
        ScriptResultValue::Text {
            value: "Ready".into()
        }
    );
    assert_eq!(
        tool.published[1].value,
        ScriptResultValue::Bytes { hex: "0000".into() }
    );
    assert!(tool.output.contains("2 results published"));
    assert!(!document.can_undo());
}

#[test]
fn committed_script_result_uses_the_new_document_revision_for_navigation() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "write 0 FF\npublish_scalar byte 0 u8".into();
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
    assert_eq!(
        tool.published[0].range,
        Some(ScriptResultRange { offset: 0, size: 1 })
    );
    assert_eq!(tool.published_owner.unwrap().revision, document.revision());
    assert_eq!(document.read(0, 1).unwrap(), [0xFF]);
}

#[test]
fn desktop_job_runs_bounded_repeat_as_one_document_edit() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source = "repeat 3 index\nwrite_u8 $index $index+1\nendrepeat".into();
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
    assert_eq!(document.read(0, 3).unwrap(), [1, 2, 3]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 3).unwrap(), [0, 0, 0]);
    assert!(!document.can_undo());
}

#[test]
fn stale_session_discards_result_and_resets_running_state() {
    let (mut tool, mut jobs, document, owner) = setup();
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    assert!(tool.handle_event(event, None).is_err());
    assert!(tool.job.is_none());
    assert!(tool.progress.is_none());
    assert!(tool.output.contains("discarded"));
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
}

#[test]
fn superseded_completion_cannot_overwrite_new_run() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let old = finish(&mut jobs);
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let current = tool.job;
    assert!(tool.accepts(&old));
    assert_eq!(tool.handle_event(old, Some(&mut document)).unwrap(), None);
    assert_eq!(tool.job, current);
    let event = finish(&mut jobs);
    tool.handle_event(event, Some(&mut document)).unwrap();
}
