use super::JobRoute;
use crate::app::FreeOrBitApp;
use crate::tools::{compare::CompareEvent, static_analysis::StaticAnalysisEvent};
use crate::ui::i18n::{Language, localized};
use freeorbit_core::{JobEvent, JobOwner};

impl FreeOrBitApp {
    pub(super) fn handle_analysis_event(
        &mut self,
        route: JobRoute,
        event: JobEvent,
        current_owner: Option<usize>,
        owner: JobOwner,
    ) {
        match route {
            JobRoute::TemplateWorkspace => self.handle_template_workspace_event(event),
            JobRoute::StructurePages => {
                if let Some(completion) = self
                    .analysis_tools
                    .structure_pages
                    .handle_event(event, current_owner.is_some())
                    && let Some(tab) = self
                        .sessions
                        .tabs
                        .iter_mut()
                        .find(|tab| tab.session_id == completion.target.owner.session_id)
                    && let Some(panel) = tab
                        .structure
                        .page_panel_mut(completion.target.destination, &tab.document)
                {
                    panel.complete_array_page(completion, &tab.document);
                }
            }
            JobRoute::Hash => {
                if let Err(error) = self
                    .analysis_tools
                    .hash
                    .handle_event(event, current_owner.is_some())
                {
                    self.error = Some(format!("Hash: {error}"));
                }
            }
            JobRoute::NumericSearch => {
                if let Err(error) = self
                    .analysis_tools
                    .numeric_search
                    .handle_event(event, current_owner.is_some())
                {
                    self.error = Some(format!("Numeric search: {error}"));
                }
            }
            JobRoute::Disassembly => {
                if let Err(error) = self
                    .analysis_tools
                    .disassembly
                    .handle_event(event, current_owner.is_some())
                {
                    self.error = Some(format!("Disassembly: {error}"));
                }
            }
            JobRoute::Compare => {
                let tabs = &self.sessions.tabs;
                let outcome = self.analysis_tools.compare.handle_event(event, |owner| {
                    tabs.iter().any(|tab| {
                        tab.session_id == owner.session_id
                            && tab.document.revision() == owner.revision
                            && tab.document.source_generation() == owner.source_generation
                    })
                });
                match outcome {
                    Ok(Some(CompareEvent::Ready {
                        changed,
                        truncated,
                        live,
                    })) => {
                        self.error = if live {
                            Some(format!(
                                "LIVE comparison complete: {changed} changed bytes{}",
                                if truncated { " (ranges truncated)" } else { "" }
                            ))
                        } else {
                            truncated.then(|| "Comparison results were truncated".into())
                        };
                    }
                    Ok(Some(CompareEvent::Exported(path))) => {
                        self.error = Some(format!("Matching bytes exported to {}", path.display()))
                    }
                    Ok(None) => {}
                    Err(error) => self.error = Some(error),
                }
            }
            JobRoute::Orf => match self
                .analysis_tools
                .orf
                .handle_event(event, current_owner.is_some())
            {
                Ok(true) => self.error = None,
                Ok(false) => {}
                Err(error) => self.error = Some(error),
            },
            JobRoute::Script => {
                let document = current_owner.map(|index| &mut self.sessions.tabs[index].document);
                match self.analysis_tools.script.handle_event(event, document) {
                    Ok(Some(cursor)) => {
                        if let Some(index) = current_owner {
                            let tab = &mut self.sessions.tabs[index];
                            tab.move_cursor(cursor, false);
                            tab.structure.document_reloaded();
                            tab.structure.set_script_analysis(
                                self.analysis_tools.script.published_results(),
                                self.analysis_tools.script.generated_structure(),
                                &tab.document,
                            );
                        }
                        self.error = None;
                    }
                    Ok(None) => {}
                    Err(error) => self.error = Some(error),
                }
            }
            JobRoute::StaticAnalysis => {
                if event.is_terminal()
                    && self.analysis_tools.static_analysis.owns(event.id())
                    && current_owner.is_none()
                    && let Some(tab) = self
                        .sessions
                        .tabs
                        .iter_mut()
                        .find(|tab| tab.session_id == owner.session_id)
                {
                    tab.static_analysis.cache.stop_scan();
                }
                let cache =
                    current_owner.map(|index| &mut self.sessions.tabs[index].static_analysis.cache);
                match self
                    .analysis_tools
                    .static_analysis
                    .handle_event(event, cache)
                {
                    Some(StaticAnalysisEvent::Completed { count, truncated }) => {
                        self.error = truncated.then(|| match self.preferences.language {
                            Language::English => format!(
                                "Static analysis completed; showing the first {count} strings"
                            ),
                            Language::SimplifiedChinese => {
                                format!("静态分析完成；显示前 {count} 条字符串")
                            }
                        });
                    }
                    Some(StaticAnalysisEvent::Stale) => {
                        self.error = Some(
                            localized(
                                self.preferences.language,
                                "Static analysis discarded because the document changed",
                                "文档已发生变化，静态分析结果已丢弃",
                            )
                            .to_owned(),
                        )
                    }
                    Some(StaticAnalysisEvent::Failed(error)) => {
                        self.error = Some(format!("Background task: {error}"))
                    }
                    Some(StaticAnalysisEvent::Cancelled) | None => {}
                }
            }
            JobRoute::ByteSearch | JobRoute::Source | JobRoute::Platform => {
                unreachable!("non-analysis job route")
            }
        }
    }
}
