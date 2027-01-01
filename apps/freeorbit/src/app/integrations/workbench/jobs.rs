use super::IntegrationWorkbench;
use freeorbit_adb::{AdbDevice, AdbProcess};
use freeorbit_core::JobId;
use freeorbit_frida::FridaProcess;
use std::path::{Path, PathBuf};

pub(in crate::app) enum IntegrationJobResult {
    AdbDevices(Vec<AdbDevice>),
    AdbPackages(Vec<String>),
    AdbProcesses(Vec<AdbProcess>),
    AdbShell(String),
    AdbPull(PathBuf),
    FridaVersion(String),
    FridaProcesses(Vec<FridaProcess>),
    FridaScript(String),
    FridaAgent(String),
    FridaDump {
        bytes: Vec<u8>,
        target: String,
        address: u64,
    },
    FridaServerProbe {
        abi: String,
        identity: String,
        server_version: Option<String>,
        detail: String,
    },
}

pub(in crate::app) enum IntegrationEffect {
    Completed,
    Ignored,
    OpenPulled(PathBuf),
    OpenDump {
        bytes: Vec<u8>,
        target: String,
        address: u64,
    },
}

impl IntegrationWorkbench {
    pub(in crate::app) fn finish_job(
        &mut self,
        id: JobId,
        result: IntegrationJobResult,
    ) -> IntegrationEffect {
        let is_current = match &result {
            IntegrationJobResult::AdbDevices(_)
            | IntegrationJobResult::AdbPackages(_)
            | IntegrationJobResult::AdbProcesses(_)
            | IntegrationJobResult::AdbShell(_)
            | IntegrationJobResult::AdbPull(_)
            | IntegrationJobResult::FridaServerProbe { .. } => self.adb_job == Some(id),
            IntegrationJobResult::FridaVersion(_)
            | IntegrationJobResult::FridaProcesses(_)
            | IntegrationJobResult::FridaScript(_)
            | IntegrationJobResult::FridaAgent(_)
            | IntegrationJobResult::FridaDump { .. } => self.frida_job == Some(id),
        };
        if !is_current {
            return IntegrationEffect::Ignored;
        }
        match result {
            IntegrationJobResult::AdbDevices(devices) if self.adb_job == Some(id) => {
                self.adb_job = None;
                self.adb_devices = devices;
                self.adb_selected_device = (self.adb_devices.len() == 1).then_some(0);
                self.adb_output = format!("{} device(s) detected", self.adb_devices.len());
            }
            IntegrationJobResult::AdbPackages(packages) if self.adb_job == Some(id) => {
                self.adb_job = None;
                self.adb_output = format!("{} package(s) loaded", packages.len());
                self.adb_packages = packages;
            }
            IntegrationJobResult::AdbProcesses(processes) if self.adb_job == Some(id) => {
                self.adb_job = None;
                self.adb_output = format!("{} process(es) loaded", processes.len());
                self.adb_processes = processes;
            }
            IntegrationJobResult::AdbShell(output) if self.adb_job == Some(id) => {
                self.adb_job = None;
                self.adb_output = output;
            }
            IntegrationJobResult::FridaServerProbe {
                abi,
                identity,
                server_version,
                detail,
            } if self.adb_job == Some(id) => {
                self.adb_job = None;
                self.frida_device_abi = Some(abi);
                self.frida_device_identity = Some(identity);
                self.frida_server_remote_version = server_version;
                self.adb_output = detail;
            }
            IntegrationJobResult::AdbPull(path) if self.adb_job == Some(id) => {
                self.adb_job = None;
                return IntegrationEffect::OpenPulled(path);
            }
            IntegrationJobResult::FridaVersion(version) if self.frida_job == Some(id) => {
                self.frida_job = None;
                self.frida_version = Some(version);
            }
            IntegrationJobResult::FridaProcesses(processes) if self.frida_job == Some(id) => {
                self.frida_job = None;
                self.frida_processes = processes;
            }
            IntegrationJobResult::FridaScript(output)
            | IntegrationJobResult::FridaAgent(output)
                if self.frida_job == Some(id) =>
            {
                self.frida_job = None;
                self.frida_output = output;
            }
            IntegrationJobResult::FridaDump {
                bytes,
                target,
                address,
            } if self.frida_job == Some(id) => {
                self.frida_job = None;
                return IntegrationEffect::OpenDump {
                    bytes,
                    target,
                    address,
                };
            }
            _ => {}
        }
        IntegrationEffect::Completed
    }

    pub(in crate::app) fn report_pull_open(&mut self, path: &Path, result: &Result<(), String>) {
        self.adb_output = match result {
            Ok(()) => format!("Pulled and opened {}", path.display()),
            Err(error) => format!("Pull succeeded, but opening failed: {error}"),
        };
    }

    pub(in crate::app) fn fail_job(&mut self, id: JobId, error: &str) {
        if self.frida_job == Some(id) {
            self.frida_job = None;
        }
        if self.adb_job == Some(id) {
            self.adb_job = None;
            self.adb_output = format!("Error: {error}");
        }
    }

    pub(in crate::app) fn cancel_job(&mut self, id: JobId) {
        if self.frida_job == Some(id) {
            self.frida_job = None;
        }
        if self.adb_job == Some(id) {
            self.adb_job = None;
            self.adb_output = "ADB command cancelled".to_owned();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{JobKind, JobManager, JobOwner, SessionId};

    #[test]
    fn adb_completion_and_stale_cancellation_do_not_cross_job_owners() {
        let mut jobs = JobManager::default();
        let owner = JobOwner {
            session_id: SessionId::new(),
            revision: 0,
            source_generation: 0,
        };
        let adb = jobs
            .submit(JobKind::Other, owner, |_| Ok::<_, String>(()))
            .unwrap();
        let frida = jobs
            .submit(JobKind::Other, owner, |_| Ok::<_, String>(()))
            .unwrap();
        let mut workbench = IntegrationWorkbench {
            adb_job: Some(adb),
            frida_job: Some(frida),
            ..Default::default()
        };

        assert!(matches!(
            workbench.finish_job(
                frida,
                IntegrationJobResult::AdbPackages(vec!["stale".into()])
            ),
            IntegrationEffect::Ignored
        ));
        assert!(workbench.adb_packages.is_empty());
        workbench.cancel_job(frida);
        assert_eq!(workbench.adb_job, Some(adb));
        assert_eq!(workbench.frida_job, None);
        assert!(matches!(
            workbench.finish_job(adb, IntegrationJobResult::AdbPackages(vec!["pkg".into()])),
            IntegrationEffect::Completed
        ));
        assert_eq!(workbench.adb_packages, ["pkg"]);
        assert_eq!(workbench.adb_job, None);
    }
}
