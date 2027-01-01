use super::*;
use crate::tools::task::tests::{owner, terminal};
use freeorbit_core::{Document, MemorySource};
use std::sync::Arc;

#[test]
fn search_uses_immutable_snapshot_and_original_owner() {
    let mut document = Document::new(Arc::new(MemorySource::new(b"abcabc".to_vec())));
    let mut jobs = JobManager::new(1, 4);
    let mut search = ByteSearch::default();
    let identity = owner();
    search
        .start(
            &mut jobs,
            identity,
            document.snapshot(),
            SearchPattern::hex("61 ?? 63").unwrap(),
        )
        .unwrap();
    document.overwrite(0, b"zzzzzz").unwrap();
    let event = terminal(&mut jobs, |event| search.accepts(event));
    let (result_owner, result) = search.handle_event(event, true).unwrap().unwrap();
    assert_eq!(result_owner, identity);
    assert_eq!(result.offsets, [0, 3]);
}

#[test]
fn stale_results_are_not_installed() {
    let document = Document::new(Arc::new(MemorySource::new(vec![1; 10])));
    let mut jobs = JobManager::new(1, 4);
    let mut search = ByteSearch::default();
    search
        .start(
            &mut jobs,
            owner(),
            document.snapshot(),
            SearchPattern::hex("01").unwrap(),
        )
        .unwrap();
    let event = terminal(&mut jobs, |event| search.accepts(event));
    assert!(search.handle_event(event, false).is_err());
    assert!(!search.task.running());
}

#[test]
fn search_preserves_result_cap() {
    let document = Document::new(Arc::new(MemorySource::new(vec![1; MAX_SEARCH_RESULTS + 1])));
    let mut jobs = JobManager::new(1, 4);
    let mut search = ByteSearch::default();
    search
        .start(
            &mut jobs,
            owner(),
            document.snapshot(),
            SearchPattern::hex("01").unwrap(),
        )
        .unwrap();
    let event = terminal(&mut jobs, |event| search.accepts(event));
    let (_, result) = search.handle_event(event, true).unwrap().unwrap();
    assert_eq!(result.offsets.len(), MAX_SEARCH_RESULTS);
    assert!(result.truncated);
}
