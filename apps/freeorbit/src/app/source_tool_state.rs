use crate::tools::{
    memory_map::MemoryMap,
    process_picker::ProcessPicker,
    raw_device::RawDeviceDialog,
    source_jobs::{AttachedProcess, CapturedMemory, SourceEvent, SourceJobs},
    write_back::coordinator::WriteBackCoordinator,
};
use freeorbit_core::{JobEvent, JobOwner, RawDeviceSource, SessionId};
use freeorbit_windows::ModuleInfo;
use std::sync::Arc;

pub(in crate::app) enum SourceEffect {
    ProcessesUpdated,
    Attached(AttachedProcess),
    Snapshot(JobOwner, CapturedMemory),
    Device(Arc<RawDeviceSource>),
}

/// Source-specific UI state and bounded job submission, separate from the
/// document sessions that receive completed sources.
#[derive(Default)]
pub(in crate::app) struct SourceToolState {
    pub(in crate::app) write_back: WriteBackCoordinator,
    pub(in crate::app) jobs: SourceJobs,
    pub(in crate::app) process_picker: ProcessPicker,
    pub(in crate::app) memory_map: MemoryMap,
    pub(in crate::app) raw_device_dialog: RawDeviceDialog,
}

impl SourceToolState {
    pub(in crate::app) fn accepts(&self, event: &JobEvent) -> bool {
        self.jobs.accepts(event)
    }

    pub(in crate::app) fn handle_event(
        &mut self,
        event: JobEvent,
        current_owner: bool,
    ) -> Result<Option<SourceEffect>, String> {
        Ok(self
            .jobs
            .handle_event(event, current_owner)?
            .map(|event| self.apply_event(event)))
    }

    fn apply_event(&mut self, event: SourceEvent) -> SourceEffect {
        match event {
            SourceEvent::Processes(processes) => {
                self.process_picker.processes = processes;
                self.process_picker.selected_process = None;
                SourceEffect::ProcessesUpdated
            }
            SourceEvent::Attached(attached) => {
                self.process_picker.show_process_picker = false;
                self.memory_map.show_memory_map = true;
                SourceEffect::Attached(attached)
            }
            SourceEvent::Snapshot(owner, captured) => {
                self.memory_map.show_memory_map = false;
                SourceEffect::Snapshot(owner, captured)
            }
            SourceEvent::Device(source) => {
                self.raw_device_dialog.show_raw_device_dialog = false;
                SourceEffect::Device(source)
            }
        }
    }

    pub(in crate::app) fn bind_attached_modules(
        &mut self,
        session_id: SessionId,
        source_generation: u64,
        modules: Vec<ModuleInfo>,
    ) {
        self.memory_map
            .bind_source((session_id, source_generation), || modules);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_refresh_clears_stale_selection_without_creating_a_session() {
        let mut state = SourceToolState::default();
        state.process_picker.selected_process = Some(7);
        assert!(matches!(
            state.apply_event(SourceEvent::Processes(Vec::new())),
            SourceEffect::ProcessesUpdated
        ));
        assert_eq!(state.process_picker.selected_process, None);
        assert!(state.process_picker.processes.is_empty());
    }

    #[test]
    fn completed_snapshot_closes_map_and_retains_original_owner() {
        let mut state = SourceToolState::default();
        state.memory_map.show_memory_map = true;
        let owner = JobOwner {
            session_id: SessionId::new(),
            revision: 3,
            source_generation: 5,
        };
        let captured = CapturedMemory {
            bytes: vec![0x42],
            pid: 7,
            start: 0x1000,
        };
        let effect = state.apply_event(SourceEvent::Snapshot(owner, captured));
        assert!(!state.memory_map.show_memory_map);
        let SourceEffect::Snapshot(actual, captured) = effect else {
            panic!("expected snapshot effect");
        };
        assert_eq!(actual, owner);
        assert_eq!(captured.bytes, [0x42]);
    }
}
