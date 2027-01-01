use thiserror::Error;

pub fn normalize_device_path(input: &str) -> String {
    let value = input.trim();
    if value.starts_with(r"\\.\") || value.starts_with(r"\\?\") {
        return value.to_owned();
    }
    if value.len() == 2 && value.as_bytes()[0].is_ascii_alphabetic() && value.as_bytes()[1] == b':'
    {
        return format!(r"\\.\{value}");
    }
    if value.to_ascii_lowercase().starts_with("physicaldrive") {
        return format!(r"\\.\{value}");
    }
    value.to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceGeometry {
    pub length: u64,
    pub bytes_per_sector: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ControlledDeviceWriteOptions {
    pub lock_volume: bool,
    pub dismount_volume: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedDeviceWrite {
    pub offset: u64,
    pub bytes_written: usize,
    pub volume_locked: bool,
    pub volume_dismounted: bool,
}

#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("raw disk sessions are only available on Windows")]
    Unsupported,
    #[error("device path is empty")]
    EmptyPath,
    #[error("device range is outside the reported device length")]
    OutOfBounds,
    #[error("device range is not aligned to the {sector_size}-byte sector size")]
    Unaligned { sector_size: u32 },
    #[error("device length is unavailable")]
    LengthUnavailable,
    #[error("controlled device write must be non-empty, equal-length and at most 16 MiB")]
    InvalidWrite,
    #[error("volume dismount requires volume locking")]
    DismountRequiresLock,
    #[error("controlled device write aborted because target bytes changed since confirmation")]
    ExpectedBytesChanged,
    #[error("controlled device write verification failed")]
    WriteVerification,
    #[error("{operation} failed for {path}: {source}")]
    Os {
        operation: &'static str,
        path: String,
        #[source]
        source: std::io::Error,
    },
}

#[cfg(windows)]
mod imp;

#[cfg(not(windows))]
mod imp {
    use super::*;

    #[derive(Debug)]
    pub struct ReadOnlyDevice;

    impl ReadOnlyDevice {
        pub fn open(_path: &str) -> Result<Self, DeviceError> {
            Err(DeviceError::Unsupported)
        }

        pub const fn geometry(&self) -> DeviceGeometry {
            DeviceGeometry {
                length: 0,
                bytes_per_sector: 1,
            }
        }

        pub fn read_at(&self, _offset: u64, _output: &mut [u8]) -> Result<usize, DeviceError> {
            Err(DeviceError::Unsupported)
        }

        pub fn validate_slice(&self, _offset: u64, _length: u64) -> Result<(), DeviceError> {
            Err(DeviceError::Unsupported)
        }

        pub fn path(&self) -> &str {
            ""
        }
    }

    pub fn controlled_write_if_unchanged(
        _path: &str,
        _offset: u64,
        _expected: &[u8],
        _replacement: &[u8],
        _options: ControlledDeviceWriteOptions,
    ) -> Result<VerifiedDeviceWrite, DeviceError> {
        Err(DeviceError::Unsupported)
    }
}

pub use imp::{ReadOnlyDevice, controlled_write_if_unchanged};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_original_python_device_path_forms() {
        assert_eq!(
            normalize_device_path("PhysicalDrive0"),
            r"\\.\PhysicalDrive0"
        );
        assert_eq!(normalize_device_path("C:"), r"\\.\C:");
        assert_eq!(
            normalize_device_path(r"\\.\PhysicalDrive1"),
            r"\\.\PhysicalDrive1"
        );
        assert_eq!(
            normalize_device_path(r"\\?\Volume{abc}"),
            r"\\?\Volume{abc}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn controlled_write_rechecks_flushes_and_verifies_regular_file() {
        let path = std::env::temp_dir().join(format!(
            "freeorbit-controlled-device-write-{}-{}.bin",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::write(&path, [0x11, 0x22, 0x33, 0x44]).unwrap();
        let path_text = path.to_str().unwrap();
        let report = controlled_write_if_unchanged(
            path_text,
            1,
            &[0x22, 0x33],
            &[0xAA, 0xBB],
            ControlledDeviceWriteOptions::default(),
        )
        .unwrap();
        assert_eq!(report.offset, 1);
        assert_eq!(report.bytes_written, 2);
        assert_eq!(std::fs::read(&path).unwrap(), [0x11, 0xAA, 0xBB, 0x44]);
        assert!(matches!(
            controlled_write_if_unchanged(
                path_text,
                1,
                &[0x22, 0x33],
                &[0x55, 0x66],
                ControlledDeviceWriteOptions::default(),
            ),
            Err(DeviceError::ExpectedBytesChanged)
        ));
        std::fs::remove_file(path).unwrap();
    }
}
