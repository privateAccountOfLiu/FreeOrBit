//! A small read-only host for the stateful variable-layout array API.
use freeorbit_core::*;
use std::{io::Read, path::PathBuf, sync::Arc};

fn main() {
    if let Err(error) = run() {
        eprintln!("Layout-array read failed: {error}");
        std::process::exit(2);
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    let usage = "usage: layout_array_page <source> <definition.json> <start> <page-size> [records/batch=64] [max-batches=64]";
    let mut args = std::env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or(usage)?);
    let definition = PathBuf::from(args.next().ok_or(usage)?);
    let start = args
        .next()
        .ok_or(usage)?
        .to_str()
        .ok_or(usage)?
        .parse::<u64>()?;
    let page_size = args
        .next()
        .ok_or(usage)?
        .to_str()
        .ok_or(usage)?
        .parse::<usize>()?;
    let records = args
        .next()
        .map(|value| {
            value
                .to_str()
                .ok_or(usage)?
                .parse::<usize>()
                .map_err(|_| usage)
        })
        .transpose()?
        .unwrap_or(64);
    let batches = args
        .next()
        .map(|value| {
            value
                .to_str()
                .ok_or(usage)?
                .parse::<usize>()
                .map_err(|_| usage)
        })
        .transpose()?
        .unwrap_or(64);
    if args.next().is_some() || !(1..=128).contains(&batches) {
        return Err(usage.into());
    }
    let mut json = String::new();
    std::fs::File::open(definition)?
        .take(MAX_LAYOUT_ARRAY_DEFINITION_JSON_BYTES as u64 + 1)
        .read_to_string(&mut json)?;
    let definition = load_layout_array_definition_json(&json)?;
    let document = Document::new(Arc::new(FileSource::open(&path)?));
    let snapshot = document.snapshot();
    let session = SessionMetadata {
        id: SessionId::new(),
        kind: SessionKind::File,
        address_space: AddressSpace::FileOffset,
        capabilities: SessionCapabilities::READ,
        display_name: path.display().to_string(),
        source_generation: document.source_generation(),
    };
    let mut index = LayoutArrayView::open(&snapshot, &definition)?;
    let request = LayoutArrayReadRequest {
        index_id: index.descriptor().index_id,
        binding: index.descriptor().binding,
        start,
        page_size,
        budget: LayoutArrayBudget {
            records,
            ..Default::default()
        },
    };
    for batch in 0..batches {
        let result = execute_layout_array_read(&snapshot, &session, &mut index, &request, None)?;
        eprintln!(
            "batch {}: boundary {} @ {:#x}, {} completed records, {} bytes read, {} checkpoints",
            batch + 1,
            result.position.index,
            result.position.offset,
            result.records_scanned,
            result.bytes_read,
            index.checkpoint_count()
        );
        if result.state != LayoutArrayReadState::Seeking || batch + 1 == batches {
            println!("{}", serde_json::to_string_pretty(&result)?);
            return Ok(());
        }
    }
    unreachable!("batch count is nonzero")
}
