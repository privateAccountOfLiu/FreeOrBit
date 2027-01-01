use super::*;

#[test]
fn ordinary_template_host_retains_nested_record_pages_and_retires_descendants() {
    let mut data = (0..41).collect::<Vec<u8>>();
    data[0] = 1;
    let (mut host, signals) = host(&data);
    let template = import_bt_template("uchar width; struct Cell { uchar tag; uchar data[width]; }; struct Row { Cell cells[2]; }; Row rows[10];",
        "Nested records", ByteOrder::Little).unwrap();
    let (id, analysis) = open(&mut host, serde_json::to_value(template).unwrap());
    assert_eq!(analysis.record_arrays["layout.rows"].descriptor.stride, 4);
    assert_eq!(signals.reads(), [(0, 1)]);
    assert_eq!(
        code(call(
            &mut host,
            page(id, "layout.rows[8].cells", 0, 1),
            None
        )),
        AnalysisErrorCode::UnknownArray
    );
    let result = success(call(&mut host, page(id, "layout.rows", 8, 1), None));
    let AnalysisHostResult::ArrayPage { page: outer, .. } = result else {
        panic!()
    };
    let AnalysisPageResult::Template(outer) = *outer else {
        panic!()
    };
    assert_eq!(
        outer.record_arrays["layout.rows[8].cells"]
            .descriptor
            .offset,
        33
    );
    assert!(signals.reads().is_empty());
    success(call(
        &mut host,
        page(id, "layout.rows[8].cells", 1, 1),
        None,
    ));
    assert_eq!(signals.reads(), [(35, 1)]);
    let result = success(call(
        &mut host,
        page(id, "layout.rows[8].cells[1].data", 0, 1),
        None,
    ));
    let AnalysisHostResult::ArrayPage { page: inner, .. } = result else {
        panic!()
    };
    let AnalysisPageResult::Packed(inner) = *inner else {
        panic!()
    };
    assert_eq!(inner.fields[0].value, "36");
    for index in 0..8 {
        success(call(&mut host, page(id, "layout.rows", index, 1), None));
    }
    assert_eq!(
        code(call(
            &mut host,
            page(id, "layout.rows[8].cells", 1, 1),
            None
        )),
        AnalysisErrorCode::UnknownArray
    );
    assert_eq!(
        code(call(
            &mut host,
            page(id, "layout.rows[8].cells[1].data", 0, 1),
            None
        )),
        AnalysisErrorCode::UnknownArray
    );
}

fn definition() -> TemplateArrayDefinition {
    import_bt_template_array(
        "uchar width; struct Row { uchar tag; uchar data[width]; }; Row rows[10] <optimize=true>;",
        "Rows",
        "rows",
        ByteOrder::Little,
    )
    .unwrap()
}
fn open_array(host: &mut AnalysisHost<Probe>) -> u64 {
    let result = success(call(
        host,
        json!({"kind":"open_template_array","request":{"definition":definition()}}),
        None,
    ));
    let AnalysisHostResult::TemplateArray { analysis_id, array } = result else {
        panic!()
    };
    assert_eq!((array.count, array.stride, array.offset), (10, 2, 1));
    analysis_id
}
fn page(id: u64, path: &str, start: u64, size: usize) -> Value {
    json!({"kind":"read_array_page","request":{"analysis_id":id,"path":path,"start":start,"page_size":size}})
}

#[test]
fn array_mode_pages_nested_fields_and_rejects_unpublished_evicted_and_closed_paths() {
    let data = (0..21).collect::<Vec<u8>>();
    let mut data = data;
    data[0] = 1;
    let (mut host, signals) = host(&data);
    let id = open_array(&mut host);
    assert_eq!(*signals.reads.lock().unwrap(), [(0, 1)]);
    assert_eq!(
        code(call(&mut host, page(id, "items[9].data", 0, 1), None)),
        AnalysisErrorCode::UnknownArray
    );
    for start in 0..9 {
        let result = success(call(&mut host, page(id, "items", start, 1), None));
        let AnalysisHostResult::ArrayPage { page, .. } = result else {
            panic!()
        };
        let AnalysisPageResult::Template(page) = *page else {
            panic!()
        };
        assert_eq!(page.bytes_read, 1);
        assert_eq!(page.fields[0].offset, 1 + start * 2);
    }
    assert_eq!(
        code(call(&mut host, page(id, "items[0].data", 0, 1), None)),
        AnalysisErrorCode::UnknownArray
    );
    let result = success(call(&mut host, page(id, "items[8].data", 0, 1), None));
    let AnalysisHostResult::ArrayPage {
        page: packed_page, ..
    } = result
    else {
        panic!()
    };
    let AnalysisPageResult::Packed(packed) = *packed_page else {
        panic!()
    };
    assert_eq!(packed.fields[0].value, "18");
    assert!(matches!(
        success(get(&mut host, id)),
        AnalysisHostResult::TemplateArray { .. }
    ));
    success(call(
        &mut host,
        json!({"kind":"close_analysis","request":{"analysis_id":id}}),
        None,
    ));
    assert_eq!(
        code(call(&mut host, page(id, "items", 0, 1), None)),
        AnalysisErrorCode::UnknownAnalysis
    );
}

#[test]
fn failed_array_open_preserves_the_previous_analysis_and_modes_replace_each_other() {
    let mut bytes = vec![1; 21];
    bytes[1] = b'3';
    let (mut host, _) = host(&bytes);
    let id = open_array(&mut host);
    let mut invalid = definition();
    invalid.count = 1000;
    assert_eq!(
        code(call(
            &mut host,
            json!({"kind":"open_template_array","request":{"definition":invalid}}),
            None
        )),
        AnalysisErrorCode::TemplateError
    );
    assert!(matches!(
        success(get(&mut host, id)),
        AnalysisHostResult::TemplateArray { .. }
    ));
    let template = json!({"schema_version":1,"id":"plain","name":"Plain","fields":[{"id":"byte","name":"Byte","at":0,"kind":{"type":"scalar","dtype":"u8"}}]});
    let (normal, _) = open(&mut host, template);
    assert_eq!(code(get(&mut host, id)), AnalysisErrorCode::UnknownAnalysis);
    let replacement = open_array(&mut host);
    assert_ne!(replacement, normal);
    assert_eq!(
        code(get(&mut host, normal)),
        AnalysisErrorCode::UnknownAnalysis
    );
    assert_eq!(
        code(call(
            &mut host,
            json!({"kind":"open_template_array","request":{"definition":definition(),"path":"elsewhere"}}),
            None
        )),
        AnalysisErrorCode::InvalidRequest
    );
    assert!(matches!(
        success(get(&mut host, replacement)),
        AnalysisHostResult::TemplateArray { .. }
    ));
}

#[test]
fn overlapping_page_owners_keep_a_child_alive_until_its_last_publisher_expires() {
    let (mut host, _) = host(&[1; 21]);
    let id = open_array(&mut host);
    success(call(&mut host, page(id, "items", 0, 2), None));
    success(call(&mut host, page(id, "items", 1, 2), None));
    for index in 2..9 {
        success(call(&mut host, page(id, "items", index, 1), None));
    }
    success(call(&mut host, page(id, "items[1].data", 0, 1), None));
    success(call(&mut host, page(id, "items", 9, 1), None));
    assert_eq!(
        code(call(&mut host, page(id, "items[1].data", 0, 1), None)),
        AnalysisErrorCode::UnknownArray
    );
}
