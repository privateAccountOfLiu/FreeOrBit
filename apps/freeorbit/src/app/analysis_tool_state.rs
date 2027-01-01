use super::background_jobs::JobRoute;
use crate::tools::{
    bookmarks::BookmarksTool, byte_operations::ByteOperations, byte_search::ByteSearch,
    compare::CompareTool, conversion::ConversionTool, disassembly::DisassemblyTool, hash::HashTool,
    inspector::Inspector, numeric_search::NumericSearchTool, orf::OrfTool, script::ScriptTool,
    static_analysis::StaticAnalysisTool, structure_pages::StructurePages,
    template_workspace::TemplateWorkspace,
};
use crate::ui::panels::search_results::SearchResultsPanel;
use freeorbit_core::{JobEvent, SearchResult};

/// Analysis and editing tools bound to the current document/view context.
#[derive(Default)]
pub(in crate::app) struct AnalysisToolState {
    pub(in crate::app) source_kind: super::tool_commands::SourceKindCache,
    pub(in crate::app) byte_search: ByteSearch,
    pub(in crate::app) hash: HashTool,
    pub(in crate::app) bookmarks: BookmarksTool,
    pub(in crate::app) byte_operations: ByteOperations,
    pub(in crate::app) compare: CompareTool,
    pub(in crate::app) disassembly: DisassemblyTool,
    pub(in crate::app) orf: OrfTool,
    pub(in crate::app) numeric_search: NumericSearchTool,
    pub(in crate::app) conversion: ConversionTool,
    pub(in crate::app) static_analysis: StaticAnalysisTool,
    pub(in crate::app) inspector: Inspector,
    pub(in crate::app) search_results_panel: SearchResultsPanel,
    pub(in crate::app) script: ScriptTool,
    pub(in crate::app) template_workspace: TemplateWorkspace,
    pub(in crate::app) structure_pages: StructurePages,
}

impl AnalysisToolState {
    pub(in crate::app) fn route_job(&self, event: &JobEvent) -> Option<JobRoute> {
        if self.byte_search.accepts(event) {
            Some(JobRoute::ByteSearch)
        } else if self.hash.accepts(event) {
            Some(JobRoute::Hash)
        } else if self.numeric_search.accepts(event) {
            Some(JobRoute::NumericSearch)
        } else if self.disassembly.accepts(event) {
            Some(JobRoute::Disassembly)
        } else if self.compare.accepts(event) {
            Some(JobRoute::Compare)
        } else if self.orf.accepts(event) {
            Some(JobRoute::Orf)
        } else if self.script.accepts(event) {
            Some(JobRoute::Script)
        } else if self.template_workspace.accepts(event) {
            Some(JobRoute::TemplateWorkspace)
        } else if self.structure_pages.accepts(event) {
            Some(JobRoute::StructurePages)
        } else if self.static_analysis.accepts(event) {
            Some(JobRoute::StaticAnalysis)
        } else {
            None
        }
    }

    pub(in crate::app) fn handle_byte_search_event(
        &mut self,
        event: JobEvent,
        current_owner: bool,
    ) -> Result<Option<SearchResult>, String> {
        self.byte_search
            .handle_event(event, current_owner)
            .map(|result| result.map(|(_, search)| search))
    }
}
