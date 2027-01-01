//! Desktop-only, bounded loading of an explicitly selected script workspace.
//! Core linking receives immutable strings and never knows these native paths.
use freeorbit_core::{
    MAX_SCRIPT_IMPORT_DEPTH, MAX_SCRIPT_MODULES, ScriptLimits, ScriptRequest, script_imports,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug)]
pub(super) struct LoadedSource {
    pub path: PathBuf,
    pub source: String,
    pub modules: BTreeMap<String, String>,
}

pub(super) fn load(
    path: &Path,
    source_override: Option<String>,
    cancellation: &AtomicBool,
) -> Result<LoadedSource, String> {
    let path = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let root = path.parent().ok_or("Script has no parent directory")?;
    let mut loader = Loader {
        root,
        modules: BTreeMap::new(),
        active: BTreeSet::new(),
        bytes: 0,
        edges: 0,
        cancellation,
    };
    let source = if let Some(source) = source_override {
        loader.charge(source.len())?;
        source
    } else {
        loader.read(&path)?
    };
    loader.dependencies(None, &source, 0)?;
    let result = LoadedSource {
        path: path.clone(),
        source,
        modules: loader.modules,
    };
    ScriptRequest {
        source: result.source.clone(),
        modules: result.modules.clone(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    }
    .validate_imports(Some(cancellation))
    .map_err(|e| e.to_string())?;
    Ok(result)
}

struct Loader<'a> {
    root: &'a Path,
    modules: BTreeMap<String, String>,
    active: BTreeSet<String>,
    bytes: usize,
    edges: usize,
    cancellation: &'a AtomicBool,
}
impl Loader<'_> {
    fn charge(&mut self, bytes: usize) -> Result<(), String> {
        self.bytes = self.bytes.saturating_add(bytes);
        if self.bytes > ScriptLimits::default().source_bytes {
            return Err("Script and libraries exceed 64 KiB".into());
        }
        Ok(())
    }
    fn read(&mut self, path: &Path) -> Result<String, String> {
        if self.cancellation.load(Ordering::Relaxed) {
            return Err("Script loading cancelled".into());
        }
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("Script source must be a regular file".into());
        }
        let mut bytes = Vec::new();
        file.take(ScriptLimits::default().source_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        self.charge(bytes.len())?;
        String::from_utf8(bytes)
            .map_err(|e| format!("{}: source is not UTF-8: {e}", path.display()))
    }
    fn dependencies(
        &mut self,
        module: Option<&str>,
        source: &str,
        depth: usize,
    ) -> Result<(), String> {
        for import in
            script_imports(source).map_err(|e| format!("{}: {e}", module.unwrap_or("<main>")))?
        {
            if self.cancellation.load(Ordering::Relaxed) {
                return Err("Script loading cancelled".into());
            }
            self.edges += 1;
            if self.edges > 128 {
                return Err("Script exceeds 128 import edges".into());
            }
            let prefix = module.and_then(|p| p.rsplit_once('/').map(|(dir, _)| dir));
            let name = prefix.map_or_else(
                || import.module.clone(),
                |dir| format!("{dir}/{}", import.module),
            );
            if self.active.contains(&name) {
                return Err(format!(
                    "{}:{}: cyclic import of {name}",
                    module.unwrap_or("<main>"),
                    import.line
                ));
            }
            if self.modules.contains_key(&name) {
                continue;
            }
            if depth == MAX_SCRIPT_IMPORT_DEPTH {
                return Err("Script import depth exceeds 16".into());
            }
            if self.modules.len() + self.active.len() >= MAX_SCRIPT_MODULES {
                return Err("Script exceeds 32 libraries".into());
            }
            // Reject reparse points at every component, not merely a final path
            // string prefix. A selected root may be canonicalized once.
            let mut target = self.root.to_path_buf();
            for component in name.split('/') {
                target.push(component);
                let metadata = fs::symlink_metadata(&target).map_err(|e| format!("{name}: {e}"))?;
                if is_reparse_point(&metadata) {
                    return Err(format!(
                        "{name}: library links/reparse points are not allowed"
                    ));
                }
            }
            let canonical = fs::canonicalize(&target).map_err(|e| e.to_string())?;
            if !canonical.starts_with(self.root) {
                return Err(format!(
                    "{name}: library is outside the selected script directory"
                ));
            }
            self.charge(name.len())?;
            let body = self.read(&canonical)?;
            self.active.insert(name.clone());
            self.dependencies(Some(&name), &body, depth + 1)?;
            self.active.remove(&name);
            self.modules.insert(name, body);
        }
        Ok(())
    }
}
fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}
