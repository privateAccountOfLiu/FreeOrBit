//! Validated acquisition inputs shared by UI and background services.
pub(crate) struct ProcessAttachRequest {
    pub(crate) pid: u32,
    pub(crate) name: String,
    pub(crate) base: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct DeviceSliceRequest {
    pub(crate) path: String,
    pub(crate) offset: u64,
    pub(crate) length: u64,
}
impl DeviceSliceRequest {
    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.path.trim().is_empty() {
            return Err("Device path cannot be empty");
        }
        if self.length == 0 || self.length > 64 * 1024 * 1024 {
            return Err("Device slice length must be between 1 byte and 64 MiB");
        }
        self.offset
            .checked_add(self.length)
            .ok_or("Device slice address range overflows")?;
        Ok(())
    }
}
