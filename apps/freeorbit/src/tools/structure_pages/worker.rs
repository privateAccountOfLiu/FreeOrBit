use super::*;
use freeorbit_core::{
    LayoutArrayBudget, LayoutArrayReadRequest, LayoutArrayReadState, LayoutArrayView,
};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) fn read(
    snapshot: &DocumentSnapshot,
    request: PageRequest,
    path: &str,
    cancel: &AtomicBool,
) -> Result<LoadedPage, String> {
    match request {
        PageRequest::Packed(page) => {
            let result = read_packed_array_field_page(snapshot, &page, path, Some(cancel))
                .map_err(|error| error.to_string())?;
            Ok(LoadedPage {
                indexed_byte_len: Some(result.page.array.byte_len),
                array: PageArray::Packed(result.page.array),
                start: result.page.start,
                len: result.page.values.len(),
                next: result.page.next_start,
                fields: result.fields,
                diagnostics: result.diagnostics,
                seeking: None,
                continuation: None,
                children: PageChildren::default(),
            })
        }
        PageRequest::Record {
            declaration,
            start,
            page_size,
        } => {
            let page = declaration
                .read(
                    snapshot,
                    &freeorbit_core::TemplateArrayReadRequest {
                        binding: declaration.descriptor.binding,
                        start,
                        page_size,
                    },
                    path,
                    Some(cancel),
                )
                .map_err(|error| error.to_string())?;
            Ok(LoadedPage {
                indexed_byte_len: Some(page.array.byte_len),
                array: PageArray::Record(declaration),
                start: page.start,
                len: page.fields.len(),
                next: page.next_start,
                fields: page.fields,
                diagnostics: page.diagnostics,
                seeking: None,
                continuation: None,
                children: PageChildren {
                    packed: page.paged_arrays,
                    layouts: page.layout_arrays,
                    records: page.record_arrays,
                },
            })
        }
        PageRequest::Layout {
            declaration,
            index,
            continuation,
            start,
            page_size,
        } => {
            if cancel.load(Ordering::Relaxed) {
                return Err("Array page read cancelled".into());
            }
            // Only worker threads acquire this lock; a retired job checks cancellation
            // before/after its bounded operation. The UI never waits on parsing.
            let mut slot = index.lock().map_err(|_| "Layout index is unavailable")?;
            if cancel.load(Ordering::Relaxed) {
                return Err("Array page read cancelled".into());
            }
            if !declaration.binding.is_current(snapshot) {
                return Err("Array source changed".into());
            }
            if slot.is_none() {
                *slot = Some(
                    LayoutArrayView::open_declaration(snapshot, &declaration)
                        .map_err(|error| error.to_string())?,
                );
            }
            let index = slot.as_mut().expect("opened index");
            let page = index
                .read(
                    snapshot,
                    &LayoutArrayReadRequest {
                        index_id: index.descriptor().index_id,
                        binding: declaration.binding,
                        start,
                        page_size,
                        budget: LayoutArrayBudget::default(),
                    },
                    Some(cancel),
                )
                .map_err(|error| error.to_string())?;
            let seeking = (page.state == LayoutArrayReadState::Seeking).then_some(page.position);
            let mut resumed = None;
            if let Some(mut continuation) = continuation
                && continuation
                    .extents
                    .record(index)
                    .map_err(|error| error.to_string())?
            {
                let analysis = freeorbit_core::continue_document_template(
                    snapshot,
                    &continuation.template,
                    continuation.limits,
                    &continuation.extents,
                    Some(cancel),
                )
                .map_err(|error| error.to_string())?;
                resumed = Some((analysis, continuation.extents));
            }
            let mut fields = Vec::with_capacity(page.items.len());
            let mut next = page.next_start;
            let mut json_bytes = 2usize;
            for item in page.items {
                let mut field = item.field;
                rebase(&mut field, path);
                let size = serde_json::to_vec(&field)
                    .map_err(|error| error.to_string())?
                    .len()
                    + 1;
                if json_bytes.saturating_add(size) > freeorbit_core::MAX_LAYOUT_ARRAY_PAGE_BYTES {
                    if fields.is_empty() {
                        return Err(
                            "One rebased layout item exceeds the 64 KiB field page budget".into(),
                        );
                    }
                    next = Some(item.index);
                    break;
                }
                json_bytes += size;
                fields.push(field);
            }
            Ok(LoadedPage {
                indexed_byte_len: index.indexed_byte_len(),
                array: PageArray::Layout(declaration),
                start,
                len: fields.len(),
                fields,
                diagnostics: Vec::new(),
                next,
                seeking,
                continuation: resumed,
                children: PageChildren::default(),
            })
        }
    }
}

fn rebase(field: &mut freeorbit_core::StructureField, path: &str) {
    field.path = format!(
        "{path}{}",
        field.path.strip_prefix("items").expect("layout item root")
    );
    for child in &mut field.children {
        rebase(child, path);
    }
}
