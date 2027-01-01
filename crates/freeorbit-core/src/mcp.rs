//! Local read-only stdio service. Only the operator supplies the source path.
mod protocol;
mod selected_file;
mod server;
pub use selected_file::open as open_snapshot;

pub fn run_stdio(
    mut args: impl Iterator<Item = std::ffi::OsString>,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{self, BufReader, BufWriter};
    let usage = "expected one regular file up to 64 MiB";
    let path = args.next().ok_or(usage)?;
    if args.next().is_some() {
        return Err(usage.into());
    }
    server::serve(
        open_snapshot(std::path::Path::new(&path))?,
        BufReader::new(io::stdin().lock()),
        BufWriter::new(io::stdout()),
    )?;
    Ok(())
}
