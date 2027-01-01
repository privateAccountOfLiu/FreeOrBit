use super::tests::{begin, finish};
use super::*;
use crate::{document_tab::DocumentTab, tools::structure_pages::StructurePages};
use freeorbit_core::{ByteOrder, JobManager, MemorySource, ScalarType, import_bt_template};
use std::sync::Arc;
#[test]
fn scalar_display_does_not_change_count_bindings_edit_input_or_undo() {
    let source = "string Show(ubyte v){string s;SPrintf(s,\"%u shown\",2*v);return s;} ubyte count <read=Show>; ubyte payload[count]; ubyte marker;";
    let data = vec![2, 10, 11, 238];
    let template = import_bt_template(source, "Display", ByteOrder::Little).unwrap();
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(data.clone())));
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let a = tab.structure.analysis().unwrap();
    let count = find_by_path(&a.fields, "layout.count").unwrap();
    assert_eq!(count.value, "2");
    assert_eq!(count.display_text(), "4 shown");
    assert_eq!(a.paged_arrays["layout.payload"].count, 2);
    let edit = crate::ui::panels::structure::model::FieldInfo::from(count);
    tab.structure.begin_scalar_edit(edit);
    assert_eq!(tab.structure.scalar_edit.as_ref().unwrap().value, "2");
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "layout.payload", 0, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    tab.write_structure_scalar("layout.count", 0, ScalarType::U8, "1")
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert!(tab.structure.pages.loaded.is_empty());
    let a = tab.structure.analysis().unwrap();
    assert_eq!(
        find_by_path(&a.fields, "layout.count")
            .unwrap()
            .display_text(),
        "2 shown"
    );
    assert_eq!(a.paged_arrays["layout.payload"].count, 1);
    assert_eq!(find_by_path(&a.fields, "layout.marker").unwrap().offset, 2);
    tab.document.undo().unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let a = tab.structure.analysis().unwrap();
    assert_eq!(
        find_by_path(&a.fields, "layout.count")
            .unwrap()
            .display_text(),
        "4 shown"
    );
    assert_eq!(a.paged_arrays["layout.payload"].count, 2);
    assert_eq!(tab.document.read(0, data.len()).unwrap(), data);
    assert!(!tab.document.can_undo());
}
#[test]
fn guarded_branches_reparse_retire_pages_and_restore_with_one_undo() {
    let data = vec![0, 5, 10, 11, 238];
    let template = import_bt_template(
        include_str!("../../../../../../../examples/bt-import/short-circuit.bt"),
        "Guarded values",
        ByteOrder::Little,
    )
    .unwrap();
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(data.clone())));
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.payload"].count,
        2
    );
    assert_eq!(
        find_by_path(&tab.structure.analysis().unwrap().fields, "layout.marker")
            .unwrap()
            .offset,
        4
    );
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "layout.payload", 1, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(
        find_by_path(
            &tab.structure.analysis().unwrap().fields,
            "layout.payload[1]"
        )
        .unwrap()
        .value,
        "11"
    );
    tab.write_structure_scalar("layout.divisor", 0, ScalarType::U8, "10")
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert!(tab.structure.pages.loaded.is_empty());
    let analysis = tab.structure.analysis().unwrap();
    assert_eq!(analysis.paged_arrays["layout.payload"].count, 1);
    assert_eq!(
        find_by_path(&analysis.fields, "layout.marker")
            .unwrap()
            .offset,
        3
    );
    let branch = &analysis.fields[0].children[1].children[0].children;
    assert!(branch.iter().any(|field| field.name == "accepted"));
    assert!(!branch.iter().any(|field| field.name == "fallback"));
    tab.document.undo().unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let analysis = tab.structure.analysis().unwrap();
    assert_eq!(analysis.paged_arrays["layout.payload"].count, 2);
    assert_eq!(
        find_by_path(&analysis.fields, "layout.marker")
            .unwrap()
            .offset,
        4
    );
    assert_eq!(tab.document.read(0, data.len()).unwrap(), data);
    assert!(!tab.document.can_undo());
}
#[test]
fn loop_control_reparse_moves_following_pages_and_one_undo_restores_the_source() {
    let data = vec![5, 0, 2, 255, 238, 10, 11, 12, 13, 14, 15, 16];
    let template = import_bt_template(
        include_str!("../../../../../../../examples/bt-import/controlled-loops.bt"),
        "Control",
        ByteOrder::Little,
    )
    .unwrap();
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(data.clone())));
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.payload"].offset,
        5
    );
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "layout.payload", 6, 1);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert!(!tab.structure.pages.loaded.is_empty());
    tab.write_structure_scalar("layout.count", 0, ScalarType::U8, "2")
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert!(tab.structure.pages.loaded.is_empty());
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.payload"].offset,
        4
    );
    assert_eq!(
        find_by_path(&tab.structure.analysis().unwrap().fields, "layout.marker")
            .unwrap()
            .offset,
        3
    );
    tab.document.undo().unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.payload"].offset,
        5
    );
    assert_eq!(tab.document.read(0, data.len()).unwrap(), data);
    assert!(!tab.document.can_undo());
}
#[test]
fn ordered_loops_reparse_after_edit_and_keep_all_iteration_pages_version_bound() {
    let data = vec![2, 1, 10, 2, 20, 21, 238, 30, 31, 32];
    let template = import_bt_template(
        include_str!("../../../../../../../examples/bt-import/ordered-loops.bt"),
        "Ordered loops",
        ByteOrder::Little,
    )
    .unwrap();
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(data.clone())));
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.tail"].count,
        3
    );
    let path = tab
        .structure
        .analysis()
        .unwrap()
        .paged_arrays
        .keys()
        .find(|p| p.ends_with("[1].payload"))
        .unwrap()
        .clone();
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, &path, 0, 16);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert!(!tab.structure.pages.loaded.is_empty());
    tab.write_structure_scalar("layout.count", 0, ScalarType::U8, "1")
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert!(tab.structure.pages.loaded.is_empty());
    assert!(
        !tab.structure
            .analysis()
            .unwrap()
            .paged_arrays
            .contains_key(&path)
    );
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.tail"].count,
        0
    );
    assert_eq!(
        find_by_path(&tab.structure.analysis().unwrap().fields, "layout.marker")
            .unwrap()
            .offset,
        3
    );
    tab.document.undo().unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.tail"].count,
        3
    );
    assert_eq!(tab.document.read(0, data.len()).unwrap(), data);
    assert!(!tab.document.can_undo());
}
#[test]
fn mutable_locals_recompute_on_edit_and_do_not_grant_file_edit_authority() {
    let data = vec![2, 16, 17, 0, 238];
    let template = import_bt_template(
        include_str!("../../../../../../../examples/bt-import/mutable-locals.bt"),
        "Mutable locals",
        ByteOrder::Little,
    )
    .unwrap();
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(data.clone())));
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.payload"].count,
        2
    );
    assert_eq!(
        find_by_path(&tab.structure.analysis().unwrap().fields, "layout.trailer")
            .unwrap()
            .offset,
        4
    );
    assert!(
        tab.write_structure_scalar("layout.width", 1, ScalarType::U32le, "3")
            .is_err()
    );
    assert!(!tab.document.can_undo());
    tab.write_structure_scalar("layout.count", 0, ScalarType::U8, "1")
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.payload"].count,
        1
    );
    assert_eq!(
        find_by_path(&tab.structure.analysis().unwrap().fields, "layout.trailer")
            .unwrap()
            .offset,
        2
    );
    tab.document.undo().unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.payload"].count,
        2
    );
    assert_eq!(tab.document.read(0, data.len()).unwrap(), data);
    assert!(!tab.document.can_undo());
}
#[test]
fn computed_local_counts_reparse_after_header_edit_without_exposing_local_edit_authority() {
    let data = vec![8, 2, 16, 17, 18, 0, 0, 0, 52, 18, 238];
    let template = import_bt_template(
        include_str!("../../../../../../../examples/bt-import/cursor-locals.bt"),
        "Cursor locals",
        ByteOrder::Little,
    )
    .unwrap();
    let mut tab = DocumentTab::untitled(1);
    tab.document = Document::new(Arc::new(MemorySource::new(data.clone())));
    tab.structure
        .load_json_text(&serde_json::to_string(&template).unwrap(), &tab.document)
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    let fields = &tab.structure.analysis().unwrap().fields[0].children;
    assert_eq!(
        fields
            .iter()
            .map(|f| (f.name.as_str(), f.offset, f.size))
            .collect::<Vec<_>>(),
        [
            ("offset", 0, 1),
            ("remote", 8, 2),
            ("count", 1, 1),
            ("payload", 2, 3),
            ("trailer", 10, 1)
        ]
    );
    assert!(
        tab.write_structure_scalar("layout.saved", 1, ScalarType::I64le, "2")
            .is_err()
    );
    assert!(!tab.document.can_undo());
    let mut tool = StructurePages::default();
    let mut jobs = JobManager::new(1, 8);
    begin(&mut tab, &mut tool, &mut jobs, "layout.payload", 0, 16);
    tab.structure
        .complete_array_page(finish(&mut tool, &mut jobs, true), &tab.document);
    assert_eq!(
        find_by_path(
            &tab.structure.analysis().unwrap().fields,
            "layout.payload[2]"
        )
        .unwrap()
        .value,
        "18"
    );
    tab.write_structure_scalar("layout.count", 1, ScalarType::U8, "1")
        .unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert!(tab.structure.pages.loaded.is_empty());
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.payload"].count,
        2
    );
    assert_eq!(
        find_by_path(&tab.structure.analysis().unwrap().fields, "layout.remote")
            .unwrap()
            .value,
        "4660"
    );
    tab.document.undo().unwrap();
    tab.structure.ensure_analysis(&tab.document).unwrap();
    assert_eq!(
        tab.structure.analysis().unwrap().paged_arrays["layout.payload"].count,
        3
    );
    assert_eq!(tab.document.read(0, data.len()).unwrap(), data);
    assert!(!tab.document.can_undo());
}
