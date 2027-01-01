use crate::app::FreeOrBitApp;
use crate::app::integrations::workbench::IntegrationJobResult;
use std::path::Path;

use super::AdbInspection;

impl FreeOrBitApp {
    pub(in crate::app::integrations) fn refresh_adb_devices(&mut self) {
        self.submit_adb_inspection(AdbInspection::Devices);
    }

    pub(in crate::app::integrations) fn refresh_adb_packages(&mut self) {
        self.submit_adb_inspection(AdbInspection::Packages);
    }

    pub(in crate::app::integrations) fn refresh_adb_processes(&mut self) {
        self.submit_adb_inspection(AdbInspection::Processes);
    }

    pub(in crate::app::integrations) fn capture_adb_log(&mut self) {
        self.submit_adb_inspection(AdbInspection::Logcat { lines: 500 });
    }

    pub(in crate::app::integrations) fn run_adb_shell(&mut self) {
        let arguments = self
            .integration_workbench
            .adb_shell_argv
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if arguments.is_empty() {
            self.error = Some("ADB shell argv is empty".to_owned());
            return;
        }
        self.submit_adb(move |client, context| {
            client
                .shell(arguments, Some(context.cancellation()))
                .map(|output| IntegrationJobResult::AdbShell(output.stdout))
                .map_err(|error| error.to_string())
        });
    }

    pub(in crate::app::integrations) fn pull_adb_file(&mut self) {
        let remote = self.integration_workbench.adb_remote_path.trim().to_owned();
        if remote.is_empty() {
            self.error = Some("Remote device path is empty".to_owned());
            return;
        }
        let suggested = Path::new(&remote)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("android-pull.bin");
        let Some(local) = rfd::FileDialog::new().set_file_name(suggested).save_file() else {
            return;
        };
        let result_path = local.clone();
        self.submit_adb(move |client, context| {
            stage_adb_pull(&local, |temporary| {
                client
                    .pull(&remote, temporary, Some(context.cancellation()))
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            })?;
            Ok(IntegrationJobResult::AdbPull(result_path))
        });
    }
}

fn stage_adb_pull(
    destination: &Path,
    pull: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let parent = destination
        .parent()
        .ok_or("ADB pull destination has no parent")?;
    let temporary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|error| error.to_string())?
        .into_temp_path();
    pull(&temporary)?;
    temporary
        .persist(destination)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_adb_pull_preserves_existing_destination() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("existing.bin");
        std::fs::write(&destination, b"original").unwrap();
        let result = stage_adb_pull(&destination, |temporary| {
            std::fs::write(temporary, b"partial").unwrap();
            Err("device disconnected".to_owned())
        });
        assert_eq!(result, Err("device disconnected".to_owned()));
        assert_eq!(std::fs::read(&destination).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn completed_adb_pull_replaces_existing_destination() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("existing.bin");
        std::fs::write(&destination, b"original").unwrap();
        stage_adb_pull(&destination, |temporary| {
            std::fs::write(temporary, b"complete").map_err(|error| error.to_string())
        })
        .unwrap();
        assert_eq!(std::fs::read(&destination).unwrap(), b"complete");
    }
}
