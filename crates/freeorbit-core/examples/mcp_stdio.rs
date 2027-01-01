//! Standalone entry point for the same server as FreeOrBit --mcp-stdio.
fn main() {
    if let Err(error) = freeorbit_core::mcp::run_stdio(std::env::args_os().skip(1)) {
        eprintln!("FreeOrBit MCP: {error}");
        std::process::exit(2);
    }
}
