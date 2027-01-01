//! Pure logic for per-extension file associations. No registry access here;
//! everything is cross-platform and unit-testable.

pub const PROG_ID: &str = "FreeOrBit.BinaryFile";

/// Common binary/container extensions offered in the integration dialog.
pub const PRESET_EXTENSIONS: &[&str] = &[
    ".bin", ".dat", ".dump", ".dmp", ".img", ".rom", ".hex", ".pak", ".elf", ".out", ".fw",
    ".srec", ".ihex",
];

/// Executable/executable-adjacent types that must never be hijacked.
const BLOCKED_EXTENSIONS: &[&str] = &[
    ".exe", ".dll", ".com", ".bat", ".cmd", ".ps1", ".scr", ".msi", ".msp", ".lnk", ".url", ".reg",
    ".vbs", ".js", ".jse", ".wsf", ".wsh", ".pif", ".cpl", ".sys", ".drv", ".ocx",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssociationStatus {
    /// The extension's effective default handler is FreeOrBit.
    Ours,
    /// Another ProgID owns the effective default handler.
    Other(String),
    /// No effective default handler.
    Free,
}

/// Lowercases, trims, and ensures a single leading dot. Rejects empty,
/// multi-dot, whitespace, or path-separator input.
pub fn normalize_extension(input: &str) -> Option<String> {
    let trimmed = input.trim().trim_start_matches('.');
    if trimmed.is_empty()
        || trimmed.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(
                    c,
                    '/' | '\\' | '.' | '"' | ':' | '*' | '?' | '<' | '>' | '|'
                )
        })
    {
        return None;
    }
    Some(format!(".{}", trimmed.to_ascii_lowercase()))
}

pub fn is_blocked_extension(normalized: &str) -> bool {
    BLOCKED_EXTENSIONS.contains(&normalized)
}

pub fn classes_key_path(normalized: &str) -> String {
    format!(r"Software\Classes\{normalized}")
}

/// Path relative to `HKEY_CLASSES_ROOT`, which is already the merged
/// `Software\Classes` view of HKCU+HKLM — so the extension itself is the key.
pub fn hkcr_classes_key_path(normalized: &str) -> String {
    normalized.to_owned()
}

pub fn prog_id_key_path() -> String {
    format!(r"Software\Classes\{PROG_ID}")
}

pub fn backup_key_path(normalized: &str) -> String {
    format!(r"{}\FreeOrBit.Backup", classes_key_path(normalized))
}

pub fn applications_key_path(exe_file_name: &str) -> String {
    format!(r"Software\Classes\Applications\{exe_file_name}")
}

pub fn status_from_effective_default(default: Option<&str>) -> AssociationStatus {
    match default {
        None => AssociationStatus::Free,
        Some("") => AssociationStatus::Free,
        Some(ours) if ours.eq_ignore_ascii_case(PROG_ID) => AssociationStatus::Ours,
        Some(other) => AssociationStatus::Other(other.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_accepts_common_forms() {
        assert_eq!(normalize_extension("bin").as_deref(), Some(".bin"));
        assert_eq!(normalize_extension(".BIN").as_deref(), Some(".bin"));
        assert_eq!(normalize_extension(" .Dat ").as_deref(), Some(".dat"));
    }

    #[test]
    fn normalize_rejects_garbage() {
        assert_eq!(normalize_extension(""), None);
        assert_eq!(normalize_extension("."), None);
        assert_eq!(normalize_extension(".a.b"), None);
        assert_eq!(normalize_extension("a/b"), None);
        assert_eq!(normalize_extension("a\\b"), None);
        assert_eq!(normalize_extension("a b"), None);
        assert_eq!(normalize_extension("exe\0suffix"), None);
        assert_eq!(normalize_extension("bin\u{7f}"), None);
    }

    #[test]
    fn blocked_list_covers_executable_types() {
        for ext in [
            ".exe", ".dll", ".bat", ".ps1", ".lnk", ".msi", ".scr", ".reg",
        ] {
            assert!(is_blocked_extension(ext), "{ext} must stay blocked");
        }
        assert!(!is_blocked_extension(".bin"));
    }

    #[test]
    fn key_paths_are_stable() {
        assert_eq!(classes_key_path(".bin"), r"Software\Classes\.bin");
        assert_eq!(hkcr_classes_key_path(".bin"), ".bin");
        assert_eq!(prog_id_key_path(), r"Software\Classes\FreeOrBit.BinaryFile");
        assert_eq!(
            backup_key_path(".bin"),
            r"Software\Classes\.bin\FreeOrBit.Backup"
        );
        assert_eq!(
            applications_key_path("freeorbit.exe"),
            r"Software\Classes\Applications\freeorbit.exe"
        );
    }

    #[test]
    fn status_maps_effective_default() {
        assert_eq!(status_from_effective_default(None), AssociationStatus::Free);
        assert_eq!(
            status_from_effective_default(Some("")),
            AssociationStatus::Free
        );
        assert_eq!(
            status_from_effective_default(Some("FreeOrBit.BinaryFile")),
            AssociationStatus::Ours
        );
        assert_eq!(
            status_from_effective_default(Some("freeorbit.BINARYFILE")),
            AssociationStatus::Ours
        );
        assert_eq!(
            status_from_effective_default(Some("OtherApp.bin")),
            AssociationStatus::Other("OtherApp.bin".to_owned())
        );
    }

    #[test]
    fn preset_list_is_normalized_and_unblocked() {
        assert_eq!(PRESET_EXTENSIONS.len(), 13);
        for ext in PRESET_EXTENSIONS {
            assert_eq!(normalize_extension(ext).as_deref(), Some(*ext));
            assert!(!is_blocked_extension(ext));
        }
    }
}
