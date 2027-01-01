use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
#[cfg(test)]
use std::sync::Arc;

#[cfg(test)]
use crate::document_tab::Bookmark;
#[cfg(test)]
use crate::document_tab::DocumentTab;
#[cfg(test)]
use crate::ui::controls as widgets;
#[cfg(test)]
use crate::ui::dock;
#[cfg(test)]
use crate::ui::dock::DockTab;
#[cfg(test)]
use crate::ui::i18n::Language;
#[cfg(test)]
use crate::ui::panels::structure::Action as StructureAction;
#[cfg(test)]
use crate::ui::property_table::inspector_table_row;
#[cfg(test)]
use eframe::egui;
#[cfg(test)]
use freeorbit_core::MemorySource;
#[cfg(test)]
use freeorbit_core::{Document, JobOwner};

mod analysis_tool_state;
mod app_bootstrap;
mod app_state;
mod background_jobs;
mod commands;
mod document_commands;
mod document_lifecycle;
mod document_sessions;
mod editor_commands;
#[cfg(test)]
use editor_commands::{
    GoToAddressMode, ascii_text, hex_text, parse_goto_address, parse_hex_text, parse_module_goto,
};
mod editor_input;
mod input_router;
mod preferences;
mod recent_history;
mod script_commands;
mod session_persistence;
mod shell_ui;
mod source_tool_state;
mod source_windows;
mod structure_commands;
mod template_catalog;
mod template_workspace_commands;
mod tool_commands;
mod ui_scenarios;
mod workspace_commands;
mod workspace_panels;
#[cfg(test)]
use crate::command_registry::AppCommand;
#[cfg(test)]
use crate::command_registry::command_matches;
pub use app_state::FreeOrBitApp;
#[cfg(test)]
use tool_commands::{StringSourceKind, string_source_kind};
mod integrations;

/// Opens the OS file manager with `path` selected.
#[cfg(target_os = "windows")]
fn reveal_in_file_manager(path: &Path) {
    let _ = std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn();
}

/// Opens the OS file manager with `path` selected.
#[cfg(not(target_os = "windows"))]
fn reveal_in_file_manager(_path: &Path) {}

#[cfg(test)]
#[path = "app/app_tests.rs"]
mod tests;
