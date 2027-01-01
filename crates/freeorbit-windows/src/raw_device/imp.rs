use std::ffi::c_void;
use std::mem::size_of;
use std::ptr;
use std::sync::Mutex;

use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_BEGIN, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FlushFileBuffers, GetFileSizeEx, OPEN_EXISTING, ReadFile, SetFilePointerEx, WriteFile,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{
    DISK_GEOMETRY_EX, FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, FSCTL_UNLOCK_VOLUME,
    GET_LENGTH_INFORMATION, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, IOCTL_DISK_GET_LENGTH_INFO,
};

use super::{
    ControlledDeviceWriteOptions, DeviceError, DeviceGeometry, VerifiedDeviceWrite,
    normalize_device_path,
};

const MAX_CONTROLLED_DEVICE_WRITE: usize = 16 * 1024 * 1024;

struct OwnedHandle(HANDLE);

unsafe impl Send for OwnedHandle {}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: this instance uniquely owns the valid handle.
            unsafe { CloseHandle(self.0) };
        }
    }
}

pub struct ReadOnlyDevice {
    handle: Mutex<OwnedHandle>,
    path: String,
    geometry: DeviceGeometry,
}

impl std::fmt::Debug for ReadOnlyDevice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ReadOnlyDevice")
            .field("path", &self.path)
            .field("geometry", &self.geometry)
            .finish_non_exhaustive()
    }
}

impl ReadOnlyDevice {
    pub fn open(path: &str) -> Result<Self, DeviceError> {
        let path = normalize_device_path(path);
        if path.is_empty() {
            return Err(DeviceError::EmptyPath);
        }
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        // SAFETY: wide is null-terminated; remaining pointer arguments are null by contract.
        let raw = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(os_error("CreateFileW", &path));
        }
        let handle = OwnedHandle(raw);
        let geometry = query_geometry(handle.0, &path)?;
        Ok(Self {
            handle: Mutex::new(handle),
            path,
            geometry,
        })
    }

    pub const fn geometry(&self) -> DeviceGeometry {
        self.geometry
    }

    pub fn path(&self) -> &str {
        &self.path
    }

    pub fn validate_slice(&self, offset: u64, length: u64) -> Result<(), DeviceError> {
        let end = offset.checked_add(length).ok_or(DeviceError::OutOfBounds)?;
        if end > self.geometry.length {
            return Err(DeviceError::OutOfBounds);
        }
        let sector = u64::from(self.geometry.bytes_per_sector.max(1));
        if !offset.is_multiple_of(sector) || !length.is_multiple_of(sector) {
            return Err(DeviceError::Unaligned {
                sector_size: self.geometry.bytes_per_sector,
            });
        }
        Ok(())
    }

    pub fn read_at(&self, offset: u64, output: &mut [u8]) -> Result<usize, DeviceError> {
        if offset > self.geometry.length {
            return Err(DeviceError::OutOfBounds);
        }
        let target = output.len().min((self.geometry.length - offset) as usize);
        if target == 0 {
            return Ok(0);
        }
        let sector = u64::from(self.geometry.bytes_per_sector.max(1));
        if !offset.is_multiple_of(sector) || !(target as u64).is_multiple_of(sector) {
            return Err(DeviceError::Unaligned {
                sector_size: self.geometry.bytes_per_sector,
            });
        }
        let handle = self.handle.lock().map_err(|_| DeviceError::Os {
            operation: "lock device handle",
            path: self.path.clone(),
            source: std::io::Error::other("device handle lock poisoned"),
        })?;
        let offset = i64::try_from(offset).map_err(|_| DeviceError::OutOfBounds)?;
        // SAFETY: handle is valid and exclusively locked; the output pointer is writable.
        if unsafe { SetFilePointerEx(handle.0, offset, ptr::null_mut(), FILE_BEGIN) } == 0 {
            return Err(os_error("SetFilePointerEx", &self.path));
        }
        let mut read = 0_u32;
        let requested = u32::try_from(target).unwrap_or(u32::MAX);
        // SAFETY: output is valid for requested bytes; handle remains locked and valid.
        if unsafe {
            ReadFile(
                handle.0,
                output.as_mut_ptr(),
                requested,
                &mut read,
                ptr::null_mut(),
            )
        } == 0
        {
            return Err(os_error("ReadFile", &self.path));
        }
        Ok(read as usize)
    }
}

pub fn controlled_write_if_unchanged(
    path: &str,
    offset: u64,
    expected: &[u8],
    replacement: &[u8],
    options: ControlledDeviceWriteOptions,
) -> Result<VerifiedDeviceWrite, DeviceError> {
    if expected.is_empty()
        || expected.len() != replacement.len()
        || expected.len() > MAX_CONTROLLED_DEVICE_WRITE
    {
        return Err(DeviceError::InvalidWrite);
    }
    if options.dismount_volume && !options.lock_volume {
        return Err(DeviceError::DismountRequiresLock);
    }
    let path = normalize_device_path(path);
    if path.is_empty() {
        return Err(DeviceError::EmptyPath);
    }
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: wide is null-terminated and this short-lived handle is never exposed.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(os_error("CreateFileW(controlled-write)", &path));
    }
    let handle = OwnedHandle(raw);
    let geometry = query_geometry(handle.0, &path)?;
    validate_range(geometry, offset, expected.len() as u64)?;

    let mut volume_locked = false;
    if options.lock_volume {
        device_control(handle.0, FSCTL_LOCK_VOLUME, "FSCTL_LOCK_VOLUME", &path)?;
        volume_locked = true;
    }
    let mut volume_dismounted = false;
    if options.dismount_volume {
        if let Err(error) = device_control(
            handle.0,
            FSCTL_DISMOUNT_VOLUME,
            "FSCTL_DISMOUNT_VOLUME",
            &path,
        ) {
            let _ = device_control(handle.0, FSCTL_UNLOCK_VOLUME, "FSCTL_UNLOCK_VOLUME", &path);
            return Err(error);
        }
        volume_dismounted = true;
    }

    let result = (|| {
        let mut current = vec![0_u8; expected.len()];
        read_exact(handle.0, offset, &mut current, &path)?;
        if current != expected {
            return Err(DeviceError::ExpectedBytesChanged);
        }
        seek(handle.0, offset, &path)?;
        let mut written = 0_u32;
        // SAFETY: replacement is readable for its bounded size and handle is valid.
        if unsafe {
            WriteFile(
                handle.0,
                replacement.as_ptr(),
                replacement.len() as u32,
                &mut written,
                ptr::null_mut(),
            )
        } == 0
            || written as usize != replacement.len()
        {
            return Err(os_error("WriteFile(controlled-write)", &path));
        }
        // SAFETY: handle is a valid writable file/device handle.
        if unsafe { FlushFileBuffers(handle.0) } == 0 {
            return Err(os_error("FlushFileBuffers", &path));
        }
        let mut verified = vec![0_u8; replacement.len()];
        read_exact(handle.0, offset, &mut verified, &path)?;
        if verified != replacement {
            return Err(DeviceError::WriteVerification);
        }
        Ok(VerifiedDeviceWrite {
            offset,
            bytes_written: written as usize,
            volume_locked,
            volume_dismounted,
        })
    })();
    if volume_locked {
        let unlock = device_control(handle.0, FSCTL_UNLOCK_VOLUME, "FSCTL_UNLOCK_VOLUME", &path);
        if result.is_ok() {
            unlock?;
        }
    }
    result
}

fn validate_range(geometry: DeviceGeometry, offset: u64, length: u64) -> Result<(), DeviceError> {
    let end = offset.checked_add(length).ok_or(DeviceError::OutOfBounds)?;
    if end > geometry.length {
        return Err(DeviceError::OutOfBounds);
    }
    let sector = u64::from(geometry.bytes_per_sector.max(1));
    if !offset.is_multiple_of(sector) || !length.is_multiple_of(sector) {
        return Err(DeviceError::Unaligned {
            sector_size: geometry.bytes_per_sector,
        });
    }
    Ok(())
}

fn seek(handle: HANDLE, offset: u64, path: &str) -> Result<(), DeviceError> {
    let offset = i64::try_from(offset).map_err(|_| DeviceError::OutOfBounds)?;
    // SAFETY: handle is valid and offset is representable by the Win32 API.
    if unsafe { SetFilePointerEx(handle, offset, ptr::null_mut(), FILE_BEGIN) } == 0 {
        return Err(os_error("SetFilePointerEx(controlled-write)", path));
    }
    Ok(())
}

fn read_exact(
    handle: HANDLE,
    offset: u64,
    output: &mut [u8],
    path: &str,
) -> Result<(), DeviceError> {
    seek(handle, offset, path)?;
    let mut read = 0_u32;
    // SAFETY: output is writable for its bounded length and handle is valid.
    if unsafe {
        ReadFile(
            handle,
            output.as_mut_ptr(),
            output.len() as u32,
            &mut read,
            ptr::null_mut(),
        )
    } == 0
        || read as usize != output.len()
    {
        return Err(os_error("ReadFile(controlled-write)", path));
    }
    Ok(())
}

fn device_control(
    handle: HANDLE,
    control: u32,
    operation: &'static str,
    path: &str,
) -> Result<(), DeviceError> {
    let mut returned = 0_u32;
    // SAFETY: this control code takes no input/output buffers and handle remains valid.
    if unsafe {
        DeviceIoControl(
            handle,
            control,
            ptr::null(),
            0,
            ptr::null_mut(),
            0,
            &mut returned,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(os_error(operation, path));
    }
    Ok(())
}

fn query_geometry(handle: HANDLE, path: &str) -> Result<DeviceGeometry, DeviceError> {
    let mut length = GET_LENGTH_INFORMATION::default();
    let mut returned = 0_u32;
    // SAFETY: output buffer points to a correctly sized initialized structure.
    let length_ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_GET_LENGTH_INFO,
            ptr::null(),
            0,
            (&raw mut length).cast::<c_void>(),
            size_of::<GET_LENGTH_INFORMATION>() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    } != 0;
    let length = if length_ok && length.Length >= 0 {
        length.Length as u64
    } else {
        let mut file_size = 0_i64;
        // SAFETY: output points to initialized storage and handle is valid.
        if unsafe { GetFileSizeEx(handle, &mut file_size) } == 0 || file_size < 0 {
            return Err(DeviceError::LengthUnavailable);
        }
        file_size as u64
    };

    let mut geometry = DISK_GEOMETRY_EX::default();
    returned = 0;
    // SAFETY: output buffer points to a correctly sized initialized structure.
    let geometry_ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
            ptr::null(),
            0,
            (&raw mut geometry).cast::<c_void>(),
            size_of::<DISK_GEOMETRY_EX>() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    } != 0;
    let bytes_per_sector = if geometry_ok {
        geometry.Geometry.BytesPerSector.max(1)
    } else {
        1
    };
    let _ = path;
    Ok(DeviceGeometry {
        length,
        bytes_per_sector,
    })
}

fn os_error(operation: &'static str, path: &str) -> DeviceError {
    DeviceError::Os {
        operation,
        path: path.to_owned(),
        source: std::io::Error::last_os_error(),
    }
}
