//! Explicit selected-file host for read-free, constant-stride template arrays.
use freeorbit_core::*;
use std::{fs::File, io::Read, path::PathBuf, sync::Arc};

fn main() {
    if let Err(error) = run() {
        eprintln!("Template array: {error}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let usage = "usage: template_array_page <regular-file> <array-definition.json> <start> <page-size> [--inner <field-path-suffix> <start> <page-size>]";
    let mut args = std::env::args().skip(1);
    let source = PathBuf::from(args.next().ok_or(usage)?);
    let definition = PathBuf::from(args.next().ok_or(usage)?);
    let start = args.next().ok_or(usage)?.parse()?;
    let page_size = args.next().ok_or(usage)?.parse()?;
    let inner = match args.next() {
        None => None,
        Some(flag) if flag == "--inner" => Some((
            args.next().ok_or(usage)?,
            args.next().ok_or(usage)?.parse::<u64>()?,
            args.next().ok_or(usage)?.parse::<usize>()?,
        )),
        _ => return Err(usage.into()),
    };
    if args.next().is_some() || !source.metadata()?.is_file() {
        return Err(usage.into());
    }
    let mut json = String::new();
    File::open(definition)?
        .take(MAX_TEMPLATE_ARRAY_DEFINITION_BYTES as u64 + 1)
        .read_to_string(&mut json)?;
    let definition = load_template_array_definition_json(&json)?;
    let document = Document::new(Arc::new(FileSource::open(&source)?));
    let snapshot = document.snapshot();
    let array = TemplateArrayView::open(&snapshot, &definition, None)?;
    let session = SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: source.display().to_string(),
        source_generation: document.source_generation(),
    };
    let request = TemplateArrayReadRequest {
        binding: array.descriptor().binding,
        start,
        page_size,
    };
    let page = execute_template_array_read(&snapshot, &session, &array, &request, "items", None)?;
    let inner = if let Some((suffix, start, page_size)) = inner {
        let arrays = page
            .paged_arrays
            .iter()
            .filter(|(path, _)| path.ends_with(&suffix))
            .collect::<Vec<_>>();
        if arrays.len() != 1 {
            return Err("inner suffix must identify exactly one published packed array".into());
        }
        let (path, array) = arrays[0];
        Some(read_packed_array_field_page(
            &snapshot,
            &PackedArrayPageRequest {
                binding: array.binding,
                layout: PackedArrayLayout {
                    types: definition.prefix.types,
                    element: array.element.clone(),
                    offset: array.offset,
                    count: array.count,
                },
                start,
                page_size,
            },
            path,
            None,
        )?)
    } else {
        None
    };
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({"page":page,"inner":inner}))?
    );
    Ok(())
}
