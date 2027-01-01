//! Association policy, independent of where its registry roots are mounted.

use std::{marker::PhantomData, path::Path, ptr};

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, KEY_READ, REG_OPTION_NON_VOLATILE,
};
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

use super::super::file_assoc::{
    AssociationStatus, PRESET_EXTENSIONS, PROG_ID, applications_key_path, backup_key_path,
    classes_key_path, hkcr_classes_key_path, is_blocked_extension, normalize_extension,
    prog_id_key_path, status_from_effective_default,
};
use super::super::quote_windows_argument;
use super::registry::{self, RegistryKey, RegistryValue};
use super::{IntegrationError, executable_text};

const OPEN_WITH_KEY: &str = r"Software\Classes\*\shell\FreeOrBit";

/// Borrowed roots cannot outlive a test sandbox. Production uses predefined roots.
/// No process-global predefined-key override or hidden fallback is permitted.
struct AssociationRegistry<'a> {
    user: HKEY,
    classes: HKEY,
    notify_shell: bool,
    create_options: u32,
    _roots: PhantomData<&'a RegistryKey>,
}

impl AssociationRegistry<'static> {
    fn production() -> Self {
        Self {
            user: HKEY_CURRENT_USER,
            classes: HKEY_CLASSES_ROOT,
            notify_shell: true,
            create_options: REG_OPTION_NON_VOLATILE,
            _roots: PhantomData,
        }
    }
}

impl AssociationRegistry<'_> {
    #[cfg(test)]
    fn isolated<'a>(user: &'a RegistryKey, classes: &'a RegistryKey) -> AssociationRegistry<'a> {
        AssociationRegistry {
            user: user.0,
            classes: classes.0,
            notify_shell: false,
            create_options: windows_sys::Win32::System::Registry::REG_OPTION_VOLATILE,
            _roots: PhantomData,
        }
    }

    fn create(&self, path: &str) -> Result<RegistryKey, IntegrationError> {
        registry::create_key(self.user, path, self.create_options).map(|(key, _)| key)
    }

    fn open_with_registered(&self) -> bool {
        registry::open_key(self.user, OPEN_WITH_KEY, KEY_READ).is_ok_and(|key| key.is_some())
    }

    fn register_open_with(&self, executable: &Path) -> Result<(), IntegrationError> {
        let executable = executable_text(executable)?;
        let command = format!("{} \"%1\"", quote_windows_argument(executable));
        let key = self.create(OPEN_WITH_KEY)?;
        registry::set_string(&key, None, "Open with FreeOrBit")?;
        registry::set_string(&key, Some("Icon"), executable)?;
        let key = self.create(&format!(r"{OPEN_WITH_KEY}\command"))?;
        registry::set_string(&key, None, &command)
    }

    fn unregister_open_with(&self) -> Result<(), IntegrationError> {
        registry::delete_tree(self.user, OPEN_WITH_KEY)
    }

    fn query(&self, extension: &str) -> Result<AssociationStatus, IntegrationError> {
        let normalized = validate_extension(extension)?;
        let default =
            registry::read_string(self.classes, &hkcr_classes_key_path(&normalized), None)?;
        Ok(status_from_effective_default(default.as_deref()))
    }

    fn register(&self, extension: &str, executable: &Path) -> Result<(), IntegrationError> {
        let normalized = validate_extension(extension)?;
        let executable = executable_text(executable)?;
        let path = classes_key_path(&normalized);
        let backup_path = backup_key_path(&normalized);
        // Read before creating the backup, which implicitly creates the extension key.
        let previous = registry::read_value(self.user, &path, None)?;
        if let Some(value) = &previous
            && matches!(
                value.kind,
                windows_sys::Win32::System::Registry::REG_SZ
                    | windows_sys::Win32::System::Registry::REG_EXPAND_SZ
            )
        {
            // Invalid strings cannot be reliably round-tripped through the native
            // string API. Reject before creating a backup or changing the owner.
            value.as_string()?;
        }
        let existed = registry::open_key(self.user, &path, KEY_READ)?.is_some();
        let has_backup = registry::open_key(self.user, &backup_path, KEY_READ)?.is_some();
        // Reinstall/update our executable without replacing the original owner's backup.
        if !is_ours(previous.as_ref()) || !has_backup {
            let backup = self.create(&backup_path)?;
            // An old registration without a backup has no recoverable previous owner.
            let previous = previous.as_ref().filter(|value| !is_ours(Some(value)));
            if let Some(value) = previous {
                registry::set_value(&backup, None, value)?;
            } else {
                registry::delete_default(self.user, &backup_path)?;
            }
            registry::set_string(
                &backup,
                Some("had_default"),
                if previous.is_some() { "1" } else { "0" },
            )?;
            registry::set_string(
                &backup,
                Some("created_key"),
                if existed { "0" } else { "1" },
            )?;
        }
        self.register_shared(executable)?;
        registry::set_string(&self.create(&path)?, None, PROG_ID)?;
        self.refresh();
        Ok(())
    }

    fn unregister(&self, extension: &str) -> Result<(), IntegrationError> {
        let normalized = validate_extension(extension)?;
        let path = classes_key_path(&normalized);
        let backup_path = backup_key_path(&normalized);
        let current = registry::read_value(self.user, &path, None)?;
        let had_default = registry::read_string(self.user, &backup_path, Some("had_default"))?
            .as_deref()
            == Some("1");
        let created = registry::read_string(self.user, &backup_path, Some("created_key"))?
            .as_deref()
            == Some("1");
        // Validate a required backup before changing any state. Preserve its raw type/bytes.
        let previous = if had_default {
            registry::read_value(self.user, &backup_path, None)?
        } else {
            None
        };
        if is_ours(current.as_ref()) {
            if had_default {
                let previous = previous.ok_or_else(|| IntegrationError::Os {
                    operation: "restore association backup",
                    source: std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "original default is missing",
                    ),
                })?;
                registry::set_value(&self.create(&path)?, None, &previous)?;
            } else {
                registry::delete_default(self.user, &path)?;
            }
        }
        // If another application took ownership, never restore an older default over it.
        registry::delete_tree(self.user, &backup_path)?;
        if created {
            registry::delete_empty_key(self.user, &path)?;
        }
        self.refresh();
        Ok(())
    }

    fn register_shared(&self, executable: &str) -> Result<(), IntegrationError> {
        let command = format!("{} \"%1\"", quote_windows_argument(executable));
        let prog_path = prog_id_key_path();
        let prog = self.create(&prog_path)?;
        registry::set_string(&prog, None, "FreeOrBit Binary")?;
        registry::set_string(&prog, Some("FriendlyAppName"), "FreeOrBit")?;
        let icon = self.create(&format!(r"{prog_path}\DefaultIcon"))?;
        registry::set_string(&icon, None, &format!("{executable},0"))?;
        let open = self.create(&format!(r"{prog_path}\shell\open\command"))?;
        registry::set_string(&open, None, &command)?;

        let app_path = applications_key_path("freeorbit.exe");
        registry::set_string(
            &self.create(&app_path)?,
            Some("FriendlyAppName"),
            "FreeOrBit",
        )?;
        let open = self.create(&format!(r"{app_path}\shell\open\command"))?;
        registry::set_string(&open, None, &command)?;
        let supported = self.create(&format!(r"{app_path}\SupportedTypes"))?;
        for extension in PRESET_EXTENSIONS {
            registry::set_string(&supported, Some(extension), "")?;
        }
        Ok(())
    }

    /// Apply only requested changes. Preserve the first failing extension and
    /// notify Explorer once, even if a later write fails after partial success.
    fn apply_changes(
        &self,
        changes: &[(String, bool)],
        executable: &Path,
    ) -> Result<(), IntegrationError> {
        if changes.is_empty() {
            return Ok(());
        }
        let quiet = AssociationRegistry {
            notify_shell: false,
            ..*self
        };
        let result = quiet.apply_without_notification(changes, executable);
        self.refresh();
        result
    }

    fn apply_without_notification(
        &self,
        changes: &[(String, bool)],
        executable: &Path,
    ) -> Result<(), IntegrationError> {
        // Validate the entire request before the first write.
        for (extension, _) in changes {
            validate_extension(extension)?;
        }
        let mut removed = false;
        for (extension, enabled) in changes {
            let result = if *enabled {
                self.register(extension, executable)
            } else {
                removed = true;
                self.unregister(extension)
            };
            result.map_err(|source| IntegrationError::Association {
                extension: extension.clone(),
                source: Box::new(source),
            })?;
        }
        if removed && !changes.iter().any(|(_, on)| *on) {
            for ext in PRESET_EXTENSIONS {
                // A read failure cannot safely be interpreted as no owner.
                if self.query(ext)? == AssociationStatus::Ours {
                    return Ok(());
                }
            }
            self.remove_shared()?;
        }
        Ok(())
    }

    fn remove_shared(&self) -> Result<(), IntegrationError> {
        registry::delete_tree(self.user, &prog_id_key_path())?;
        registry::delete_tree(self.user, &applications_key_path("freeorbit.exe"))?;
        self.refresh();
        Ok(())
    }

    fn refresh(&self) {
        if self.notify_shell {
            refresh_shell_associations()
        }
    }
}

fn is_ours(value: Option<&RegistryValue>) -> bool {
    value
        .and_then(|value| value.as_string().ok())
        .is_some_and(|value| status_from_effective_default(Some(&value)) == AssociationStatus::Ours)
}

fn validate_extension(extension: &str) -> Result<String, IntegrationError> {
    let normalized = normalize_extension(extension).filter(|ext| !is_blocked_extension(ext));
    normalized.ok_or_else(|| IntegrationError::Os {
        operation: "validate extension",
        source: std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid extension or executable file type",
        ),
    })
}

pub fn is_open_with_registered() -> bool {
    AssociationRegistry::production().open_with_registered()
}
pub fn register_open_with(executable: &Path) -> Result<(), IntegrationError> {
    let registry = AssociationRegistry::production();
    registry.register_open_with(executable)?;
    registry.refresh();
    Ok(())
}
pub fn unregister_open_with() -> Result<(), IntegrationError> {
    let registry = AssociationRegistry::production();
    registry.unregister_open_with()?;
    registry.refresh();
    Ok(())
}
/// Reads the effective merged HKCU/HKLM classes default (not a UserChoice override).
pub fn query_association(extension: &str) -> Result<AssociationStatus, IntegrationError> {
    AssociationRegistry::production().query(extension)
}
pub fn register_association(extension: &str, executable: &Path) -> Result<(), IntegrationError> {
    AssociationRegistry::production().register(extension, executable)
}
pub fn unregister_association(extension: &str) -> Result<(), IntegrationError> {
    AssociationRegistry::production().unregister(extension)
}
pub fn apply_association_changes(
    changes: &[(String, bool)],
    executable: &Path,
) -> Result<(), IntegrationError> {
    AssociationRegistry::production().apply_changes(changes, executable)
}
pub fn remove_shared_registration() -> Result<(), IntegrationError> {
    AssociationRegistry::production().remove_shared()
}
pub fn refresh_shell_associations() {
    // SAFETY: notification contains no borrowed pointers or native handles.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            ptr::null(),
            ptr::null(),
        )
    };
}

#[cfg(test)]
mod tests;
