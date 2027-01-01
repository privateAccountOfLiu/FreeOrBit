use std::{collections::HashSet, ops::Range};

use freeorbit_core::{
    ByteView, CancellationPolicy, DocumentSnapshot, JobEvent, JobId, JobKind, JobManager, JobOwner,
    OrfMatch, OrfOptions, OrfResult, OrfScalarType, RangeInclusiveUsize, SessionId,
    scan_orf_with_progress,
};

use crate::ui::windows::orf::{
    OffsetBin, build_offset_bins, parse_exclude_ranges, parse_optional_float,
};

mod view;
pub(crate) use view::OrfView;

const MAX_ORF_RESULTS: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OrfStatus {
    Idle,
    Scanning,
    Complete,
}

pub(crate) struct OrfTool {
    visible: bool,
    scalar_type: OrfScalarType,
    minimum: String,
    maximum: String,
    exclusions: String,
    selection_only: bool,
    decimal_filter: bool,
    decimal_minimum: usize,
    decimal_maximum: usize,
    value_search: String,
    whole_word: bool,
    results: Vec<OrfMatch>,
    bins: Vec<OffsetBin>,
    truncated: bool,
    cancelled: bool,
    status: OrfStatus,
    column_widths: Vec<f32>,
    bound_session: Option<SessionId>,
    result_owner: Option<JobOwner>,
    active: Option<(JobId, JobOwner)>,
    retired: HashSet<JobId>,
    progress: Option<(u64, u64)>,
}

impl Default for OrfTool {
    fn default() -> Self {
        Self {
            visible: false,
            scalar_type: OrfScalarType::I8,
            minimum: String::new(),
            maximum: String::new(),
            exclusions: String::new(),
            selection_only: false,
            decimal_filter: false,
            decimal_minimum: 0,
            decimal_maximum: 12,
            value_search: String::new(),
            whole_word: false,
            results: Vec::new(),
            bins: Vec::new(),
            truncated: false,
            cancelled: false,
            status: OrfStatus::Idle,
            column_widths: Vec::new(),
            bound_session: None,
            result_owner: None,
            active: None,
            retired: HashSet::new(),
            progress: None,
        }
    }
}

impl OrfTool {
    pub(crate) fn bound_session(&self) -> Option<SessionId> {
        if self.visible {
            self.bound_session
        } else {
            None
        }
    }

    pub(crate) fn open(&mut self, session: SessionId, jobs: &JobManager) {
        if self.bound_session != Some(session) {
            self.close(jobs);
            self.clear_results();
            self.bound_session = Some(session);
        }
        self.visible = true;
    }

    fn clear_results(&mut self) {
        self.results.clear();
        self.bins.clear();
        self.result_owner = None;
        self.truncated = false;
        self.cancelled = false;
    }

    fn retire_active(&mut self, jobs: &JobManager) {
        if let Some((id, _)) = self.active.take() {
            self.retired.insert(id);
            jobs.cancel(id);
        }
    }

    pub(crate) fn close(&mut self, jobs: &JobManager) {
        self.retire_active(jobs);
        self.visible = false;
        self.status = OrfStatus::Idle;
        self.progress = None;
    }

    /// Keep ownership until the terminal event to retain marked partial results.
    pub(crate) fn cancel(&self, jobs: &JobManager) {
        if let Some((id, _)) = self.active {
            jobs.cancel(id);
        }
    }

    pub(crate) fn owns(&self, id: JobId) -> bool {
        self.active.is_some_and(|(active, _)| active == id)
    }

    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.owns(event.id())
            || self.retired.contains(&event.id())
            || matches!(event, JobEvent::Finished { result, .. } if result.is::<OrfResult>())
    }

    pub(crate) fn result_is_current(&self, owner: JobOwner) -> bool {
        self.result_owner == Some(owner)
    }

    #[cfg(test)]
    pub(crate) fn result_count(&self) -> usize {
        self.results.len()
    }

    fn options(&self, len: u64, selection: Option<(u64, u64)>) -> Result<OrfOptions, String> {
        if len == 0 {
            return Err("ORF: the document is empty".into());
        }
        let range: Range<u64> = if self.selection_only {
            let (start, end) = selection.ok_or("ORF: select a byte range first")?;
            start..end
        } else {
            0..len
        };
        if range.start > range.end || range.end > len {
            return Err("ORF: the scan range is outside the document".into());
        }
        if range.end - range.start < self.scalar_type.width() as u64 {
            return Err("ORF: the scan range is shorter than the selected type".into());
        }
        if self.scalar_type.is_float()
            && self.decimal_filter
            && self.decimal_minimum > self.decimal_maximum
        {
            return Err("ORF: decimal-place minimum exceeds maximum".into());
        }
        Ok(OrfOptions {
            scalar_type: self.scalar_type,
            range,
            minimum: parse_optional_float(&self.minimum),
            maximum: parse_optional_float(&self.maximum),
            exclude_ranges: parse_exclude_ranges(&self.exclusions, self.scalar_type.is_float()),
            decimal_places: (self.scalar_type.is_float() && self.decimal_filter).then_some(
                RangeInclusiveUsize {
                    minimum: self.decimal_minimum,
                    maximum: self.decimal_maximum,
                },
            ),
            value_search: self.value_search.trim().to_owned(),
            whole_word: self.whole_word,
            max_results: Some(MAX_ORF_RESULTS),
        })
    }

    pub(crate) fn run(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        owner: JobOwner,
        selection: Option<(u64, u64)>,
    ) -> Result<(), String> {
        if self.bound_session != Some(owner.session_id) {
            return Err("ORF: the bound session changed".into());
        }
        let options = self.options(snapshot.len(), selection)?;
        let total = options.range.end - options.range.start;
        let id = jobs
            .submit_with_policy(
                JobKind::Orf,
                owner,
                CancellationPolicy::PreserveSuccessfulResult,
                move |context| {
                    let mut result = scan_orf_with_progress(
                        &snapshot,
                        &options,
                        Some(context.cancellation()),
                        |completed, total| {
                            context.progress(
                                completed,
                                Some(total),
                                Some("ORF: scanning scalar windows".into()),
                            );
                        },
                    )
                    .map_err(|error| error.to_string())?;
                    result.cancelled |= context.is_cancelled();
                    Ok(result)
                },
            )
            .map_err(|error| format!("ORF: {error}"))?;
        self.retire_active(jobs);
        self.active = Some((id, owner));
        self.clear_results();
        self.status = OrfStatus::Scanning;
        self.progress = Some((0, total));
        Ok(())
    }

    /// The shell validates stable session, revision and source generation.
    /// false means progress or a superseded event; true means terminal success.
    pub(crate) fn handle_event(&mut self, event: JobEvent, current: bool) -> Result<bool, String> {
        if !self.owns(event.id()) {
            if event.is_terminal() {
                self.retired.remove(&event.id());
            }
            return Ok(false);
        }
        if let JobEvent::Progress {
            completed, total, ..
        } = &event
        {
            self.progress = total.map(|total| ((*completed).min(total), total));
            return Ok(false);
        }
        self.active = None;
        self.progress = None;
        if !current {
            self.status = OrfStatus::Idle;
            self.clear_results();
            return Err("ORF: result discarded because the bound document changed".into());
        }
        self.status = OrfStatus::Complete;
        match event {
            JobEvent::Finished { owner, result, .. } => {
                let result = result
                    .downcast::<OrfResult>()
                    .map_err(|_| "ORF task returned an unknown result".to_owned())?;
                self.accept_result(*result, owner);
                Ok(true)
            }
            JobEvent::Cancelled { .. } => {
                self.cancelled = true;
                Ok(true)
            }
            JobEvent::Failed { error, .. } => {
                self.clear_results();
                Err(format!("ORF: {error}"))
            }
            JobEvent::Progress { .. } => unreachable!(),
        }
    }

    fn accept_result(&mut self, result: OrfResult, owner: JobOwner) {
        self.bins = build_offset_bins(
            &result
                .matches
                .iter()
                .map(|item| item.offset)
                .collect::<Vec<_>>(),
        );
        self.results = result.matches;
        self.truncated = result.truncated;
        self.cancelled = result.cancelled;
        self.result_owner = Some(owner);
        self.status = OrfStatus::Complete;
    }

    /// Used by the existing runtime UI-preview scenario, not by scan completion.
    pub(crate) fn preview_results(
        &mut self,
        kind: OrfScalarType,
        results: Vec<OrfMatch>,
        owner: JobOwner,
        jobs: &JobManager,
    ) {
        self.open(owner.session_id, jobs);
        self.scalar_type = kind;
        self.accept_result(
            OrfResult {
                matches: results,
                truncated: false,
                cancelled: false,
            },
            owner,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{Document, MemorySource};
    use std::sync::Arc;

    fn owner() -> JobOwner {
        JobOwner {
            session_id: SessionId::new(),
            revision: 0,
            source_generation: 0,
        }
    }
    fn document() -> Document {
        Document::new(Arc::new(MemorySource::new(vec![1, 2, 3, 4, 5, 6])))
    }
    fn terminal(jobs: &mut JobManager, tool: &OrfTool) -> JobEvent {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            if let Some(event) = jobs
                .poll()
                .into_iter()
                .find(|event| event.is_terminal() && tool.owns(event.id()))
            {
                return event;
            }
            assert!(std::time::Instant::now() < deadline, "ORF job timed out");
            std::thread::yield_now();
        }
    }

    #[test]
    fn selection_scan_returns_absolute_offsets_and_bound_result_identity() {
        let mut jobs = JobManager::new(1, 8);
        let owner = owner();
        let mut tool = OrfTool {
            scalar_type: OrfScalarType::U16Le,
            selection_only: true,
            ..Default::default()
        };
        tool.open(owner.session_id, &jobs);
        tool.run(&mut jobs, document().snapshot(), owner, Some((1, 5)))
            .unwrap();
        let event = terminal(&mut jobs, &tool);
        assert_eq!(tool.handle_event(event, true), Ok(true));
        assert_eq!(
            tool.results
                .iter()
                .map(|item| (item.offset, item.phase))
                .collect::<Vec<_>>(),
            [(1, 1), (2, 0), (3, 1)]
        );
        assert!(tool.result_is_current(owner));
        assert!(!tool.result_is_current(JobOwner {
            revision: 1,
            ..owner
        }));
        assert!(!tool.result_is_current(JobOwner {
            source_generation: 1,
            ..owner
        }));
    }

    #[test]
    fn stale_result_is_discarded_without_applying_to_another_session() {
        let mut jobs = JobManager::new(1, 8);
        let owner = owner();
        let mut tool = OrfTool::default();
        tool.open(owner.session_id, &jobs);
        tool.run(&mut jobs, document().snapshot(), owner, None)
            .unwrap();
        let event = terminal(&mut jobs, &tool);
        assert!(
            tool.handle_event(event, false)
                .unwrap_err()
                .contains("document changed")
        );
        assert_eq!(tool.result_count(), 0);
        assert!(!tool.result_is_current(owner));
    }

    #[test]
    fn reopening_on_a_different_session_ignores_old_terminal_events() {
        let mut jobs = JobManager::new(1, 8);
        let original = owner();
        let mut tool = OrfTool::default();
        tool.open(original.session_id, &jobs);
        tool.run(&mut jobs, document().snapshot(), original, None)
            .unwrap();
        let old = tool.active.unwrap().0;
        let replacement = owner();
        tool.open(replacement.session_id, &jobs);
        tool.run(&mut jobs, document().snapshot(), replacement, None)
            .unwrap();
        let new = tool.active.unwrap().0;
        let late = JobEvent::Failed {
            id: old,
            owner: original,
            error: "late failure".into(),
        };
        assert!(tool.accepts(&late));
        assert_eq!(tool.handle_event(late, true), Ok(false));
        assert!(tool.owns(new));
        assert_eq!(tool.status, OrfStatus::Scanning);
        assert_eq!(tool.bound_session(), Some(replacement.session_id));
    }

    #[test]
    fn marked_partial_result_is_retained_on_cancel() {
        let mut jobs = JobManager::new(1, 8);
        let owner = owner();
        let mut tool = OrfTool::default();
        tool.open(owner.session_id, &jobs);
        tool.run(&mut jobs, document().snapshot(), owner, None)
            .unwrap();
        let id = tool.active.unwrap().0;
        tool.cancel(&jobs);
        let mut result = freeorbit_core::scan_orf_document(
            &document(),
            &OrfOptions {
                range: 0..2,
                ..Default::default()
            },
            None,
        )
        .unwrap();
        result.cancelled = true;
        assert_eq!(
            tool.handle_event(
                JobEvent::Finished {
                    id,
                    owner,
                    result: Box::new(result)
                },
                true
            ),
            Ok(true)
        );
        assert_eq!(tool.result_count(), 2);
        assert!(tool.cancelled);
        assert!(tool.result_is_current(owner));
    }

    #[test]
    fn range_above_old_copy_limit_is_accepted_with_fixed_result_bound() {
        let tool = OrfTool::default();
        let options = tool.options(128 * 1024 * 1024, None).unwrap();
        assert_eq!(options.range, 0..128 * 1024 * 1024);
        assert_eq!(options.max_results, Some(MAX_ORF_RESULTS));
    }
}
