use super::*;
#[test]
fn position_queries_share_the_selected_host_view_and_window_pages() {
    let data = include_bytes!("../../../../examples/layout-array/bounded-stream/data.txt");
    let (mut host, signals) = host(data);
    let result = success(call(
        &mut host,
        json!({"kind":"run_script", "request":{"source":"let end view_end()\nseek 1\nlet rest remaining()\nassert_value tell()==1 && !eof()\nseek view_end()\nassert_value eof()"}}),
        None,
    ));
    let AnalysisHostResult::Script(plan) = result else {
        panic!("expected script plan")
    };
    assert_eq!(plan.values["end"], ScriptValue::from(8));
    assert_eq!(plan.values["rest"], ScriptValue::from(7));
    assert!(plan.edits.is_empty());
    assert!(signals.reads().is_empty());
    let template = serde_json::from_str(include_str!(
        "../../../../examples/layout-array/bounded-stream/template.json"
    ))
    .unwrap();
    let (id, _) = open(&mut host, template);
    signals.reads();
    let result = success(call(
        &mut host,
        json!({"kind":"read_array_page","request":{"analysis_id":id,"path":"frame.packets","start":0,"page_size":1}}),
        None,
    ));
    let AnalysisHostResult::ArrayPage { page, .. } = result else {
        panic!("expected page")
    };
    let AnalysisPageResult::Layout(page) = *page else {
        panic!("expected executable page")
    };
    assert_eq!((page.items[0].offset, page.items[0].size), (1, 5));
    assert_eq!(signals.reads(), [(1, 1), (2, 2), (4, 1), (5, 1)]);
}
#[test]
fn predicate_scripts_return_structured_source_faults_and_keep_the_host_usable() {
    let (mut host, signals) = host(b"unchanged");
    let failure = call(
        &mut host,
        json!({"kind":"run_script","request":{
            "source":"import \"lib/check.fobscript\" as checks\ncall result checks::check 0",
            "modules":{"lib/check.fobscript":"function check value\nassert_value $value\nreturn $value\nendfunction"}
        }}),
        None,
    );
    let AnalysisOutcome::Error(fault) = failure else {
        panic!("expected failure")
    };
    assert_eq!(fault.code, AnalysisErrorCode::ScriptError);
    let diagnostic = fault.diagnostic.unwrap();
    assert_eq!(diagnostic.kind, ScriptDiagnosticKind::Assertion);
    assert_eq!(
        (diagnostic.source.as_deref(), diagnostic.line),
        (Some("lib/check.fobscript"), Some(2))
    );
    let good = success(call(
        &mut host,
        json!({"kind":"run_script","request":{"source":"let n 0\nwhile $n<3\nlet n $n+1\nendwhile\nassert_value $n==3"}}),
        None,
    ));
    let AnalysisHostResult::Script(plan) = good else {
        panic!("expected script")
    };
    assert_eq!(plan.values["n"], ScriptValue::Unsigned { value: 3 });
    assert!(plan.edits.is_empty());
    assert!(signals.reads().is_empty());
}
