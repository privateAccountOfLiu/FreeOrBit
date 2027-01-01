//! Request validation and cache-handle allocation; never performs source IO.
use super::*;
impl StructurePanelState {
    pub(crate) fn array_page_request(
        &mut self,
        document: &Document,
        path: &str,
        generation: u64,
        binding: AnalysisDocumentBinding,
        start: u64,
        page_size: usize,
    ) -> Result<(StructurePageRequest, PageArray), String> {
        if !(1..=MAX_PACKED_ARRAY_PAGE_ITEMS).contains(&page_size) {
            return Err("Page size must be in 1..=128".into());
        }
        self.ensure_analysis(document)?;
        if generation != self.template_generation
            || self.show_script_results
            || !binding.is_current(document)
        {
            return Err("Array page target changed; reopen the page".into());
        }
        let array = self
            .analysis()
            .and_then(|analysis| array(analysis, path))
            .filter(|array| array.binding() == binding)
            .ok_or("Array declaration is no longer current")?;
        if start > array.count() {
            return Err("Array index exceeds count".into());
        }
        if let PageArray::Layout(declaration) = &array {
            let continuation = if declaration.deferred {
                Some(Box::new(LayoutContinuation {
                    template: self
                        .template
                        .clone()
                        .ok_or("Array template is unavailable")?,
                    limits: match self.page_destination {
                        PageDestination::Installed => freeorbit_core::ParseLimits::default(),
                        PageDestination::Draft(_) => {
                            crate::tools::template_workspace::PREVIEW_LIMITS
                        }
                    },
                    extents: self.pages.extents.clone(),
                }))
            } else {
                None
            };
            if !self.pages.indices.contains_key(path)
                && self.pages.indices.len() >= MAX_CACHED_PAGES
            {
                let oldest = self
                    .pages
                    .indices
                    .keys()
                    .min_by_key(|path| self.pages.loaded.get(*path).map_or(0, |page| page.ticket))
                    .cloned()
                    .unwrap();
                self.pages.indices.remove(&oldest);
            }
            let index = self.pages.indices.entry(path.into()).or_default().clone();
            return Ok((
                StructurePageRequest {
                    destination: self.page_destination,
                    path: path.into(),
                    generation,
                    page: PageRequest::Layout {
                        declaration: declaration.clone(),
                        index,
                        continuation,
                        start,
                        page_size,
                    },
                },
                array,
            ));
        }
        if let PageArray::Record(declaration) = &array {
            let page_size = page_size
                .min(
                    (freeorbit_core::MAX_TEMPLATE_ARRAY_PAGE_NODES
                        / declaration.descriptor.nodes_per_item.max(1))
                        as usize,
                )
                .max(1);
            return Ok((
                StructurePageRequest {
                    destination: self.page_destination,
                    path: path.into(),
                    generation,
                    page: PageRequest::Record {
                        declaration: declaration.clone(),
                        start,
                        page_size,
                    },
                },
                array,
            ));
        }
        let PageArray::Packed(packed) = &array else {
            unreachable!()
        };
        let types = self
            .template
            .as_ref()
            .ok_or("Array template is unavailable")?
            .document()
            .types
            .clone();
        let page_size = if start == packed.count {
            page_size
        } else {
            fitted_size(&types, &packed.element, page_size)?
        };
        let page = PackedArrayPageRequest {
            binding,
            layout: PackedArrayLayout {
                types,
                element: packed.element.clone(),
                offset: packed.offset,
                count: packed.count,
            },
            start,
            page_size,
        };
        page.validate().map_err(|error| error.to_string())?;
        Ok((
            StructurePageRequest {
                destination: self.page_destination,
                path: path.into(),
                generation,
                page: PageRequest::Packed(page),
            },
            array,
        ))
    }

    pub(super) fn fitted_array_page_size(
        &self,
        element: &str,
        requested: usize,
    ) -> Result<usize, String> {
        let types = &self
            .template
            .as_ref()
            .ok_or("Array template is unavailable")?
            .document()
            .types;
        fitted_size(types, element, requested)
    }
}
fn fitted_size(
    types: &BTreeMap<String, freeorbit_core::NamedTypeDefinition>,
    element: &str,
    requested: usize,
) -> Result<usize, String> {
    if !(1..=MAX_PACKED_ARRAY_PAGE_ITEMS).contains(&requested) {
        return Err("Page size must be in 1..=128".into());
    }
    let registry = NamedTypeRegistry::compile(types).map_err(|error| error.to_string())?;
    let nodes = registry
        .expanded_nodes(element)
        .map_err(|error| error.to_string())?;
    let capacity = ((MAX_PACKED_ARRAY_PAGE_NODES - 1) / nodes.max(1)) as usize;
    if capacity == 0 {
        return Err("One array element exceeds the page node budget".into());
    }
    Ok(requested.min(capacity))
}
