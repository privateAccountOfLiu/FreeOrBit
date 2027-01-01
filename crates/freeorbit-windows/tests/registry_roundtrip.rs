//! Only fail-before-IO checks use the public production adapter. Native roundtrips
//! live beside the private service and borrow isolated registry roots.

#![cfg(windows)]

use freeorbit_windows::register_association;

#[test]
fn blocked_extensions_are_rejected_without_touching_the_registry() {
    for extension in [".exe", ".dll", ".lnk", ".exe\0suffix", ".bin\u{7f}"] {
        assert!(
            register_association(extension, std::path::Path::new("C:\\freeorbit.exe")).is_err()
        );
    }
}
