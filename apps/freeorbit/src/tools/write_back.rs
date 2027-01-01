pub(crate) mod audit;
pub(crate) mod coordinator;
pub(crate) mod execution;
pub(crate) mod model;
pub(crate) mod review;
fn hex_preview(bytes: &[u8], maximum: usize) -> String {
    let mut output = bytes
        .iter()
        .take(maximum)
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    if bytes.len() > maximum {
        output.push_str(&format!(" … (+{} B)", bytes.len() - maximum));
    }
    output
}
