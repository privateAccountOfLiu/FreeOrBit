use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};

use super::{
    LinkedSource, MAX_IMPORTS, MAX_SCRIPT_IMPORT_DEPTH, ScriptError, SourceRange,
    imports::{validate_library, validate_sources},
    module_error, script_imports, syntax,
};

const MAX_LINK_METADATA_BYTES: usize = 64 * 1024;

pub(crate) fn link(
    source: &str,
    modules: &BTreeMap<String, String>,
    limit: usize,
    cancellation: Option<&AtomicBool>,
) -> Result<LinkedSource, ScriptError> {
    validate_sources(source, modules, limit)?;
    let mut linker = Linker {
        modules,
        visited: BTreeSet::new(),
        depths: BTreeMap::new(),
        active: Vec::new(),
        units: Vec::new(),
        order: Vec::new(),
        aliases: BTreeMap::new(),
        imports: 0,
        cancellation,
    };
    linker.visit(None, "", source)?;
    let mut linked = LinkedSource {
        text: String::new(),
        modules: linker.order,
        ranges: Vec::new(),
    };
    if linker.units.is_empty() {
        linked.text = source.into();
        linked.ranges.push(SourceRange {
            module: None,
            namespace: String::new(),
            first: 1,
            lines: source.lines().count(),
        });
        return Ok(linked);
    }
    append(&mut linked, None, "", source, limit)?;
    for (path, namespace) in linker.units {
        append(
            &mut linked,
            Some(path.clone()),
            &namespace,
            &modules[&path],
            limit,
        )?;
    }
    Ok(linked)
}

struct Linker<'a> {
    modules: &'a BTreeMap<String, String>,
    visited: BTreeSet<(String, String)>,
    depths: BTreeMap<(String, String), usize>,
    active: Vec<String>,
    units: Vec<(String, String)>,
    order: Vec<String>,
    aliases: BTreeMap<String, String>,
    imports: usize,
    cancellation: Option<&'a AtomicBool>,
}

impl Linker<'_> {
    fn visit(
        &mut self,
        module: Option<&str>,
        namespace: &str,
        source: &str,
    ) -> Result<usize, ScriptError> {
        if self
            .cancellation
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
        {
            return Err(ScriptError::Cancelled);
        }
        if module.is_some() {
            validate_library(source).map_err(|error| module_error(module, error))?
        }
        let mut depth = 0;
        for import in script_imports(source).map_err(|error| module_error(module, error))? {
            self.imports += 1;
            if self.imports > MAX_IMPORTS {
                return Err(module_error(
                    module,
                    syntax(import.line, "linked program exceeds 128 import edges"),
                ));
            }
            let prefix = module.and_then(|path| path.rsplit_once('/').map(|(dir, _)| dir));
            let path = prefix.map_or_else(
                || import.module.clone(),
                |dir| format!("{dir}/{}", import.module),
            );
            let scope = if let Some(alias) = &import.alias {
                let scope = crate::name_scope::reference(namespace, alias)
                    .map_err(|error| module_error(module, syntax(import.line, error)))?;
                if !crate::name_scope::namespace(&scope) {
                    return Err(module_error(
                        module,
                        syntax(import.line, "namespace nesting exceeds 16"),
                    ));
                }
                if self.aliases.get(&scope).is_some_and(|owner| owner != &path) {
                    return Err(module_error(
                        module,
                        syntax(
                            import.line,
                            format!("namespace {scope:?} is already bound to another module"),
                        ),
                    ));
                }
                self.aliases.insert(scope.clone(), path.clone());
                scope
            } else {
                namespace.to_owned()
            };
            if self.active.contains(&path) {
                return Err(module_error(
                    module,
                    syntax(
                        import.line,
                        format!("cyclic import: {} -> {path}", self.active.join(" -> ")),
                    ),
                ));
            }
            let key = (path.clone(), scope.clone());
            if self.visited.contains(&key) {
                let cached = self.depths[&key];
                if self.active.len() + cached > MAX_SCRIPT_IMPORT_DEPTH {
                    return Err(module_error(
                        module,
                        syntax(import.line, "script import depth exceeds 16"),
                    ));
                }
                depth = depth.max(cached);
                continue;
            }
            if self.active.len() == MAX_SCRIPT_IMPORT_DEPTH {
                return Err(module_error(
                    module,
                    syntax(import.line, "script import depth exceeds 16"),
                ));
            }
            let body = self.modules.get(&path).ok_or_else(|| {
                module_error(
                    module,
                    syntax(
                        import.line,
                        format!("module {path:?} was not provided by the host"),
                    ),
                )
            })?;
            self.active.push(path.clone());
            let child_depth = self.visit(Some(&path), &scope, body)?;
            self.active.pop();
            self.visited.insert(key.clone());
            self.depths.insert(key, child_depth);
            self.units.push((path.clone(), scope));
            if !self.order.contains(&path) {
                self.order.push(path);
            }
            depth = depth.max(child_depth);
        }
        Ok(depth + usize::from(module.is_some()))
    }
}

fn append(
    linked: &mut LinkedSource,
    module: Option<String>,
    namespace: &str,
    source: &str,
    limit: usize,
) -> Result<(), ScriptError> {
    let metadata = linked
        .ranges
        .iter()
        .map(|range| range.namespace.len() + range.module.as_ref().map_or(0, String::len) + 64)
        .sum::<usize>();
    if linked
        .text
        .len()
        .saturating_add(source.len())
        .saturating_add(1)
        > limit
    {
        return Err(ScriptError::SourceLimit { limit });
    }
    // Source limits describe source bytes, not a fixed per-range allocation.
    // Keep metadata bounded independently, preserving small valid legacy limits.
    if metadata
        .saturating_add(namespace.len())
        .saturating_add(module.as_ref().map_or(0, String::len))
        .saturating_add(64)
        > MAX_LINK_METADATA_BYTES
    {
        return Err(ScriptError::SourceLimit {
            limit: MAX_LINK_METADATA_BYTES,
        });
    }
    let first = linked
        .ranges
        .last()
        .map_or(1, |range| range.first + range.lines);
    let mut lines = 0;
    for raw in source.lines() {
        let raw = if lines == 0 {
            raw.strip_prefix('\u{feff}').unwrap_or(raw)
        } else {
            raw
        };
        let command = raw.split_whitespace().next().unwrap_or("");
        linked
            .text
            .push_str(if command.eq_ignore_ascii_case("import") {
                "#"
            } else {
                raw
            });
        linked.text.push('\n');
        lines += 1;
    }
    linked.ranges.push(SourceRange {
        module,
        namespace: namespace.into(),
        first,
        lines,
    });
    Ok(())
}
