use super::super::FreeOrBitApp;
use super::workbench::{JobBackend, WorkbenchAction};
use eframe::egui;
use freeorbit_frida::BuiltinAgent;

impl FreeOrBitApp {
    pub(in crate::app) fn adb_window(&mut self, context: &egui::Context) {
        let Some(actions) = self
            .integration_workbench
            .show_window(context, self.preferences.language)
        else {
            return;
        };
        if actions.settings_changed {
            self.persistence_coordinator.mark_settings();
        }
        if let Some(action) = actions.operation {
            self.execute_workbench_action(action);
        }
        if let Some(backend) = actions.cancel {
            let job = match backend {
                JobBackend::Adb => self.integration_workbench.adb_job,
                JobBackend::Frida => self.integration_workbench.frida_job,
            };
            if let Some(id) = job {
                self.jobs.cancel(id);
            }
        }
    }

    fn execute_workbench_action(&mut self, action: WorkbenchAction) {
        match action {
            WorkbenchAction::RefreshDevices => self.refresh_adb_devices(),
            WorkbenchAction::RefreshPackages => self.refresh_adb_packages(),
            WorkbenchAction::RefreshProcesses => self.refresh_adb_processes(),
            WorkbenchAction::CaptureLog => self.capture_adb_log(),
            WorkbenchAction::RunShell => self.run_adb_shell(),
            WorkbenchAction::Pull => self.pull_adb_file(),
            WorkbenchAction::ProbeFrida => self.probe_frida_version(),
            WorkbenchAction::ListFridaProcesses => self.refresh_frida_processes(),
            WorkbenchAction::ChooseFridaScript => {
                self.integration_workbench.frida_script_path = rfd::FileDialog::new()
                    .add_filter("Frida JavaScript", &["js"])
                    .pick_file();
            }
            WorkbenchAction::RunFridaScript => self.run_frida_script(),
            WorkbenchAction::DumpFridaMemory => self.dump_frida_memory(),
            WorkbenchAction::DumpFridaModuleMemory => self.dump_frida_module_memory(),
            WorkbenchAction::RunModuleAgent => {
                self.run_frida_builtin_agent(BuiltinAgent::ModuleInventory);
            }
            WorkbenchAction::RunIl2CppAgent => {
                self.run_frida_builtin_agent(BuiltinAgent::Il2CppSummary);
            }
            WorkbenchAction::ExportFridaOutput => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Text", &["txt", "log"])
                    .set_file_name("frida-output.txt")
                    .save_file()
                {
                    match std::fs::write(path, &self.integration_workbench.frida_output) {
                        Ok(()) => self.error = None,
                        Err(error) => self.error = Some(format!("Frida output export: {error}")),
                    }
                }
            }
            WorkbenchAction::ChooseFridaServer => {
                self.integration_workbench.frida_server_path = rfd::FileDialog::new()
                    .set_title("Choose a verified local frida-server binary")
                    .pick_file();
            }
            WorkbenchAction::ProbeFridaServer => self.probe_frida_server(),
            WorkbenchAction::InstallFridaServer => self.install_frida_server(),
            WorkbenchAction::StartFridaServer => self.start_frida_server(),
            WorkbenchAction::CleanupFridaServer => self.cleanup_frida_server(),
        }
    }
}
