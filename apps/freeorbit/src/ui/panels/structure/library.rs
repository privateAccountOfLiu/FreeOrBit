use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use freeorbit_core::{MAX_TEMPLATE_JSON_BYTES, load_template_json};

pub(super) const MAX_TEMPLATE_BYTES: u64 = MAX_TEMPLATE_JSON_BYTES as u64;

/// Check the opened file and cap the actual read, so growth after a metadata
/// check cannot allocate an unbounded buffer.
pub(super) fn read_template_file(path: &Path) -> io::Result<String> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a regular file",
        ));
    }
    if metadata.len() > MAX_TEMPLATE_BYTES {
        return Err(template_too_large());
    }
    let mut bytes = Vec::new();
    file.take(MAX_TEMPLATE_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_TEMPLATE_BYTES {
        return Err(template_too_large());
    }
    String::from_utf8(bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn template_too_large() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "JSON safe template exceeds the 1 MiB limit.",
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TemplateLibraryEntry {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
}

pub(crate) struct TemplateLibraryScan {
    pub(crate) entries: Vec<TemplateLibraryEntry>,
    pub(crate) diagnostics: Vec<String>,
}

pub(crate) fn scan_template_directories(directories: &[PathBuf]) -> TemplateLibraryScan {
    const MAX_FILES_PER_DIRECTORY: usize = 512;
    let mut entries = Vec::new();
    let mut diagnostics = Vec::new();
    for directory in directories {
        let listing = match std::fs::read_dir(directory) {
            Ok(listing) => listing,
            Err(error) => {
                diagnostics.push(format!("{}: {error}", directory.display()));
                continue;
            }
        };
        let mut paths = listing
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
            })
            .collect::<Vec<_>>();
        paths.sort();
        if paths.len() > MAX_FILES_PER_DIRECTORY {
            diagnostics.push(format!(
                "{}: only the first {MAX_FILES_PER_DIRECTORY} JSON files were scanned",
                directory.display()
            ));
            paths.truncate(MAX_FILES_PER_DIRECTORY);
        }
        for path in paths {
            let json = match read_template_file(&path) {
                Ok(json) => json,
                Err(error) => {
                    diagnostics.push(format!("{}: {error}", path.display()));
                    continue;
                }
            };
            match load_template_json(&json) {
                Ok(template) => entries.push(TemplateLibraryEntry {
                    name: template.document().name.clone(),
                    path,
                }),
                Err(error) => diagnostics.push(format!("{}: {error}", path.display())),
            }
        }
    }
    entries.sort_by(|left, right| {
        left.name
            .to_ascii_lowercase()
            .cmp(&right.name.to_ascii_lowercase())
            .then_with(|| left.path.cmp(&right.path))
    });
    entries.dedup_by(|left, right| left.path == right.path);
    TemplateLibraryScan {
        entries,
        diagnostics,
    }
}
