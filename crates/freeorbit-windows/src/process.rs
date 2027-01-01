#[cfg(windows)]
mod imp;
#[cfg(not(windows))]
mod imp {
    use std::fmt;

    use thiserror::Error;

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
            false
        }
        pub const fn writable(self) -> bool {
            false
        }
        pub const fn executable(self) -> bool {
            false
        }
        pub const fn guard(self) -> bool {
            false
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
            false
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

    pub struct ReadOnlyProcess;

    impl fmt::Debug for ReadOnlyProcess {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.debug_struct("ReadOnlyProcess").finish()
        }
    }

    impl ReadOnlyProcess {
        pub fn open(_pid: u32) -> Result<Self, ProcessError> {
            Err(ProcessError::Unsupported)
        }
        pub const fn pid(&self) -> u32 {
            0
        }
        pub fn image_path(&self) -> Result<String, ProcessError> {
            Err(ProcessError::Unsupported)
        }
        pub fn architecture(&self) -> Result<ProcessArchitecture, ProcessError> {
            Err(ProcessError::Unsupported)
        }
        pub fn modules(&self) -> Result<Vec<ModuleInfo>, ProcessError> {
            Err(ProcessError::Unsupported)
        }
        pub fn regions(&self) -> Result<Vec<MemoryRegion>, ProcessError> {
            Err(ProcessError::Unsupported)
        }
        pub fn read_at(
            &self,
            _address: u64,
            _output: &mut [u8],
        ) -> Result<ReadResult, ProcessError> {
            Err(ProcessError::Unsupported)
        }
    }

    pub const fn is_supported() -> bool {
        false
    }

    pub fn list_processes() -> Result<Vec<ProcessInfo>, ProcessError> {
        Err(ProcessError::Unsupported)
    }

    pub fn controlled_write_if_unchanged(
        _pid: u32,
        _address: u64,
        _expected: &[u8],
        _replacement: &[u8],
    ) -> Result<VerifiedWrite, ProcessError> {
        Err(ProcessError::Unsupported)
    }
}

pub use imp::*;
