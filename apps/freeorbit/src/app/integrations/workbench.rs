use freeorbit_adb::{AdbDevice, AdbProcess};
use freeorbit_core::JobId;
use freeorbit_frida::FridaProcess;
use std::path::PathBuf;

mod actions;
mod jobs;
mod view;
pub(super) use actions::{JobBackend, WorkbenchAction, WorkbenchActions};
pub(in crate::app) use jobs::{IntegrationEffect, IntegrationJobResult};

pub(super) const FRIDA_SERVER_REMOTE: &str = "/data/local/tmp/freeorbit-frida-server";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FridaLaunchMode {
    Attach,
    Spawn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AndroidWorkbenchPage {
    Device,
    Adb,
    Frida,
}

pub(in crate::app) struct IntegrationWorkbench {
    pub(super) visible: bool,
    pub(super) page: AndroidWorkbenchPage,
    pub(super) adb_executable: String,
    pub(super) adb_devices: Vec<AdbDevice>,
    pub(super) adb_selected_device: Option<usize>,
    pub(super) adb_packages: Vec<String>,
    pub(super) adb_package_column_widths: Vec<f32>,
    pub(super) adb_processes: Vec<AdbProcess>,
    pub(super) adb_process_column_widths: Vec<f32>,
    pub(super) adb_filter: String,
    pub(super) adb_shell_argv: String,
    pub(super) adb_output: String,
    pub(super) adb_job: Option<JobId>,
    pub(super) adb_remote_path: String,
    pub(super) frida_executable: String,
    pub(super) frida_version: Option<String>,
    pub(super) frida_processes: Vec<FridaProcess>,
    pub(super) frida_process_column_widths: Vec<f32>,
    pub(super) frida_job: Option<JobId>,
    pub(super) frida_target: String,
    pub(super) frida_script_path: Option<PathBuf>,
    pub(super) frida_output: String,
    pub(super) frida_launch_mode: FridaLaunchMode,
    pub(super) frida_spawn_arguments: String,
    pub(super) frida_dump_address: String,
    pub(super) frida_dump_size: String,
    pub(super) frida_dump_module: String,
    pub(super) frida_dump_rva: String,
    pub(super) frida_server_path: Option<PathBuf>,
    pub(super) frida_server_authorized: bool,
    pub(super) frida_server_confirmation: String,
    pub(super) frida_device_abi: Option<String>,
    pub(super) frida_device_identity: Option<String>,
    pub(super) frida_server_remote_version: Option<String>,
}

impl Default for IntegrationWorkbench {
    fn default() -> Self {
        Self {
            visible: false,
            page: AndroidWorkbenchPage::Device,
            adb_executable: "adb".to_owned(),
            adb_devices: Vec::new(),
            adb_selected_device: None,
            adb_packages: Vec::new(),
            adb_package_column_widths: Vec::new(),
            adb_processes: Vec::new(),
            adb_process_column_widths: Vec::new(),
            adb_filter: String::new(),
            adb_shell_argv: "getprop ro.build.version.release".to_owned(),
            adb_output: String::new(),
            adb_job: None,
            adb_remote_path: "/sdcard/Download/sample.bin".to_owned(),
            frida_executable: "frida".to_owned(),
            frida_version: None,
            frida_processes: Vec::new(),
            frida_process_column_widths: Vec::new(),
            frida_job: None,
            frida_target: String::new(),
            frida_script_path: None,
            frida_output: String::new(),
            frida_launch_mode: FridaLaunchMode::Attach,
            frida_spawn_arguments: String::new(),
            frida_dump_address: "0x0".to_owned(),
            frida_dump_size: "256".to_owned(),
            frida_dump_module: "libil2cpp.so".to_owned(),
            frida_dump_rva: "0x0".to_owned(),
            frida_server_path: None,
            frida_server_authorized: false,
            frida_server_confirmation: String::new(),
            frida_device_abi: None,
            frida_device_identity: None,
            frida_server_remote_version: None,
        }
    }
}

impl IntegrationWorkbench {
    pub(in crate::app) fn open(&mut self) {
        self.visible = true;
    }

    fn open_page(&mut self, page: AndroidWorkbenchPage) {
        self.page = page;
        self.visible = true;
    }

    pub(in crate::app) fn preview_adb(
        &mut self,
        packages: Vec<String>,
        processes: Vec<AdbProcess>,
    ) {
        self.open_page(AndroidWorkbenchPage::Adb);
        self.adb_packages = packages;
        self.adb_processes = processes;
    }

    pub(in crate::app) fn preview_frida(&mut self, version: String, processes: Vec<FridaProcess>) {
        self.open_page(AndroidWorkbenchPage::Frida);
        self.frida_version = Some(version);
        self.frida_processes = processes;
    }

    pub(in crate::app) fn set_frida_executable(&mut self, executable: String) {
        self.frida_executable = executable;
    }

    pub(in crate::app) fn frida_executable(&self) -> &str {
        &self.frida_executable
    }
}

pub(super) fn frida_arch_for_android_abi(abi: &str) -> Option<&'static str> {
    match abi.trim().to_ascii_lowercase().as_str() {
        "arm64-v8a" | "aarch64" => Some("arm64"),
        "armeabi-v7a" | "armeabi" | "arm" => Some("arm"),
        "x86_64" => Some("x86_64"),
        "x86" => Some("x86"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{JobKind, JobManager, JobOwner, SessionId};

    #[test]
    fn android_abis_map_to_official_frida_arch_names() {
        assert_eq!(frida_arch_for_android_abi("arm64-v8a"), Some("arm64"));
        assert_eq!(frida_arch_for_android_abi("armeabi-v7a"), Some("arm"));
        assert_eq!(frida_arch_for_android_abi("x86_64"), Some("x86_64"));
        assert_eq!(frida_arch_for_android_abi("mips"), None);
    }

    #[test]
    fn workbench_accepts_only_the_current_job_result() {
        let mut jobs = JobManager::default();
        let owner = JobOwner {
            session_id: SessionId::new(),
            revision: 0,
            source_generation: 0,
        };
        let current = jobs
            .submit(JobKind::Other, owner, |_| Ok::<_, String>(()))
            .unwrap();
        let stale = jobs
            .submit(JobKind::Other, owner, |_| Ok::<_, String>(()))
            .unwrap();
        let mut workbench = IntegrationWorkbench {
            frida_job: Some(current),
            ..Default::default()
        };

        assert!(matches!(
            workbench.finish_job(stale, IntegrationJobResult::FridaVersion("stale".into())),
            IntegrationEffect::Ignored
        ));
        assert_eq!(workbench.frida_job, Some(current));
        assert!(matches!(
            workbench.finish_job(current, IntegrationJobResult::FridaVersion("17.2.0".into())),
            IntegrationEffect::Completed
        ));
        assert_eq!(workbench.frida_job, None);
        assert_eq!(workbench.frida_version.as_deref(), Some("17.2.0"));
    }
}
