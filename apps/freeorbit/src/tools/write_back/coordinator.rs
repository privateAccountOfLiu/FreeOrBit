use std::ops::Range;

use eframe::egui;
use freeorbit_core::{Document, JobId, JobKind, JobManager};
use freeorbit_windows::ControlledDeviceWriteOptions;

use crate::{document_tab::DocumentTab, ui::i18n::Language};

use super::{
    audit::{
        audit_device_write_outcome, audit_device_write_plan, audit_process_write_outcome,
        audit_process_write_plan,
    },
    execution,
    model::{
        DeviceWriteOutcome, DeviceWritePlan, DeviceWriteRange, MAX_DEVICE_WRITE_BYTES,
        MAX_DEVICE_WRITE_RANGES, MAX_PROCESS_WRITE_BYTES, MAX_PROCESS_WRITE_RANGES,
        ProcessWriteOutcome, ProcessWritePlan, ProcessWriteRange,
    },
    review::WriteReview,
};

pub(crate) enum WriteJobResult {
    Process(ProcessWriteOutcome),
    Device(DeviceWriteOutcome),
}

#[derive(Default)]
pub(crate) struct WriteBackCoordinator {
    review: WriteReview,
    process_job: Option<JobId>,
    device_job: Option<JobId>,
}

impl WriteBackCoordinator {
    pub(crate) fn process_busy(&self) -> bool {
        self.process_job.is_some()
    }

    pub(crate) fn device_busy(&self) -> bool {
        self.device_job.is_some()
    }

    pub(crate) fn preview_process(&mut self, plan: ProcessWritePlan) {
        self.review.process_write_plan = Some(plan);
    }

    pub(crate) fn preview_device(&mut self, plan: DeviceWritePlan) {
        self.review.device_write_plan = Some(plan);
    }

    pub(crate) fn prepare_process(&mut self, tab: &DocumentTab) -> Result<(), String> {
        if self.process_busy() {
            return Err("A controlled process write is already running".to_owned());
        }
        let source = tab.process_source.clone().ok_or_else(|| {
            "Controlled write is only available for a LIVE process tab".to_owned()
        })?;
        if !tab.document.is_dirty() {
            return Err("The LIVE process tab has no edited overlay bytes".to_owned());
        }
        source
            .refresh()
            .map_err(|error| format!("Process refresh before write review: {error}"))?;
        let ranges = tab
            .document
            .overlay_ranges(MAX_PROCESS_WRITE_RANGES, MAX_PROCESS_WRITE_BYTES)
            .map_err(|error| {
                format!(
                    "Controlled write overlay exceeds {} ranges / 1 MiB: {error}",
                    MAX_PROCESS_WRITE_RANGES
                )
            })?;
        let modules = source.modules().unwrap_or_default();
        let mut planned = Vec::new();
        for range in ranges {
            let address = source
                .base_address()
                .checked_add(range.start)
                .ok_or_else(|| "Controlled write address overflow".to_owned())?;
            let length = range.end - range.start;
            let expected = source
                .capture_region(address, length, None)
                .map_err(|error| {
                    format!("Cannot capture LIVE bytes at 0x{address:016X}: {error}")
                })?;
            let replacement = tab
                .document
                .read(range.start, expected.len())
                .map_err(|error| format!("Cannot read edited overlay: {error}"))?;
            if expected == replacement {
                continue;
            }
            let module = modules
                .iter()
                .find(|module| {
                    module.base <= address && address < module.base.saturating_add(module.size)
                })
                .map(|module| module.name.clone())
                .unwrap_or_else(|| "<private / unmapped>".to_owned());
            planned.push(ProcessWriteRange {
                address,
                module,
                expected,
                replacement,
            });
        }
        if planned.is_empty() {
            return Err(
                "No overlay bytes differ from the freshly captured LIVE process".to_owned(),
            );
        }
        self.review.process_write_plan = Some(ProcessWritePlan {
            session_id: tab.session_id,
            revision: tab.document.revision(),
            source_generation: tab.document.source_generation(),
            pid: source.pid(),
            ranges: planned,
            acknowledged: false,
            confirmation: String::new(),
        });
        Ok(())
    }

    pub(crate) fn prepare_device(
        &mut self,
        tab: &DocumentTab,
        administrator: bool,
    ) -> Result<(), String> {
        if !administrator {
            return Err(
                "Controlled disk write requires an explicit administrator restart".to_owned(),
            );
        }
        if self.device_busy() {
            return Err("A controlled device write is already running".to_owned());
        }
        let source = tab
            .raw_device_source
            .clone()
            .ok_or_else(|| "Controlled disk write requires a raw device tab".to_owned())?;
        if !tab.document.is_dirty() {
            return Err("The device overlay has no edited bytes".to_owned());
        }
        source.refresh();
        let dirty = tab
            .document
            .overlay_ranges(MAX_DEVICE_WRITE_RANGES, MAX_DEVICE_WRITE_BYTES)
            .map_err(|error| format!("Controlled disk overlay limit: {error}"))?;
        let sector = u64::from(source.geometry().bytes_per_sector.max(1));
        let mut aligned: Vec<Range<u64>> = Vec::new();
        for range in dirty {
            let start = range.start / sector * sector;
            let end = range
                .end
                .checked_add(sector - 1)
                .map(|end| end / sector * sector)
                .ok_or_else(|| "Controlled disk range overflow".to_owned())?;
            if let Some(previous) = aligned.last_mut()
                && start <= previous.end
            {
                previous.end = previous.end.max(end);
            } else {
                aligned.push(start..end);
            }
        }
        let total: u64 = aligned.iter().map(|range| range.end - range.start).sum();
        if total > MAX_DEVICE_WRITE_BYTES || aligned.len() > MAX_DEVICE_WRITE_RANGES {
            return Err("Sector-expanded device write exceeds 64 ranges or 16 MiB".to_owned());
        }
        let mut ranges = Vec::new();
        for range in aligned {
            let length = range.end - range.start;
            let expected = source.capture_range(range.start, length).map_err(|error| {
                format!(
                    "Cannot capture device bytes at physical offset 0x{:X}: {error}",
                    source.base_offset() + range.start
                )
            })?;
            let replacement = tab
                .document
                .read(range.start, expected.len())
                .map_err(|error| format!("Cannot read device overlay: {error}"))?;
            if expected != replacement {
                ranges.push(DeviceWriteRange {
                    offset: source.base_offset() + range.start,
                    expected,
                    replacement,
                });
            }
        }
        if ranges.is_empty() {
            return Err("No overlay bytes differ from the refreshed device".to_owned());
        }
        self.review.device_write_plan = Some(DeviceWritePlan {
            session_id: tab.session_id,
            revision: tab.document.revision(),
            source_generation: tab.document.source_generation(),
            path: source.path().to_owned(),
            sector_size: source.geometry().bytes_per_sector.max(1),
            ranges,
            lock_volume: false,
            dismount_volume: false,
            acknowledged: false,
            confirmation: String::new(),
        });
        Ok(())
    }

    pub(crate) fn show_process(
        &mut self,
        context: &egui::Context,
        language: Language,
        tabs: &[DocumentTab],
    ) -> bool {
        let valid_owner = self
            .review
            .process_write_plan
            .as_ref()
            .is_some_and(|plan| tabs.iter().any(|tab| tab.job_owner() == plan.owner()));
        self.review
            .process(context, language, valid_owner, self.process_busy())
    }

    pub(crate) fn show_device(
        &mut self,
        context: &egui::Context,
        language: Language,
        tabs: &[DocumentTab],
        administrator: bool,
    ) -> bool {
        let valid_owner = self
            .review
            .device_write_plan
            .as_ref()
            .is_some_and(|plan| tabs.iter().any(|tab| tab.job_owner() == plan.owner()));
        self.review.device(
            context,
            language,
            valid_owner,
            self.device_busy(),
            administrator,
        )
    }

    pub(crate) fn submit_process(
        &mut self,
        tabs: &[DocumentTab],
        jobs: &mut JobManager,
    ) -> Result<&'static str, String> {
        let plan = self
            .review
            .process_write_plan
            .as_ref()
            .ok_or_else(|| "No controlled process write plan is open".to_owned())?;
        let owner = tabs
            .iter()
            .find(|tab| tab.session_id == plan.session_id)
            .map(DocumentTab::job_owner);
        plan.authorize(owner)?;
        if self.process_busy() {
            return Err("A controlled write is already running".to_owned());
        }
        audit_process_write_plan(plan).map_err(|error| {
            format!("Controlled write refused because the audit log is unavailable: {error}")
        })?;
        let owner = plan.owner();
        let pid = plan.pid;
        let ranges = plan.ranges.clone();
        let id = jobs
            .submit_with_policy(
                JobKind::Save,
                owner,
                execution::WRITE_CANCELLATION_POLICY,
                move |context| {
                    Ok(WriteJobResult::Process(execution::process(
                        pid,
                        ranges,
                        context.cancellation(),
                    )))
                },
            )
            .map_err(|error| format!("Controlled process write: {error}"))?;
        self.process_job = Some(id);
        self.review.process_write_plan = None;
        Ok("Controlled process write running…")
    }

    pub(crate) fn submit_device(
        &mut self,
        tabs: &[DocumentTab],
        jobs: &mut JobManager,
        administrator: bool,
    ) -> Result<&'static str, String> {
        let plan = self
            .review
            .device_write_plan
            .as_ref()
            .ok_or_else(|| "No controlled device write plan is open".to_owned())?;
        let owner = tabs
            .iter()
            .find(|tab| tab.session_id == plan.session_id)
            .map(DocumentTab::job_owner);
        plan.authorize(owner, administrator)?;
        if self.device_busy() {
            return Err("A controlled write is already running".to_owned());
        }
        audit_device_write_plan(plan).map_err(|error| {
            format!("Controlled device write refused because the audit log is unavailable: {error}")
        })?;
        let owner = plan.owner();
        let path = plan.path.clone();
        let ranges = plan.ranges.clone();
        let options = ControlledDeviceWriteOptions {
            lock_volume: plan.lock_volume,
            dismount_volume: plan.dismount_volume,
        };
        let id = jobs
            .submit_with_policy(
                JobKind::Save,
                owner,
                execution::WRITE_CANCELLATION_POLICY,
                move |context| {
                    Ok(WriteJobResult::Device(execution::device(
                        path,
                        ranges,
                        options,
                        context.cancellation(),
                    )))
                },
            )
            .map_err(|error| format!("Controlled device write: {error}"))?;
        self.device_job = Some(id);
        self.review.device_write_plan = None;
        Ok("Controlled device write running…")
    }

    pub(crate) fn handle_finished(
        &mut self,
        id: JobId,
        result: WriteJobResult,
        current_tab: Option<&mut DocumentTab>,
    ) -> Option<String> {
        match result {
            WriteJobResult::Process(outcome) if self.process_job == Some(id) => {
                self.process_job = None;
                Some(finish_process(outcome, current_tab))
            }
            WriteJobResult::Device(outcome) if self.device_job == Some(id) => {
                self.device_job = None;
                Some(finish_device(outcome, current_tab))
            }
            _ => None,
        }
    }

    pub(crate) fn handle_failed_or_cancelled(&mut self, id: JobId) {
        if self.process_job == Some(id) {
            self.process_job = None;
        }
        if self.device_job == Some(id) {
            self.device_job = None;
        }
    }
}

fn finish_process(outcome: ProcessWriteOutcome, tab: Option<&mut DocumentTab>) -> String {
    let audit_error = audit_process_write_outcome(&outcome).err();
    let completed_ranges = outcome.completed.len();
    let completed_bytes: usize = outcome
        .completed
        .iter()
        .map(|item| item.range.replacement.len())
        .sum();
    let had_current_tab = tab.is_some();
    if let Some(tab) = tab
        && let Some(source) = tab.process_source.clone()
    {
        if let Err(error) = source.refresh() {
            return format!("Process write completed, but LIVE refresh failed: {error}");
        }
        if outcome.failure.is_none() && !outcome.cancelled {
            tab.document = Document::new(source);
            tab.structure.document_reloaded();
            tab.pending_nibble = None;
        }
    }
    let status = if let Some((address, error)) = outcome.failure {
        format!(
            "Controlled write stopped at 0x{address:016X}: {error}; {completed_ranges} earlier range(s) / {completed_bytes} B verified. Remaining overlay retained"
        )
    } else if outcome.cancelled {
        format!(
            "Controlled write cancelled after {completed_ranges} range(s) / {completed_bytes} B. Remaining overlay retained"
        )
    } else if !had_current_tab {
        format!(
            "Controlled write verified {completed_ranges} range(s) / {completed_bytes} B, but the originating session changed"
        )
    } else {
        format!(
            "Controlled write verified {completed_ranges} range(s) / {completed_bytes} B in PID {}",
            outcome.pid
        )
    };
    if let Some(error) = audit_error {
        format!("{status}; AUDIT LOG ERROR: {error}")
    } else {
        status
    }
}

fn finish_device(outcome: DeviceWriteOutcome, tab: Option<&mut DocumentTab>) -> String {
    let audit_error = audit_device_write_outcome(&outcome).err();
    let completed_ranges = outcome.completed.len();
    let completed_bytes: usize = outcome
        .completed
        .iter()
        .map(|item| item.range.replacement.len())
        .sum();
    let had_current_tab = tab.is_some();
    if let Some(tab) = tab
        && let Some(source) = tab.raw_device_source.clone()
    {
        source.refresh();
        if outcome.failure.is_none() && !outcome.cancelled {
            tab.document = Document::new(source);
            tab.structure.document_reloaded();
            tab.pending_nibble = None;
        }
    }
    let status = if let Some((offset, error)) = outcome.failure {
        format!(
            "Controlled device write stopped at offset 0x{offset:016X}: {error}; {completed_ranges} earlier range(s) / {completed_bytes} B verified. Remaining overlay retained"
        )
    } else if outcome.cancelled {
        format!(
            "Controlled device write cancelled after {completed_ranges} range(s) / {completed_bytes} B. Remaining overlay retained"
        )
    } else if !had_current_tab {
        format!(
            "Controlled device write verified {completed_ranges} range(s), but the originating session changed"
        )
    } else {
        format!(
            "Controlled device write flushed and verified {completed_ranges} range(s) / {completed_bytes} B"
        )
    };
    if let Some(error) = audit_error {
        format!("{status}; AUDIT LOG ERROR: {error}")
    } else {
        status
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{JobOwner, SessionId};

    fn job_id(jobs: &mut JobManager) -> JobId {
        jobs.submit(
            JobKind::Other,
            JobOwner {
                session_id: SessionId::new(),
                revision: 0,
                source_generation: 0,
            },
            |_| Ok::<_, String>(()),
        )
        .unwrap()
    }

    #[test]
    fn preparation_rejects_incompatible_sessions_before_creating_a_plan() {
        let tab = DocumentTab::untitled(1);
        let mut coordinator = WriteBackCoordinator::default();
        assert!(
            coordinator
                .prepare_process(&tab)
                .unwrap_err()
                .contains("LIVE process")
        );
        assert!(
            coordinator
                .prepare_device(&tab, false)
                .unwrap_err()
                .contains("administrator")
        );
    }

    #[test]
    fn stale_write_results_cannot_clear_the_current_job() {
        let mut jobs = JobManager::default();
        let current = job_id(&mut jobs);
        let stale = job_id(&mut jobs);
        let mut coordinator = WriteBackCoordinator {
            process_job: Some(current),
            ..Default::default()
        };
        let cancelled = || {
            WriteJobResult::Process(ProcessWriteOutcome {
                pid: 42,
                completed: Vec::new(),
                failure: None,
                cancelled: true,
            })
        };

        assert!(
            coordinator
                .handle_finished(stale, cancelled(), None)
                .is_none()
        );
        assert_eq!(coordinator.process_job, Some(current));
        let status = coordinator
            .handle_finished(current, cancelled(), None)
            .unwrap();
        assert!(status.contains("cancelled"));
        assert_eq!(coordinator.process_job, None);
    }
}
