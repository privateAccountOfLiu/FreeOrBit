use super::*;
use crate::tools::task::tests::{owner, terminal};
use freeorbit_core::{Document, MemorySource};
use std::sync::Arc;

#[test]
fn decoder_owns_snapshot_and_rejects_stale_completion() {
    let mut doc = Document::new(Arc::new(MemorySource::new(vec![0x90; 32])));
    let mut jobs = JobManager::new(1, 4);
    let owner = owner();
    let mut tool = DisassemblyTool::default();
    tool.refresh(&mut jobs, doc.snapshot(), owner, 4, Some((4, 8)))
        .unwrap();
    doc.overwrite(4, &[0xCC; 4]).unwrap();
    let event = terminal(&mut jobs, |e| tool.accepts(e));
    tool.handle_event(event, true).unwrap();
    assert_eq!(tool.instructions[0].mnemonic, "nop");
    assert_eq!(tool.navigation_owner(), Some(owner));
    tool.refresh(&mut jobs, doc.snapshot(), owner, 4, Some((4, 8)))
        .unwrap();
    let event = terminal(&mut jobs, |e| tool.accepts(e));
    assert!(tool.handle_event(event, false).is_err());
    assert_eq!(tool.instructions[0].mnemonic, "nop");
}

#[test]
fn refresh_signature_uses_session_and_source_generation() {
    let mut tool = DisassemblyTool {
        open: true,
        ..Default::default()
    };
    let jobs = JobManager::new(1, 4);
    let context = egui::Context::default();
    let first = owner();
    assert!(!tool.auto_refresh_due(first, 0, None, &context, &jobs));
    tool.changed_at = Some(Instant::now() - REFRESH_DEBOUNCE);
    assert!(tool.auto_refresh_due(first, 0, None, &context, &jobs));
    let refreshed = JobOwner {
        source_generation: 1,
        ..first
    };
    assert!(!tool.auto_refresh_due(refreshed, 0, None, &context, &jobs));
    assert_eq!(tool.observed.unwrap().owner, refreshed);
    assert!(!tool.auto_refresh_due(owner(), 0, None, &context, &jobs));
}

#[test]
fn export_uses_report_architecture_and_is_independent_of_current_selection() {
    let doc = Document::new(Arc::new(MemorySource::new(vec![0x90; 4])));
    let mut jobs = JobManager::new(1, 4);
    let owner = owner();
    let mut tool = DisassemblyTool::default();
    tool.refresh(&mut jobs, doc.snapshot(), owner, 0, None)
        .unwrap();
    let event = terminal(&mut jobs, |e| tool.accepts(e));
    tool.handle_event(event, true).unwrap();
    tool.architecture = DisassemblyArchitecture::Arm;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("report.asm");
    std::fs::write(&path, b"old report").unwrap();
    tool.export(&mut jobs, path.clone()).unwrap();
    tool.instructions.clear();
    let event = terminal(&mut jobs, |e| tool.accepts(e));
    tool.handle_event(event, false).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains("# Architecture: x86-64"));
    assert!(text.contains("nop"));
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
}
