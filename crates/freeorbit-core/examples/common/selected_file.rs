//! Explicit operator selection shared by the local integration examples.
use freeorbit_core::*;
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::Arc,
};

const MAX_CAPTURE_BYTES: u64 = 64 * 1024 * 1024;

pub fn open(path: &Path) -> Result<AnalysisHost<DocumentSnapshot>, Box<dyn std::error::Error>> {
    let check = |metadata: &std::fs::Metadata| {
        if !metadata.is_file() || metadata.len() > MAX_CAPTURE_BYTES {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected a regular file of at most 64 MiB",
            ))
        } else {
            Ok(())
        }
    };
    check(&std::fs::metadata(path)?)?;
    let mut file = File::open(path)?;
    let before = file.metadata()?;
    check(&before)?;
    let mut bytes = vec![0; before.len() as usize];
    file.read_exact(&mut bytes)?;
    let grew = file.read(&mut [0])? != 0;
    let after = file.metadata()?;
    if grew || after.len() != before.len() || after.modified()? != before.modified()? {
        return Err(io::Error::other("source changed during capture").into());
    }
    let document = Document::new(Arc::new(SnapshotSource::new(bytes)));
    Ok(AnalysisHost::new(
        document.snapshot(),
        SessionMetadata {
            id: SessionId::new(),
            kind: SessionKind::File,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ,
            display_name: "Selected file".into(),
            source_generation: document.source_generation(),
        },
    )?)
}
