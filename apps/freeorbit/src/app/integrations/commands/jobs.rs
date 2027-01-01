use crate::app::FreeOrBitApp;
use crate::app::integrations::workbench::IntegrationJobResult;
use freeorbit_adb::AdbClient;
use freeorbit_core::{JobKind, JobOwner};
use freeorbit_frida::FridaClient;

use super::{AdbInspection, FridaInspection};

impl FreeOrBitApp {
    pub(in crate::app::integrations) fn submit_adb_inspection(&mut self, request: AdbInspection) {
        match request.validate() {
            Ok(request) => self.submit_adb(move |client, context| request.execute(client, context)),
            Err(error) => self.error = Some(error),
        }
    }

    pub(in crate::app::integrations) fn submit_frida_inspection(
        &mut self,
        request: FridaInspection,
    ) {
        self.submit_frida(move |client, context| request.execute(client, context));
    }

    pub(in crate::app::integrations) fn adb_client(&self) -> Result<AdbClient, String> {
        let serial = self
            .integration_workbench
            .adb_selected_device
            .and_then(|index| self.integration_workbench.adb_devices.get(index))
            .map(|device| device.serial.clone());
        AdbClient::new(self.integration_workbench.adb_executable.trim())
            .map(|client| client.with_serial(serial))
            .map_err(|error| error.to_string())
    }

    pub(in crate::app::integrations) fn submit_adb(
        &mut self,
        task: impl FnOnce(
            AdbClient,
            &freeorbit_core::JobContext,
        ) -> Result<IntegrationJobResult, String>
        + Send
        + 'static,
    ) {
        if let Some(id) = self.integration_workbench.adb_job.take() {
            self.jobs.cancel(id);
        }
        let client = match self.adb_client() {
            Ok(client) => client,
            Err(error) => {
                self.error = Some(format!("ADB: {error}"));
                return;
            }
        };
        let owner = JobOwner {
            session_id: self.current().session_id,
            revision: self.current().document.revision(),
            source_generation: self.current().document.source_generation(),
        };
        match self
            .jobs
            .submit(JobKind::Other, owner, move |context| task(client, &context))
        {
            Ok(id) => {
                self.integration_workbench.adb_job = Some(id);
                self.integration_workbench.adb_output = "Running ADB command…".to_owned();
                self.error = None;
            }
            Err(error) => self.error = Some(format!("ADB: {error}")),
        }
    }

    pub(in crate::app::integrations) fn frida_client(&self) -> Result<FridaClient, String> {
        let device = self
            .integration_workbench
            .adb_selected_device
            .and_then(|index| self.integration_workbench.adb_devices.get(index))
            .map(|device| device.serial.clone());
        FridaClient::new(self.integration_workbench.frida_executable.trim())
            .map(|client| client.with_device(device))
            .map_err(|error| error.to_string())
    }

    pub(in crate::app::integrations) fn submit_frida(
        &mut self,
        task: impl FnOnce(
            FridaClient,
            &freeorbit_core::JobContext,
        ) -> Result<IntegrationJobResult, String>
        + Send
        + 'static,
    ) {
        if let Some(id) = self.integration_workbench.frida_job.take() {
            self.jobs.cancel(id);
        }
        let client = match self.frida_client() {
            Ok(client) => client,
            Err(error) => {
                self.error = Some(format!("Frida: {error}"));
                return;
            }
        };
        let owner = JobOwner {
            session_id: self.current().session_id,
            revision: self.current().document.revision(),
            source_generation: self.current().document.source_generation(),
        };
        match self
            .jobs
            .submit(JobKind::Other, owner, move |context| task(client, &context))
        {
            Ok(id) => self.integration_workbench.frida_job = Some(id),
            Err(error) => self.error = Some(format!("Frida: {error}")),
        }
    }
}
