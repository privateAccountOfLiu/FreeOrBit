use freeorbit_core::{JobOwner, SessionId};
pub(crate) const MAX_PROCESS_WRITE_BYTES: u64 = 1024 * 1024;
pub(crate) const MAX_PROCESS_WRITE_RANGES: usize = 64;
pub(crate) const MAX_DEVICE_WRITE_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const MAX_DEVICE_WRITE_RANGES: usize = 64;
#[derive(Debug, Clone)]
pub(crate) struct ProcessWriteRange {
    pub(crate) address: u64,
    pub(crate) module: String,
    pub(crate) expected: Vec<u8>,
    pub(crate) replacement: Vec<u8>,
}

#[derive(Debug, Clone)]
pub(crate) struct ProcessWritePlan {
    pub(crate) session_id: SessionId,
    pub(crate) revision: u64,
    pub(crate) source_generation: u64,
    pub(crate) pid: u32,
    pub(crate) ranges: Vec<ProcessWriteRange>,
    pub(crate) acknowledged: bool,
    pub(crate) confirmation: String,
}

#[derive(Debug)]
pub(crate) struct CompletedProcessWrite {
    pub(crate) range: ProcessWriteRange,
    pub(crate) executable: bool,
}

#[derive(Debug)]
pub(crate) struct ProcessWriteOutcome {
    pub(crate) pid: u32,
    pub(crate) completed: Vec<CompletedProcessWrite>,
    pub(crate) failure: Option<(u64, String)>,
    pub(crate) cancelled: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct DeviceWriteRange {
    pub(crate) offset: u64,
    pub(crate) expected: Vec<u8>,
    pub(crate) replacement: Vec<u8>,
}

#[derive(Debug, Clone)]
pub(crate) struct DeviceWritePlan {
    pub(crate) session_id: SessionId,
    pub(crate) revision: u64,
    pub(crate) source_generation: u64,
    pub(crate) path: String,
    pub(crate) sector_size: u32,
    pub(crate) ranges: Vec<DeviceWriteRange>,
    pub(crate) lock_volume: bool,
    pub(crate) dismount_volume: bool,
    pub(crate) acknowledged: bool,
    pub(crate) confirmation: String,
}

#[derive(Debug)]
pub(crate) struct CompletedDeviceWrite {
    pub(crate) range: DeviceWriteRange,
    pub(crate) volume_locked: bool,
    pub(crate) volume_dismounted: bool,
}

#[derive(Debug)]
pub(crate) struct DeviceWriteOutcome {
    pub(crate) path: String,
    pub(crate) completed: Vec<CompletedDeviceWrite>,
    pub(crate) failure: Option<(u64, String)>,
    pub(crate) cancelled: bool,
}

impl ProcessWritePlan {
    pub(crate) fn owner(&self) -> JobOwner {
        JobOwner {
            session_id: self.session_id,
            revision: self.revision,
            source_generation: self.source_generation,
        }
    }
    pub(crate) fn authorize(&self, owner: Option<JobOwner>) -> Result<(), String> {
        if owner != Some(self.owner()) {
            return Err("The originating process session changed; create a new write plan".into());
        }
        if !self.acknowledged || self.confirmation != format!("WRITE {}", self.pid) {
            return Err("Process write requires acknowledgement and exact PID confirmation".into());
        }
        validate_ranges(
            self.ranges.iter().map(|range| {
                (
                    range.address,
                    range.expected.as_slice(),
                    range.replacement.as_slice(),
                )
            }),
            MAX_PROCESS_WRITE_RANGES,
            MAX_PROCESS_WRITE_BYTES,
        )
    }
}

impl DeviceWritePlan {
    pub(crate) fn owner(&self) -> JobOwner {
        JobOwner {
            session_id: self.session_id,
            revision: self.revision,
            source_generation: self.source_generation,
        }
    }
    pub(crate) fn authorize(
        &self,
        owner: Option<JobOwner>,
        administrator: bool,
    ) -> Result<(), String> {
        if !administrator {
            return Err("Controlled disk write requires an explicit administrator restart".into());
        }
        if owner != Some(self.owner()) {
            return Err("The originating device session changed; create a new write plan".into());
        }
        if !self.acknowledged || self.confirmation != "WRITE DISK" {
            return Err(
                "Device write requires acknowledgement and exact WRITE DISK confirmation".into(),
            );
        }
        if self.path.trim().is_empty() || self.sector_size == 0 {
            return Err("Invalid device identity or sector size".into());
        }
        if self.dismount_volume && !self.lock_volume {
            return Err("Dismount requires volume locking".into());
        }
        let sector = u64::from(self.sector_size);
        if self.ranges.iter().any(|range| {
            !range.offset.is_multiple_of(sector)
                || !(range.replacement.len() as u64).is_multiple_of(sector)
        }) {
            return Err("Device write ranges must be sector aligned".into());
        }
        validate_ranges(
            self.ranges.iter().map(|range| {
                (
                    range.offset,
                    range.expected.as_slice(),
                    range.replacement.as_slice(),
                )
            }),
            MAX_DEVICE_WRITE_RANGES,
            MAX_DEVICE_WRITE_BYTES,
        )
    }
}

fn validate_ranges<'a>(
    ranges: impl Iterator<Item = (u64, &'a [u8], &'a [u8])>,
    max_ranges: usize,
    max_bytes: u64,
) -> Result<(), String> {
    let mut count = 0;
    let mut total = 0_u64;
    let mut previous_end = None;
    for (start, expected, replacement) in ranges {
        if replacement.is_empty() || replacement.len() != expected.len() {
            return Err(
                "Write ranges require equal, nonempty expected and replacement bytes".into(),
            );
        }
        let end = start
            .checked_add(replacement.len() as u64)
            .ok_or("Write range address overflow")?;
        if previous_end.is_some_and(|end| start < end) {
            return Err("Write ranges must be ordered and non-overlapping".into());
        }
        previous_end = Some(end);
        count += 1;
        total = total
            .checked_add(replacement.len() as u64)
            .ok_or("Write size overflow")?;
        if count > max_ranges || total > max_bytes {
            return Err("Write plan exceeds allowed range or byte limits".into());
        }
    }
    if count == 0 {
        return Err("Write plan has no ranges".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests;
