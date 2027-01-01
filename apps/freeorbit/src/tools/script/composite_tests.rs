use super::tests::{environment, finish, setup};
use super::*;
use freeorbit_core::ScriptValue;

#[test]
fn composite_preview_apply_preserves_complete_values_and_clears_stale_observations() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.source="let entry {items:[{id:7,count:-1}],bytes:[9,8]}\npublish_value entry $entry\nwrite_value_bytes 0 bytes($entry.bytes)".into();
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
    assert!(tool.reveal_results);
    assert!(matches!(&tool.values["entry"], ScriptValue::Record { .. }));
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
    let value = tool.values["entry"].clone();
    tool.apply_preview(Some(&mut document)).unwrap();
    assert_eq!(tool.values["entry"], value);
    assert_eq!(document.read(0, 2).unwrap(), [9, 8]);
    document.undo().unwrap();
    assert_eq!(document.read(0, 2).unwrap(), [0, 0]);
    tool.set_source("message next");
    assert!(tool.values.is_empty());
    assert!(tool.published.is_empty());
}

#[test]
fn growing_nested_records_and_paged_arrays_keep_bilingual_compact_width_fixed() {
    use crate::ui::i18n::Language;
    use eframe::egui;
    for language in [Language::English, Language::SimplifiedChinese] {
        let context = egui::Context::default();
        let mut tool = ScriptTool {
            visible: true,
            ..Default::default()
        };
        let viewport = egui::vec2(420.0, 460.0);
        let mut initial = None;
        for frame in 0..12 {
            let alias = format!("Scalar_{}", "x".repeat(110));
            let record = format!("Record_{}", "x".repeat(110));
            tool.types = BTreeMap::from([
                (
                    alias.clone(),
                    freeorbit_core::NamedTypeDefinition::Flags {
                        storage: "u16be".into(),
                        members: (0..(frame + 1) * 4)
                            .map(|n| {
                                (
                                    format!("Bit{n}_{}", "x".repeat(90)),
                                    (1_u16 << (n % 16)).to_string(),
                                )
                            })
                            .collect(),
                    },
                ),
                (
                    record.clone(),
                    if frame % 2 == 0 {
                        freeorbit_core::NamedTypeDefinition::Record {
                            fields: (0..(frame + 1) * 8)
                                .map(|n| {
                                    freeorbit_core::NamedTypeField::new(
                                        format!("field{n}_{}", "x".repeat(90)),
                                        alias.clone(),
                                    )
                                })
                                .collect(),
                        }
                    } else {
                        freeorbit_core::NamedTypeDefinition::Union {
                            fields: (0..(frame + 1) * 8)
                                .map(|n| {
                                    freeorbit_core::NamedTypeField::new(
                                        format!("view{n}_{}", "x".repeat(90)),
                                        alias.clone(),
                                    )
                                })
                                .collect(),
                        }
                    },
                ),
                (
                    "Rows".into(),
                    freeorbit_core::NamedTypeDefinition::Array {
                        element: record,
                        count: 2,
                    },
                ),
            ]);
            let key = format!("long_member_{}", "x".repeat(90));
            let value = ScriptValue::Record {
                fields: BTreeMap::from([(
                    key,
                    ScriptValue::Array {
                        values: (0..(frame + 1) * 10)
                            .map(|n| ScriptValue::from(n as u64))
                            .collect(),
                    },
                )]),
            };
            tool.values.insert("entry".into(), value.clone());
            tool.published = vec![ScriptResult {
                name: "entry".into(),
                value: freeorbit_core::ScriptResultValue::Value { value },
                range: None,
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
                    tool.show(&context, language, false);
                })
                .drop_without_applying_deltas();
            let rect = context
                .memory(|memory| memory.area_rect(egui::Id::new("script_workspace")))
                .unwrap();
            let width = *initial.get_or_insert(rect.width());
            assert!(rect.width() <= width + 0.1, "{rect:?}");
            assert!(rect.right() <= viewport.x + 0.1 && rect.bottom() <= viewport.y + 0.1);
        }
    }
}

#[test]
fn publication_previews_escape_and_bound_nested_collection_text() {
    let value = ScriptValue::Array {
        values: vec![
            ScriptValue::Record {
                fields: BTreeMap::from([(
                    "label".into(),
                    ScriptValue::Text {
                        value: "\n猫".repeat(2000)
                    }
                )])
            };
            3
        ],
    };
    let preview =
        super::view::published_value_preview(&freeorbit_core::ScriptResultValue::Value { value });
    assert!(!preview.contains('\n'));
    assert!(preview.chars().count() <= 140);
}
