use crate::{
    app::FreeOrBitApp,
    tools::{memory_map::MemoryMapView, source_jobs::MAX_MEMORY_SNAPSHOT},
};
use eframe::egui;
use freeorbit_core::ProcessMemorySource;
use freeorbit_windows::MemoryRegion;
use std::sync::Arc;

impl FreeOrBitApp {
    pub(in crate::app) fn open_process_picker(&mut self) {
        self.source_tools.process_picker.show_process_picker = true;
        self.refresh_processes();
    }

    fn refresh_processes(&mut self) {
        let owner = self.current().job_owner();
        match self
            .source_tools
            .jobs
            .refresh_processes(&mut self.jobs, owner)
        {
            Ok(()) => self.error = Some("Enumerating processes in background…".into()),
            Err(error) => self.error = Some(format!("Process list: {error}")),
        }
    }

    fn attach_selected_process(&mut self) {
        let request = match self.source_tools.process_picker.request() {
            Ok(request) => request,
            Err(error) => {
                self.error = Some(error.into());
                return;
            }
        };
        let owner = self.current().job_owner();
        match self
            .source_tools
            .jobs
            .attach(&mut self.jobs, owner, request)
        {
            Ok(()) => self.error = Some("Attaching read-only in background…".into()),
            Err(error) => self.error = Some(format!("Attach process: {error}")),
        }
    }

    pub(in crate::app) fn process_picker(&mut self, context: &egui::Context) {
        let was_open = self.source_tools.process_picker.show_process_picker;
        let actions = self.source_tools.process_picker.show(
            context,
            self.preferences.language,
            self.source_tools.jobs.listing(),
            self.source_tools.jobs.attaching(),
        );
        if actions.refresh {
            self.refresh_processes();
        }
        if actions.attach {
            self.attach_selected_process();
        }
        if was_open && !self.source_tools.process_picker.show_process_picker {
            self.source_tools.jobs.cancel_attach(&self.jobs);
        }
    }

    pub(in crate::app) fn memory_map_window(&mut self, context: &egui::Context) {
        if !self.source_tools.memory_map.show_memory_map {
            return;
        }
        let Some(source) = self.current().process_source.clone() else {
            self.source_tools.memory_map.show_memory_map = false;
            return;
        };
        let regions = source.memory_regions();
        let source_key = (
            self.current().session_id,
            self.current().document.source_generation(),
        );
        self.source_tools
            .memory_map
            .bind_source(source_key, || source.modules().unwrap_or_default());
        let actions = self.source_tools.memory_map.show(
            context,
            MemoryMapView {
                language: self.preferences.language,
                pid: source.pid(),
                base: source.base_address(),
                regions: &regions,
                snapshot_busy: self.source_tools.jobs.capturing(),
                max_snapshot_bytes: MAX_MEMORY_SNAPSHOT,
            },
        );
        if actions.refresh {
            match source.refresh() {
                Ok(()) => {
                    self.source_tools.memory_map.memory_map_modules =
                        source.modules().unwrap_or_default();
                    self.source_tools.memory_map.selected_memory_region = None;
                    self.error = Some("Memory map and modules refreshed".to_owned());
                }
                Err(error) => self.error = Some(format!("Memory map: {error}")),
            }
        }
        if let Some(region) = actions.capture {
            self.capture_memory_region(source.clone(), region);
        }
        if let Some(offset) = actions.navigate {
            let tab = self.current_mut();
            tab.move_cursor(offset.min(tab.document.len()), false);
            tab.view.first_row = offset / tab.view.bytes_per_row;
        }
    }

    fn capture_memory_region(&mut self, source: Arc<ProcessMemorySource>, region: MemoryRegion) {
        let owner = self.current().job_owner();
        let start = region.start;
        let end = region.end();
        match self
            .source_tools
            .jobs
            .capture(&mut self.jobs, owner, source, region)
        {
            Ok(()) => {
                self.error = Some(format!(
                    "Capturing region 0x{start:016X}–0x{end:016X} in background…"
                ))
            }
            Err(error) => self.error = Some(format!("Memory snapshot: {error}")),
        }
    }
}
