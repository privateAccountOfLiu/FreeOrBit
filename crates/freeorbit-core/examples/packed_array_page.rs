//! Read a bounded page from a host-selected file without loading the full array.
use std::{io::Read, path::PathBuf, sync::Arc};

use freeorbit_core::{Document, FileSource, PackedArrayLayout, PackedArrayView};

fn main() {
    if let Err(error) = run() {
        eprintln!("Packed-array page failed: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let usage = "usage: packed_array_page <source> <layout.json> <start> <page-size>";
    let mut args = std::env::args_os().skip(1);
    let source = PathBuf::from(args.next().ok_or(usage)?);
    let layout_path = PathBuf::from(args.next().ok_or(usage)?);
    let start = args
        .next()
        .ok_or(usage)?
        .to_string_lossy()
        .parse::<u64>()
        .map_err(|error| error.to_string())?;
    let page_size = args
        .next()
        .ok_or(usage)?
        .to_string_lossy()
        .parse::<usize>()
        .map_err(|error| error.to_string())?;
    if args.next().is_some() {
        return Err(usage.into());
    }
    // Bound even a concurrently growing layout file. The byte source itself
    // uses positional reads and is never copied into this metadata buffer.
    let mut json = Vec::new();
    std::fs::File::open(layout_path)
        .map_err(|error| error.to_string())?
        .take(256 * 1024 + 1)
        .read_to_end(&mut json)
        .map_err(|error| error.to_string())?;
    if json.len() > 256 * 1024 {
        return Err("layout JSON exceeds 256 KiB".into());
    }
    let layout: PackedArrayLayout =
        serde_json::from_slice(&json).map_err(|error| error.to_string())?;
    let document = Document::new(Arc::new(
        FileSource::open(source).map_err(|error| error.to_string())?,
    ));
    let snapshot = document.snapshot();
    let array = PackedArrayView::open(&snapshot, &layout).map_err(|error| error.to_string())?;
    let page = array
        .read_page(&snapshot, start, page_size, None)
        .map_err(|error| error.to_string())?;
    println!(
        "{}",
        serde_json::to_string_pretty(&page).map_err(|error| error.to_string())?
    );
    Ok(())
}
