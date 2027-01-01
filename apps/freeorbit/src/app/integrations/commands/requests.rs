use crate::app::integrations::workbench::IntegrationJobResult;
use freeorbit_adb::AdbClient;
use freeorbit_core::JobContext;
use freeorbit_frida::FridaClient;

/// Read-only Android operations. This payload contains no UI state or native
/// handles, so a future non-GUI caller can use the same bounded job path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app::integrations) enum AdbInspection {
    Devices,
    Packages,
    Processes,
    Logcat { lines: usize },
}

impl AdbInspection {
    pub(super) fn validate(self) -> Result<Self, String> {
        if let Self::Logcat { lines } = self
            && !(1..=10_000).contains(&lines)
        {
            return Err("ADB log line count must be 1..=10000".to_owned());
        }
        Ok(self)
    }

    pub(super) fn execute(
        self,
        client: AdbClient,
        context: &JobContext,
    ) -> Result<IntegrationJobResult, String> {
        match self.validate()? {
            Self::Devices => client
                .devices(Some(context.cancellation()))
                .map(IntegrationJobResult::AdbDevices),
            Self::Packages => client
                .packages(false, Some(context.cancellation()))
                .map(IntegrationJobResult::AdbPackages),
            Self::Processes => client
                .processes(Some(context.cancellation()))
                .map(IntegrationJobResult::AdbProcesses),
            Self::Logcat { lines } => client
                .logcat(lines, Some(context.cancellation()))
                .map(|output| IntegrationJobResult::AdbShell(output.stdout)),
        }
        .map_err(|error| error.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app::integrations) enum FridaInspection {
    Version,
    Processes,
}

impl FridaInspection {
    pub(super) fn execute(
        self,
        client: FridaClient,
        context: &JobContext,
    ) -> Result<IntegrationJobResult, String> {
        match self {
            Self::Version => client
                .version(Some(context.cancellation()))
                .map(IntegrationJobResult::FridaVersion),
            Self::Processes => client
                .processes(false, Some(context.cancellation()))
                .map(IntegrationJobResult::FridaProcesses),
        }
        .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adb_log_request_rejects_unbounded_counts() {
        assert!(AdbInspection::Logcat { lines: 0 }.validate().is_err());
        assert!(AdbInspection::Logcat { lines: 10_001 }.validate().is_err());
        assert_eq!(
            AdbInspection::Logcat { lines: 500 }.validate(),
            Ok(AdbInspection::Logcat { lines: 500 })
        );
    }

    #[test]
    fn read_only_requests_are_copyable_without_app_state() {
        let adb = AdbInspection::Devices;
        let frida = FridaInspection::Processes;
        assert_eq!(adb, AdbInspection::Devices);
        assert_eq!(frida, FridaInspection::Processes);
    }
}
