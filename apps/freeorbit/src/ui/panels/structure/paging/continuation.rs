//! Publish replayed metadata while retaining pages for identical declarations.
use super::*;

impl StructurePanelState {
    pub(super) fn merge_template_continuation(
        &mut self,
        mut resumed: StructureAnalysis,
        extents: freeorbit_core::TemplateExtents,
    ) {
        let Some(previous) = &mut self.analysis else {
            return;
        };
        for path in array_paths(&resumed) {
            if !same_declaration(previous, &resumed, path) {
                self.collapsed.insert(path.clone());
            }
        }
        let mut paths = self.pages.loaded.keys().cloned().collect::<Vec<_>>();
        paths.sort_by_key(String::len);
        let mut moved: Vec<String> = Vec::new();
        for path in paths {
            if moved.iter().any(|root| is_within(&path, root))
                || !same_declaration(previous, &resumed, &path)
            {
                continue;
            }
            let (Some(old), Some(current)) = (
                find_mut(&mut previous.fields, &path),
                find_mut(&mut resumed.fields, &path),
            ) else {
                continue;
            };
            current.children = std::mem::take(&mut old.children);
            if current.status == old.status && current.size <= old.size {
                current.size = old.size;
                current.value = std::mem::take(&mut old.value);
            }
            // The entire visible subtree moved, including its private readers.
            // Replaying metadata must not discard child page registrations.
            resumed.paged_arrays.extend(
                previous
                    .paged_arrays
                    .iter()
                    .filter(|(child, _)| *child != &path && is_within(child, &path))
                    .map(|(p, a)| (p.clone(), a.clone())),
            );
            resumed.layout_arrays.extend(
                previous
                    .layout_arrays
                    .iter()
                    .filter(|(child, _)| *child != &path && is_within(child, &path))
                    .map(|(p, a)| (p.clone(), a.clone())),
            );
            resumed.record_arrays.extend(
                previous
                    .record_arrays
                    .iter()
                    .filter(|(child, _)| *child != &path && is_within(child, &path))
                    .map(|(p, a)| (p.clone(), a.clone())),
            );
            moved.push(path);
        }
        self.pages
            .indices
            .retain(|path, _| same_declaration(previous, &resumed, path));
        self.pages.loaded.retain(|path, _| {
            same_declaration(previous, &resumed, path)
                && find_by_path(&resumed.fields, path).is_some()
        });
        for page in self.pages.loaded.values() {
            for diagnostic in &page.diagnostics {
                if !resumed.diagnostics.contains(diagnostic) {
                    resumed.diagnostics.push(diagnostic.clone());
                }
            }
        }
        *previous = resumed;
        self.pages.extents = extents;
        self.inline_edit = None;
    }
}

fn same_declaration(previous: &StructureAnalysis, resumed: &StructureAnalysis, path: &str) -> bool {
    if let Some(old) = previous.layout_arrays.get(path) {
        resumed.layout_arrays.get(path) == Some(old)
    } else if let Some(old) = previous.paged_arrays.get(path) {
        resumed.paged_arrays.get(path) == Some(old)
    } else if let Some(old) = previous.record_arrays.get(path) {
        resumed.record_arrays.get(path) == Some(old)
    } else {
        false
    }
}
