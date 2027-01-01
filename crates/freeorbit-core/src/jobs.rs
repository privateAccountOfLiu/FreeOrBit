use std::any::Any;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use thiserror::Error;

use crate::SessionId;

static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JobId(u64);

impl JobId {
    fn next() -> Self {
        Self(NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed))
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobOwner {
    pub session_id: SessionId,
    pub revision: u64,
    pub source_generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Search,
    Digest,
    Strings,
    StaticAnalysis,
    Orf,
    Compare,
    Structure,
    Disassembly,
    Script,
    Save,
    Export,
    Other,
}

/// Most jobs must discard work on cancellation (especially edit plans). A
/// read-only scanner may explicitly return a successful, marked partial result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CancellationPolicy {
    #[default]
    DiscardResult,
    PreserveSuccessfulResult,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum SubmitError {
    #[error("background job queue is full")]
    QueueFull,
    #[error("background job manager has shut down")]
    Shutdown,
}

pub enum JobEvent {
    Progress {
        id: JobId,
        owner: JobOwner,
        completed: u64,
        total: Option<u64>,
        message: Option<String>,
    },
    Finished {
        id: JobId,
        owner: JobOwner,
        result: Box<dyn Any + Send>,
    },
    Failed {
        id: JobId,
        owner: JobOwner,
        error: String,
    },
    Cancelled {
        id: JobId,
        owner: JobOwner,
    },
}

impl JobEvent {
    pub const fn id(&self) -> JobId {
        match self {
            Self::Progress { id, .. }
            | Self::Finished { id, .. }
            | Self::Failed { id, .. }
            | Self::Cancelled { id, .. } => *id,
        }
    }

    pub const fn owner(&self) -> JobOwner {
        match self {
            Self::Progress { owner, .. }
            | Self::Finished { owner, .. }
            | Self::Failed { owner, .. }
            | Self::Cancelled { owner, .. } => *owner,
        }
    }

    pub const fn is_terminal(&self) -> bool {
        !matches!(self, Self::Progress { .. })
    }
}

#[derive(Clone)]
pub struct JobContext {
    id: JobId,
    owner: JobOwner,
    cancellation: Arc<AtomicBool>,
    events: mpsc::Sender<JobEvent>,
}

impl JobContext {
    pub fn is_cancelled(&self) -> bool {
        self.cancellation.load(Ordering::Relaxed)
    }

    pub fn cancellation(&self) -> &AtomicBool {
        &self.cancellation
    }

    pub fn progress(&self, completed: u64, total: Option<u64>, message: Option<String>) {
        let _ = self.events.send(JobEvent::Progress {
            id: self.id,
            owner: self.owner,
            completed,
            total,
            message,
        });
    }
}

type JobResult = Result<Box<dyn Any + Send>, String>;
type JobTask = Box<dyn FnOnce(JobContext) -> JobResult + Send + 'static>;

struct Work {
    id: JobId,
    owner: JobOwner,
    cancellation: Arc<AtomicBool>,
    cancellation_policy: CancellationPolicy,
    task: JobTask,
}

enum WorkerMessage {
    Run(Work),
    Shutdown,
}

/// Latest numeric progress for one active job, without its payload or messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobActivity {
    pub kind: JobKind,
    pub progress: Option<(u64, u64)>,
}

struct ActiveJob {
    cancellation: Arc<AtomicBool>,
    activity: JobActivity,
}

pub struct JobManager {
    work: mpsc::SyncSender<WorkerMessage>,
    events: mpsc::Receiver<JobEvent>,
    active: HashMap<JobId, ActiveJob>,
    workers: Vec<JoinHandle<()>>,
}

impl JobManager {
    pub fn new(worker_count: usize, queue_capacity: usize) -> Self {
        let worker_count = worker_count.max(1);
        let (work_sender, work_receiver) = mpsc::sync_channel(queue_capacity.max(1));
        let work_receiver = Arc::new(Mutex::new(work_receiver));
        let (event_sender, event_receiver) = mpsc::channel();
        let mut workers = Vec::with_capacity(worker_count);
        for index in 0..worker_count {
            let receiver = Arc::clone(&work_receiver);
            let events = event_sender.clone();
            workers.push(
                std::thread::Builder::new()
                    .name(format!("freeorbit-job-{index}"))
                    .spawn(move || worker(receiver, events))
                    .expect("background worker thread must start"),
            );
        }
        Self {
            work: work_sender,
            events: event_receiver,
            active: HashMap::new(),
            workers,
        }
    }

    pub fn submit<T: Any + Send + 'static>(
        &mut self,
        kind: JobKind,
        owner: JobOwner,
        task: impl FnOnce(JobContext) -> Result<T, String> + Send + 'static,
    ) -> Result<JobId, SubmitError> {
        self.submit_with_policy(kind, owner, CancellationPolicy::DiscardResult, task)
    }

    pub fn submit_with_policy<T: Any + Send + 'static>(
        &mut self,
        kind: JobKind,
        owner: JobOwner,
        cancellation_policy: CancellationPolicy,
        task: impl FnOnce(JobContext) -> Result<T, String> + Send + 'static,
    ) -> Result<JobId, SubmitError> {
        let id = JobId::next();
        let cancellation = Arc::new(AtomicBool::new(false));
        let work = Work {
            id,
            owner,
            cancellation: Arc::clone(&cancellation),
            cancellation_policy,
            task: Box::new(move |context| {
                task(context).map(|result| Box::new(result) as Box<dyn Any + Send>)
            }),
        };
        match self.work.try_send(WorkerMessage::Run(work)) {
            Ok(()) => {
                self.active.insert(
                    id,
                    ActiveJob {
                        cancellation,
                        activity: JobActivity {
                            kind,
                            progress: None,
                        },
                    },
                );
                Ok(id)
            }
            Err(mpsc::TrySendError::Full(_)) => Err(SubmitError::QueueFull),
            Err(mpsc::TrySendError::Disconnected(_)) => Err(SubmitError::Shutdown),
        }
    }

    pub fn cancel(&self, id: JobId) -> bool {
        self.active.get(&id).is_some_and(|job| {
            job.cancellation.store(true, Ordering::Relaxed);
            true
        })
    }

    pub fn poll(&mut self) -> Vec<JobEvent> {
        let events: Vec<_> = self.events.try_iter().collect();
        for event in &events {
            if let JobEvent::Progress {
                id,
                completed,
                total,
                ..
            } = event
            {
                if let Some(job) = self.active.get_mut(id) {
                    job.activity.progress =
                        total.filter(|&n| n > 0).map(|n| ((*completed).min(n), n));
                }
            } else {
                self.active.remove(&event.id());
            }
        }
        events
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Jobs may count different units. Only expose a fraction for a single job.
    pub fn single_activity(&self) -> Option<JobActivity> {
        if self.active.len() != 1 {
            return None;
        }
        self.active.values().next().map(|job| job.activity)
    }

    pub fn cancel_all(&self) {
        for job in self.active.values() {
            job.cancellation.store(true, Ordering::Relaxed);
        }
    }
}

impl Default for JobManager {
    fn default() -> Self {
        let workers = std::thread::available_parallelism()
            .map_or(2, usize::from)
            .clamp(2, 8);
        Self::new(workers, workers * 4)
    }
}

impl Drop for JobManager {
    fn drop(&mut self) {
        self.cancel_all();
        for _ in 0..self.workers.len() {
            let _ = self.work.send(WorkerMessage::Shutdown);
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

fn worker(receiver: Arc<Mutex<mpsc::Receiver<WorkerMessage>>>, events: mpsc::Sender<JobEvent>) {
    loop {
        let message = match receiver.lock() {
            Ok(receiver) => receiver.recv(),
            Err(_) => return,
        };
        let Ok(message) = message else {
            return;
        };
        let WorkerMessage::Run(work) = message else {
            return;
        };
        let context = JobContext {
            id: work.id,
            owner: work.owner,
            cancellation: Arc::clone(&work.cancellation),
            events: events.clone(),
        };
        let result = (work.task)(context);
        let event = if work.cancellation.load(Ordering::Relaxed)
            && !(work.cancellation_policy == CancellationPolicy::PreserveSuccessfulResult
                && result.is_ok())
        {
            JobEvent::Cancelled {
                id: work.id,
                owner: work.owner,
            }
        } else {
            match result {
                Ok(result) => JobEvent::Finished {
                    id: work.id,
                    owner: work.owner,
                    result,
                },
                Err(error) => JobEvent::Failed {
                    id: work.id,
                    owner: work.owner,
                    error,
                },
            }
        };
        let _ = events.send(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner() -> JobOwner {
        JobOwner {
            session_id: SessionId::new(),
            revision: 3,
            source_generation: 7,
        }
    }

    #[test]
    fn returns_typed_results_with_owner_identity() {
        let mut manager = JobManager::new(2, 4);
        let owner = owner();
        let id = manager
            .submit(JobKind::Other, owner, |_| Ok::<_, String>(42_u64))
            .unwrap();
        loop {
            if let Some(JobEvent::Finished {
                id: result_id,
                owner: result_owner,
                result,
            }) = manager.poll().into_iter().next()
            {
                assert_eq!(result_id, id);
                assert_eq!(result_owner, owner);
                assert_eq!(*result.downcast::<u64>().unwrap(), 42);
                break;
            }
            std::thread::yield_now();
        }
    }

    #[test]
    fn cancellation_is_observable_and_terminal() {
        let mut manager = JobManager::new(1, 2);
        let id = manager
            .submit(JobKind::Other, owner(), |context| {
                while !context.is_cancelled() {
                    std::thread::yield_now();
                }
                Ok::<_, String>(())
            })
            .unwrap();
        assert!(manager.cancel(id));
        loop {
            if manager.poll().into_iter().any(
                |event| matches!(event, JobEvent::Cancelled { id: event_id, .. } if event_id == id),
            ) {
                break;
            }
            std::thread::yield_now();
        }
        assert_eq!(manager.active_count(), 0);
    }

    fn wait_terminal(manager: &mut JobManager) -> JobEvent {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            if let Some(event) = manager.poll().into_iter().find(JobEvent::is_terminal) {
                return event;
            }
            assert!(std::time::Instant::now() < deadline, "job timed out");
            std::thread::yield_now();
        }
    }

    #[test]
    fn single_activity_tracks_progress_without_combining_jobs_or_retaining_finished_work() {
        let mut manager = JobManager::new(1, 4);
        let (resume, wait) = mpsc::channel();
        manager
            .submit(JobKind::Search, owner(), move |context| {
                context.progress(5, Some(10), None);
                wait.recv_timeout(std::time::Duration::from_secs(5))
                    .map_err(|e| e.to_string())
            })
            .unwrap();
        assert_eq!(manager.single_activity().unwrap().progress, None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while manager.poll().is_empty() {
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(
            manager.single_activity(),
            Some(JobActivity {
                kind: JobKind::Search,
                progress: Some((5, 10)),
            })
        );
        manager
            .submit(JobKind::Digest, owner(), |_| Ok(()))
            .unwrap();
        assert_eq!(manager.single_activity(), None);
        resume.send(()).unwrap();
        while manager.active_count() != 0 {
            assert!(matches!(
                wait_terminal(&mut manager),
                JobEvent::Finished { .. }
            ));
        }
        assert_eq!(manager.single_activity(), None);
    }

    #[test]
    fn preserving_partial_results_is_an_explicit_opt_in() {
        for policy in [
            CancellationPolicy::DiscardResult,
            CancellationPolicy::PreserveSuccessfulResult,
        ] {
            let mut manager = JobManager::new(1, 2);
            let id = manager
                .submit_with_policy(JobKind::Orf, owner(), policy, |context| {
                    while !context.is_cancelled() {
                        std::thread::yield_now();
                    }
                    Ok::<_, String>(42_u64)
                })
                .unwrap();
            manager.cancel(id);
            match (policy, wait_terminal(&mut manager)) {
                (
                    CancellationPolicy::PreserveSuccessfulResult,
                    JobEvent::Finished { result, .. },
                ) => assert_eq!(*result.downcast::<u64>().unwrap(), 42),
                (CancellationPolicy::DiscardResult, JobEvent::Cancelled { .. }) => {}
                _ => panic!("unexpected cancellation result policy"),
            }
            assert_eq!(manager.active_count(), 0);
        }
    }

    #[test]
    fn cancelled_failure_never_becomes_a_successful_partial_result() {
        let mut manager = JobManager::new(1, 2);
        let id = manager
            .submit_with_policy(
                JobKind::Orf,
                owner(),
                CancellationPolicy::PreserveSuccessfulResult,
                |context| {
                    while !context.is_cancelled() {
                        std::thread::yield_now();
                    }
                    Err::<(), _>("cancelled read".into())
                },
            )
            .unwrap();
        manager.cancel(id);
        assert!(matches!(
            wait_terminal(&mut manager),
            JobEvent::Cancelled { .. }
        ));
    }
}
