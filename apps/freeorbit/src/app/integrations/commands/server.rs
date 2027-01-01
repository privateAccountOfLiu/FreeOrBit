use crate::app::FreeOrBitApp;
use crate::app::integrations::workbench::{
    FRIDA_SERVER_REMOTE, IntegrationJobResult, frida_arch_for_android_abi,
};
use crate::tools::write_back::audit::unix_audit_timestamp;
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

impl FreeOrBitApp {
    pub(in crate::app::integrations) fn install_frida_server(&mut self) {
        let Some(path) = self.integration_workbench.frida_server_path.clone() else {
            self.error = Some("Choose a local frida-server binary first".to_owned());
            return;
        };
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() && metadata.len() <= 128 * 1024 * 1024 => metadata,
            Ok(_) => {
                self.error =
                    Some("frida-server must be a regular file no larger than 128 MiB".to_owned());
                return;
            }
            Err(error) => {
                self.error = Some(format!("frida-server: {error}"));
                return;
            }
        };
        let _ = metadata;
        let Some(version) = self.integration_workbench.frida_version.as_deref() else {
            self.error =
                Some("Probe the local Frida client version before installing a server".to_owned());
            return;
        };
        let Some(abi) = self.integration_workbench.frida_device_abi.as_deref() else {
            self.error = Some("Probe the selected Android device ABI before installing".to_owned());
            return;
        };
        let Some(frida_arch) = frida_arch_for_android_abi(abi) else {
            self.error = Some(format!(
                "Unsupported Android ABI `{abi}` for Frida server mapping"
            ));
            return;
        };
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if ["xz", "zip", "gz", "bz2", "7z"].iter().any(|extension| {
            path.extension()
                .and_then(|value| value.to_str())
                .is_some_and(|value| value.eq_ignore_ascii_case(extension))
        }) {
            self.error =
                Some("Select the unpacked frida-server ELF, not a compressed archive".to_owned());
            return;
        }
        let mut header = [0_u8; 4];
        match File::open(&path)
            .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut header))
        {
            Ok(()) if header == [0x7F, b'E', b'L', b'F'] => {}
            Ok(()) => {
                self.error = Some("Selected frida-server is not an ELF binary".to_owned());
                return;
            }
            Err(error) => {
                self.error = Some(format!("Cannot inspect frida-server: {error}"));
                return;
            }
        }
        let expected = format!("frida-server-{version}-android-{frida_arch}").to_ascii_lowercase();
        if !file_name.contains(&expected) {
            self.error = Some(format!(
                "Server filename must contain `{expected}` to match the probed client version"
            ));
            return;
        }
        if !self.integration_workbench.frida_server_authorized
            || self.integration_workbench.frida_server_confirmation != "FRIDA SERVER"
        {
            self.error = Some("Acknowledge device authorization and type FRIDA SERVER".to_owned());
            return;
        }
        if let Err(error) = self.audit_frida_server_action("install", Some(&path)) {
            self.error = Some(format!("Frida server audit unavailable: {error}"));
            return;
        }
        self.submit_adb(move |client, context| {
            let push = client
                .push(&path, FRIDA_SERVER_REMOTE, Some(context.cancellation()))
                .map_err(|error| error.to_string())?;
            let chmod = client
                .shell(
                    ["chmod", "755", FRIDA_SERVER_REMOTE],
                    Some(context.cancellation()),
                )
                .map_err(|error| error.to_string())?;
            Ok(IntegrationJobResult::AdbShell(format!(
                "Installed local frida-server to {FRIDA_SERVER_REMOTE}\n{}\n{}",
                push.stdout, chmod.stdout
            )))
        });
    }

    pub(in crate::app::integrations) fn start_frida_server(&mut self) {
        if !self.integration_workbench.frida_server_authorized
            || self.integration_workbench.frida_server_confirmation != "FRIDA SERVER"
        {
            self.error = Some("Acknowledge device authorization and type FRIDA SERVER".to_owned());
            return;
        }
        if let Err(error) = self.audit_frida_server_action("start", None) {
            self.error = Some(format!("Frida server audit unavailable: {error}"));
            return;
        }
        self.submit_adb(|client, context| {
            // `su 0` receives argv directly; no command string, redirection or shell operators.
            client
                .shell(
                    ["su", "0", FRIDA_SERVER_REMOTE, "-D"],
                    Some(context.cancellation()),
                )
                .map(|output| IntegrationJobResult::AdbShell(output.stdout))
                .map_err(|error| error.to_string())
        });
    }

    pub(in crate::app::integrations) fn probe_frida_server(&mut self) {
        self.submit_adb(|client, context| {
            let abi = client
                .shell(
                    ["getprop", "ro.product.cpu.abi"],
                    Some(context.cancellation()),
                )
                .map_err(|error| error.to_string())?;
            let root = client
                .shell(["id"], Some(context.cancellation()))
                .map_err(|error| error.to_string())?;
            let server = client.shell(
                [FRIDA_SERVER_REMOTE, "--version"],
                Some(context.cancellation()),
            );
            let (server_version, server_detail) = match server {
                Ok(output) => {
                    let version = output.stdout.trim().to_owned();
                    (Some(version.clone()), version)
                }
                Err(error) => (None, format!("unavailable: {error}")),
            };
            let abi = abi.stdout.trim().to_owned();
            let identity = root.stdout.trim().to_owned();
            Ok(IntegrationJobResult::FridaServerProbe {
                detail: format!(
                    "ABI: {abi}\nIdentity: {identity}\nFreeOrBit server: {server_detail}"
                ),
                abi,
                identity,
                server_version,
            })
        });
    }

    pub(in crate::app::integrations) fn cleanup_frida_server(&mut self) {
        if !self.integration_workbench.frida_server_authorized
            || self.integration_workbench.frida_server_confirmation != "FRIDA SERVER"
        {
            self.error = Some("Acknowledge device authorization and type FRIDA SERVER".to_owned());
            return;
        }
        if let Err(error) = self.audit_frida_server_action("stop_cleanup", None) {
            self.error = Some(format!("Frida server audit unavailable: {error}"));
            return;
        }
        self.submit_adb(|client, context| {
            let stop = client.shell(
                ["pkill", "-f", FRIDA_SERVER_REMOTE],
                Some(context.cancellation()),
            );
            let remove = client
                .shell(
                    ["rm", "-f", FRIDA_SERVER_REMOTE],
                    Some(context.cancellation()),
                )
                .map_err(|error| error.to_string())?;
            Ok(IntegrationJobResult::AdbShell(format!(
                "Stopped/cleaned FreeOrBit Frida server only.\nStop: {}\nRemove: {}",
                stop.map_or_else(|error| error.to_string(), |output| output.stdout),
                remove.stdout
            )))
        });
    }

    pub(in crate::app::integrations) fn audit_frida_server_action(
        &self,
        action: &str,
        local_path: Option<&Path>,
    ) -> Result<(), String> {
        let serial = self
            .integration_workbench
            .adb_selected_device
            .and_then(|index| self.integration_workbench.adb_devices.get(index))
            .map(|device| device.serial.as_str())
            .ok_or("no selected ADB device")?;
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or("LOCALAPPDATA is unavailable")?;
        let directory = local.join("FreeOrBit").join("logs");
        std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(directory.join("frida-server-audit.log"))
            .map_err(|error| error.to_string())?;
        writeln!(
            file,
            "{} action={} serial={:?} remote={:?} local={:?} client_version={:?} abi={:?} identity={:?}",
            unix_audit_timestamp()?,
            action,
            serial,
            FRIDA_SERVER_REMOTE,
            local_path.map(Path::to_path_buf),
            self.integration_workbench.frida_version,
            self.integration_workbench.frida_device_abi,
            self.integration_workbench.frida_device_identity,
        )
        .map_err(|error| error.to_string())?;
        file.flush().map_err(|error| error.to_string())
    }
}
