use crate::app::FreeOrBitApp;
use crate::tools::static_analysis::StaticAnalysisStartError;
use crate::ui::i18n::localized;
use freeorbit_core::JobOwner;

impl FreeOrBitApp {
    pub(in crate::app) fn calculate_digest(&mut self) {
        let tab = &self.sessions.tabs[self.sessions.active_tab];
        self.error = self
            .analysis_tools
            .hash
            .run(
                &mut self.jobs,
                tab.document.snapshot(),
                tab.job_owner(),
                tab.selection(),
            )
            .err();
    }

    pub(in crate::app) fn start_static_analysis(&mut self) {
        let tab = self.current();
        let snapshot = tab.document.snapshot();
        let owner = JobOwner {
            session_id: tab.session_id,
            revision: tab.document.revision(),
            source_generation: tab.document.source_generation(),
        };
        let options = tab.static_analysis.extraction_options();
        match self
            .analysis_tools
            .static_analysis
            .run(&mut self.jobs, snapshot, owner, options)
        {
            Ok(previous) => {
                if let Some(previous) = previous
                    && let Some(tab) = self
                        .sessions
                        .tabs
                        .iter_mut()
                        .find(|tab| tab.session_id == previous.session_id)
                {
                    tab.static_analysis.cache.stop_scan();
                }
                self.current_mut().static_analysis.cache.begin_scan();
                self.error = None;
            }
            Err(error) => {
                self.error = Some(match error {
                    StaticAnalysisStartError::EmptyDocument => localized(
                        self.preferences.language,
                        "Open or enter document bytes before running static analysis",
                        "请先打开文件、内存或输入数据，再运行静态分析",
                    )
                    .to_owned(),
                    StaticAnalysisStartError::NoEncoding => localized(
                        self.preferences.language,
                        "Select at least one string encoding",
                        "请至少选择一种字符串编码",
                    )
                    .to_owned(),
                    StaticAnalysisStartError::Submit(error) => format!("Static analysis: {error}"),
                })
            }
        }
    }
}
