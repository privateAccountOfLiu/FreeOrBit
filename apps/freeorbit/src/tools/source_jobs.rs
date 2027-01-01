//! Read-only source acquisition. Never acquires write capabilities.
use super::{
    source_requests::{DeviceSliceRequest, ProcessAttachRequest},
    task::TaskSlot,
};
use freeorbit_core::{
    CancellationPolicy, JobEvent, JobKind, JobManager, JobOwner, ProcessMemorySource,
    RawDeviceSource,
};
use freeorbit_windows::{MemoryRegion, ModuleInfo, ProcessInfo, list_processes};
use std::sync::Arc;

pub(crate) const MAX_MEMORY_SNAPSHOT: u64 = 256 * 1024 * 1024;

pub(crate) struct AttachedProcess {
    pub(crate) source: Arc<ProcessMemorySource>,
    pub(crate) name: String,
    pub(crate) modules: Vec<ModuleInfo>,
}
pub(crate) struct CapturedMemory {
    pub(crate) bytes: Vec<u8>,
    pub(crate) pid: u32,
    pub(crate) start: u64,
}
pub(crate) enum SourceEvent {
    Processes(Vec<ProcessInfo>),
    Attached(AttachedProcess),
    Device(Arc<RawDeviceSource>),
    Snapshot(JobOwner, CapturedMemory),
}
#[derive(Default)]
pub(crate) struct SourceJobs {
    processes: TaskSlot<Vec<ProcessInfo>>,
    attach: TaskSlot<AttachedProcess>,
    device: TaskSlot<Arc<RawDeviceSource>>,
    snapshot: TaskSlot<CapturedMemory>,
}
impl SourceJobs {
    pub(crate) fn listing(&self) -> bool {
        self.processes.running()
    }
    pub(crate) fn attaching(&self) -> bool {
        self.attach.running()
    }
    pub(crate) fn opening_device(&self) -> bool {
        self.device.running()
    }
    pub(crate) fn capturing(&self) -> bool {
        self.snapshot.running()
    }
    pub(crate) fn cancel_attach(&mut self, jobs: &JobManager) {
        self.attach.retire(jobs);
    }
    pub(crate) fn cancel_device(&mut self, jobs: &JobManager) {
        self.device.retire(jobs);
    }

    pub(crate) fn refresh_processes(
        &mut self,
        jobs: &mut JobManager,
        owner: JobOwner,
    ) -> Result<(), String> {
        self.processes.submit(
            jobs,
            JobKind::Other,
            owner,
            CancellationPolicy::DiscardResult,
            |_| list_processes().map_err(|e| e.to_string()),
        )
    }
    pub(crate) fn attach(
        &mut self,
        jobs: &mut JobManager,
        owner: JobOwner,
        request: ProcessAttachRequest,
    ) -> Result<(), String> {
        self.attach.submit(
            jobs,
            JobKind::Other,
            owner,
            CancellationPolicy::DiscardResult,
            move |context| {
                if context.is_cancelled() {
                    return Err("Attach cancelled".into());
                }
                let source = Arc::new(ProcessMemorySource::open(request.pid, request.base)?);
                if context.is_cancelled() {
                    return Err("Attach cancelled".into());
                }
                let modules = source.modules().unwrap_or_default();
                Ok(AttachedProcess {
                    source,
                    modules,
                    name: format!("{} [{}] LIVE", request.name, request.pid),
                })
            },
        )
    }
    pub(crate) fn open_device(
        &mut self,
        jobs: &mut JobManager,
        owner: JobOwner,
        request: DeviceSliceRequest,
    ) -> Result<(), String> {
        request.validate()?;
        self.device.submit(
            jobs,
            JobKind::Other,
            owner,
            CancellationPolicy::DiscardResult,
            move |context| {
                if context.is_cancelled() {
                    return Err("Device open cancelled".into());
                }
                RawDeviceSource::open(&request.path, request.offset, request.length).map(Arc::new)
            },
        )
    }
    pub(crate) fn capture(
        &mut self,
        jobs: &mut JobManager,
        owner: JobOwner,
        source: Arc<ProcessMemorySource>,
        region: MemoryRegion,
    ) -> Result<(), String> {
        validate_capture_region(&region)?;
        self.snapshot.submit(
            jobs,
            JobKind::Save,
            owner,
            CancellationPolicy::DiscardResult,
            move |context| {
                source
                    .capture_region(region.start, region.size, Some(context.cancellation()))
                    .map(|bytes| CapturedMemory {
                        bytes,
                        pid: source.pid(),
                        start: region.start,
                    })
                    .map_err(|e| e.to_string())
            },
        )
    }
    pub(crate) fn accepts(&self, event: &JobEvent) -> bool {
        self.processes.accepts(event)
            || self.attach.accepts(event)
            || self.device.accepts(event)
            || self.snapshot.accepts(event)
    }
    pub(crate) fn handle_event(
        &mut self,
        event: JobEvent,
        current: bool,
    ) -> Result<Option<SourceEvent>, String> {
        // Acquisition creates independent sessions. Only snapshots depend on an
        // existing LIVE document; editing/closing an unrelated tab must not lose an open.
        if self.processes.accepts(&event) {
            self.processes
                .receive(event, true)
                .map(|result| result.map(|(_, value)| SourceEvent::Processes(value)))
        } else if self.attach.accepts(&event) {
            self.attach
                .receive(event, true)
                .map(|result| result.map(|(_, value)| SourceEvent::Attached(value)))
        } else if self.device.accepts(&event) {
            self.device
                .receive(event, true)
                .map(|result| result.map(|(_, value)| SourceEvent::Device(value)))
        } else {
            self.snapshot
                .receive(event, current)
                .map(|result| result.map(|(owner, value)| SourceEvent::Snapshot(owner, value)))
        }
    }
}
fn validate_capture_region(region: &MemoryRegion) -> Result<(), String> {
    if !region.readable() || region.size == 0 || region.size > MAX_MEMORY_SNAPSHOT {
        return Err("Select a readable region up to 256 MiB".into());
    }
    region
        .start
        .checked_add(region.size)
        .ok_or("Memory region address range overflows")?;
    Ok(())
}

#[cfg(test)]
mod tests;
