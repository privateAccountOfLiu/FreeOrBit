//! One replaceable, typed task. Tool state and result policy stay with the caller.
#[cfg(test)]
pub(super) mod tests;
use freeorbit_core::{
    CancellationPolicy, JobContext, JobEvent, JobId, JobKind, JobManager, JobOwner,
};
use std::{collections::HashSet, marker::PhantomData};

pub(super) struct TaskSlot<T> {
    active: Option<(JobId, JobOwner)>,
    retired: HashSet<JobId>,
    pub(super) progress: Option<(u64, u64)>,
    marker: PhantomData<T>,
}

impl<T> Default for TaskSlot<T> {
    fn default() -> Self {
        Self {
            active: None,
            retired: HashSet::new(),
            progress: None,
            marker: PhantomData,
        }
    }
}

impl<T: Send + 'static> TaskSlot<T> {
    pub(super) fn running(&self) -> bool {
        self.active.is_some()
    }

    pub(super) fn owns_active(&self, event: &JobEvent) -> bool {
        self.active.is_some_and(|(id, _)| id == event.id())
    }

    pub(super) fn submit(
        &mut self,
        jobs: &mut JobManager,
        kind: JobKind,
        owner: JobOwner,
        policy: CancellationPolicy,
        work: impl FnOnce(JobContext) -> Result<T, String> + Send + 'static,
    ) -> Result<(), String> {
        // Queue failure must not cancel the existing request.
        let id = jobs
            .submit_with_policy(kind, owner, policy, work)
            .map_err(|e| e.to_string())?;
        self.retire(jobs);
        self.active = Some((id, owner));
        Ok(())
    }

    pub(super) fn request_cancel(&self, jobs: &JobManager) {
        if let Some((id, _)) = self.active {
            jobs.cancel(id);
        }
    }

    pub(super) fn retire(&mut self, jobs: &JobManager) {
        if let Some((id, _)) = self.active.take() {
            jobs.cancel(id);
            self.retired.insert(id);
        }
        self.progress = None;
    }

    pub(super) fn accepts(&self, event: &JobEvent) -> bool {
        self.active.is_some_and(|(id, _)| id == event.id()) || self.retired.contains(&event.id())
    }

    pub(super) fn receive(
        &mut self,
        event: JobEvent,
        current: bool,
    ) -> Result<Option<(JobOwner, T)>, String> {
        let Some((id, owner)) = self.active.filter(|(id, _)| *id == event.id()) else {
            if event.is_terminal() {
                self.retired.remove(&event.id());
            }
            return Ok(None);
        };
        debug_assert_eq!(id, event.id());
        if let JobEvent::Progress {
            completed, total, ..
        } = event
        {
            self.progress = total.map(|total| (completed.min(total), total));
            return Ok(None);
        }
        self.active = None;
        self.progress = None;
        match event {
            JobEvent::Finished { result, .. } if current => result
                .downcast::<T>()
                .map(|value| Some((owner, *value)))
                .map_err(|_| "Unexpected task result type".into()),
            JobEvent::Finished { .. } => Err("Result discarded because its source changed".into()),
            JobEvent::Failed { error, .. } => Err(error),
            JobEvent::Cancelled { .. } => Ok(None),
            JobEvent::Progress { .. } => unreachable!(),
        }
    }
}
