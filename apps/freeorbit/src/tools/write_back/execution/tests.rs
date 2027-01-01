use super::*;
use crate::tools::task::tests::owner;
use freeorbit_core::{JobEvent, JobKind, JobManager};
fn process_ranges() -> Vec<ProcessWriteRange> {
    (0..3)
        .map(|index| ProcessWriteRange {
            address: 4096 + index,
            module: "test".into(),
            expected: vec![0],
            replacement: vec![1],
        })
        .collect()
}
fn device_ranges() -> Vec<DeviceWriteRange> {
    (0..3)
        .map(|index| DeviceWriteRange {
            offset: index * 512,
            expected: vec![0; 512],
            replacement: vec![1; 512],
        })
        .collect()
}
#[test]
fn cancelled_write_job_preserves_already_completed_ranges() {
    let mut jobs = JobManager::new(1, 4);
    let id = jobs
        .submit_with_policy(
            JobKind::Save,
            owner(),
            WRITE_CANCELLATION_POLICY,
            |context| {
                Ok(process_with(
                    42,
                    process_ranges(),
                    context.cancellation(),
                    |_| {
                        context.cancellation().store(true, Ordering::Relaxed);
                        Ok(false)
                    },
                ))
            },
        )
        .unwrap();
    let event = crate::tools::task::tests::terminal(&mut jobs, |event| event.id() == id);
    let JobEvent::Finished { result, .. } = event else {
        panic!("completed write outcome was discarded")
    };
    let result = result.downcast::<ProcessWriteOutcome>().unwrap();
    assert_eq!(result.completed.len(), 1);
    assert!(result.cancelled);
    assert!(result.failure.is_none());
}
#[test]
fn failed_process_range_stops_later_writes_and_preserves_earlier_success() {
    let mut calls = 0;
    let outcome = process_with(42, process_ranges(), &AtomicBool::new(false), |_| {
        calls += 1;
        if calls == 2 {
            Err("target changed".into())
        } else {
            Ok(true)
        }
    });
    assert_eq!(calls, 2);
    assert_eq!(outcome.completed.len(), 1);
    assert_eq!(outcome.failure, Some((4097, "target changed".into())));
}
#[test]
fn cancelled_device_retains_verification_flags() {
    let cancelled = AtomicBool::new(false);
    let outcome = device_with("test-only".into(), device_ranges(), &cancelled, |_| {
        cancelled.store(true, Ordering::Relaxed);
        Ok((true, true))
    });
    assert_eq!(outcome.completed.len(), 1);
    assert!(outcome.completed[0].volume_locked && outcome.completed[0].volume_dismounted);
    assert!(outcome.cancelled);
}
#[test]
fn failed_device_range_stops_without_losing_verified_prefix() {
    let mut calls = 0;
    let outcome = device_with(
        "test-only".into(),
        device_ranges(),
        &AtomicBool::new(false),
        |_| {
            calls += 1;
            if calls == 2 {
                Err("changed".into())
            } else {
                Ok((false, false))
            }
        },
    );
    assert_eq!(calls, 2);
    assert_eq!(outcome.completed.len(), 1);
    assert_eq!(outcome.failure, Some((512, "changed".into())));
}
