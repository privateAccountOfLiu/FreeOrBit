use super::*;
use crate::tools::task::tests::{owner, terminal};
use freeorbit_windows::{MemoryProtection, MemoryState, MemoryType};

#[test]
#[cfg(windows)]
fn read_only_attach_executes_on_worker_and_returns_own_process() {
    let mut jobs = JobManager::new(1, 4);
    let mut sources = SourceJobs::default();
    let pid = std::process::id();
    sources
        .attach(
            &mut jobs,
            owner(),
            ProcessAttachRequest {
                pid,
                name: "self-test".into(),
                base: None,
            },
        )
        .unwrap();
    assert!(sources.attaching());
    let event = terminal(&mut jobs, |event| sources.accepts(event));
    let Some(SourceEvent::Attached(attached)) = sources.handle_event(event, false).unwrap() else {
        panic!("expected read-only attachment");
    };
    assert_eq!(attached.source.pid(), pid);
    assert_eq!(attached.name, format!("self-test [{pid}] LIVE"));
    assert!(!attached.source.memory_regions().is_empty());
    assert!(!sources.attaching());
}

#[test]
fn process_list_is_independent_of_the_editors_current_owner() {
    let mut jobs = JobManager::new(1, 4);
    let mut sources = SourceJobs::default();
    sources
        .processes
        .submit(
            &mut jobs,
            JobKind::Other,
            owner(),
            CancellationPolicy::DiscardResult,
            |_| Ok(vec![]),
        )
        .unwrap();
    let event = terminal(&mut jobs, |event| sources.accepts(event));
    assert!(matches!(
        sources.handle_event(event, false).unwrap(),
        Some(SourceEvent::Processes(_))
    ));
    assert!(!sources.listing());
}

#[test]
fn snapshot_is_rejected_after_live_source_changes() {
    let mut jobs = JobManager::new(1, 4);
    let mut sources = SourceJobs::default();
    sources
        .snapshot
        .submit(
            &mut jobs,
            JobKind::Save,
            owner(),
            CancellationPolicy::DiscardResult,
            |_| {
                Ok(CapturedMemory {
                    bytes: vec![1],
                    pid: 42,
                    start: 4096,
                })
            },
        )
        .unwrap();
    let event = terminal(&mut jobs, |event| sources.accepts(event));
    assert!(sources.handle_event(event, false).is_err());
    assert!(!sources.capturing());
}

#[test]
fn snapshot_returns_original_identity_and_address() {
    let mut jobs = JobManager::new(1, 4);
    let mut sources = SourceJobs::default();
    let original = owner();
    sources
        .snapshot
        .submit(
            &mut jobs,
            JobKind::Save,
            original,
            CancellationPolicy::DiscardResult,
            |_| {
                Ok(CapturedMemory {
                    bytes: vec![1, 2],
                    pid: 42,
                    start: 4096,
                })
            },
        )
        .unwrap();
    let event = terminal(&mut jobs, |event| sources.accepts(event));
    let Some(SourceEvent::Snapshot(identity, capture)) = sources.handle_event(event, true).unwrap()
    else {
        panic!("expected snapshot")
    };
    assert_eq!(identity, original);
    assert_eq!(
        (capture.pid, capture.start, capture.bytes),
        (42, 4096, vec![1, 2])
    );
}

#[test]
fn closed_attach_consumes_late_failure_without_displaying_it() {
    let mut jobs = JobManager::new(1, 4);
    let mut sources = SourceJobs::default();
    sources
        .attach
        .submit(
            &mut jobs,
            JobKind::Other,
            owner(),
            CancellationPolicy::DiscardResult,
            |_| Err("old attach failed".into()),
        )
        .unwrap();
    let event = terminal(&mut jobs, |event| sources.accepts(event));
    sources.cancel_attach(&jobs);
    assert!(!sources.attaching());
    assert!(sources.handle_event(event, false).unwrap().is_none());
}

#[test]
fn closed_device_consumes_late_failure_without_displaying_it() {
    let mut jobs = JobManager::new(1, 4);
    let mut sources = SourceJobs::default();
    sources
        .device
        .submit(
            &mut jobs,
            JobKind::Other,
            owner(),
            CancellationPolicy::DiscardResult,
            |_| Err("old device open failed".into()),
        )
        .unwrap();
    let event = terminal(&mut jobs, |event| sources.accepts(event));
    sources.cancel_device(&jobs);
    assert!(!sources.opening_device());
    assert!(sources.handle_event(event, false).unwrap().is_none());
}

#[test]
fn capture_validation_enforces_readable_bounded_nonoverflowing_regions() {
    let mut region = MemoryRegion {
        start: 4096,
        size: 4096,
        allocation_base: 4096,
        state: MemoryState::Commit,
        protection: MemoryProtection(0x04),
        kind: MemoryType::Private,
    };
    assert!(validate_capture_region(&region).is_ok());
    region.size = MAX_MEMORY_SNAPSHOT + 1;
    assert!(validate_capture_region(&region).is_err());
    region.size = 0;
    assert!(validate_capture_region(&region).is_err());
    region.size = 4096;
    region.start = u64::MAX - 1;
    assert!(validate_capture_region(&region).is_err());
    region.start = 4096;
    region.protection = MemoryProtection(0x01);
    assert!(validate_capture_region(&region).is_err());
}

#[test]
fn invalid_device_request_never_enters_the_worker_queue() {
    let mut jobs = JobManager::new(1, 4);
    let mut sources = SourceJobs::default();
    assert!(
        sources
            .open_device(
                &mut jobs,
                owner(),
                DeviceSliceRequest {
                    path: "PhysicalDrive0".into(),
                    offset: u64::MAX,
                    length: 2
                }
            )
            .is_err()
    );
    assert!(!sources.opening_device());
    assert_eq!(jobs.active_count(), 0);
}
