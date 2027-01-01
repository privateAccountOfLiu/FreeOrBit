use super::*;
use freeorbit_core::SessionId;

pub(in crate::tools) fn owner() -> JobOwner {
    JobOwner {
        session_id: SessionId::new(),
        revision: 0,
        source_generation: 0,
    }
}

pub(in crate::tools) fn terminal(
    jobs: &mut JobManager,
    accepts: impl Fn(&JobEvent) -> bool,
) -> JobEvent {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        for event in jobs.poll() {
            if accepts(&event) && event.is_terminal() {
                return event;
            }
        }
        assert!(std::time::Instant::now() < deadline, "tool task timed out");
        std::thread::yield_now();
    }
}

#[test]
fn retired_events_cannot_finish_or_update_a_replacement() {
    let mut jobs = JobManager::new(1, 4);
    let mut slot = TaskSlot::<u32>::default();
    let owner = owner();
    slot.submit(
        &mut jobs,
        JobKind::Other,
        owner,
        CancellationPolicy::DiscardResult,
        |_| Ok(1),
    )
    .unwrap();
    let old = slot.active.unwrap().0;
    slot.submit(
        &mut jobs,
        JobKind::Other,
        owner,
        CancellationPolicy::DiscardResult,
        |_| Ok(2),
    )
    .unwrap();
    let next = slot.active.unwrap().0;
    slot.receive(
        JobEvent::Progress {
            id: old,
            owner,
            completed: 99,
            total: Some(100),
            message: None,
        },
        true,
    )
    .unwrap();
    assert!(slot.progress.is_none());
    assert!(
        slot.receive(
            JobEvent::Finished {
                id: old,
                owner,
                result: Box::new(1_u32)
            },
            true
        )
        .unwrap()
        .is_none()
    );
    assert_eq!(slot.active.unwrap().0, next);
    assert!(!slot.retired.contains(&old));
    let event = terminal(&mut jobs, |e| e.id() == next);
    assert_eq!(slot.receive(event, true).unwrap(), Some((owner, 2)));
}

#[test]
fn queue_failure_keeps_existing_work_and_stale_result_is_rejected() {
    let mut jobs = JobManager::new(1, 1);
    let mut slot = TaskSlot::<u32>::default();
    let owner = owner();
    let (started, receiver) = std::sync::mpsc::channel();
    slot.submit(
        &mut jobs,
        JobKind::Other,
        owner,
        CancellationPolicy::DiscardResult,
        move |context| {
            started.send(()).unwrap();
            while !context.is_cancelled() {
                std::thread::yield_now();
            }
            Ok(1)
        },
    )
    .unwrap();
    receiver
        .recv_timeout(std::time::Duration::from_secs(3))
        .unwrap();
    let original = slot.active;
    jobs.submit(JobKind::Other, owner, |_| Ok(())).unwrap();
    let failure = slot.submit(
        &mut jobs,
        JobKind::Other,
        owner,
        CancellationPolicy::DiscardResult,
        |_| Ok(2),
    );
    assert!(failure.is_err());
    assert_eq!(slot.active, original);
    slot.request_cancel(&jobs);
    let event = terminal(&mut jobs, |e| slot.accepts(e));
    assert!(slot.receive(event, true).unwrap().is_none());
    let mut jobs = JobManager::new(1, 4);
    slot.submit(
        &mut jobs,
        JobKind::Other,
        owner,
        CancellationPolicy::DiscardResult,
        |_| Ok(3),
    )
    .unwrap();
    let event = terminal(&mut jobs, |e| slot.accepts(e));
    assert!(slot.receive(event, false).is_err());
    assert!(!slot.running());
}
