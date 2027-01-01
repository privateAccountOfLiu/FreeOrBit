use super::task::TaskSlot;
use freeorbit_core::{
    CancellationPolicy, DocumentSnapshot, JobEvent, JobKind, JobManager, JobOwner,
    scan_numeric_with_progress,
};
#[cfg(test)]
mod tests;
mod view;

use freeorbit_core::{
    ByteOrder, NumericBound, NumericMatch, NumericSearchOptions, NumericSearchResult, NumericType,
    SessionId, parse_numeric_bound,
};

const MAX_RESULTS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumericSearchScope {
    Whole,
    Selection,
    CursorToEnd,
}

#[derive(Debug, Clone)]
pub(crate) struct NumericSearchConfig {
    pub(crate) numeric_type: NumericType,
    pub(crate) byte_order: ByteOrder,
    pub(crate) minimum: Option<freeorbit_core::NumericBound>,
    pub(crate) maximum: Option<freeorbit_core::NumericBound>,
    pub(crate) scope: NumericSearchScope,
}

impl NumericSearchConfig {
    pub(crate) fn width(&self) -> u64 {
        self.numeric_type.width() as u64
    }
}

pub(crate) enum NumericSearchAction {
    RequestScan(NumericSearchConfig),
    Navigate { offset: u64, width: u64 },
    Error(String),
    Cancel,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumericSearchStatus {
    Idle,
    Scanning,
    Complete,
}

pub(crate) struct NumericSearchTool {
    show: bool,
    open: Option<SessionId>,
    numeric_type: NumericType,
    byte_order: ByteOrder,
    minimum: String,
    maximum: String,
    scope: NumericSearchScope,
    results: Vec<NumericMatch>,
    status: NumericSearchStatus,
    truncated: bool,
    cancelled: bool,
    task: TaskSlot<NumericSearchResult>,
    result_owner: Option<JobOwner>,
    result_column_widths: Vec<f32>,
}

impl Default for NumericSearchTool {
    fn default() -> Self {
        Self {
            show: false,
            open: None,
            numeric_type: NumericType::U32,
            byte_order: ByteOrder::Little,
            minimum: String::new(),
            maximum: String::new(),
            scope: NumericSearchScope::Whole,
            results: Vec::new(),
            status: NumericSearchStatus::Idle,
            truncated: false,
            cancelled: false,
            task: TaskSlot::default(),
            result_owner: None,
            result_column_widths: Vec::new(),
        }
    }
}

impl NumericSearchTool {
    pub(crate) fn open(&mut self, session_id: SessionId, jobs: &JobManager) {
        if self.open != Some(session_id) {
            self.task.retire(jobs);
            self.results.clear();
            self.result_owner = None;
            self.truncated = false;
            self.cancelled = false;
            self.status = NumericSearchStatus::Idle;
        }
        self.open = Some(session_id);
        self.show = true;
    }

    pub(crate) fn enable_ui_preview(&mut self, session_id: SessionId) {
        self.open = Some(session_id);
        self.show = true;
        self.results = (0_u64..256)
            .map(|index| {
                let value = index.saturating_mul(257);
                NumericMatch {
                    offset: index.saturating_mul(17),
                    bytes: (value as u32).to_le_bytes().to_vec(),
                    value: NumericBound::Unsigned(value),
                    display: value.to_string(),
                }
            })
            .collect();
        self.status = NumericSearchStatus::Complete;
    }

    pub(crate) fn session_removed(&mut self, session_id: SessionId, jobs: &JobManager) {
        if self.open == Some(session_id) {
            self.close(jobs);
        }
    }

    pub(crate) fn bound_session(&self) -> Option<SessionId> {
        self.show.then_some(self.open).flatten()
    }

    pub(crate) fn close(&mut self, jobs: &JobManager) {
        self.task.retire(jobs);
        self.show = false;
        self.open = None;
    }

    fn build_request(&self) -> NumericSearchAction {
        if self.minimum.trim().is_empty() && self.maximum.trim().is_empty() {
            return NumericSearchAction::Error(
                "Numeric search: enter a minimum, a maximum, or both".to_owned(),
            );
        }
        let minimum = if self.minimum.trim().is_empty() {
            None
        } else {
            match parse_numeric_bound(&self.minimum, self.numeric_type) {
                Ok(value) => Some(value),
                Err(error) => {
                    return NumericSearchAction::Error(format!("Numeric search minimum: {error}"));
                }
            }
        };
        let maximum = if self.maximum.trim().is_empty() {
            None
        } else {
            match parse_numeric_bound(&self.maximum, self.numeric_type) {
                Ok(value) => Some(value),
                Err(error) => {
                    return NumericSearchAction::Error(format!("Numeric search maximum: {error}"));
                }
            }
        };
        NumericSearchAction::RequestScan(NumericSearchConfig {
            numeric_type: self.numeric_type,
            byte_order: self.byte_order,
            minimum,
            maximum,
            scope: self.scope,
        })
    }

    pub(crate) fn start_scan(
        &mut self,
        jobs: &mut JobManager,
        snapshot: DocumentSnapshot,
        owner: JobOwner,
        selection: Option<(u64, u64)>,
        cursor: u64,
        config: NumericSearchConfig,
    ) -> Result<(), String> {
        if self.open != Some(owner.session_id) {
            return Err("Numeric search session is not open".into());
        }
        use freeorbit_core::ByteView;
        let length = snapshot.len();
        let range = match config.scope {
            NumericSearchScope::Whole => 0..length,
            NumericSearchScope::Selection => {
                let (start, end) = selection.ok_or("Numeric search: select a byte range first")?;
                start..end
            }
            NumericSearchScope::CursorToEnd => cursor.min(length)..length,
        };
        if range.start > range.end || range.end > length || range.end - range.start < config.width()
        {
            return Err("Numeric search: invalid or too short scan range".into());
        }
        self.task.submit(
            jobs,
            JobKind::Search,
            owner,
            CancellationPolicy::PreserveSuccessfulResult,
            move |context| {
                scan_numeric_with_progress(
                    &snapshot,
                    config.numeric_type,
                    config.byte_order,
                    &NumericSearchOptions {
                        range,
                        minimum: config.minimum,
                        maximum: config.maximum,
                        max_results: Some(MAX_RESULTS),
                    },
                    Some(context.cancellation()),
                    |done, total| context.progress(done, Some(total), None),
                )
                .map_err(|error| error.to_string())
            },
        )?;
        self.status = NumericSearchStatus::Scanning;
        Ok(())
    }

    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.task.accepts(event)
    }

    pub(crate) fn handle_event(&mut self, event: JobEvent, current: bool) -> Result<(), String> {
        let outcome = self.task.receive(event, current);
        if !self.task.running() {
            self.status = if self.result_owner.is_some() {
                NumericSearchStatus::Complete
            } else {
                NumericSearchStatus::Idle
            };
        }
        if let Some((owner, result)) = outcome? {
            self.results = result.matches;
            self.truncated = result.truncated;
            self.cancelled = result.cancelled;
            self.result_owner = Some(owner);
            self.status = NumericSearchStatus::Complete;
        }
        Ok(())
    }

    pub(crate) fn cancel(&self, jobs: &JobManager) {
        self.task.request_cancel(jobs);
    }

    pub(crate) fn navigation_is_current(&self, owner: JobOwner) -> bool {
        self.result_owner == Some(owner)
    }
}
