//! Local, read-only MCP tools for a single operator-selected file.
#[path = "mcp/protocol.rs"]
mod protocol;
#[path = "common/selected_file.rs"]
mod selected_file;
#[path = "mcp/server.rs"]
mod server;

use std::{
    io::{self, BufReader, BufWriter},
    path::Path,
};

fn main() {
    if let Err(error) = run() {
        eprintln!("FreeOrBit MCP: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let usage = "usage: mcp_stdio <regular-file, up to 64 MiB>";
    let path = args.next().ok_or(usage)?;
    if args.next().is_some() {
        return Err(usage.into());
    }
    let host = selected_file::open(Path::new(&path))?;
    server::serve(
        host,
        BufReader::new(io::stdin().lock()),
        BufWriter::new(io::stdout()),
    )?;
    Ok(())
}
