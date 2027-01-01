use std::collections::HashSet;

use freeorbit_core::{
    ByteView, DocumentSnapshot, JobEvent, JobId, JobKind, JobManager, JobOwner,
    StaticAnalysisReport, StringExtractionOptions, analyze_static,
};

use super::StaticAnalysisCache;

#[derive(Default)]
pub(crate) struct StaticAnalysisTool {
    active: Option<(JobId, JobOwner)>,
    retired: HashSet<JobId>,
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use freeorbit_core::{Document, MemorySource, SessionId};

    use super::*;

    fn document() -> Document {
        Document::new(Arc::new(MemorySource::new(b"hello-world\0".to_vec())))
    }

    fn owner() -> JobOwner {
        JobOwner {
            session_id: SessionId::new(),
            revision: 3,
            source_generation: 0,
        }
    }

    fn active(jobs: &mut JobManager, owner: JobOwner) -> (StaticAnalysisTool, JobId) {
        let id = jobs.submit(JobKind::Other, owner, |_| Ok(())).unwrap();
        (
            StaticAnalysisTool {
                active: Some((id, owner)),
                ..Default::default()
            },
            id,
        )
    }

    #[test]
    fn typed_result_applies_only_to_validated_cache() {
        let mut jobs = JobManager::new(1, 8);
        let owner = owner();
        let (mut tool, id) = active(&mut jobs, owner);
        let report = analyze_static(&document(), StringExtractionOptions::default(), None).unwrap();
        let count = report.strings.strings.len();
        let mut cache = StaticAnalysisCache::default();
        cache.begin_scan();
        let event = JobEvent::Finished {
            id,
            owner,
            result: Box::new(report),
        };
        assert!(tool.accepts(&event));
        assert_eq!(
            tool.handle_event(event, Some(&mut cache)),
            Some(StaticAnalysisEvent::Completed {
                count,
                truncated: false
            })
        );
        assert_eq!(cache.scanned_revision(), Some(owner.revision));
        assert!(!tool.owns(id));
    }

    #[test]
    fn stale_completion_never_replaces_a_report() {
        let mut jobs = JobManager::new(1, 8);
        let owner = owner();
        let (mut tool, id) = active(&mut jobs, owner);
        let report = analyze_static(&document(), StringExtractionOptions::default(), None).unwrap();
        assert_eq!(
            tool.handle_event(
                JobEvent::Finished {
                    id,
                    owner,
                    result: Box::new(report)
                },
                None
            ),
            Some(StaticAnalysisEvent::Stale)
        );
        assert!(!tool.owns(id));
    }

    #[test]
    fn cancelled_jobs_late_failure_cannot_stop_replacement_scan() {
        let mut jobs = JobManager::new(1, 8);
        let original = owner();
        let (mut tool, id) = active(&mut jobs, original);
        assert_eq!(tool.cancel(&jobs), Some(original));
        let replacement = owner();
        tool.run(
            &mut jobs,
            document().snapshot(),
            replacement,
            StringExtractionOptions::default(),
        )
        .unwrap();
        let replacement_id = tool.active.unwrap().0;
        let mut cache = StaticAnalysisCache::default();
        cache.begin_scan();
        let event = JobEvent::Failed {
            id,
            owner: original,
            error: "late failure".into(),
        };
        assert!(tool.accepts(&event));
        assert_eq!(tool.handle_event(event, Some(&mut cache)), None);
        assert_eq!(cache.status(), super::super::StaticAnalysisStatus::Scanning);
        assert!(tool.owns(replacement_id));
        assert!(!tool.retired.contains(&id));
    }

    #[test]
    fn invalid_request_retains_current_job() {
        let mut jobs = JobManager::new(1, 8);
        let owner = owner();
        let (mut tool, id) = active(&mut jobs, owner);
        let options = StringExtractionOptions {
            include_utf8: false,
            include_utf16: false,
            ..Default::default()
        };
        assert_eq!(
            tool.run(&mut jobs, document().snapshot(), owner, options),
            Err(StaticAnalysisStartError::NoEncoding)
        );
        assert!(tool.owns(id));
        let empty = Document::new(Arc::new(MemorySource::default()));
        assert_eq!(
            tool.run(
                &mut jobs,
                empty.snapshot(),
                owner,
                StringExtractionOptions::default()
            ),
            Err(StaticAnalysisStartError::EmptyDocument)
        );
        assert!(tool.owns(id));
    }

    #[test]
    fn queue_failure_does_not_cancel_running_analysis() {
        use std::sync::mpsc;
        use std::time::Duration;

        let mut jobs = JobManager::new(1, 1);
        let owner = owner();
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let id = jobs
            .submit(JobKind::StaticAnalysis, owner, move |_| {
                started_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                Ok(())
            })
            .unwrap();
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let mut tool = StaticAnalysisTool {
            active: Some((id, owner)),
            ..Default::default()
        };
        jobs.submit(JobKind::Other, owner, |_| Ok(())).unwrap();
        let result = tool.run(
            &mut jobs,
            document().snapshot(),
            owner,
            StringExtractionOptions::default(),
        );
        release_tx.send(()).unwrap();
        assert!(matches!(result, Err(StaticAnalysisStartError::Submit(_))));
        assert!(tool.owns(id));
        assert!(tool.retired.is_empty());
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StaticAnalysisStartError {
    EmptyDocument,
    NoEncoding,
    Submit(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum StaticAnalysisEvent {
    Completed { count: usize, truncated: bool },
    Cancelled,
    Stale,
    Failed(String),
}

impl StaticAnalysisTool {
    pub(crate) fn running_for(&self, owner: JobOwner) -> bool {
        self.active.is_some_and(|(_, active)| active == owner)
    }

    pub(crate) fn owns(&self, id: JobId) -> bool {
        self.active.is_some_and(|(active, _)| active == id)
    }

    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.owns(event.id())
            || self.retired.contains(&event.id())
            || matches!(event, JobEvent::Finished { result, .. } if result.is::<StaticAnalysisReport>())
    }

    /// Submit first: a queue failure must not cancel an existing analysis.
    pub(crate) fn run(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        owner: JobOwner,
        options: StringExtractionOptions,
    ) -> Result<Option<JobOwner>, StaticAnalysisStartError> {
        if snapshot.len() == 0 {
            return Err(StaticAnalysisStartError::EmptyDocument);
        }
        if !options.include_utf8 && !options.include_utf16 {
            return Err(StaticAnalysisStartError::NoEncoding);
        }
        let id = jobs
            .submit(JobKind::StaticAnalysis, owner, move |context| {
                context.progress(
                    0,
                    Some(snapshot.len()),
                    Some("Analyzing metadata, PE structure, imports, and strings…".into()),
                );
                let report = analyze_static(&snapshot, options, Some(context.cancellation()))
                    .map_err(|error| error.to_string())?;
                context.progress(
                    snapshot.len(),
                    Some(snapshot.len()),
                    Some("Static analysis complete".into()),
                );
                Ok(report)
            })
            .map_err(|error| StaticAnalysisStartError::Submit(error.to_string()))?;
        let previous = self.cancel(jobs);
        self.active = Some((id, owner));
        Ok(previous)
    }

    /// Return the stable owner so the shell can stop its view's scan indicator.
    pub(crate) fn cancel(&mut self, jobs: &JobManager) -> Option<JobOwner> {
        let (id, owner) = self.active.take()?;
        self.retired.insert(id);
        jobs.cancel(id);
        Some(owner)
    }

    /// Only a cache validated against the original session, revision and source
    /// generation may receive a report. Superseded events never alter new work.
    pub(crate) fn handle_event(
        &mut self,
        event: JobEvent,
        cache: Option<&mut StaticAnalysisCache>,
    ) -> Option<StaticAnalysisEvent> {
        if !self.owns(event.id()) {
            if event.is_terminal() {
                self.retired.remove(&event.id());
            }
            return None;
        }
        if !event.is_terminal() {
            return None;
        }
        self.active = None;
        match event {
            JobEvent::Finished { owner, result, .. } => {
                let Some(cache) = cache else {
                    return Some(StaticAnalysisEvent::Stale);
                };
                let Ok(report) = result.downcast::<StaticAnalysisReport>() else {
                    cache.stop_scan();
                    return Some(StaticAnalysisEvent::Failed(
                        "Static analysis task returned an unknown result".into(),
                    ));
                };
                let outcome = StaticAnalysisEvent::Completed {
                    count: report.strings.strings.len(),
                    truncated: report.strings.truncated,
                };
                cache.accept_report(*report, owner.revision, owner.source_generation);
                Some(outcome)
            }
            JobEvent::Cancelled { .. } => {
                if let Some(cache) = cache {
                    cache.stop_scan();
                }
                Some(StaticAnalysisEvent::Cancelled)
            }
            JobEvent::Failed { error, .. } => {
                if let Some(cache) = cache {
                    cache.stop_scan();
                }
                Some(StaticAnalysisEvent::Failed(error))
            }
            JobEvent::Progress { .. } => unreachable!("progress is not terminal"),
        }
    }
}
