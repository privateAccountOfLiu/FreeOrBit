use super::hex_preview;
use super::model::*;
use std::{fs::OpenOptions, io::Write, path::PathBuf};
pub(crate) fn audit_process_write_outcome(outcome: &ProcessWriteOutcome) -> Result<(), String> {
    let path = process_write_audit_path()?;
    let timestamp = unix_audit_timestamp()?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    write_process_write_outcome(&mut file, outcome, &timestamp)
}

fn write_process_write_outcome(
    file: &mut impl Write,
    outcome: &ProcessWriteOutcome,
    timestamp: &str,
) -> Result<(), String> {
    for completed in &outcome.completed {
        writeln!(
            file,
            "{timestamp} status=verified pid={} module={:?} address=0x{:016X} bytes={} executable={} old={} new={}",
            outcome.pid,
            completed.range.module,
            completed.range.address,
            completed.range.replacement.len(),
            completed.executable,
            hex_preview(&completed.range.expected, 32),
            hex_preview(&completed.range.replacement, 32),
        )
        .map_err(|error| error.to_string())?;
    }
    if let Some((address, error)) = &outcome.failure {
        writeln!(
            file,
            "{timestamp} status=rejected pid={} address=0x{:016X} error={:?}",
            outcome.pid, address, error,
        )
        .map_err(|error| error.to_string())?;
    }
    if outcome.cancelled {
        writeln!(
            file,
            "{timestamp} status=cancelled pid={} completed_ranges={}",
            outcome.pid,
            outcome.completed.len(),
        )
        .map_err(|error| error.to_string())?;
    }
    file.flush().map_err(|error| error.to_string())
}

pub(crate) fn audit_process_write_plan(plan: &ProcessWritePlan) -> Result<(), String> {
    let path = process_write_audit_path()?;
    let timestamp = unix_audit_timestamp()?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    write_process_write_plan(&mut file, plan, &timestamp)
}

fn write_process_write_plan(
    file: &mut impl Write,
    plan: &ProcessWritePlan,
    timestamp: &str,
) -> Result<(), String> {
    for range in &plan.ranges {
        writeln!(
            file,
            "{timestamp} status=confirmed pid={} module={:?} address=0x{:016X} bytes={} revision={} old={} new={}",
            plan.pid,
            range.module,
            range.address,
            range.replacement.len(),
            plan.revision,
            hex_preview(&range.expected, 32),
            hex_preview(&range.replacement, 32),
        )
        .map_err(|error| error.to_string())?;
    }
    file.flush().map_err(|error| error.to_string())
}

fn process_write_audit_path() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or("LOCALAPPDATA is unavailable")?;
    let directory = local.join("FreeOrBit").join("logs");
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    Ok(directory.join("process-write-audit.log"))
}

pub(crate) fn audit_device_write_plan(plan: &DeviceWritePlan) -> Result<(), String> {
    let path = device_write_audit_path()?;
    let timestamp = unix_audit_timestamp()?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    write_device_write_plan(&mut file, plan, &timestamp)
}

fn write_device_write_plan(
    file: &mut impl Write,
    plan: &DeviceWritePlan,
    timestamp: &str,
) -> Result<(), String> {
    for range in &plan.ranges {
        writeln!(
            file,
            "{timestamp} status=confirmed path={:?} offset=0x{:016X} lba={} bytes={} sector={} lock={} dismount={} revision={} old={} new={}",
            plan.path,
            range.offset,
            range.offset / u64::from(plan.sector_size),
            range.replacement.len(),
            plan.sector_size,
            plan.lock_volume,
            plan.dismount_volume,
            plan.revision,
            hex_preview(&range.expected, 32),
            hex_preview(&range.replacement, 32),
        )
        .map_err(|error| error.to_string())?;
    }
    file.flush().map_err(|error| error.to_string())
}

pub(crate) fn audit_device_write_outcome(outcome: &DeviceWriteOutcome) -> Result<(), String> {
    let path = device_write_audit_path()?;
    let timestamp = unix_audit_timestamp()?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    write_device_write_outcome(&mut file, outcome, &timestamp)
}

fn write_device_write_outcome(
    file: &mut impl Write,
    outcome: &DeviceWriteOutcome,
    timestamp: &str,
) -> Result<(), String> {
    for completed in &outcome.completed {
        writeln!(
            file,
            "{timestamp} status=verified path={:?} offset=0x{:016X} bytes={} locked={} dismounted={} old={} new={}",
            outcome.path,
            completed.range.offset,
            completed.range.replacement.len(),
            completed.volume_locked,
            completed.volume_dismounted,
            hex_preview(&completed.range.expected, 32),
            hex_preview(&completed.range.replacement, 32),
        )
        .map_err(|error| error.to_string())?;
    }
    if let Some((offset, error)) = &outcome.failure {
        writeln!(
            file,
            "{timestamp} status=rejected path={:?} offset=0x{:016X} error={:?}",
            outcome.path, offset, error,
        )
        .map_err(|error| error.to_string())?;
    }
    if outcome.cancelled {
        writeln!(
            file,
            "{timestamp} status=cancelled path={:?} completed_ranges={}",
            outcome.path,
            outcome.completed.len(),
        )
        .map_err(|error| error.to_string())?;
    }
    file.flush().map_err(|error| error.to_string())
}

fn device_write_audit_path() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or("LOCALAPPDATA is unavailable")?;
    let directory = local.join("FreeOrBit").join("logs");
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    Ok(directory.join("device-write-audit.log"))
}

pub(crate) fn unix_audit_timestamp() -> Result<String, String> {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?;
    Ok(format!(
        "{}.{}",
        timestamp.as_secs(),
        timestamp.subsec_millis()
    ))
}

#[cfg(test)]
mod tests;
