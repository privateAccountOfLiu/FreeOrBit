//! Bounded Win32 value IO. Every operation is relative to an explicit root.

use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, KEY_READ, KEY_SET_VALUE, KEY_WRITE, REG_CREATED_NEW_KEY, REG_EXPAND_SZ, REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW, RegQueryInfoKeyW,
    RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::UI::Shell::SHDeleteEmptyKeyW;

use super::{IntegrationError, status_error, wide};

const MAX_VALUE_BYTES: u32 = 64 * 1024;

pub(super) struct RegistryKey(pub(super) HKEY);

impl Drop for RegistryKey {
    fn drop(&mut self) {
        // SAFETY: this wrapper uniquely owns a key returned by a successful open/create.
        unsafe { RegCloseKey(self.0) };
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RegistryValue {
    pub(super) kind: u32,
    pub(super) bytes: Vec<u8>,
}

impl RegistryValue {
    pub(super) fn string(value: &str) -> Result<Self, IntegrationError> {
        if value.contains('\0') {
            return Err(invalid_data("registry string contains a NUL character"));
        }
        let bytes = wide(value).into_iter().flat_map(u16::to_le_bytes).collect();
        Ok(Self {
            kind: REG_SZ,
            bytes,
        })
    }

    pub(super) fn as_string(&self) -> Result<String, IntegrationError> {
        if !matches!(self.kind, REG_SZ | REG_EXPAND_SZ) || !self.bytes.len().is_multiple_of(2) {
            return Err(invalid_data("registry value is not a UTF-16 string"));
        }
        let mut units: Vec<_> = self
            .bytes
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect();
        if units.pop() != Some(0) {
            return Err(invalid_data(
                "registry string has no terminating NUL character",
            ));
        }
        if units.contains(&0) {
            return Err(invalid_data(
                "registry string contains an embedded NUL character",
            ));
        }
        String::from_utf16(&units).map_err(|_| invalid_data("registry string has invalid UTF-16"))
    }
}

pub(super) fn create_key(
    root: HKEY,
    path: &str,
    options: u32,
) -> Result<(RegistryKey, bool), IntegrationError> {
    let path = checked_wide(path)?;
    let mut key = ptr::null_mut();
    let mut disposition = 0;
    // SAFETY: the supplied root remains owned by the caller, strings and outputs are valid.
    let status = unsafe {
        RegCreateKeyExW(
            root,
            path.as_ptr(),
            0,
            ptr::null(),
            options,
            KEY_READ | KEY_WRITE,
            ptr::null(),
            &mut key,
            &mut disposition,
        )
    };
    if status == ERROR_SUCCESS {
        Ok((RegistryKey(key), disposition == REG_CREATED_NEW_KEY))
    } else {
        Err(status_error("RegCreateKeyExW", status))
    }
}

pub(super) fn open_key(
    root: HKEY,
    path: &str,
    access: u32,
) -> Result<Option<RegistryKey>, IntegrationError> {
    let path = checked_wide(path)?;
    let mut key = ptr::null_mut();
    // SAFETY: root is valid for the call; path/output have sufficient lifetimes.
    let status = unsafe { RegOpenKeyExW(root, path.as_ptr(), 0, access, &mut key) };
    if missing(status) {
        Ok(None)
    } else if status == ERROR_SUCCESS {
        Ok(Some(RegistryKey(key)))
    } else {
        Err(status_error("RegOpenKeyExW", status))
    }
}

pub(super) fn read_value(
    root: HKEY,
    path: &str,
    name: Option<&str>,
) -> Result<Option<RegistryValue>, IntegrationError> {
    let Some(key) = open_key(root, path, KEY_READ)? else {
        return Ok(None);
    };
    let name = name.map(checked_wide).transpose()?;
    let name = name.as_ref().map_or(ptr::null(), |name| name.as_ptr());
    let mut size = 0;
    let mut kind = 0;
    // SAFETY: size/type outputs are writable; no data buffer is supplied for this query.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name,
            ptr::null_mut(),
            &mut kind,
            ptr::null_mut(),
            &mut size,
        )
    };
    if missing(status) {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(status_error("RegQueryValueExW(size)", status));
    }
    if size > MAX_VALUE_BYTES {
        return Err(invalid_data("registry value exceeds 64 KiB"));
    }
    // At least one byte keeps the second call a data read even for an empty value.
    let mut bytes = vec![0; (size as usize).max(1)];
    // SAFETY: allocation is at least the reported byte count; a growing value returns MORE_DATA.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name,
            ptr::null_mut(),
            &mut kind,
            bytes.as_mut_ptr(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(status_error("RegQueryValueExW(read)", status));
    }
    bytes.truncate(size as usize);
    Ok(Some(RegistryValue { kind, bytes }))
}

pub(super) fn read_string(
    root: HKEY,
    path: &str,
    name: Option<&str>,
) -> Result<Option<String>, IntegrationError> {
    read_value(root, path, name)?
        .map(|value| value.as_string())
        .transpose()
}

pub(super) fn set_value(
    key: &RegistryKey,
    name: Option<&str>,
    value: &RegistryValue,
) -> Result<(), IntegrationError> {
    let size = u32::try_from(value.bytes.len())
        .ok()
        .filter(|size| *size <= MAX_VALUE_BYTES)
        .ok_or_else(|| invalid_data("registry value exceeds 64 KiB"))?;
    let name = name.map(checked_wide).transpose()?;
    // SAFETY: owned bytes and optional UTF-16 name are valid for the call.
    let status = unsafe {
        RegSetValueExW(
            key.0,
            name.as_ref().map_or(ptr::null(), |name| name.as_ptr()),
            0,
            value.kind,
            value.bytes.as_ptr(),
            size,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(status_error("RegSetValueExW", status))
    }
}

pub(super) fn set_string(
    key: &RegistryKey,
    name: Option<&str>,
    value: &str,
) -> Result<(), IntegrationError> {
    set_value(key, name, &RegistryValue::string(value)?)
}

pub(super) fn delete_default(root: HKEY, path: &str) -> Result<(), IntegrationError> {
    let Some(key) = open_key(root, path, KEY_SET_VALUE)? else {
        return Ok(());
    };
    // SAFETY: key is owned; a null name selects only the default value, not the key.
    success("RegDeleteValueW", unsafe {
        RegDeleteValueW(key.0, ptr::null())
    })
}

pub(super) fn delete_tree(root: HKEY, path: &str) -> Result<(), IntegrationError> {
    let path = checked_wide(path)?;
    // SAFETY: caller supplies an explicit root and a nonempty validated relative subkey.
    success("RegDeleteTreeW", unsafe {
        RegDeleteTreeW(root, path.as_ptr())
    })
}

pub(super) fn delete_empty_key(root: HKEY, path: &str) -> Result<(), IntegrationError> {
    let wide_path = checked_wide(path)?;
    // SAFETY: unlike RegDeleteKey, this API refuses keys containing values as well as children.
    let status = unsafe { SHDeleteEmptyKeyW(root, wide_path.as_ptr()) };
    if status == ERROR_SUCCESS || missing(status) {
        return Ok(());
    }
    if let Some(key) = open_key(root, path, KEY_READ)? {
        let mut children = 0;
        let mut values = 0;
        // SAFETY: all optional unused outputs are null; the two counts are writable.
        let query = unsafe {
            RegQueryInfoKeyW(
                key.0,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
                &mut children,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut values,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
            )
        };
        if query == ERROR_SUCCESS && (children != 0 || values != 0) {
            return Ok(()); // Data added by another application must survive unregister.
        }
    }
    Err(status_error("SHDeleteEmptyKeyW", status))
}

fn checked_wide(value: &str) -> Result<Vec<u16>, IntegrationError> {
    if value.is_empty() || value.contains('\0') {
        return Err(invalid_data(
            "empty registry path/name or embedded NUL character",
        ));
    }
    Ok(wide(value))
}

fn missing(status: u32) -> bool {
    matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
}

fn success(operation: &'static str, status: u32) -> Result<(), IntegrationError> {
    if status == ERROR_SUCCESS || missing(status) {
        Ok(())
    } else {
        Err(status_error(operation, status))
    }
}

fn invalid_data(message: &str) -> IntegrationError {
    IntegrationError::Os {
        operation: "registry value validation",
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, message),
    }
}
