use freeorbit_core::{
    ByteView, CompareOptions, DifferenceKind, DifferenceRange, Document, DocumentSnapshot,
    FileSource, JobContext, JobEvent, JobId, JobKind, JobManager, JobOwner, ProcessMemorySource,
    SessionId, SnapshotSource, compare_with_progress,
};
use std::{collections::HashSet, path::PathBuf, sync::Arc};

mod export;
mod sampling;
mod view;

const MAX_RANGES: usize = 20_000;

pub(crate) struct CompareData {
    left_name: String,
    right_name: String,
    ranges: Vec<DifferenceRange>,
    left: DocumentSnapshot,
    right: DocumentSnapshot,
    dot_points: Vec<(u16, u16)>,
    dot_size: (u16, u16),
    truncated: bool,
}

impl CompareData {
    fn calculate(
        left_name: String,
        right_name: String,
        left: DocumentSnapshot,
        right: DocumentSnapshot,
        context: Option<&JobContext>,
    ) -> Result<Self, String> {
        let result = compare_with_progress(
            &left,
            &right,
            CompareOptions {
                max_ranges: Some(MAX_RANGES),
            },
            context.map(JobContext::cancellation),
            |done, total| {
                if let Some(context) = context {
                    context.progress(done, Some(total), Some("Comparing bytes".into()));
                }
            },
        )
        .map_err(|error| error.to_string())?;
        if result.cancelled {
            return Err("Comparison cancelled".into());
        }
        let (dot_points, dot_size) = sampling::sample(&left, &right, 320, context)?;
        Ok(Self {
            left_name,
            right_name,
            left,
            right,
            ranges: result.ranges,
            dot_points,
            dot_size,
            truncated: result.truncated,
        })
    }

    fn changed_bytes(&self) -> u64 {
        self.ranges
            .iter()
            .filter(|range| range.kind != DifferenceKind::Equal)
            .map(|range| {
                (range.left.end - range.left.start).max(range.right.end - range.right.start)
            })
            .sum()
    }
}

struct ActiveComparison {
    id: JobId,
    dependencies: Vec<JobOwner>,
    live: bool,
}

#[derive(Default)]
pub(crate) struct CompareTool {
    data: Option<Arc<CompareData>>,
    active: Option<ActiveComparison>,
    retired: HashSet<JobId>,
    export_job: Option<JobId>,
    export_progress: Option<(u64, u64)>,
    progress: Option<(u64, u64)>,
    message: Option<String>,
    result_index: Option<usize>,
    show_equal: bool,
    // Keep the byte anchor stable when a resize changes the number of columns.
    first_offset: u64,
}

pub(crate) enum CompareEvent {
    Ready {
        changed: u64,
        truncated: bool,
        live: bool,
    },
    Exported(PathBuf),
}

impl CompareTool {
    fn begin(&mut self, jobs: &JobManager, id: JobId, dependencies: Vec<JobOwner>, live: bool) {
        if let Some(active) = self.active.take() {
            jobs.cancel(active.id);
            self.retired.insert(active.id);
        }
        self.active = Some(ActiveComparison {
            id,
            dependencies,
            live,
        });
        self.progress = None;
        self.message = Some(
            if live {
                "Reading LIVE memory for comparison…"
            } else {
                "Opening comparison files…"
            }
            .into(),
        );
    }

    pub(crate) fn compare_files(
        &mut self,
        jobs: &mut JobManager,
        left_path: PathBuf,
        right_path: PathBuf,
    ) -> Result<(), String> {
        let owner = JobOwner {
            session_id: SessionId::new(),
            revision: 0,
            source_generation: 0,
        };
        let id = jobs
            .submit(JobKind::Compare, owner, move |context| {
                let left = Document::with_path(
                    Arc::new(FileSource::open(&left_path).map_err(|error| error.to_string())?),
                    left_path.clone(),
                );
                let right = Document::with_path(
                    Arc::new(FileSource::open(&right_path).map_err(|error| error.to_string())?),
                    right_path.clone(),
                );
                CompareData::calculate(
                    file_name(&left_path),
                    file_name(&right_path),
                    left.snapshot(),
                    right.snapshot(),
                    Some(&context),
                )
            })
            .map_err(|error| format!("Compare: {error}"))?;
        self.begin(jobs, id, Vec::new(), false);
        Ok(())
    }

    pub(crate) fn compare_live(
        &mut self,
        jobs: &mut JobManager,
        request: LiveCompareRequest,
    ) -> Result<(), String> {
        if request.snapshot.len() > 256 * 1024 * 1024 {
            return Err("LIVE comparison exceeds the 256 MiB capture limit".into());
        }
        let dependencies = vec![request.snapshot_owner, request.live_owner];
        let owner = request.snapshot_owner;
        let id = jobs
            .submit(JobKind::Compare, owner, move |context| {
                context.progress(0, None, Some("Reading LIVE memory for comparison…".into()));
                let bytes = request
                    .source
                    .capture_region(
                        request.start,
                        request.snapshot.len(),
                        Some(context.cancellation()),
                    )
                    .map_err(|error| error.to_string())?;
                let live = Document::new(Arc::new(SnapshotSource::new(bytes)));
                CompareData::calculate(
                    format!("PID {} SNAPSHOT · 0x{:016X}", request.pid, request.start),
                    format!("PID {} LIVE · 0x{:016X}", request.pid, request.start),
                    request.snapshot,
                    live.snapshot(),
                    Some(&context),
                )
            })
            .map_err(|error| format!("Compare LIVE memory: {error}"))?;
        self.begin(jobs, id, dependencies, true);
        Ok(())
    }

    pub(crate) fn cancel(&mut self, jobs: &JobManager) {
        if let Some(active) = self.active.take() {
            jobs.cancel(active.id);
            self.retired.insert(active.id);
            self.message = Some("Comparison cancelled".into());
            self.progress = None;
        }
    }

    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.id == event.id())
            || self.export_job == Some(event.id())
            || self.retired.contains(&event.id())
            || matches!(event, JobEvent::Finished { result, .. } if result.is::<CompareData>() || result.is::<export::ExportedComparison>())
    }

    pub(crate) fn cancel_export(&self, jobs: &JobManager) {
        if let Some(id) = self.export_job {
            jobs.cancel(id);
        }
    }

    pub(crate) fn handle_event(
        &mut self,
        event: JobEvent,
        mut current: impl FnMut(JobOwner) -> bool,
    ) -> Result<Option<CompareEvent>, String> {
        if self.export_job == Some(event.id()) {
            if let JobEvent::Progress {
                completed, total, ..
            } = &event
            {
                self.export_progress = total.map(|total| ((*completed).min(total), total));
            }
            if event.is_terminal() {
                self.export_job = None;
                self.export_progress = None;
            }
            return export::handle_event(event);
        }
        if !self
            .active
            .as_ref()
            .is_some_and(|active| active.id == event.id())
        {
            if event.is_terminal() {
                self.retired.remove(&event.id());
            }
            return Ok(None);
        }
        if let JobEvent::Progress {
            completed,
            total,
            message,
            ..
        } = event
        {
            self.progress = total.map(|total| (completed.min(total), total));
            self.message = message;
            return Ok(None);
        }
        let active = self.active.take().expect("owned job");
        self.progress = None;
        let result = match event {
            JobEvent::Finished { result, .. } => {
                if !active.dependencies.iter().copied().all(&mut current) {
                    Err("Comparison discarded because a snapshot or LIVE session changed".into())
                } else {
                    let data = *result
                        .downcast::<CompareData>()
                        .map_err(|_| "Comparison returned an unknown result".to_owned())?;
                    let outcome = CompareEvent::Ready {
                        changed: data.changed_bytes(),
                        truncated: data.truncated,
                        live: active.live,
                    };
                    self.install(data);
                    Ok(Some(outcome))
                }
            }
            JobEvent::Failed { error, .. } => Err(format!("Compare: {error}")),
            JobEvent::Cancelled { .. } => {
                self.message = Some("Comparison cancelled".into());
                Ok(None)
            }
            JobEvent::Progress { .. } => unreachable!(),
        };
        if let Err(error) = &result {
            self.message = Some(error.clone());
        }
        result
    }

    fn install(&mut self, data: CompareData) {
        self.data = Some(Arc::new(data));
        self.result_index = None;
        self.first_offset = 0;
        self.message = None;
    }

    pub(crate) fn preview(
        &mut self,
        left_name: &str,
        right_name: &str,
        left: DocumentSnapshot,
        right: DocumentSnapshot,
    ) -> Result<(), String> {
        let data = CompareData::calculate(left_name.into(), right_name.into(), left, right, None)?;
        self.install(data);
        Ok(())
    }

    fn navigate_difference(&mut self, backwards: bool) {
        let Some(data) = &self.data else {
            return;
        };
        let differences: Vec<_> = data
            .ranges
            .iter()
            .filter(|range| range.kind != DifferenceKind::Equal)
            .collect();
        if differences.is_empty() {
            return;
        }
        let index = match (self.result_index, backwards) {
            (None, false) => 0,
            (None, true) => differences.len() - 1,
            (Some(index), false) => (index + 1) % differences.len(),
            (Some(index), true) => index.checked_sub(1).unwrap_or(differences.len() - 1),
        };
        self.result_index = Some(index);
        let range = differences[index];
        self.first_offset = if range.left.is_empty() {
            range.right.start
        } else {
            range.left.start
        };
    }

    pub(crate) fn export(&mut self, jobs: &mut JobManager, path: PathBuf) -> Result<(), String> {
        if self.export_job.is_some() {
            return Err("Comparison export is already running".into());
        }
        let data = self.data.clone().ok_or("No comparison to export")?;
        let owner = JobOwner {
            session_id: SessionId::new(),
            revision: 0,
            source_generation: 0,
        };
        let id = jobs
            .submit_with_policy(
                JobKind::Export,
                owner,
                freeorbit_core::CancellationPolicy::PreserveSuccessfulResult,
                move |context| {
                    export::write_file(&path, &data, &context)?;
                    Ok(export::ExportedComparison(path))
                },
            )
            .map_err(|error| format!("Export: {error}"))?;
        self.export_job = Some(id);
        self.export_progress = None;
        Ok(())
    }
}

pub(crate) struct LiveCompareRequest {
    pub(crate) snapshot: DocumentSnapshot,
    pub(crate) snapshot_owner: JobOwner,
    pub(crate) live_owner: JobOwner,
    pub(crate) source: Arc<ProcessMemorySource>,
    pub(crate) pid: u32,
    pub(crate) start: u64,
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("binary")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::MemorySource;

    fn snapshot(bytes: &[u8]) -> DocumentSnapshot {
        Document::new(Arc::new(MemorySource::new(bytes.to_vec()))).snapshot()
    }
    fn data(name: &str) -> CompareData {
        CompareData::calculate(
            name.into(),
            "right".into(),
            snapshot(b"aXcY"),
            snapshot(b"abcd"),
            None,
        )
        .unwrap()
    }
    fn owner() -> JobOwner {
        JobOwner {
            session_id: SessionId::new(),
            revision: 0,
            source_generation: 0,
        }
    }
    fn terminal(jobs: &mut JobManager, id: JobId) -> JobEvent {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            if let Some(event) = jobs
                .poll()
                .into_iter()
                .find(|event| event.id() == id && event.is_terminal())
            {
                return event;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "compare job timed out"
            );
            std::thread::yield_now();
        }
    }

    #[test]
    fn file_comparison_runs_without_an_editor_session() {
        let directory = tempfile::tempdir().unwrap();
        let left = directory.path().join("left.bin");
        let right = directory.path().join("right.bin");
        std::fs::write(&left, b"aXcY").unwrap();
        std::fs::write(&right, b"abcd").unwrap();
        let mut jobs = JobManager::new(1, 4);
        let mut tool = CompareTool::default();
        tool.compare_files(&mut jobs, left, right).unwrap();
        let event = terminal(&mut jobs, tool.active.as_ref().unwrap().id);
        assert!(matches!(
            tool.handle_event(event, |_| false).unwrap(),
            Some(CompareEvent::Ready {
                changed: 2,
                live: false,
                ..
            })
        ));
        assert_eq!(tool.data.as_ref().unwrap().left_name, "left.bin");
    }

    #[test]
    fn export_replaces_existing_file_and_releases_job_state() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("report.txt");
        std::fs::write(&path, b"previous report").unwrap();
        let mut jobs = JobManager::new(1, 4);
        let mut tool = CompareTool::default();
        tool.install(data("original report"));
        tool.export(&mut jobs, path.clone()).unwrap();
        let id = tool.export_job.unwrap();
        // Replacing the visible report must not change an in-flight export.
        tool.install(data("replacement report"));
        let event = terminal(&mut jobs, id);
        assert!(tool.accepts(&event));
        assert!(matches!(
            tool.handle_event(event, |_| false).unwrap(),
            Some(CompareEvent::Exported(exported)) if exported == path
        ));
        assert!(tool.export_job.is_none());
        assert!(tool.export_progress.is_none());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# File A: original report"));
        assert!(!text.contains("replacement report"));
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn memory_comparison_requires_both_owners_to_remain_current() {
        for stale_side in [0, 1] {
            let mut jobs = JobManager::new(1, 4);
            let owners = [owner(), owner()];
            let id = jobs
                .submit(JobKind::Compare, owners[0], |_| Ok(()))
                .unwrap();
            let mut tool = CompareTool::default();
            tool.install(data("previous"));
            tool.begin(&jobs, id, owners.to_vec(), true);
            let event = JobEvent::Finished {
                id,
                owner: owners[0],
                result: Box::new(data("new")),
            };
            let error = tool
                .handle_event(event, |owner| owner != owners[stale_side])
                .err()
                .unwrap();
            assert!(error.contains("session changed"));
            assert_eq!(tool.data.as_ref().unwrap().left_name, "previous");
        }
    }

    #[test]
    fn cancellation_and_late_completion_preserve_previous_report() {
        let mut jobs = JobManager::new(1, 4);
        let owner = owner();
        let id = jobs.submit(JobKind::Compare, owner, |_| Ok(())).unwrap();
        let mut tool = CompareTool::default();
        tool.install(data("previous"));
        tool.begin(&jobs, id, Vec::new(), false);
        tool.cancel(&jobs);
        let next = jobs.submit(JobKind::Compare, owner, |_| Ok(())).unwrap();
        tool.begin(&jobs, next, Vec::new(), false);
        let event = JobEvent::Finished {
            id,
            owner,
            result: Box::new(data("cancelled")),
        };
        assert!(tool.accepts(&event));
        assert!(tool.handle_event(event, |_| true).unwrap().is_none());
        assert_eq!(tool.active.as_ref().unwrap().id, next);
        assert_eq!(tool.data.as_ref().unwrap().left_name, "previous");
        assert!(!tool.retired.contains(&id));
    }

    #[test]
    fn next_difference_starts_at_first_and_wraps() {
        let mut left = vec![0; 80];
        left[16] = 1;
        left[48] = 1;
        let mut tool = CompareTool::default();
        tool.preview("left", "right", snapshot(&left), snapshot(&[0; 80]))
            .unwrap();
        tool.navigate_difference(false);
        assert_eq!(tool.first_offset, 16);
        tool.navigate_difference(false);
        assert_eq!(tool.first_offset, 48);
        tool.navigate_difference(false);
        assert_eq!(tool.first_offset, 16);
        tool.navigate_difference(true);
        assert_eq!(tool.first_offset, 48);
    }

    #[test]
    fn sampling_a_non_divisible_length_never_invents_zeroes() {
        let (points, size) =
            sampling::sample(&snapshot(&[1; 321]), &snapshot(&[2; 321]), 320, None).unwrap();
        assert_eq!(size, (320, 320));
        assert!(points.is_empty());
    }
}
