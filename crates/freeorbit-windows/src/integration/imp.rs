use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_NOT_ALL_ASSIGNED, ERROR_SUCCESS, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    SetLastError,
};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_DEBUG_NAME,
    SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use super::{IntegrationError, quote_windows_argument};

mod associations;
mod registry;
pub use associations::*;

struct TokenHandle(HANDLE);

impl Drop for TokenHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: this wrapper uniquely owns a process-token handle.
            unsafe { CloseHandle(self.0) };
        }
    }
}

pub fn is_administrator() -> bool {
    // SAFETY: IsUserAnAdmin takes no borrowed arguments.
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn restart_as_administrator(
    executable: &Path,
    arguments: &[String],
) -> Result<(), IntegrationError> {
    let executable = executable_text(executable)?;
    let executable = wide(executable);
    let verb = wide("runas");
    let parameters = arguments
        .iter()
        .map(|argument| quote_windows_argument(argument))
        .collect::<Vec<_>>()
        .join(" ");
    let parameters = wide(&parameters);
    // SAFETY: all strings are null-terminated and live for the duration of the call.
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            executable.as_ptr(),
            parameters.as_ptr(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if result > 32 {
        Ok(())
    } else {
        Err(IntegrationError::ElevationCancelled)
    }
}

pub fn enable_debug_privilege() -> Result<(), IntegrationError> {
    let mut raw = ptr::null_mut();
    // SAFETY: output points to writable HANDLE storage and pseudo-process handle is valid.
    if unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut raw,
        )
    } == 0
    {
        return Err(os_error("OpenProcessToken"));
    }
    let token = TokenHandle(raw);
    let mut luid = Default::default();
    // SAFETY: SE_DEBUG_NAME is a static null-terminated string and luid is writable.
    if unsafe { LookupPrivilegeValueW(ptr::null(), SE_DEBUG_NAME, &mut luid) } == 0 {
        return Err(os_error("LookupPrivilegeValueW(SeDebugPrivilege)"));
    }
    let privileges = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES {
            Luid: luid,
            Attributes: SE_PRIVILEGE_ENABLED,
        }],
    };
    // AdjustTokenPrivileges may return success while reporting NOT_ALL_ASSIGNED via last error.
    unsafe { SetLastError(ERROR_SUCCESS) };
    // SAFETY: token and privileges remain valid for this synchronous call.
    if unsafe {
        AdjustTokenPrivileges(token.0, 0, &privileges, 0, ptr::null_mut(), ptr::null_mut())
    } == 0
    {
        return Err(os_error("AdjustTokenPrivileges(SeDebugPrivilege)"));
    }
    // SAFETY: immediately observes the documented result of AdjustTokenPrivileges.
    let status = unsafe { GetLastError() };
    if status == ERROR_NOT_ALL_ASSIGNED {
        return Err(IntegrationError::DebugPrivilegeNotAssigned);
    }
    if status != ERROR_SUCCESS {
        return Err(status_error(
            "AdjustTokenPrivileges(SeDebugPrivilege)",
            status,
        ));
    }
    Ok(())
}

fn status_error(operation: &'static str, status: u32) -> IntegrationError {
    IntegrationError::Os {
        operation,
        source: std::io::Error::from_raw_os_error(status as i32),
    }
}

fn os_error(operation: &'static str) -> IntegrationError {
    IntegrationError::Os {
        operation,
        source: std::io::Error::last_os_error(),
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

fn executable_text(executable: &Path) -> Result<&str, IntegrationError> {
    executable
        .to_str()
        .filter(|path| !path.is_empty() && !path.contains('\0'))
        .ok_or(IntegrationError::InvalidExecutablePath)
}
