#![cfg_attr(not(windows), allow(dead_code))]

mod integration;
mod process;
mod raw_device;

pub use integration::{
    AssociationStatus, IntegrationError, PRESET_EXTENSIONS, PROG_ID, apply_association_changes,
    enable_debug_privilege, is_administrator, is_open_with_registered, query_association,
    quote_windows_argument, refresh_shell_associations, register_association, register_open_with,
    remove_shared_registration, restart_as_administrator, unregister_association,
    unregister_open_with,
};
pub use process::{
    MemoryProtection, MemoryRegion, MemoryState, MemoryType, ModuleInfo, ProcessArchitecture,
    ProcessError, ProcessInfo, ReadOnlyProcess, ReadResult, VerifiedWrite,
    controlled_write_if_unchanged, is_supported, list_processes,
};
pub use raw_device::{
    ControlledDeviceWriteOptions, DeviceError, DeviceGeometry, ReadOnlyDevice, VerifiedDeviceWrite,
    controlled_write_if_unchanged as controlled_device_write_if_unchanged, normalize_device_path,
};
