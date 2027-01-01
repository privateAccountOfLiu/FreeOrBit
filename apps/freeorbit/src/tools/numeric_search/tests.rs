use super::*;
use crate::tools::task::tests::{owner, terminal};
use freeorbit_core::{Document, MemorySource};
use std::sync::Arc;

fn config(scope: NumericSearchScope) -> NumericSearchConfig {
    NumericSearchConfig {
        numeric_type: NumericType::U8,
        byte_order: ByteOrder::Little,
        minimum: Some(NumericBound::Unsigned(7)),
        maximum: Some(NumericBound::Unsigned(7)),
        scope,
    }
}

#[test]
fn all_scopes_keep_absolute_offsets_and_snapshot_identity() {
    let mut jobs = JobManager::new(1, 4);
    let owner = owner();
    for (scope, expected) in [
        (NumericSearchScope::Whole, vec![0, 2, 4]),
        (NumericSearchScope::Selection, vec![2]),
        (NumericSearchScope::CursorToEnd, vec![2, 4]),
    ] {
        let mut doc = Document::new(Arc::new(MemorySource::new(vec![7, 0, 7, 0, 7])));
        let snapshot = doc.snapshot();
        doc.overwrite(0, &[0; 5]).unwrap();
        let mut tool = NumericSearchTool::default();
        tool.open(owner.session_id, &jobs);
        tool.start_scan(&mut jobs, snapshot, owner, Some((1, 4)), 2, config(scope))
            .unwrap();
        let event = terminal(&mut jobs, |e| tool.accepts(e));
        tool.handle_event(event, true).unwrap();
        assert_eq!(
            tool.results.iter().map(|m| m.offset).collect::<Vec<_>>(),
            expected
        );
        assert!(tool.navigation_is_current(owner));
        assert!(!tool.navigation_is_current(JobOwner {
            revision: 1,
            ..owner
        }));
        assert!(!tool.navigation_is_current(JobOwner {
            source_generation: 1,
            ..owner
        }));
    }
}

#[test]
fn stale_results_and_session_switch_do_not_install_matches() {
    let doc = Document::new(Arc::new(MemorySource::new(vec![7; 128])));
    let mut jobs = JobManager::new(1, 4);
    let owner = owner();
    let mut tool = NumericSearchTool::default();
    tool.open(owner.session_id, &jobs);
    tool.start_scan(
        &mut jobs,
        doc.snapshot(),
        owner,
        None,
        0,
        config(NumericSearchScope::Whole),
    )
    .unwrap();
    let event = terminal(&mut jobs, |e| tool.accepts(e));
    assert!(tool.handle_event(event, false).is_err());
    assert!(tool.results.is_empty());
    tool.start_scan(
        &mut jobs,
        doc.snapshot(),
        owner,
        None,
        0,
        config(NumericSearchScope::Whole),
    )
    .unwrap();
    tool.open(SessionId::new(), &jobs);
    let event = terminal(&mut jobs, |e| tool.accepts(e));
    tool.handle_event(event, true).unwrap();
    assert!(tool.results.is_empty());
    assert_eq!(tool.status, NumericSearchStatus::Idle);
}

#[test]
fn larger_than_old_copy_limit_runs_without_a_whole_range_read() {
    use freeorbit_core::{ByteSource, SourceCapabilities, SourceError, SourceId};
    struct BoundedSource(SourceId);
    impl ByteSource for BoundedSource {
        fn id(&self) -> SourceId {
            self.0
        }
        fn len(&self) -> u64 {
            65 * 1024 * 1024
        }
        fn capabilities(&self) -> SourceCapabilities {
            SourceCapabilities::READ_ONLY
        }
        fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, SourceError> {
            assert!(output.len() <= 65536, "attempted a whole-range copy");
            let count = output.len().min(self.len().saturating_sub(offset) as usize);
            output[..count].fill(7);
            Ok(count)
        }
    }
    let doc = Document::new(Arc::new(BoundedSource(SourceId::new())));
    let mut jobs = JobManager::new(1, 4);
    let owner = owner();
    let mut tool = NumericSearchTool::default();
    tool.open(owner.session_id, &jobs);
    tool.start_scan(
        &mut jobs,
        doc.snapshot(),
        owner,
        None,
        0,
        config(NumericSearchScope::Whole),
    )
    .unwrap();
    let event = terminal(&mut jobs, |e| tool.accepts(e));
    tool.handle_event(event, true).unwrap();
    assert_eq!(tool.results.len(), MAX_RESULTS);
    assert!(tool.truncated);
}
