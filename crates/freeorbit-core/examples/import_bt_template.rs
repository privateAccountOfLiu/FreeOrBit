//! Explicit offline import; stdout is JSON, diagnostics go to stderr.
use freeorbit_core::{
    ByteOrder, MAX_BT_SOURCE_BYTES, import_bt_template, import_bt_template_array,
};
use std::{
    fs::File,
    io::{self, Read, Write},
    path::PathBuf,
};

fn main() {
    if let Err(error) = run() {
        eprintln!("Binary Template import failed: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let usage = "usage: import_bt_template <source.bt> [little|big] [--array declaration_name]";
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or(usage)?);
    let mut order = ByteOrder::Little;
    let mut array = None;
    let mut seen_order = false;
    while let Some(value) = args.next() {
        if (value == "little" || value == "big") && !seen_order {
            order = if value == "big" {
                ByteOrder::Big
            } else {
                ByteOrder::Little
            };
            seen_order = true;
        } else if value == "--array" && array.is_none() {
            array = Some(args.next().ok_or(usage)?.into_string().map_err(|_| usage)?);
        } else {
            return Err(usage.into());
        }
    }
    let file = File::open(&path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > MAX_BT_SOURCE_BYTES as u64 {
        return Err("input must be a regular UTF-8 file of at most 256 KiB".into());
    }
    let mut source = String::new();
    file.take(MAX_BT_SOURCE_BYTES as u64 + 1)
        .read_to_string(&mut source)?;
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("Binary Template");
    let mut stdout = io::stdout().lock();
    // Canonical compact output respects the 1 MiB JSON import limit.
    if let Some(array) = array {
        serde_json::to_writer(
            &mut stdout,
            &import_bt_template_array(&source, name, &array, order)?,
        )?;
    } else {
        serde_json::to_writer(&mut stdout, &import_bt_template(&source, name, order)?)?;
    }
    stdout.write_all(b"\n")?;
    Ok(())
}
