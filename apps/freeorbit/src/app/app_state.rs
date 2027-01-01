use super::{
    analysis_tool_state::AnalysisToolState, document_sessions::DocumentSessions, integrations,
    preferences::AppPreferences, recent_history::RecentHistory, session_persistence,
    source_tool_state::SourceToolState, template_catalog::TemplateCatalog,
    workspace_panels::WorkspacePanels,
};
use crate::tools::windows_integration::WindowsIntegration;
use crate::ui::{
    about_dialog::AboutDialog, command_palette::CommandPalette, navigation::NavigationState,
    session_dialogs::SessionDialogs,
};
use freeorbit_core::JobManager;
use freeorbit_windows::is_administrator;
use std::{path::PathBuf, time::Instant};

pub struct FreeOrBitApp {
    pub(super) source_tools: SourceToolState,
    pub(super) analysis_tools: AnalysisToolState,
    pub(super) sessions: DocumentSessions,
    pub(super) navigation: NavigationState,
    pub(super) command_palette: CommandPalette,
    pub(super) row_width_override: Option<u64>,
    pub(super) recents: RecentHistory,
    pub(super) error: Option<String>,
    pub(super) session_dialogs: SessionDialogs,
    pub(super) allow_exit: bool,
    pub(super) preferences: AppPreferences,
    pub(super) persistence_coordinator: session_persistence::PersistenceCoordinator,
    pub(super) jobs: JobManager,
    pub(super) is_administrator: bool,
    pub(super) debug_privilege_enabled: bool,
    pub(super) windows_integration: WindowsIntegration,
    pub(super) panels: WorkspacePanels,
    pub(super) integration_workbench: integrations::IntegrationWorkbench,
    pub(super) about_dialog: AboutDialog,
    pub(super) smoke_test_frames: Option<u8>,
    pub(super) ui_screenshot: Option<(PathBuf, u8, bool, Instant)>,
    pub(super) ui_structure_default_open: bool,
    pub(super) preview_activity: Option<freeorbit_core::JobActivity>,
    pub(super) templates: TemplateCatalog,
}

impl Default for FreeOrBitApp {
    fn default() -> Self {
        Self {
            sessions: DocumentSessions::default(),
            navigation: NavigationState::default(),
            command_palette: CommandPalette::default(),
            row_width_override: None,
            recents: RecentHistory::default(),
            source_tools: SourceToolState::default(),
            analysis_tools: AnalysisToolState::default(),
            error: None,
            session_dialogs: SessionDialogs::default(),
            allow_exit: false,
            preferences: AppPreferences::default(),
            persistence_coordinator: session_persistence::PersistenceCoordinator::default(),
            jobs: JobManager::default(),
            is_administrator: is_administrator(),
            debug_privilege_enabled: false,
            windows_integration: WindowsIntegration::default(),
            panels: WorkspacePanels::default(),
            integration_workbench: integrations::IntegrationWorkbench::default(),
            about_dialog: AboutDialog::default(),
            smoke_test_frames: None,
            ui_screenshot: None,
            ui_structure_default_open: false,
            preview_activity: None,
            templates: TemplateCatalog::default(),
        }
    }
}
