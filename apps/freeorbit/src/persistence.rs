use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ui::i18n::Language;
use crate::ui::theme::{ThemePreference, UiDensity};

const SETTINGS_VERSION: u32 = 1;
const WORKSPACE_VERSION: u32 = 2;
const MAX_WORKSPACE_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowWidthPolicy {
    #[default]
    Adaptive,
    Bytes8,
    Bytes16,
    Bytes32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ByteOrderPreference {
    #[default]
    Little,
    Big,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceLayout {
    #[default]
    Binary,
    Memory,
    Compare,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub version: u32,
    pub theme: ThemePreference,
    pub show_workspace: bool,
    pub show_inspector: bool,
    pub goto_history: Vec<String>,
    pub ui_scale_percent: u16,
    pub ui_density: UiDensity,
    pub recent_files: Vec<PathBuf>,
    pub row_width: RowWidthPolicy,
    pub byte_order: ByteOrderPreference,
    pub language: Language,
    pub template_directories: Vec<PathBuf>,
    pub frida_executable: String,
    pub workspace_layout: WorkspaceLayout,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceEdit {
    pub offset: u64,
    pub expected: Vec<u8>,
    pub replacement: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceBookmark {
    pub name: String,
    pub offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceTab {
    pub path: Option<PathBuf>,
    pub file_length: Option<u64>,
    pub file_modified_unix_nanos: Option<u128>,
    pub name: String,
    pub cursor: u64,
    pub selection_anchor: Option<u64>,
    pub first_row: u64,
    pub bookmarks: Vec<WorkspaceBookmark>,
    pub recovery: Vec<WorkspaceEdit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub version: u32,
    pub active_tab: usize,
    pub tabs: Vec<WorkspaceTab>,
    #[serde(default)]
    pub dock: Option<egui_dock::DockState<crate::ui::dock::DockTab>>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            version: WORKSPACE_VERSION,
            active_tab: 0,
            tabs: Vec::new(),
            dock: None,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            theme: ThemePreference::System,
            show_workspace: true,
            show_inspector: true,
            goto_history: Vec::new(),
            ui_scale_percent: 100,
            ui_density: UiDensity::Comfortable,
            recent_files: Vec::new(),
            row_width: RowWidthPolicy::Adaptive,
            byte_order: ByteOrderPreference::Little,
            language: Language::English,
            template_directories: Vec::new(),
            frida_executable: "frida".to_owned(),
            workspace_layout: WorkspaceLayout::Binary,
        }
    }
}

pub fn settings_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|path| path.join("FreeOrBit").join("settings-v1.json"))
}

pub fn workspace_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|path| path.join("FreeOrBit").join("workspace-v1.json"))
}

pub fn load(path: &Path) -> Result<Settings, String> {
    if !path.exists() {
        return Ok(Settings::default());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let settings: Settings = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if settings.version != SETTINGS_VERSION {
        return Err(format!(
            "unsupported settings version {}; expected {SETTINGS_VERSION}",
            settings.version
        ));
    }
    Ok(settings)
}

pub fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    let data = serde_json::to_vec_pretty(settings).map_err(|error| error.to_string())?;
    atomic_replace(path, &data)
}

pub fn load_workspace(path: &Path) -> Result<Workspace, String> {
    if !path.exists() {
        return Ok(Workspace::default());
    }
    let metadata = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_WORKSPACE_BYTES {
        return Err("workspace file exceeds 32 MiB".to_owned());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let mut workspace: Workspace = match serde_json::from_slice(&bytes) {
        Ok(workspace) => workspace,
        Err(original) => {
            // Recover the documents independently if an older/newer panel ID
            // prevents decoding only the dock. Still validate all other fields.
            let mut value: serde_json::Value =
                serde_json::from_slice(&bytes).map_err(|_| original.to_string())?;
            if value.get("dock").is_none_or(serde_json::Value::is_null) {
                return Err(original.to_string());
            }
            value["dock"] = serde_json::Value::Null;
            serde_json::from_value(value).map_err(|_| original.to_string())?
        }
    };
    if workspace.version == 1 {
        // v1 had no dock tree; fall back to the layout preset at restore time.
        workspace.version = WORKSPACE_VERSION;
        workspace.dock = None;
    }
    if workspace.version != WORKSPACE_VERSION {
        return Err(format!(
            "unsupported workspace version {}; expected {WORKSPACE_VERSION}",
            workspace.version
        ));
    }
    if workspace.tabs.len() > 128 {
        return Err("workspace exceeds 128 tabs".to_owned());
    }
    Ok(workspace)
}

pub fn save_workspace(path: &Path, workspace: &Workspace) -> Result<(), String> {
    if workspace.tabs.len() > 128 {
        return Err("workspace exceeds 128 tabs".to_owned());
    }
    // Unlaid-out dock nodes carry non-finite rects that serde_json cannot
    // round-trip; scrub a copy before serializing.
    let mut workspace = workspace.clone();
    if let Some(dock) = workspace.dock.as_mut() {
        crate::ui::dock::sanitize_for_serde(dock);
    }
    let data = serde_json::to_vec_pretty(&workspace).map_err(|error| error.to_string())?;
    if data.len() as u64 > MAX_WORKSPACE_BYTES {
        return Err("workspace exceeds 32 MiB".to_owned());
    }
    atomic_replace(path, &data)
}

pub fn quarantine_workspace(path: &Path) -> Result<PathBuf, String> {
    // Never overwrite a previously quarantined recovery snapshot.
    let mut corrupt = path.with_extension("json.corrupt");
    let mut suffix = 0u64;
    while corrupt.try_exists().map_err(|e| e.to_string())? {
        suffix += 1;
        corrupt = path.with_extension(format!("json.corrupt.{suffix}"));
    }
    std::fs::rename(path, &corrupt).map_err(|error| error.to_string())?;
    Ok(corrupt)
}

fn atomic_replace(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("persistence path has no parent")?;
    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    // Unique names keep concurrent instances from writing through the same
    // temporary file. Retain the old file until the new one is ready.
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    file.write_all(data).map_err(|e| e.to_string())?;
    file.as_file().sync_all().map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "freeorbit-settings-{}-{}-{name}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn round_trip_and_missing_file_are_safe() {
        let path = path("round-trip");
        assert_eq!(load(&path).unwrap(), Settings::default());
        let settings = Settings {
            theme: ThemePreference::Dark,
            show_workspace: false,
            goto_history: vec!["0x401000".to_owned(), "512".to_owned()],
            ui_scale_percent: 125,
            ui_density: UiDensity::Compact,
            recent_files: vec![PathBuf::from(r"C:\samples\demo.bin")],
            row_width: RowWidthPolicy::Bytes32,
            byte_order: ByteOrderPreference::Big,
            language: Language::SimplifiedChinese,
            template_directories: vec![PathBuf::from(r"C:\templates")],
            frida_executable: r"C:\tools\frida.exe".to_owned(),
            ..Settings::default()
        };
        save(&path, &settings).unwrap();
        assert_eq!(load(&path).unwrap(), settings);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn settings_and_workspace_writes_leave_unrelated_temporary_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        let other = path.with_extension("json.tmp");
        let backup = path.with_extension("json.bak");
        std::fs::write(&other, b"other instance").unwrap();
        std::fs::write(&backup, b"prior backup").unwrap();
        save(&path, &Settings::default()).unwrap();
        save_workspace(&path, &Workspace::default()).unwrap();
        assert_eq!(load_workspace(&path).unwrap().version, WORKSPACE_VERSION);
        assert_eq!(std::fs::read(other).unwrap(), b"other instance");
        assert_eq!(std::fs::read(backup).unwrap(), b"prior backup");
    }

    #[test]
    fn damaged_and_future_settings_are_rejected() {
        let path = path("damaged");
        std::fs::write(&path, b"not json").unwrap();
        assert!(load(&path).is_err());
        std::fs::write(
            &path,
            br#"{"version":99,"theme":"system","show_workspace":true,"show_inspector":true}"#,
        )
        .unwrap();
        assert!(
            load(&path)
                .unwrap_err()
                .contains("unsupported settings version")
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn workspace_round_trip_is_bounded_and_atomic() {
        let path = path("workspace");
        let workspace = Workspace {
            active_tab: 0,
            tabs: vec![WorkspaceTab {
                path: Some(PathBuf::from(r"C:\samples\demo.bin")),
                file_length: Some(4),
                file_modified_unix_nanos: Some(123),
                name: "demo.bin".to_owned(),
                cursor: 2,
                selection_anchor: Some(1),
                first_row: 0,
                bookmarks: vec![WorkspaceBookmark {
                    name: "header".to_owned(),
                    offset: 0,
                }],
                recovery: vec![WorkspaceEdit {
                    offset: 1,
                    expected: vec![2],
                    replacement: vec![9],
                }],
            }],
            ..Workspace::default()
        };
        save_workspace(&path, &workspace).unwrap();
        let restored = load_workspace(&path).unwrap();
        assert_eq!(restored.version, workspace.version);
        assert_eq!(restored.active_tab, workspace.active_tab);
        assert_eq!(restored.tabs, workspace.tabs);
        assert!(restored.dock.is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn workspace_v1_without_dock_migrates_to_v2() {
        let path = path("workspace-v1-migration");
        // v1 file: no dock field, version = 1.
        std::fs::write(&path, br#"{"version":1,"active_tab":0,"tabs":[]}"#).unwrap();
        let workspace = load_workspace(&path).unwrap();
        assert_eq!(workspace.version, 2);
        assert!(workspace.dock.is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn workspace_v2_round_trip_preserves_dock_tree() {
        let path = path("workspace-v2-round-trip");
        let workspace = Workspace {
            dock: Some(crate::ui::dock::binary_preset()),
            ..Workspace::default()
        };
        save_workspace(&path, &workspace).unwrap();
        let restored = load_workspace(&path).unwrap();
        assert_eq!(restored.version, workspace.version);
        assert_eq!(restored.active_tab, workspace.active_tab);
        assert_eq!(restored.tabs, workspace.tabs);
        let before: Vec<crate::ui::dock::DockTab> = workspace
            .dock
            .as_ref()
            .unwrap()
            .iter_all_tabs()
            .map(|(_, tab)| *tab)
            .collect();
        let after: Vec<crate::ui::dock::DockTab> = restored
            .dock
            .as_ref()
            .unwrap()
            .iter_all_tabs()
            .map(|(_, tab)| *tab)
            .collect();
        assert_eq!(before, after);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn unsupported_panel_keeps_documents_but_invalid_tab_data_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("work.json");
        let tab = WorkspaceTab {
            path: None,
            file_length: None,
            file_modified_unix_nanos: None,
            name: "keep".into(),
            cursor: 0,
            selection_anchor: None,
            first_row: 0,
            bookmarks: vec![],
            recovery: vec![WorkspaceEdit {
                offset: 0,
                expected: vec![],
                replacement: vec![12],
            }],
        };
        let mut workspace = Workspace {
            tabs: vec![tab.clone()],
            dock: Some(crate::ui::dock::binary_preset()),
            ..Default::default()
        };
        save_workspace(&path, &workspace).unwrap();
        let json = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\"Documents\"", "\"UnknownPanel\"");
        std::fs::write(&path, &json).unwrap();
        let restored = load_workspace(&path).unwrap();
        assert_eq!(restored.tabs, workspace.tabs);
        assert!(restored.dock.is_none());
        workspace.tabs.resize(129, tab);
        assert!(save_workspace(&path, &workspace).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), json);
        std::fs::write(&path, json.replace("\"cursor\"", "\"wrong\"")).unwrap();
        assert!(load_workspace(&path).is_err());
    }

    #[test]
    fn workspace_v3_is_rejected() {
        let path = path("workspace-v3");
        std::fs::write(&path, br#"{"version":3,"active_tab":0,"tabs":[]}"#).unwrap();
        assert!(load_workspace(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn damaged_workspace_can_be_quarantined() {
        let path = path("workspace-damaged");
        std::fs::write(&path, b"not json").unwrap();
        assert!(load_workspace(&path).is_err());
        let corrupt = quarantine_workspace(&path).unwrap();
        assert!(!path.exists());
        assert_eq!(std::fs::read(&corrupt).unwrap(), b"not json");
        std::fs::remove_file(corrupt).unwrap();
    }
}
