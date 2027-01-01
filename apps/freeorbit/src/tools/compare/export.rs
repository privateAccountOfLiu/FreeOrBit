use super::{CompareData, CompareEvent};
use freeorbit_core::{ByteView, DifferenceKind, JobContext, JobEvent};
use std::{
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

pub(super) struct ExportedComparison(pub(super) PathBuf);

pub(super) fn write_file(
    path: &Path,
    data: &CompareData,
    context: &JobContext,
) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    {
        let mut writer = BufWriter::new(temporary.as_file_mut());
        write_matches(&mut writer, data, |done, total| {
            context.progress(done, Some(total), Some("Exporting matching bytes".into()));
            context.is_cancelled()
        })?;
        writer.flush().map_err(|error| error.to_string())?;
    }
    if context.is_cancelled() {
        return Err("Comparison export cancelled".into());
    }
    temporary
        .as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    temporary.persist(path).map_err(|error| error.to_string())?;
    Ok(())
}

fn write_matches(
    writer: &mut impl Write,
    data: &CompareData,
    mut cancelled: impl FnMut(u64, u64) -> bool,
) -> Result<(), String> {
    let matching: u64 = data
        .ranges
        .iter()
        .filter(|range| range.kind == DifferenceKind::Equal)
        .map(|range| range.left.end - range.left.start)
        .sum();
    let write = |error: std::io::Error| error.to_string();
    writeln!(writer, "# FreeOrBit binary compare - matching bytes export").map_err(write)?;
    writeln!(writer, "# File A: {}", data.left_name).map_err(write)?;
    writeln!(writer, "# File B: {}", data.right_name).map_err(write)?;
    if data.truncated {
        writeln!(
            writer,
            "# Comparison ranges truncated; this export is partial"
        )
        .map_err(write)?;
    }
    writeln!(writer, "# Matching bytes: {matching}\n").map_err(write)?;
    let mut completed = 0;
    for range in data
        .ranges
        .iter()
        .filter(|range| range.kind == DifferenceKind::Equal)
    {
        let mut offset = range.left.start;
        while offset < range.left.end {
            if cancelled(completed, matching) {
                return Err("Comparison export cancelled".into());
            }
            let count = (range.left.end - offset).min(64 * 1024) as usize;
            let bytes = data
                .left
                .read(offset, count)
                .map_err(|error| error.to_string())?;
            if bytes.len() != count {
                return Err("Comparison source changed during export".into());
            }
            for (row, bytes) in bytes.chunks(16).enumerate() {
                let address = offset + row as u64 * 16;
                let hex = bytes
                    .iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                let ascii: String = bytes
                    .iter()
                    .map(|byte| {
                        if (0x20..=0x7e).contains(byte) {
                            char::from(*byte)
                        } else {
                            '.'
                        }
                    })
                    .collect();
                writeln!(writer, "{address:08X}  {hex}  {ascii}").map_err(write)?;
            }
            offset += count as u64;
            completed += count as u64;
        }
        writeln!(writer).map_err(write)?;
    }
    if cancelled(completed, matching) {
        return Err("Comparison export cancelled".into());
    }
    Ok(())
}

pub(super) fn handle_event(event: JobEvent) -> Result<Option<CompareEvent>, String> {
    match event {
        JobEvent::Finished { result, .. } => {
            let exported = result
                .downcast::<ExportedComparison>()
                .map_err(|_| "Comparison export returned an unknown result")?;
            Ok(Some(CompareEvent::Exported(exported.0)))
        }
        JobEvent::Failed { error, .. } => Err(format!("Export: {error}")),
        JobEvent::Cancelled { .. } => Err("Comparison export cancelled".into()),
        JobEvent::Progress { .. } => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeorbit_core::{Document, JobKind, JobManager, JobOwner, MemorySource, SessionId};
    use std::sync::Arc;

    fn data() -> CompareData {
        let left = Document::new(Arc::new(MemorySource::new(b"abcXdef".to_vec())));
        let right = Document::new(Arc::new(MemorySource::new(b"abcYdef".to_vec())));
        CompareData::calculate(
            "left".into(),
            "right".into(),
            left.snapshot(),
            right.snapshot(),
            None,
        )
        .unwrap()
    }

    #[test]
    fn export_only_contains_equal_bytes_and_marks_truncation() {
        let mut data = data();
        data.truncated = true;
        let mut output = Vec::new();
        write_matches(&mut output, &data, |_, _| false).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(text.contains("# Matching bytes: 6"));
        assert!(text.contains("export is partial"));
        assert!(text.contains("00000000  61 62 63  abc"));
        assert!(text.contains("00000004  64 65 66  def"));
        assert!(!text.contains("58"));
    }

    #[test]
    fn cancelled_export_preserves_existing_file_and_removes_temporary() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("report.txt");
        std::fs::write(&path, b"previous report").unwrap();
        let task_path = path.clone();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let mut jobs = JobManager::new(1, 2);
        let owner = JobOwner {
            session_id: SessionId::new(),
            revision: 0,
            source_generation: 0,
        };
        let id = jobs
            .submit(JobKind::Export, owner, move |context| {
                started_tx.send(()).unwrap();
                while !context.is_cancelled() {
                    std::thread::yield_now();
                }
                write_file(&task_path, &data(), &context)
            })
            .unwrap();
        started_rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap();
        jobs.cancel(id);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            if jobs.poll().iter().any(JobEvent::is_terminal) {
                break;
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(std::fs::read(&path).unwrap(), b"previous report");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}
