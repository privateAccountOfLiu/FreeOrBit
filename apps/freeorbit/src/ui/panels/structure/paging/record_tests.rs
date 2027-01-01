use super::tests::{begin, finish};
use super::*;
use crate::{document_tab::DocumentTab, tools::structure_pages::StructurePages};
use freeorbit_core::{ByteOrder, JobManager, MemorySource, import_bt_template};
use std::sync::Arc;

fn records(count: u64) -> DocumentTab {
    let mut bytes = count.to_le_bytes().to_vec();
    bytes.extend([2, 0, 1]);
    bytes.resize(11 + count as usize * 7, 0);
    let last = bytes.len() - 7;
    bytes[last..].copy_from_slice(&[171, 1, 2, 3, 4, 5, 6]);
    bytes.push(127);
    let template = import_bt_template(
        include_str!("../../../../../../../examples/template-array/rows.bt"),
        "Paged rows",
        ByteOrder::Little,
    )
    .unwrap();
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(bytes)));
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    tab
}

#[test]
fn huge_outer_pages_publish_children_and_revoke_them_when_replaced() {
    let mut tab = records(100_000);
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    let analysis = tab.structure.analysis().unwrap();
    assert!(analysis.paged_arrays.is_empty());
    assert_eq!(
        analysis.record_arrays["layout.rows"].descriptor.count,
        100_000
    );
    assert_eq!(analysis.fields[0].children[2].offset, 700_011);
    assert!(
        tab.structure
            .array_action("layout.rows[99999].bt-if-0.then.pixels", 0, 1)
            .is_none()
    );
    begin(&mut tab, &mut tool, &mut jobs, "layout.rows", 99_999, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let inner = "layout.rows[99999].bt-if-0.then.pixels";
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays[inner].offset,
        700_005
    );
    begin(&mut tab, &mut tool, &mut jobs, inner, 1, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let pixel = find_by_path(
        &tab.structure.analysis().unwrap().fields,
        &format!("{inner}[1]"),
    )
    .unwrap();
    assert_eq!((pixel.offset, pixel.value.as_str()), (700_008, "04:0605"));
    begin(&mut tab, &mut tool, &mut jobs, "layout.rows", 0, 16);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert!(tab.structure.array_action(inner, 0, 1).is_none());
    assert!(!tab.structure.pages.loaded.contains_key(inner));
    assert_eq!(tab.structure.analysis().unwrap().paged_arrays.len(), 16);
    assert_eq!(tab.structure.pages.loaded.len(), 1);
    assert!(!tab.document.can_undo());
}

#[test]
fn changed_header_rebuilds_stride_and_rejects_old_child_completion() {
    let mut tab = records(10);
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "layout.rows", 9, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    let inner = "layout.rows[9].bt-if-0.then.pixels";
    begin(&mut tab, &mut tool, &mut jobs, inner, 1, 1);
    let old = finish(&mut tool, &mut jobs, true);
    tab.write_structure_scalar(
        "layout.header.columns",
        8,
        freeorbit_core::ScalarType::U16le,
        "1",
    )
    .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    tab.structure.complete_array_page(old, &tab.document);
    let analysis = tab.structure.analysis().unwrap();
    assert_eq!(analysis.record_arrays["layout.rows"].descriptor.stride, 4);
    assert_eq!(analysis.fields[0].children[2].offset, 51);
    assert!(analysis.paged_arrays.is_empty());
    assert!(tab.structure.pages.loaded.is_empty());
    tab.document.undo().unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().record_arrays["layout.rows"]
            .descriptor
            .stride,
        7
    );
    assert!(!tab.document.can_undo());
}

#[test]
fn evicting_parent_page_retires_descendant_metadata_and_caches() {
    let mut tab = DocumentTab::untitled(1);
    let source = (0..9)
        .map(|i| {
            format!("struct Row{i} {{ uchar marker; uchar data[width]; }}; Row{i} rows{i}[1];")
        })
        .collect::<String>();
    let source = format!("uchar width; {source}");
    tab.document = Document::new(Arc::new(MemorySource::new(vec![1; 19])));
    let template = import_bt_template(&source, "Cache", ByteOrder::Little).unwrap();
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    for i in 0..9 {
        begin(
            &mut tab,
            &mut tool,
            &mut jobs,
            &format!("layout.rows{i}"),
            0,
            1,
        );
        tab.structure
            .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    }
    let analysis = tab.structure.analysis().unwrap();
    assert_eq!(tab.structure.pages.loaded.len(), 8);
    assert_eq!(analysis.paged_arrays.len(), 8);
    assert!(!analysis.paged_arrays.contains_key("layout.rows0[0].data"));
    assert!(analysis.record_arrays.contains_key("layout.rows0"));
    assert!(
        find_by_path(&analysis.fields, "layout.rows0")
            .unwrap()
            .children
            .is_empty()
    );
}

#[test]
fn unrelated_deferred_replay_preserves_loaded_record_subtrees_and_child_caches() {
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(
        include_bytes!("../../../../../../../examples/layout-array/deferred/data.txt").to_vec(),
    )));
    let mut template: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../../../templates/layout-deferred-array.json"
    ))
    .unwrap();
    template["fields"].as_array_mut().unwrap().push(serde_json::json!({
        "id":"extra", "name":"Independent records", "at":0,
        "kind":{"type":"record_array","count":2,"item":{"id":"row","name":"Row","at":0,
            "kind":{"type":"sequence","fields":[
                {"id":"tag","name":"Tag","at":0,"kind":{"type":"scalar","dtype":"u8"}},
                {"id":"payload","name":"Payload","at":0,"kind":{"type":"paged_array","element":"u8","count":1}}
            ]}}}
    }));
    tab.structure
        .load_json_text(&template.to_string(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    for (path, start, size) in [
        ("extra", 0, 2),
        ("extra[1].payload", 0, 1),
        ("frame.packet.records", 2, 1),
    ] {
        begin(&mut tab, &mut tool, &mut jobs, path, start, size);
        tab.structure
            .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    }
    let analysis = tab.structure.analysis().unwrap();
    assert_eq!(analysis.status, freeorbit_core::FieldStatus::Complete);
    assert!(tab.structure.pages.loaded.contains_key("extra"));
    assert!(tab.structure.pages.loaded.contains_key("extra[1].payload"));
    assert!(analysis.paged_arrays.contains_key("extra[1].payload"));
    assert!(find_by_path(&analysis.fields, "extra[1].payload[0]").is_some());
}

#[test]
fn node_fitted_record_pages_keep_previous_navigation_on_the_actual_page_boundary() {
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(vec![1; 20_000])));
    let fields = (0..20)
        .map(|n| {
            serde_json::json!({"id":format!("v{n}"),"name":format!("V{n}"),"at":0,
        "kind":{"type":"scalar","dtype":"u8"}})
        })
        .collect::<Vec<_>>();
    let template = serde_json::json!({"schema_version":1,"id":"fit","name":"Fit", "fields":[
        {"id":"rows","name":"Rows","at":0,"kind":{"type":"record_array","count":1000,
            "item":{"id":"row","name":"Row","at":0,"kind":{"type":"sequence","fields":fields}}}}
    ]});
    tab.structure
        .load_json_text(&template.to_string(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    let mut start = 0;
    let mut previous = 0;
    for _ in 0..3 {
        begin(&mut tab, &mut tool, &mut jobs, "rows", start, 128);
        tab.structure
            .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
        let page = &tab.structure.pages.loaded["rows"];
        assert_eq!((page.len, page.page_size), (12, 12));
        previous = start;
        start = page.next.unwrap();
    }
    let context = eframe::egui::Context::default();
    crate::ui::theme::configure(&context);
    assert!(
        matches!(super::tests::click_pager_button(&context, &mut tab.structure, "‹"),
        Some(Action::LoadArrayPage { start, .. }) if start == previous - 12)
    );
}
