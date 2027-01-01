//! Executing a confirmed plan preserves partial results for reconciliation/audit.
use super::model::*;
use freeorbit_windows::{
    ControlledDeviceWriteOptions, controlled_device_write_if_unchanged,
    controlled_write_if_unchanged,
};
use std::sync::atomic::{AtomicBool, Ordering};
pub(crate) const WRITE_CANCELLATION_POLICY: freeorbit_core::CancellationPolicy =
    freeorbit_core::CancellationPolicy::PreserveSuccessfulResult;

pub(crate) fn process(
    pid: u32,
    ranges: Vec<ProcessWriteRange>,
    cancellation: &AtomicBool,
) -> ProcessWriteOutcome {
    process_with(pid, ranges, cancellation, |range| {
        controlled_write_if_unchanged(pid, range.address, &range.expected, &range.replacement)
            .map(|report| report.executable)
            .map_err(|error| error.to_string())
    })
}
fn process_with(
    pid: u32,
    ranges: Vec<ProcessWriteRange>,
    cancellation: &AtomicBool,
    mut write: impl FnMut(&ProcessWriteRange) -> Result<bool, String>,
) -> ProcessWriteOutcome {
    let mut outcome = ProcessWriteOutcome {
        pid,
        completed: Vec::new(),
        failure: None,
        cancelled: false,
    };
    for range in ranges {
        if cancellation.load(Ordering::Relaxed) {
            outcome.cancelled = true;
            break;
        }
        match write(&range) {
            Ok(executable) => outcome
                .completed
                .push(CompletedProcessWrite { range, executable }),
            Err(error) => {
                outcome.failure = Some((range.address, error));
                break;
            }
        }
    }
    outcome
}
pub(crate) fn device(
    path: String,
    ranges: Vec<DeviceWriteRange>,
    options: ControlledDeviceWriteOptions,
    cancellation: &AtomicBool,
) -> DeviceWriteOutcome {
    let target = path.clone();
    device_with(path, ranges, cancellation, |range| {
        controlled_device_write_if_unchanged(
            &target,
            range.offset,
            &range.expected,
            &range.replacement,
            options,
        )
        .map(|report| (report.volume_locked, report.volume_dismounted))
        .map_err(|error| error.to_string())
    })
}
fn device_with(
    path: String,
    ranges: Vec<DeviceWriteRange>,
    cancellation: &AtomicBool,
    mut write: impl FnMut(&DeviceWriteRange) -> Result<(bool, bool), String>,
) -> DeviceWriteOutcome {
    let mut outcome = DeviceWriteOutcome {
        path,
        completed: Vec::new(),
        failure: None,
        cancelled: false,
    };
    for range in ranges {
        if cancellation.load(Ordering::Relaxed) {
            outcome.cancelled = true;
            break;
        }
        match write(&range) {
            Ok((volume_locked, volume_dismounted)) => {
                outcome.completed.push(CompletedDeviceWrite {
                    range,
                    volume_locked,
                    volume_dismounted,
                })
            }
            Err(error) => {
                outcome.failure = Some((range.offset, error));
                break;
            }
        }
    }
    outcome
}

#[cfg(test)]
mod tests;
