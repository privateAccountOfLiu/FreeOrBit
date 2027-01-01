use crate::app::FreeOrBitApp;
use crate::app::source_tool_state::SourceEffect;
use crate::document_tab::DocumentTab;
use freeorbit_core::{JobEvent, format_bytes};

impl FreeOrBitApp {
    pub(super) fn handle_byte_search_event(
        &mut self,
        event: JobEvent,
        current_owner: Option<usize>,
    ) {
        match self
            .analysis_tools
            .handle_byte_search_event(event, current_owner.is_some())
        {
            Ok(Some(result)) => {
                if let Some(index) = current_owner {
                    let count = result.offsets.len();
                    let tab = &mut self.sessions.tabs[index];
                    tab.set_search_results(result.offsets);
                    self.error = if result.truncated {
                        Some(format!("Showing first {count} search results"))
                    } else if count == 0 {
                        Some("No matches found".into())
                    } else {
                        None
                    };
                }
            }
            Ok(None) => {}
            Err(error) => self.error = Some(format!("Search: {error}")),
        }
    }

    pub(super) fn handle_source_event(&mut self, event: JobEvent, current_owner: Option<usize>) {
        match self
            .source_tools
            .handle_event(event, current_owner.is_some())
        {
            Ok(Some(SourceEffect::ProcessesUpdated)) => {
                self.error = None;
            }
            Ok(Some(SourceEffect::Attached(attached))) => {
                self.sessions
                    .push(DocumentTab::from_process(attached.source, attached.name));
                self.reveal_editor();
                let owner = self.current().job_owner();
                self.source_tools.bind_attached_modules(
                    owner.session_id,
                    owner.source_generation,
                    attached.modules,
                );
                self.error = Some("Attached read-only by default. Edits stay in an overlay; controlled write-back requires a separate review and typed confirmation.".into());
            }
            Ok(Some(SourceEffect::Snapshot(owner, captured))) => {
                self.sessions.push(DocumentTab::from_memory_snapshot(
                    captured.bytes,
                    captured.pid,
                    captured.start,
                    owner.session_id,
                ));
                self.reveal_editor();
                self.error = Some("Snapshot captured as an independent read-only session".into());
            }
            Ok(Some(SourceEffect::Device(source))) => {
                let geometry = source.geometry();
                let base = source.base_offset();
                self.sessions.push(DocumentTab::from_raw_device(source));
                self.reveal_editor();
                self.error = Some(format!(
                    "Opened read-only device slice · sector {} B · offset 0x{base:X} · device {}",
                    geometry.bytes_per_sector,
                    format_bytes(geometry.length)
                ));
            }
            Ok(None) => {}
            Err(error) => self.error = Some(format!("Source task: {error}")),
        }
    }
}
