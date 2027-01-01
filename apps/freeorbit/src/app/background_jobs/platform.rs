use crate::app::{FreeOrBitApp, integrations};
use crate::document_tab::DocumentTab;
use crate::tools::write_back::coordinator::WriteJobResult;
use freeorbit_core::{Document, JobEvent, SnapshotSource};
use std::sync::Arc;

impl FreeOrBitApp {
    pub(super) fn handle_platform_event(&mut self, event: JobEvent, current_owner: Option<usize>) {
        match event {
            JobEvent::Finished { id, result, .. } => {
                let result = match result.downcast::<integrations::IntegrationJobResult>() {
                    Ok(result) => {
                        match self.integration_workbench.finish_job(id, *result) {
                            integrations::IntegrationEffect::Completed => {
                                self.error = None;
                            }
                            integrations::IntegrationEffect::Ignored => {}
                            integrations::IntegrationEffect::OpenPulled(path) => {
                                let open_result = self.open_path(&path, false);
                                self.integration_workbench
                                    .report_pull_open(&path, &open_result);
                                self.error = open_result.err();
                            }
                            integrations::IntegrationEffect::OpenDump {
                                bytes,
                                target,
                                address,
                            } => {
                                let length = bytes.len();
                                let mut tab = DocumentTab::untitled(1);
                                tab.document = Document::new(Arc::new(SnapshotSource::new(bytes)));
                                tab.name = format!(
                                    "Frida {target} · VA 0x{address:016X} · {length} B SNAPSHOT"
                                );
                                tab.address_base = Some(address);
                                self.sessions.push(tab);
                                self.error = None;
                            }
                        }
                        return;
                    }
                    Err(result) => result,
                };
                let Ok(result) = result.downcast::<WriteJobResult>() else {
                    self.error = Some("Background task returned an unknown result".to_owned());
                    return;
                };
                let current_tab = current_owner.map(|index| &mut self.sessions.tabs[index]);
                if let Some(status) =
                    self.source_tools
                        .write_back
                        .handle_finished(id, *result, current_tab)
                {
                    self.error = Some(status);
                }
            }
            JobEvent::Failed { id, error, .. } => {
                self.integration_workbench.fail_job(id, &error);
                self.source_tools.write_back.handle_failed_or_cancelled(id);
                self.error = Some(format!("Background task: {error}"));
            }
            JobEvent::Cancelled { id, .. } => {
                self.integration_workbench.cancel_job(id);
                self.source_tools.write_back.handle_failed_or_cancelled(id);
            }
            JobEvent::Progress { .. } => {}
        }
    }
}
