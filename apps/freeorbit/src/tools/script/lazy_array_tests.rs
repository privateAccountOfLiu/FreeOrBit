use super::tests::{environment, finish, setup};
use super::*;
use freeorbit_core::{Document, MemorySource, ScriptDebugCommand, ScriptValue};
use std::{
    sync::{Arc, atomic::AtomicBool},
    time::{Duration, Instant},
};

const FIXTURE: &[u8] = include_bytes!("../../../../../examples/scripts/lazy-arrays/data.txt");

#[test]
fn lazy_array_file_previews_ranges_and_debug_watches_observe_only_owned_results() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/scripts/lazy-arrays/read.fobscript");
    let loaded = source_files::load(&path, None, &AtomicBool::new(false)).unwrap();
    let (mut tool, mut jobs, _, owner) = setup();
    let mut doc = Document::new(Arc::new(MemorySource::new(FIXTURE.to_vec())));
    tool.set_source_bundle(&loaded.source, loaded.modules);
    tool.preview(
        &mut jobs,
        doc.snapshot(),
        0,
        owner,
        environment(&doc, owner),
    )
    .unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut doc))
        .unwrap();
    let root = &tool.generated_structure()[0];
    assert_eq!((root.name.as_str(), root.offset, root.size), ("last", 5, 4));
    assert_eq!(root.children[1].value, "DEF");
    assert_eq!(tool.generated_structure()[1].offset, 9);
    assert!(!tool.values.contains_key("records"));
    assert_eq!(tool.apply_preview(Some(&mut doc)).unwrap(), 0);

    let line = loaded
        .source
        .lines()
        .position(|line| line.starts_with("let extent"))
        .unwrap()
        + 1;
    tool.set_debug_configuration(&line.to_string(), false);
    tool.set_watch_expression("$last.text");
    tool.debug(
        &mut jobs,
        doc.snapshot(),
        0,
        owner,
        environment(&doc, owner),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !tool.debug_paused() {
        tool.poll_debug(&jobs, Some(&doc));
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let state = tool.debug.as_ref().unwrap().state.as_ref().unwrap();
    assert_eq!(
        state.evaluate_value_watch("$last.text").unwrap(),
        ScriptValue::Text {
            value: "DEF".into()
        }
    );
    assert!(state.evaluate_value_watch("$records[2]").is_err());
    assert_eq!(state.cursor, 0);
    assert_eq!(state.statements, 12);
    assert_eq!(state.bytes_accessed, 9);
    tool.resume_debug(ScriptDebugCommand::Continue).unwrap();
    tool.handle_event(finish(&mut jobs), Some(&mut doc))
        .unwrap();
    assert_eq!(doc.read(0, FIXTURE.len()).unwrap(), FIXTURE);
    assert!(!doc.can_undo());
}
