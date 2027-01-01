use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/FreeOrBit.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo output directory"));
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/FreeOrBit.ico");
    let resource = out_dir.join("freeorbit.rc");
    let version = env!("CARGO_PKG_VERSION");
    let fields = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    std::fs::write(
        &resource,
        format!(
            r#"#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
 FILEVERSION {fields}
 PRODUCTVERSION {fields}
 FILEOS 0x40004
 FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "FreeOrBit\0"
            VALUE "ProductName", "FreeOrBit\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "ProductVersion", "{version}\0"
            VALUE "OriginalFilename", "freeorbit.exe\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#,
            icon = icon.display().to_string().replace('\\', "/")
        ),
    )
    .expect("write Windows resource script");
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        compile_msvc_resource(&resource, &out_dir);
    } else {
        compile_gnu_resource(&resource, &out_dir);
    }
}

fn compile_msvc_resource(resource: &Path, out_dir: &Path) {
    let rc = windows_sdk_rc().unwrap_or_else(|| PathBuf::from("rc.exe"));
    let output = out_dir.join("freeorbit.res");
    match Command::new(rc)
        .arg("/nologo")
        .arg("/fo")
        .arg(&output)
        .arg(resource)
        .status()
    {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg={}", output.display());
        }
        Ok(status) => {
            panic!("rc.exe returned {status}");
        }
        Err(error) => {
            panic!("rc.exe failed ({error})");
        }
    }
}

fn windows_sdk_rc() -> Option<PathBuf> {
    [
        Path::new(r"C:\Program Files (x86)\Windows Kits\11\bin"),
        Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin"),
    ]
    .iter()
    .filter_map(|root| std::fs::read_dir(root).ok())
    .flat_map(|entries| entries.filter_map(Result::ok).map(|entry| entry.path()))
    .map(|version| version.join("x64").join("rc.exe"))
    .filter(|rc| rc.is_file())
    .max()
}

fn compile_gnu_resource(resource: &Path, out_dir: &Path) {
    let object = out_dir.join("freeorbit-resource.o");
    let result = Command::new("windres")
        .args([
            "--target=pe-x86-64",
            "--input-format=rc",
            "--output-format=coff",
        ])
        .arg(resource)
        .arg(&object)
        .status();
    match result {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg={}", object.display());
        }
        Ok(status) => {
            panic!("windres returned {status}")
        }
        Err(error) => {
            panic!("windres unavailable ({error})")
        }
    }
}
