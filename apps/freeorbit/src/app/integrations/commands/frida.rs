use crate::app::FreeOrBitApp;
use crate::app::integrations::workbench::{FridaLaunchMode, IntegrationJobResult};
use crate::tools::source_input::parse_offset;
use freeorbit_frida::{BuiltinAgent, LaunchMode};
use std::time::Duration;

use super::FridaInspection;

impl FreeOrBitApp {
    pub(in crate::app::integrations) fn probe_frida_version(&mut self) {
        self.submit_frida_inspection(FridaInspection::Version);
    }

    pub(in crate::app::integrations) fn refresh_frida_processes(&mut self) {
        self.submit_frida_inspection(FridaInspection::Processes);
    }

    pub(in crate::app::integrations) fn run_frida_script(&mut self) {
        let target = self.integration_workbench.frida_target.trim().to_owned();
        let mode = match self.integration_workbench.frida_launch_mode {
            FridaLaunchMode::Attach => LaunchMode::Attach,
            FridaLaunchMode::Spawn => LaunchMode::Spawn,
        };
        let spawn_arguments = self
            .integration_workbench
            .frida_spawn_arguments
            .lines()
            .map(str::trim)
            .filter(|argument| !argument.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let Some(script) = self.integration_workbench.frida_script_path.clone() else {
            self.error = Some("Frida: select a local JavaScript file first".to_owned());
            return;
        };
        self.submit_frida(move |client, context| {
            client
                .run_script(
                    mode,
                    &target,
                    &spawn_arguments,
                    &script,
                    Duration::from_secs(15),
                    Some(context.cancellation()),
                )
                .map(|output| {
                    let text = if output.stderr.trim().is_empty() {
                        output.stdout
                    } else if output.stdout.trim().is_empty() {
                        output.stderr
                    } else {
                        format!("{}\n{}", output.stdout, output.stderr)
                    };
                    IntegrationJobResult::FridaScript(text)
                })
                .map_err(|error| error.to_string())
        });
    }

    pub(in crate::app::integrations) fn dump_frida_memory(&mut self) {
        if self.integration_workbench.frida_launch_mode != FridaLaunchMode::Attach {
            self.error = Some("Frida dump requires Attach mode".to_owned());
            return;
        }
        let target = self.integration_workbench.frida_target.trim().to_owned();
        let Some(address) = parse_offset(&self.integration_workbench.frida_dump_address) else {
            self.error = Some("Frida dump address must be decimal or 0x hex".to_owned());
            return;
        };
        let Some(size) = parse_offset(&self.integration_workbench.frida_dump_size)
            .and_then(|size| usize::try_from(size).ok())
            .filter(|size| (1..=1024 * 1024).contains(size))
        else {
            self.error = Some("Frida dump size must be 1..=1048576 bytes".to_owned());
            return;
        };
        let result_target = target.clone();
        self.submit_frida(move |client, context| {
            client
                .dump_memory(&target, address, size, Some(context.cancellation()))
                .map(|bytes| IntegrationJobResult::FridaDump {
                    bytes,
                    target: result_target,
                    address,
                })
                .map_err(|error| error.to_string())
        });
    }

    pub(in crate::app::integrations) fn dump_frida_module_memory(&mut self) {
        if self.integration_workbench.frida_launch_mode != FridaLaunchMode::Attach {
            self.error = Some("Frida RVA dump requires Attach mode".to_owned());
            return;
        }
        let target = self.integration_workbench.frida_target.trim().to_owned();
        let module = self
            .integration_workbench
            .frida_dump_module
            .trim()
            .to_owned();
        let Some(rva) = parse_offset(&self.integration_workbench.frida_dump_rva) else {
            self.error = Some("Frida RVA must be decimal or 0x hex".to_owned());
            return;
        };
        let Some(size) = parse_offset(&self.integration_workbench.frida_dump_size)
            .and_then(|size| usize::try_from(size).ok())
            .filter(|size| (1..=1024 * 1024).contains(size))
        else {
            self.error = Some("Frida dump size must be 1..=1048576 bytes".to_owned());
            return;
        };
        let result_target = format!("{target}:{module}+0x{rva:X}");
        self.submit_frida(move |client, context| {
            client
                .dump_module_memory(&target, &module, rva, size, Some(context.cancellation()))
                .map(|(bytes, address)| IntegrationJobResult::FridaDump {
                    bytes,
                    target: result_target,
                    address,
                })
                .map_err(|error| error.to_string())
        });
    }

    pub(in crate::app::integrations) fn run_frida_builtin_agent(&mut self, agent: BuiltinAgent) {
        if self.integration_workbench.frida_launch_mode != FridaLaunchMode::Attach {
            self.error = Some("Built-in Frida agents require Attach mode".to_owned());
            return;
        }
        let target = self.integration_workbench.frida_target.trim().to_owned();
        if target.is_empty() {
            self.error = Some("Frida target is empty".to_owned());
            return;
        }
        self.submit_frida(move |client, context| {
            client
                .run_builtin_agent(&target, agent, Some(context.cancellation()))
                .map(IntegrationJobResult::FridaAgent)
                .map_err(|error| error.to_string())
        });
    }
}
