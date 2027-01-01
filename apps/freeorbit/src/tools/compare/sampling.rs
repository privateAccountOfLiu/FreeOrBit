use freeorbit_core::{ByteView, DocumentError, JobContext};

pub(super) type DotSamples = (Vec<(u16, u16)>, (u16, u16));

/// Map a matrix coordinate to the exact byte sampled on that axis.
pub(super) fn sample_offset(index: u16, count: u16, length: u64) -> u64 {
    (u128::from(index) * u128::from(length) / u128::from(count.max(1))) as u64
}

pub(super) fn sample(
    left: &impl ByteView,
    right: &impl ByteView,
    max_dim: u16,
    context: Option<&JobContext>,
) -> Result<DotSamples, String> {
    if left.is_empty() || right.is_empty() || max_dim == 0 {
        return Ok((Vec::new(), (0, 0)));
    }
    let width = left.len().min(u64::from(max_dim)) as u16;
    let height = right.len().min(u64::from(max_dim)) as u16;
    let read = |view: &dyn ByteView, count: u16| -> Result<Vec<u8>, String> {
        (0..count)
            .map(|index| {
                if context.is_some_and(JobContext::is_cancelled) {
                    return Err("Comparison cancelled".into());
                }
                let offset = sample_offset(index, count, view.len());
                let mut byte = [0];
                if view
                    .read_into(offset, &mut byte)
                    .map_err(|error| error.to_string())?
                    != 1
                {
                    return Err(DocumentError::OutOfBounds.to_string());
                }
                Ok(byte[0])
            })
            .collect()
    };
    let left_samples = read(left, width)?;
    let right_samples = read(right, height)?;
    let mut points = Vec::new();
    for (y, right) in right_samples.iter().enumerate() {
        for (x, left) in left_samples.iter().enumerate() {
            if left == right {
                points.push((x as u16, y as u16));
            }
        }
    }
    Ok((points, (width, height)))
}
