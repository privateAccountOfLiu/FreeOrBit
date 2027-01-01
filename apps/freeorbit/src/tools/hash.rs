use super::task::TaskSlot;
use freeorbit_core::{
    ByteView, CancellationPolicy, DigestAlgorithm, DigestResult, DocumentSnapshot, JobEvent,
    JobKind, JobManager, JobOwner, digest_with_progress,
};
use std::ops::Range;
#[cfg(test)]
mod tests;
mod view;
pub(crate) enum HashAction {
    Calculate,
    Cancel,
}
pub(crate) struct HashTool {
    algorithm: DigestAlgorithm,
    report: Option<(JobOwner, Range<u64>, DigestResult)>,
    task: TaskSlot<(Range<u64>, DigestResult)>,
    column_widths: Vec<f32>,
}
impl Default for HashTool {
    fn default() -> Self {
        Self {
            algorithm: DigestAlgorithm::Sha256,
            report: None,
            task: TaskSlot::default(),
            column_widths: Vec::new(),
        }
    }
}
impl HashTool {
    pub(crate) fn run(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        owner: JobOwner,
        selection: Option<(u64, u64)>,
    ) -> Result<(), String> {
        let range = selection.map_or(0..snapshot.len(), |(start, end)| start..end);
        let algorithm = self.algorithm;
        self.task.submit(
            jobs,
            JobKind::Digest,
            owner,
            CancellationPolicy::DiscardResult,
            move |context| {
                let result = digest_with_progress(
                    &snapshot,
                    range.clone(),
                    algorithm,
                    Some(context.cancellation()),
                    |done, total| context.progress(done, Some(total), None),
                )
                .map_err(|e| e.to_string())?;
                Ok((range, result))
            },
        )
    }
    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.task.accepts(event)
    }
    pub(crate) fn handle_event(&mut self, event: JobEvent, current: bool) -> Result<(), String> {
        if let Some((owner, (range, result))) = self.task.receive(event, current)? {
            self.report = Some((owner, range, result));
        }
        Ok(())
    }
    pub(crate) fn cancel(&self, jobs: &JobManager) {
        self.task.request_cancel(jobs);
    }
    pub(crate) fn enable_ui_preview(&mut self, owner: JobOwner, snapshot: DocumentSnapshot) {
        let range = 0..snapshot.len();
        if let Ok(digest) =
            freeorbit_core::digest_document(&snapshot, range.clone(), self.algorithm)
        {
            self.report = Some((owner, range, digest));
        }
    }
}
