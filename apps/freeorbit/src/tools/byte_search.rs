//! Snapshot-based ordinary byte/text search task lifecycle.
use super::task::TaskSlot;
use freeorbit_core::{
    CancellationPolicy, DocumentSnapshot, JobEvent, JobKind, JobManager, JobOwner, SearchOptions,
    SearchPattern, SearchResult, search_document,
};

const MAX_SEARCH_RESULTS: usize = 10_000;
#[derive(Default)]
pub(crate) struct ByteSearch {
    task: TaskSlot<SearchResult>,
}
impl ByteSearch {
    pub(crate) fn start(
        &mut self,
        jobs: &mut JobManager,
        owner: JobOwner,
        snapshot: DocumentSnapshot,
        pattern: SearchPattern,
    ) -> Result<(), String> {
        self.task.submit(
            jobs,
            JobKind::Search,
            owner,
            CancellationPolicy::DiscardResult,
            move |context| {
                search_document(
                    &snapshot,
                    &pattern,
                    SearchOptions {
                        max_results: Some(MAX_SEARCH_RESULTS),
                    },
                    Some(context.cancellation()),
                )
                .map_err(|e| e.to_string())
            },
        )
    }
    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.task.accepts(event)
    }
    pub(crate) fn handle_event(
        &mut self,
        event: JobEvent,
        current: bool,
    ) -> Result<Option<(JobOwner, SearchResult)>, String> {
        self.task.receive(event, current)
    }
}

#[cfg(test)]
mod tests;
