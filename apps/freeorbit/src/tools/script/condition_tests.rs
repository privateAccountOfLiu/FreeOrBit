use super::tests::{environment, finish, setup};
#[test]
fn position_bound_preview_uses_the_normal_worker_and_stays_non_mutating() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source("let count 0\narray bytes\nwhile !eof()\nfield byte u8\nlet count $count+1\nendwhile\nendarray\nassert_value remaining()==0 && tell()==view_end()\npublish_value count $count");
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
    assert!(tool.failure.is_none());
    assert_eq!(tool.variables["count"], 8);
    assert_eq!(tool.generated_structure()[0].children.len(), 8);
    assert!(
        tool.preview
            .as_ref()
            .unwrap()
            .execution
            .planned_edits()
            .is_empty()
    );
    assert!(!document.can_undo());
    tool.apply_preview(Some(&mut document)).unwrap();
    assert!(!document.can_undo());
}
#[test]
fn failed_condition_keeps_source_location_and_never_applies_prior_edits() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source("write 0 AA\nassert_value 0");
    tool.run(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    assert!(
        tool.handle_event(finish(&mut jobs), Some(&mut document))
            .is_err()
    );
    let failure = tool.failure.as_ref().unwrap();
    assert_eq!(failure.line, Some(2));
    assert_eq!(
        failure.kind,
        freeorbit_core::ScriptDiagnosticKind::Assertion
    );
    assert!(!document.can_undo());
    assert_eq!(document.read(0, 1).unwrap(), [0]);
    assert!(tool.preview_owner().is_none());
    tool.set_source("tell");
    assert!(tool.failure.is_none());
}
#[test]
fn failed_module_debugging_uses_the_original_library_context() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source_bundle(
        "import \"lib/check.fobscript\" as checks\ncall result checks::check 0",
        std::collections::BTreeMap::from([(
            "lib/check.fobscript".into(),
            "function check value\nassert_value $value\nreturn $value\nendfunction".into(),
        )]),
    );
    tool.set_debug_configuration("", false);
    tool.debug(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    assert!(
        tool.handle_event(finish(&mut jobs), Some(&mut document))
            .is_err()
    );
    let error = tool.failure.as_ref().unwrap();
    assert_eq!(error.source.as_deref(), Some("lib/check.fobscript"));
    assert_eq!(error.line, Some(2));
    assert!(tool.debug.is_none());
    assert!(!document.can_undo());
}
#[test]
fn stale_failure_is_discarded_after_document_or_source_changes() {
    let (mut tool, mut jobs, mut document, owner) = setup();
    tool.set_source("assert_value 0");
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    document.overwrite(0, &[9]).unwrap();
    assert!(tool.handle_event(event, Some(&mut document)).is_err());
    assert!(tool.failure.is_none());
    tool.preview(
        &mut jobs,
        document.snapshot(),
        0,
        owner,
        environment(&document, owner),
    )
    .unwrap();
    let event = finish(&mut jobs);
    tool.set_source("tell");
    assert!(tool.handle_event(event, Some(&mut document)).is_err());
    assert!(tool.failure.is_none());
}
#[test]
fn source_jump_ranges_use_characters_and_keep_crlf_and_unicode_positions() {
    assert_eq!(
        super::diagnostics::line_range("猫\r\nαβ\nlast", 2),
        Some(3..5)
    );
    assert_eq!(
        super::diagnostics::line_range("猫\r\nαβ\nlast", 3),
        Some(6..10)
    );
    assert!(super::diagnostics::line_range("abc", 0).is_none());
    assert!(super::diagnostics::line_range("abc", 3).is_none());
    let context = eframe::egui::Context::default();
    let mut tool = super::ScriptTool {
        source: "猫\nαβ\nlast".into(),
        source_jump: Some(2),
        ..Default::default()
    };
    let mut frame = context.run_ui(Default::default(), |ui| {
        let mut output = eframe::egui::TextEdit::multiline(&mut tool.source).show(ui);
        tool.jump_to_source(ui, &mut output);
        let range = output
            .state
            .cursor
            .char_range()
            .unwrap()
            .as_sorted_char_range();
        assert_eq!((range.start.0, range.end.0), (2, 4));
    });
    frame.textures_delta.clear();
}
