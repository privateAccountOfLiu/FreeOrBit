use std::ffi::c_void;
use std::fmt;
use std::mem::size_of;

use thiserror::Error;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Diagnostics::Debug::{
    FlushInstructionCache, ReadProcessMemory, WriteProcessMemory,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W,
    Process32FirstW, Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_FREE, MEM_IMAGE, MEM_MAPPED, MEM_PRIVATE, MEM_RESERVE,
    MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOPY, VirtualQueryEx,
};
use windows_sys::Win32::System::SystemInformation::{
    IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_AMD64, IMAGE_FILE_MACHINE_ARM, IMAGE_FILE_MACHINE_ARM64,
    IMAGE_FILE_MACHINE_I386, IMAGE_FILE_MACHINE_UNKNOWN,
};
use windows_sys::Win32::System::Threading::{
    IsWow64Process2, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION,
    PROCESS_VM_READ, PROCESS_VM_WRITE, QueryFullProcessImageNameW,
};

const MAX_CONTROLLED_WRITE: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessArchitecture {
    X86,
    X86_64,
    Arm32,
    Arm64,
    Unknown(u16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub image_path: Option<String>,
    pub architecture: Option<ProcessArchitecture>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleInfo {
    pub base: u64,
    pub size: u64,
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryState {
    Commit,
    Reserve,
    Free,
    Unknown(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryType {
    Image,
    Mapped,
    Private,
    None,
    Unknown(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryProtection(pub u32);

impl MemoryProtection {
    pub const fn readable(self) -> bool {
        if self.guard() || self.0 & PAGE_NOACCESS != 0 {
            return false;
        }
        matches!(
            self.0 & 0xff,
            PAGE_READONLY
                | PAGE_READWRITE
                | PAGE_WRITECOPY
                | PAGE_EXECUTE_READ
                | PAGE_EXECUTE_READWRITE
                | PAGE_EXECUTE_WRITECOPY
        )
    }

    pub const fn writable(self) -> bool {
        matches!(
            self.0 & 0xff,
            PAGE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
        )
    }

    pub const fn executable(self) -> bool {
        matches!(
            self.0 & 0xff,
            PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
        )
    }

    pub const fn guard(self) -> bool {
        self.0 & PAGE_GUARD != 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryRegion {
    pub start: u64,
    pub size: u64,
    pub allocation_base: u64,
    pub state: MemoryState,
    pub protection: MemoryProtection,
    pub kind: MemoryType,
}

impl MemoryRegion {
    pub const fn end(&self) -> u64 {
        self.start.saturating_add(self.size)
    }

    pub const fn readable(&self) -> bool {
        matches!(self.state, MemoryState::Commit) && self.protection.readable()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadResult {
    pub bytes_read: usize,
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedWrite {
    pub address: u64,
    pub bytes_written: usize,
    pub executable: bool,
}

#[derive(Debug, Error)]
pub enum ProcessError {
    #[error("process sessions are only available on Windows")]
    Unsupported,
    #[error("invalid process id")]
    InvalidPid,
    #[error("virtual address overflow")]
    AddressOverflow,
    #[error("virtual address is not in a readable committed region")]
    UnreadableAddress,
    #[error("target process is no longer available")]
    Disconnected,
    #[error("controlled write must be non-empty, equal-length and at most 1 MiB")]
    InvalidWrite,
    #[error("controlled write target is not a committed writable region")]
    UnwritableAddress,
    #[error("controlled write aborted because target bytes changed since confirmation")]
    ExpectedBytesChanged,
    #[error("controlled write verification failed")]
    WriteVerification,
    #[error("{operation} failed: {source}")]
    Os {
        operation: &'static str,
        #[source]
        source: std::io::Error,
    },
}

pub fn controlled_write_if_unchanged(
    pid: u32,
    address: u64,
    expected: &[u8],
    replacement: &[u8],
) -> Result<VerifiedWrite, ProcessError> {
    if pid == 0 {
        return Err(ProcessError::InvalidPid);
    }
    if expected.is_empty()
        || expected.len() != replacement.len()
        || replacement.len() > MAX_CONTROLLED_WRITE
    {
        return Err(ProcessError::InvalidWrite);
    }
    let start = usize::try_from(address).map_err(|_| ProcessError::AddressOverflow)?;
    let end = start
        .checked_add(replacement.len())
        .ok_or(ProcessError::AddressOverflow)?;
    // SAFETY: OpenProcess receives a plain PID and the handle is not inherited. Unlike
    // ReadOnlyProcess this short-lived handle exists only for one confirmed transaction.
    let handle = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION
                | PROCESS_VM_READ
                | PROCESS_VM_WRITE
                | PROCESS_VM_OPERATION,
            0,
            pid,
        )
    };
    let handle = OwnedHandle::new(handle, "OpenProcess(controlled-write)")?;
    let mut info = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: info is a valid output structure and the handle remains owned here.
    let queried = unsafe {
        VirtualQueryEx(
            handle.0,
            start as *const c_void,
            &mut info,
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    let region_start = info.BaseAddress as usize;
    let region_end = region_start.saturating_add(info.RegionSize);
    let protection = MemoryProtection(info.Protect);
    if queried == 0
        || info.State != MEM_COMMIT
        || !protection.readable()
        || !protection.writable()
        || start < region_start
        || end > region_end
    {
        return Err(ProcessError::UnwritableAddress);
    }
    let mut current = vec![0_u8; expected.len()];
    read_exact_handle(&handle, start, &mut current)?;
    if current != expected {
        return Err(ProcessError::ExpectedBytesChanged);
    }
    let mut written = 0_usize;
    // SAFETY: replacement is readable for its length, the target span was checked against a
    // committed writable region, and Windows reports the exact byte count.
    let ok = unsafe {
        WriteProcessMemory(
            handle.0,
            start as *mut c_void,
            replacement.as_ptr().cast(),
            replacement.len(),
            &mut written,
        )
    };
    if ok == 0 || written != replacement.len() {
        return Err(os_error("WriteProcessMemory"));
    }
    if protection.executable() {
        // SAFETY: the handle and written address range remain valid for this transaction.
        if unsafe { FlushInstructionCache(handle.0, start as *const c_void, replacement.len()) }
            == 0
        {
            return Err(os_error("FlushInstructionCache"));
        }
    }
    let mut verified = vec![0_u8; replacement.len()];
    read_exact_handle(&handle, start, &mut verified)?;
    if verified != replacement {
        return Err(ProcessError::WriteVerification);
    }
    Ok(VerifiedWrite {
        address,
        bytes_written: written,
        executable: protection.executable(),
    })
}

fn read_exact_handle(
    handle: &OwnedHandle,
    address: usize,
    output: &mut [u8],
) -> Result<(), ProcessError> {
    let mut read = 0_usize;
    // SAFETY: output is writable, the handle is valid, and the caller checked the address span.
    let ok = unsafe {
        ReadProcessMemory(
            handle.0,
            address as *const c_void,
            output.as_mut_ptr().cast(),
            output.len(),
            &mut read,
        )
    };
    if ok == 0 || read != output.len() {
        return Err(os_error("ReadProcessMemory(controlled-write)"));
    }
    Ok(())
}

struct OwnedHandle(HANDLE);

unsafe impl Send for OwnedHandle {}
unsafe impl Sync for OwnedHandle {}

impl OwnedHandle {
    fn new(handle: HANDLE, operation: &'static str) -> Result<Self, ProcessError> {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            Err(os_error(operation))
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed exactly once here.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

pub struct ReadOnlyProcess {
    pid: u32,
    handle: OwnedHandle,
}

impl fmt::Debug for ReadOnlyProcess {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReadOnlyProcess")
            .field("pid", &self.pid)
            .field("access", &"query + read only")
            .finish()
    }
}

impl ReadOnlyProcess {
    pub fn open(pid: u32) -> Result<Self, ProcessError> {
        if pid == 0 {
            return Err(ProcessError::InvalidPid);
        }
        // SAFETY: OpenProcess is called with a valid PID value and no inherited handle.
        // Access intentionally excludes VM_WRITE and VM_OPERATION.
        let handle =
            unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid) };
        Ok(Self {
            pid,
            handle: OwnedHandle::new(handle, "OpenProcess(read-only)")?,
        })
    }

    pub const fn pid(&self) -> u32 {
        self.pid
    }

    pub fn image_path(&self) -> Result<String, ProcessError> {
        let mut buffer = vec![0_u16; 32_768];
        let mut length = u32::try_from(buffer.len()).expect("path buffer fits u32");
        // SAFETY: buffer is writable for `length` UTF-16 units and handle remains valid.
        let ok = unsafe {
            QueryFullProcessImageNameW(self.handle.0, 0, buffer.as_mut_ptr(), &mut length)
        };
        if ok == 0 {
            return Err(os_error("QueryFullProcessImageNameW"));
        }
        Ok(String::from_utf16_lossy(&buffer[..length as usize]))
    }

    pub fn architecture(&self) -> Result<ProcessArchitecture, ProcessError> {
        let mut process_machine: IMAGE_FILE_MACHINE = IMAGE_FILE_MACHINE_UNKNOWN;
        let mut native_machine: IMAGE_FILE_MACHINE = IMAGE_FILE_MACHINE_UNKNOWN;
        // SAFETY: output pointers reference initialized local variables.
        let ok =
            unsafe { IsWow64Process2(self.handle.0, &mut process_machine, &mut native_machine) };
        if ok == 0 {
            return Err(os_error("IsWow64Process2"));
        }
        let machine = if process_machine == IMAGE_FILE_MACHINE_UNKNOWN {
            native_machine
        } else {
            process_machine
        };
        Ok(architecture(machine))
    }

    pub fn modules(&self) -> Result<Vec<ModuleInfo>, ProcessError> {
        module_snapshot(self.pid)
    }

    pub fn regions(&self) -> Result<Vec<MemoryRegion>, ProcessError> {
        let mut regions = Vec::new();
        let mut address = 0_usize;
        loop {
            let mut info = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: info points to a correctly sized output structure; handle is valid.
            let result = unsafe {
                VirtualQueryEx(
                    self.handle.0,
                    address as *const c_void,
                    &mut info,
                    size_of::<MEMORY_BASIC_INFORMATION>(),
                )
            };
            if result == 0 {
                break;
            }
            let start = info.BaseAddress as usize;
            let size = info.RegionSize;
            if size == 0 {
                break;
            }
            regions.push(MemoryRegion {
                start: start as u64,
                size: size as u64,
                allocation_base: info.AllocationBase as usize as u64,
                state: memory_state(info.State),
                protection: MemoryProtection(info.Protect),
                kind: memory_type(info.Type),
            });
            let next = start
                .checked_add(size)
                .ok_or(ProcessError::AddressOverflow)?;
            if next <= address {
                break;
            }
            address = next;
        }
        Ok(regions)
    }

    pub fn read_at(&self, address: u64, output: &mut [u8]) -> Result<ReadResult, ProcessError> {
        if output.is_empty() {
            return Ok(ReadResult {
                bytes_read: 0,
                complete: true,
            });
        }
        let address = usize::try_from(address).map_err(|_| ProcessError::AddressOverflow)?;
        let mut read = 0_usize;
        // SAFETY: output is writable for its length; the process handle is valid. Windows
        // reports partial-copy behavior through the byte count and return value.
        let ok = unsafe {
            ReadProcessMemory(
                self.handle.0,
                address as *const c_void,
                output.as_mut_ptr().cast(),
                output.len(),
                &mut read,
            )
        };
        if ok == 0 && read == 0 {
            let error = std::io::Error::last_os_error();
            return Err(ProcessError::Os {
                operation: "ReadProcessMemory",
                source: error,
            });
        }
        Ok(ReadResult {
            bytes_read: read,
            complete: read == output.len(),
        })
    }
}

pub const fn is_supported() -> bool {
    true
}

pub fn list_processes() -> Result<Vec<ProcessInfo>, ProcessError> {
    // SAFETY: system snapshot call has no borrowed inputs.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    let snapshot = OwnedHandle::new(snapshot, "CreateToolhelp32Snapshot(processes)")?;
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut processes = Vec::new();
    // SAFETY: entry is a writable, correctly sized structure.
    let mut has_entry = unsafe { Process32FirstW(snapshot.0, &mut entry) } != 0;
    while has_entry {
        let pid = entry.th32ProcessID;
        let name = wide_array(&entry.szExeFile);
        let details = ReadOnlyProcess::open(pid).ok();
        let image_path = details
            .as_ref()
            .and_then(|process| process.image_path().ok());
        let architecture = details
            .as_ref()
            .and_then(|process| process.architecture().ok());
        processes.push(ProcessInfo {
            pid,
            parent_pid: entry.th32ParentProcessID,
            name,
            image_path,
            architecture,
        });
        // SAFETY: entry remains writable and snapshot is valid.
        has_entry = unsafe { Process32NextW(snapshot.0, &mut entry) } != 0;
    }
    let error = std::io::Error::last_os_error();
    if error.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
        return Err(ProcessError::Os {
            operation: "Process32NextW",
            source: error,
        });
    }
    processes.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
            .then(left.pid.cmp(&right.pid))
    });
    Ok(processes)
}

fn module_snapshot(pid: u32) -> Result<Vec<ModuleInfo>, ProcessError> {
    // SAFETY: snapshot inputs are plain values.
    let snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) };
    let snapshot = OwnedHandle::new(snapshot, "CreateToolhelp32Snapshot(modules)")?;
    let mut entry = MODULEENTRY32W {
        dwSize: size_of::<MODULEENTRY32W>() as u32,
        ..Default::default()
    };
    let mut modules = Vec::new();
    // SAFETY: entry is writable and correctly sized.
    let mut has_entry = unsafe { Module32FirstW(snapshot.0, &mut entry) } != 0;
    while has_entry {
        modules.push(ModuleInfo {
            base: entry.modBaseAddr as usize as u64,
            size: entry.modBaseSize as u64,
            name: wide_array(&entry.szModule),
            path: wide_array(&entry.szExePath),
        });
        // SAFETY: entry remains writable and snapshot is valid.
        has_entry = unsafe { Module32NextW(snapshot.0, &mut entry) } != 0;
    }
    Ok(modules)
}

fn architecture(machine: IMAGE_FILE_MACHINE) -> ProcessArchitecture {
    match machine {
        IMAGE_FILE_MACHINE_I386 => ProcessArchitecture::X86,
        IMAGE_FILE_MACHINE_AMD64 => ProcessArchitecture::X86_64,
        IMAGE_FILE_MACHINE_ARM => ProcessArchitecture::Arm32,
        IMAGE_FILE_MACHINE_ARM64 => ProcessArchitecture::Arm64,
        other => ProcessArchitecture::Unknown(other),
    }
}

fn memory_state(state: u32) -> MemoryState {
    match state {
        MEM_COMMIT => MemoryState::Commit,
        MEM_RESERVE => MemoryState::Reserve,
        MEM_FREE => MemoryState::Free,
        other => MemoryState::Unknown(other),
    }
}

fn memory_type(kind: u32) -> MemoryType {
    match kind {
        MEM_IMAGE => MemoryType::Image,
        MEM_MAPPED => MemoryType::Mapped,
        MEM_PRIVATE => MemoryType::Private,
        0 => MemoryType::None,
        other => MemoryType::Unknown(other),
    }
}

fn wide_array<const N: usize>(value: &[u16; N]) -> String {
    let length = value.iter().position(|unit| *unit == 0).unwrap_or(N);
    String::from_utf16_lossy(&value[..length])
}

fn os_error(operation: &'static str) -> ProcessError {
    ProcessError::Os {
        operation,
        source: std::io::Error::last_os_error(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protection_flags_expose_rwx_and_guard() {
        assert!(MemoryProtection(PAGE_READONLY).readable());
        assert!(MemoryProtection(PAGE_READWRITE).writable());
        assert!(MemoryProtection(PAGE_EXECUTE_READ).executable());
        assert!(!MemoryProtection(PAGE_NOACCESS).readable());
        assert!(!MemoryProtection(PAGE_READWRITE | PAGE_GUARD).readable());
    }

    #[test]
    fn can_enumerate_and_read_own_process_without_write_rights() {
        let processes = list_processes().unwrap();
        assert!(
            processes
                .iter()
                .any(|process| process.pid == std::process::id())
        );
        let process = ReadOnlyProcess::open(std::process::id()).unwrap();
        assert_eq!(process.pid(), std::process::id());
        assert!(!process.image_path().unwrap().is_empty());
        assert!(!process.regions().unwrap().is_empty());
        let value = 0xA5A5_5A5A_u32;
        let address = (&value as *const u32) as usize as u64;
        let mut output = [0_u8; 4];
        let result = process.read_at(address, &mut output).unwrap();
        assert!(result.complete);
        assert_eq!(output, value.to_ne_bytes());
    }

    #[test]
    fn controlled_write_checks_expected_bytes_and_verifies_own_buffer() {
        let mut buffer = Box::new([0x11_u8, 0x22, 0x33, 0x44]);
        let address = buffer.as_mut_ptr() as usize as u64;
        let report = controlled_write_if_unchanged(
            std::process::id(),
            address,
            &[0x11, 0x22],
            &[0xAA, 0xBB],
        )
        .unwrap();
        assert_eq!(&buffer[..], &[0xAA, 0xBB, 0x33, 0x44]);
        assert_eq!(report.bytes_written, 2);
        assert!(matches!(
            controlled_write_if_unchanged(
                std::process::id(),
                address,
                &[0x11, 0x22],
                &[0xCC, 0xDD]
            ),
            Err(ProcessError::ExpectedBytesChanged)
        ));
        controlled_write_if_unchanged(std::process::id(), address, &[0xAA, 0xBB], &[0x11, 0x22])
            .unwrap();
        assert_eq!(&buffer[..], &[0x11, 0x22, 0x33, 0x44]);
    }
}
