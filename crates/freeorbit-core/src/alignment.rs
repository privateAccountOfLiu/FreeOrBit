/// Bound alignment so a malformed template or script cannot skip an
/// unreasonably large range in one step.
pub(crate) fn valid_boundary(boundary: u64) -> bool {
    (2..=4096).contains(&boundary) && boundary.is_power_of_two()
}

pub(crate) fn align_up(offset: u64, boundary: u64) -> Option<u64> {
    if !valid_boundary(boundary) {
        return None;
    }
    let padding = (boundary - offset % boundary) % boundary;
    offset.checked_add(padding)
}
