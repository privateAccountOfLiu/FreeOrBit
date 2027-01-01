use crate::app::FreeOrBitApp;
use crate::app::{analysis_tool_state::AnalysisToolState, source_tool_state::SourceToolState};
use crate::document_tab::DocumentTab;
use eframe::egui;
use freeorbit_core::{JobEvent, JobOwner};

mod analysis;
mod platform;
mod source;

fn resolve_owner(tabs: &[DocumentTab], owner: JobOwner) -> Option<usize> {
    tabs.iter()
        .position(|tab| tab.session_id == owner.session_id)
        .filter(|index| tabs[*index].job_owner() == owner)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum JobRoute {
    ByteSearch,
    Source,
    Hash,
    NumericSearch,
    Disassembly,
    Compare,
    Orf,
    Script,
    TemplateWorkspace,
    StructurePages,
    StaticAnalysis,
    Platform,
}

fn route_job_event(
    analysis: &AnalysisToolState,
    source: &SourceToolState,
    event: &JobEvent,
) -> JobRoute {
    if source.accepts(event) {
        JobRoute::Source
    } else {
        analysis.route_job(event).unwrap_or(JobRoute::Platform)
    }
}

impl FreeOrBitApp {
    pub(super) fn poll_jobs(&mut self, context: &egui::Context) {
        let events = self.jobs.poll();
        if self.jobs.active_count() > 0 {
            context.request_repaint();
        }
        for event in events {
            let owner = event.owner();
            let current_owner = resolve_owner(&self.sessions.tabs, owner);
            match route_job_event(&self.analysis_tools, &self.source_tools, &event) {
                JobRoute::ByteSearch => self.handle_byte_search_event(event, current_owner),
                JobRoute::Source => self.handle_source_event(event, current_owner),
                route @ (JobRoute::Hash
                | JobRoute::NumericSearch
                | JobRoute::Disassembly
                | JobRoute::Compare
                | JobRoute::Orf
                | JobRoute::Script
                | JobRoute::TemplateWorkspace
                | JobRoute::StructurePages
                | JobRoute::StaticAnalysis) => {
                    self.handle_analysis_event(route, event, current_owner, owner);
                }
                JobRoute::Platform => self.handle_platform_event(event, current_owner),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_resolution_follows_session_identity_and_rejects_new_revisions() {
        let first = DocumentTab::untitled(1);
        let owner = first.job_owner();
        let mut second = DocumentTab::untitled(2);
        let mut tabs = vec![second, first];
        assert_eq!(resolve_owner(&tabs, owner), Some(1));

        tabs.swap(0, 1);
        assert_eq!(resolve_owner(&tabs, owner), Some(0));
        second = tabs.remove(0);
        second.document.insert(0, &[1]).unwrap();
        tabs.push(second);
        assert_eq!(resolve_owner(&tabs, owner), None);
    }
}
