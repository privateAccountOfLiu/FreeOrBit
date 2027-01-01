#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app::integrations) enum WorkbenchAction {
    RefreshDevices,
    RefreshPackages,
    RefreshProcesses,
    CaptureLog,
    RunShell,
    Pull,
    ProbeFrida,
    ListFridaProcesses,
    ChooseFridaScript,
    RunFridaScript,
    DumpFridaMemory,
    DumpFridaModuleMemory,
    RunModuleAgent,
    RunIl2CppAgent,
    ExportFridaOutput,
    ChooseFridaServer,
    ProbeFridaServer,
    InstallFridaServer,
    StartFridaServer,
    CleanupFridaServer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app::integrations) enum JobBackend {
    Adb,
    Frida,
}

#[derive(Default)]
pub(in crate::app::integrations) struct WorkbenchActions {
    pub(in crate::app::integrations) operation: Option<WorkbenchAction>,
    pub(in crate::app::integrations) cancel: Option<JobBackend>,
    pub(in crate::app::integrations) settings_changed: bool,
}

impl WorkbenchActions {
    pub(in crate::app::integrations) fn request(&mut self, action: WorkbenchAction) {
        self.operation.get_or_insert(action);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workbench_dispatch_accepts_one_operation_per_frame() {
        let mut actions = WorkbenchActions::default();
        actions.request(WorkbenchAction::RefreshDevices);
        actions.request(WorkbenchAction::RunFridaScript);
        actions.cancel = Some(JobBackend::Frida);
        assert_eq!(actions.operation, Some(WorkbenchAction::RefreshDevices));
        assert_eq!(actions.cancel, Some(JobBackend::Frida));
    }
}
