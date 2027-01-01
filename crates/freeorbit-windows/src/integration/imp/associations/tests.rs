use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::System::Registry::{REG_BINARY, REG_EXPAND_SZ, REG_OPTION_VOLATILE};

use super::*;

const TEST_PREFIX: &str = r"Software\FreeOrBit\Tests\Registry\";
const EXT: &str = ".fobtest";
const EXE: &str = r"C:\FreeOrBit Test\freeorbit.exe";
static NEXT_SCOPE: AtomicU64 = AtomicU64::new(0);

struct Sandbox {
    path: String,
    root: Option<RegistryKey>,
    classes: Option<RegistryKey>,
    owned: bool,
}

impl Sandbox {
    fn new() -> Self {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = format!(
            "{TEST_PREFIX}{}-{time}-{}",
            std::process::id(),
            NEXT_SCOPE.fetch_add(1, Ordering::Relaxed)
        );
        let (root, created) =
            registry::create_key(HKEY_CURRENT_USER, &path, REG_OPTION_VOLATILE).unwrap();
        assert!(
            created,
            "never claim or delete a pre-existing registry scope"
        );
        let mut sandbox = Self {
            path,
            root: Some(root),
            classes: None,
            owned: true,
        };
        sandbox.classes = Some(
            registry::create_key(sandbox.root().0, r"Software\Classes", REG_OPTION_VOLATILE)
                .unwrap()
                .0,
        );
        sandbox
    }

    fn root(&self) -> &RegistryKey {
        self.root.as_ref().unwrap()
    }

    fn scope(&self) -> AssociationRegistry<'_> {
        AssociationRegistry::isolated(self.root(), self.classes.as_ref().unwrap())
    }

    fn string(&self, path: &str, name: Option<&str>, value: &str) {
        let key = self.scope().create(path).unwrap();
        registry::set_string(&key, name, value).unwrap();
    }

    fn value(&self, path: &str) -> Option<RegistryValue> {
        registry::read_value(self.root().0, path, None).unwrap()
    }

    fn exists(&self, path: &str) -> bool {
        registry::open_key(self.root().0, path, KEY_READ)
            .unwrap()
            .is_some()
    }

    fn cleanup(&mut self) -> Result<(), IntegrationError> {
        if !self.owned {
            return Ok(());
        }
        assert!(self.path.starts_with(TEST_PREFIX) && self.path.len() > TEST_PREFIX.len());
        self.classes.take();
        self.root.take();
        registry::delete_tree(HKEY_CURRENT_USER, &self.path)?;
        self.owned = false;
        Ok(())
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if let Err(error) = self.cleanup() {
            eprintln!("isolated registry cleanup failed: {error}")
        }
    }
}

#[test]
fn register_query_unregister_roundtrip_restores_free_state() {
    let mut sandbox = Sandbox::new();
    {
        let scope = sandbox.scope();
        assert!(!scope.notify_shell);
        assert_eq!(scope.query(EXT).unwrap(), AssociationStatus::Free);
        scope.register(EXT, Path::new(EXE)).unwrap();
        assert_eq!(scope.query(EXT).unwrap(), AssociationStatus::Ours);
        assert!(sandbox.exists(&prog_id_key_path()));
        assert!(sandbox.exists(&applications_key_path("freeorbit.exe")));
        scope.unregister(EXT).unwrap();
        assert_eq!(scope.query(EXT).unwrap(), AssociationStatus::Free);
        assert!(!sandbox.exists(&classes_key_path(EXT)));
        scope.remove_shared().unwrap();
        assert!(!sandbox.exists(&prog_id_key_path()));
        assert!(!sandbox.exists(&applications_key_path("freeorbit.exe")));
    }
    sandbox.cleanup().unwrap();
    assert!(
        registry::open_key(HKEY_CURRENT_USER, &sandbox.path, KEY_READ)
            .unwrap()
            .is_none()
    );
}

#[test]
fn repeated_registration_preserves_original_owner_and_updates_commands() {
    let sandbox = Sandbox::new();
    sandbox.string(&classes_key_path(EXT), None, "OtherApp.Binary");
    let scope = sandbox.scope();
    scope.register(EXT, Path::new(EXE)).unwrap();
    scope
        .register(EXT, Path::new(r"D:\New Install\freeorbit.exe"))
        .unwrap();
    let command = format!(r"{}\shell\open\command", prog_id_key_path());
    assert_eq!(
        sandbox.value(&command).unwrap().as_string().unwrap(),
        "\"D:\\New Install\\freeorbit.exe\" \"%1\""
    );
    scope.unregister(EXT).unwrap();
    assert_eq!(
        scope.query(EXT).unwrap(),
        AssociationStatus::Other("OtherApp.Binary".into())
    );
    assert!(!sandbox.exists(&backup_key_path(EXT)));
}

#[test]
fn empty_default_and_existing_empty_key_are_distinct_from_an_absent_key() {
    for with_empty_default in [false, true] {
        let sandbox = Sandbox::new();
        let key = sandbox.scope().create(&classes_key_path(EXT)).unwrap();
        if with_empty_default {
            registry::set_string(&key, None, "").unwrap()
        }
        drop(key);
        let original = sandbox.value(&classes_key_path(EXT));
        sandbox.scope().register(EXT, Path::new(EXE)).unwrap();
        sandbox.scope().unregister(EXT).unwrap();
        assert!(sandbox.exists(&classes_key_path(EXT)));
        assert_eq!(sandbox.value(&classes_key_path(EXT)), original);
    }
}

#[test]
fn unregister_without_backup_preserves_another_applications_default() {
    let sandbox = Sandbox::new();
    sandbox.string(&classes_key_path(EXT), None, "Unrelated.Owner");
    sandbox.scope().unregister(EXT).unwrap();
    assert_eq!(
        sandbox.scope().query(EXT).unwrap(),
        AssociationStatus::Other("Unrelated.Owner".into())
    );
}

#[test]
fn a_legacy_own_registration_without_backup_never_backs_up_itself() {
    let sandbox = Sandbox::new();
    sandbox.string(&classes_key_path(EXT), None, "freeorbit.BINARYFILE");
    assert_eq!(sandbox.scope().query(EXT).unwrap(), AssociationStatus::Ours);
    sandbox.scope().register(EXT, Path::new(EXE)).unwrap();
    sandbox.scope().register(EXT, Path::new(EXE)).unwrap();
    sandbox.scope().unregister(EXT).unwrap();
    assert_eq!(sandbox.scope().query(EXT).unwrap(), AssociationStatus::Free);
    assert!(sandbox.exists(&classes_key_path(EXT)));
}

#[test]
fn ownership_changes_after_registration_are_preserved() {
    let sandbox = Sandbox::new();
    sandbox.string(&classes_key_path(EXT), None, "Original.Owner");
    sandbox.scope().register(EXT, Path::new(EXE)).unwrap();
    sandbox.string(&classes_key_path(EXT), None, "New.Owner");
    sandbox.scope().unregister(EXT).unwrap();
    assert_eq!(
        sandbox.scope().query(EXT).unwrap(),
        AssociationStatus::Other("New.Owner".into())
    );
    assert!(!sandbox.exists(&backup_key_path(EXT)));
}

#[test]
fn explicit_reregistration_backs_up_the_latest_external_owner() {
    let sandbox = Sandbox::new();
    let scope = sandbox.scope();
    scope.register(EXT, Path::new(EXE)).unwrap();
    sandbox.string(&classes_key_path(EXT), None, "New.Owner");
    scope.register(EXT, Path::new(EXE)).unwrap();
    scope.unregister(EXT).unwrap();
    assert_eq!(
        scope.query(EXT).unwrap(),
        AssociationStatus::Other("New.Owner".into())
    );
}

#[test]
fn new_extension_cleanup_preserves_added_values_and_subkeys() {
    for add_child in [false, true] {
        let sandbox = Sandbox::new();
        let scope = sandbox.scope();
        scope.register(EXT, Path::new(EXE)).unwrap();
        let path = if add_child {
            format!(r"{}\OtherApp", classes_key_path(EXT))
        } else {
            classes_key_path(EXT)
        };
        sandbox.string(&path, Some("Unrelated"), "must survive");
        scope.unregister(EXT).unwrap();
        assert!(sandbox.exists(&classes_key_path(EXT)));
        assert_eq!(
            registry::read_string(scope.user, &path, Some("Unrelated"))
                .unwrap()
                .as_deref(),
            Some("must survive")
        );
        assert!(!sandbox.exists(&backup_key_path(EXT)));
        assert!(sandbox.value(&classes_key_path(EXT)).is_none());
    }
}

#[test]
fn original_native_value_type_and_bytes_are_restored_exactly() {
    for original in [
        RegistryValue {
            kind: REG_BINARY,
            bytes: vec![0, 255, 1, 0, 128],
        },
        RegistryValue {
            kind: REG_EXPAND_SZ,
            bytes: "%APPDATA%\\Other"
                .encode_utf16()
                .chain(Some(0))
                .flat_map(u16::to_le_bytes)
                .collect(),
        },
    ] {
        let sandbox = Sandbox::new();
        let key = sandbox.scope().create(&classes_key_path(EXT)).unwrap();
        registry::set_value(&key, None, &original).unwrap();
        drop(key);
        sandbox.scope().register(EXT, Path::new(EXE)).unwrap();
        sandbox.scope().unregister(EXT).unwrap();
        assert_eq!(sandbox.value(&classes_key_path(EXT)), Some(original));
    }
}

#[test]
fn invalid_input_fails_before_any_registration_is_created() {
    let sandbox = Sandbox::new();
    for extension in ["exe", ".exe\0bin", "a/b", "a\u{1f}b"] {
        assert!(sandbox.scope().register(extension, Path::new(EXE)).is_err());
    }
    for path in ["", "C:\\valid.exe\0different"] {
        assert!(sandbox.scope().register(EXT, Path::new(path)).is_err());
        assert!(sandbox.scope().register_open_with(Path::new(path)).is_err());
    }
    assert!(!sandbox.exists(&classes_key_path(EXT)));
    assert!(!sandbox.exists(&prog_id_key_path()));
    assert!(!sandbox.exists(OPEN_WITH_KEY));
}

#[test]
fn open_with_and_shared_registrations_stay_within_borrowed_roots() {
    let sandbox = Sandbox::new();
    let scope = sandbox.scope();
    assert!(!scope.open_with_registered());
    scope.register_open_with(Path::new(EXE)).unwrap();
    assert!(scope.open_with_registered());
    assert_eq!(
        sandbox
            .value(&format!(r"{OPEN_WITH_KEY}\command"))
            .unwrap()
            .as_string()
            .unwrap(),
        format!("\"{EXE}\" \"%1\"")
    );
    scope.register(EXT, Path::new(EXE)).unwrap();
    let supported = format!(r"{}\SupportedTypes", applications_key_path("freeorbit.exe"));
    for extension in PRESET_EXTENSIONS {
        assert_eq!(
            registry::read_string(scope.user, &supported, Some(extension))
                .unwrap()
                .as_deref(),
            Some("")
        );
    }
    scope.unregister_open_with().unwrap();
    assert!(!scope.open_with_registered());
}

#[test]
fn concurrent_scopes_are_independent_without_global_root_overrides() {
    let threads: Vec<_> = (0..6)
        .map(|index| {
            std::thread::spawn(move || {
                let sandbox = Sandbox::new();
                let owner = format!("Owner.{index}");
                sandbox.string(&classes_key_path(EXT), None, &owner);
                sandbox.scope().register(EXT, Path::new(EXE)).unwrap();
                sandbox.scope().unregister(EXT).unwrap();
                assert_eq!(
                    sandbox.scope().query(EXT).unwrap(),
                    AssociationStatus::Other(owner)
                );
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap()
    }
}

#[test]
fn sandbox_cleans_its_owned_tree_during_unwinding() {
    let sandbox = Sandbox::new();
    let path = sandbox.path.clone();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _sandbox = sandbox;
        panic!("exercise sandbox Drop");
    }));
    assert!(result.is_err());
    assert!(
        registry::open_key(HKEY_CURRENT_USER, &path, KEY_READ)
            .unwrap()
            .is_none()
    );
}

#[test]
fn incomplete_backup_preserves_the_current_association() {
    let sandbox = Sandbox::new();
    sandbox.scope().register(EXT, Path::new(EXE)).unwrap();
    sandbox.string(&backup_key_path(EXT), Some("had_default"), "1");
    assert!(sandbox.scope().unregister(EXT).is_err());
    assert_eq!(sandbox.scope().query(EXT).unwrap(), AssociationStatus::Ours);
    assert!(sandbox.exists(&backup_key_path(EXT)));
}

#[test]
fn registering_another_extension_does_not_replace_independent_backups() {
    let sandbox = Sandbox::new();
    sandbox.string(&classes_key_path(EXT), None, "First.Owner");
    sandbox.string(&classes_key_path(".fobtest2"), None, "Second.Owner");
    let scope = sandbox.scope();
    scope.register(EXT, Path::new(EXE)).unwrap();
    scope.register(".fobtest2", Path::new(EXE)).unwrap();
    scope.unregister(EXT).unwrap();
    assert_eq!(
        scope.query(EXT).unwrap(),
        AssociationStatus::Other("First.Owner".into())
    );
    assert_eq!(scope.query(".fobtest2").unwrap(), AssociationStatus::Ours);
    scope.unregister(".fobtest2").unwrap();
    assert_eq!(
        scope.query(".fobtest2").unwrap(),
        AssociationStatus::Other("Second.Owner".into())
    );
}

#[test]
fn oversized_native_default_is_rejected_before_backup_or_shared_registration() {
    let sandbox = Sandbox::new();
    let key = sandbox.scope().create(&classes_key_path(EXT)).unwrap();
    let bytes = vec![0xAB; 64 * 1024 + 1];
    // SAFETY: this intentionally bypasses our bounded writer only to seed the
    // owned test subtree; the buffer length matches the native byte count.
    let status = unsafe {
        windows_sys::Win32::System::Registry::RegSetValueExW(
            key.0,
            ptr::null(),
            0,
            REG_BINARY,
            bytes.as_ptr(),
            bytes.len() as u32,
        )
    };
    assert_eq!(status, windows_sys::Win32::Foundation::ERROR_SUCCESS);
    assert!(sandbox.scope().register(EXT, Path::new(EXE)).is_err());
    assert!(!sandbox.exists(&backup_key_path(EXT)));
    assert!(!sandbox.exists(&prog_id_key_path()));
}

#[test]
fn isolated_roundtrip_leaves_existing_production_registration_values_unchanged() {
    let paths = [
        classes_key_path(EXT),
        prog_id_key_path(),
        applications_key_path("freeorbit.exe"),
        format!(r"{}\shell\open\command", prog_id_key_path()),
        format!(
            r"{}\shell\open\command",
            applications_key_path("freeorbit.exe")
        ),
        OPEN_WITH_KEY.to_owned(),
        format!(r"{OPEN_WITH_KEY}\command"),
    ];
    // Read-only production evidence: every mutation below is through the scoped service.
    let before: Vec<_> = paths
        .iter()
        .map(|path| registry::read_value(HKEY_CURRENT_USER, path, None).unwrap())
        .collect();
    {
        let sandbox = Sandbox::new();
        let scope = sandbox.scope();
        scope.register_open_with(Path::new(EXE)).unwrap();
        scope.register(EXT, Path::new(EXE)).unwrap();
        scope.unregister(EXT).unwrap();
        scope.remove_shared().unwrap();
        scope.unregister_open_with().unwrap();
    }
    let after: Vec<_> = paths
        .iter()
        .map(|path| registry::read_value(HKEY_CURRENT_USER, path, None).unwrap())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn malformed_existing_strings_fail_before_any_association_mutation() {
    let sandbox = Sandbox::new();
    for bytes in [vec![1], vec![0, 216], vec![65, 0, 0, 0, 66, 0]] {
        let value = RegistryValue {
            kind: windows_sys::Win32::System::Registry::REG_SZ,
            bytes,
        };
        let key = sandbox.scope().create(&classes_key_path(EXT)).unwrap();
        registry::set_value(&key, None, &value).unwrap();
        drop(key);
        assert!(sandbox.scope().query(EXT).is_err());
        let before = sandbox.value(&classes_key_path(EXT));
        assert!(sandbox.scope().register(EXT, Path::new(EXE)).is_err());
        assert_eq!(sandbox.value(&classes_key_path(EXT)), before);
        assert!(!sandbox.exists(&backup_key_path(EXT)));
        assert!(!sandbox.exists(&prog_id_key_path()));
    }
}

#[test]
fn batch_changes_preserve_unrelated_defaults_and_remove_only_unused_handlers() {
    let sandbox = Sandbox::new();
    let scope = sandbox.scope();
    let exe = Path::new(EXE);
    sandbox.string(&classes_key_path(".bin"), None, "Existing.Editor");
    let batch = |names: &[&str], enabled: bool| {
        let changes: Vec<_> = names
            .iter()
            .map(|name| (name.to_string(), enabled))
            .collect();
        scope.apply_changes(&changes, exe)
    };
    assert!(batch(&[".bin", ".exe"], true).is_err());
    assert!(!sandbox.exists(&prog_id_key_path()));
    batch(&[".bin", ".hex"], true).unwrap();
    batch(&[".bin"], false).unwrap();
    assert_eq!(
        scope.query(".bin").unwrap(),
        AssociationStatus::Other("Existing.Editor".into())
    );
    assert_eq!(scope.query(".hex").unwrap(), AssociationStatus::Ours);
    assert!(sandbox.exists(&prog_id_key_path()));
    batch(&[".hex"], false).unwrap();
    assert!(!sandbox.exists(&prog_id_key_path()));
    assert_eq!(
        scope.query(".bin").unwrap(),
        AssociationStatus::Other("Existing.Editor".into())
    );
}
