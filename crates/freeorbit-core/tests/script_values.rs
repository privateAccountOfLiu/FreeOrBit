use freeorbit_core::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const EXAMPLE: &str = include_str!("../../../examples/scripts/typed-record.fobscript");
#[path = "script_values/short_circuit.rs"]
mod short_circuit;
fn document(bytes: &[u8]) -> Document {
    Document::new(Arc::new(MemorySource::new(bytes.to_vec())))
}
fn request(source: &str) -> ScriptRequest {
    ScriptRequest {
        modules: Default::default(),
        source: source.into(),
        initial_cursor: 0,
        limits: ScriptLimits::default(),
    }
}
fn run(source: &str) -> Result<ScriptExecution, ScriptError> {
    execute_script_request(&document(&[0; 128]), &request(source), None)
}
fn unsigned(value: u64) -> ScriptValue {
    ScriptValue::Unsigned { value }
}
fn signed(value: i64) -> ScriptValue {
    ScriptValue::Signed { value }
}
fn text(value: &str) -> ScriptValue {
    ScriptValue::Text {
        value: value.into(),
    }
}
fn bytes(value: &[u8]) -> ScriptValue {
    ScriptValue::Bytes {
        value: value.into(),
    }
}
fn environment(document: &Document, permissions: ScriptPermissions) -> ScriptEnvironment {
    ScriptEnvironment::capture(
        document,
        SessionMetadata {
            id: SessionId::new(),
            kind: SessionKind::File,
            address_space: AddressSpace::FileOffset,
            capabilities: SessionCapabilities::READ,
            display_name: "typed.bin".into(),
            source_generation: document.source_generation(),
        },
        permissions,
    )
}
fn invalid(expression: &str) {
    assert!(
        matches!(
            run(&format!("let result {expression}")),
            Err(ScriptError::Syntax { .. })
        ),
        "accepted {expression}"
    );
}

#[test]
fn comparison_expressions_reuse_typed_ordering_and_return_unsigned_flags() {
    let result = run("let less -3 < -1\nlet eq [1,2] == [1,2]\nlet ordered 2 << 1 >= 4\nlet precedence 7 & 1 == 0\nlet grouped (7 & 1) != 0\nlet different \"AB\" != \"CD\"").unwrap();
    for (name, expected) in [
        ("less", 1),
        ("eq", 1),
        ("ordered", 1),
        ("precedence", 0),
        ("grouped", 1),
        ("different", 1),
    ] {
        assert_eq!(result.values[name], unsigned(expected));
    }
    invalid("[1,2] < [2,3]");
}

#[test]
fn number_text_shares_bounded_integer_and_float_rendering() {
    let result = run(include_str!(
        "../../../examples/scripts/number-text.fobscript"
    ))
    .unwrap();
    assert_eq!(result.values["identifier"], text("FFFFFFFFFFFFFFFF"));
    assert_eq!(result.values["delta"], text("-0042"));
    assert_eq!(result.values["measured"], text("  1.25"));
    for expression in [
        r#"number_text(1, {format:"unknown"})"#,
        r#"number_text(-1, {format:"hex_upper"})"#,
        r#"number_text(1, {format:"hex_upper", width:65})"#,
        r#"number_text(1, {format:"hex_upper", precision:2})"#,
        r#"number_text(1.0, {format:"fixed_float", precision:17})"#,
        r#"number_text(1, {format:"fixed_float"})"#,
        r#"number_text(1, {format:"hex_upper", zero_pad:2})"#,
        r#"number_text(1, {format:"hex_upper", callback:"unsafe"})"#,
        r#"number_text(1, "hex_upper")"#,
    ] {
        invalid(expression);
    }
}

#[test]
fn typed_external_record_declares_observations_and_computes_values() {
    let doc = document(b"\xFF\xCD\xCC\xCC\x3D\x03\xE7\x8C\xAB\0");
    let result = execute_script_request(&doc, &request(EXAMPLE), None).unwrap();
    assert_eq!(result.values["score"], signed(-1));
    assert_eq!(result.values["label"], text("猫"));
    assert_eq!(result.values["flags"], bytes(&[0]));
    assert_eq!(result.values["summary"], text("猫: -1"));
    assert_eq!(result.output, "猫: -1");
    assert_eq!(result.variables.len(), 1);
    assert_eq!(result.variables["name_bytes"], 3);
    assert_eq!(result.cursor, 10);
    assert_eq!(result.structure[0].children.len(), 5);
    assert_eq!(result.results.len(), 3);
    assert!(result.results.iter().all(|value| value.range.is_none()));
    assert_eq!(result.plan().values, result.values);
    assert!(!doc.can_undo());
}
#[test]
fn signed_arithmetic_accepts_full_range_without_changing_unsigned_underflow() {
    let result = run("let min -9223372036854775808\nlet max i64(9223372036854775807)\nlet sum $min + $max\nlet difference i64(0) - 1\nlet bits ~i64(0)\nlet shifted (-8 >> 2)").unwrap();
    assert_eq!(result.values["min"], signed(i64::MIN));
    assert_eq!(result.values["sum"], signed(-1));
    assert_eq!(result.values["difference"], signed(-1));
    assert_eq!(result.values["bits"], signed(-1));
    assert_eq!(result.values["shifted"], signed(-2));
    for expression in [
        "0 - 1",
        "-9223372036854775809",
        "i64(9223372036854775807) + 1",
        "-9223372036854775808 / -1",
        "(-1 << 64)",
        "(1 << 64)",
        "(0xFFFFFFFFFFFFFFFF << 1)",
    ] {
        invalid(expression);
    }
}

#[test]
fn typed_example_breakpoint_pauses_in_the_function_with_observed_parameters() {
    let doc = document(b"\xFF\xCD\xCC\xCC\x3D\x03\xE7\x8C\xAB\0");
    let env = environment(&doc, ScriptPermissions::DESKTOP);
    let line = EXAMPLE
        .lines()
        .position(|line| line.starts_with("return "))
        .unwrap()
        + 1;
    let options = ScriptDebugOptions {
        module_breakpoints: Default::default(),
        breakpoints: vec![line],
        pause_on_entry: false,
    };
    let mut pauses = 0;
    let result = debug_script_with_progress_in_environment(
        &doc,
        &request(EXAMPLE),
        &env,
        None,
        ScriptDebugControl {
            options: &options,
            pause_requested: None,
            on_pause: &mut |state| {
                pauses += 1;
                assert_eq!(state.line, line);
                assert_eq!(state.frames.len(), 2);
                assert_eq!(state.reason, ScriptDebugReason::Breakpoint);
                assert_eq!(
                    state.evaluate_value_watch("$label + text($score)").unwrap(),
                    text("猫-1")
                );
                assert_eq!(state.values["score"], signed(-1));
                Ok(ScriptDebugCommand::Continue)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert_eq!(pauses, 1);
    assert_eq!(result.output, "猫: -1");
    assert!(!doc.can_undo());
}
#[test]
fn floats_and_conversions_check_range_and_integer_precision() {
    let result = run("let ratio 1.5\nlet computed $ratio * 2 + 0.25\nlet exact f64(9007199254740994)\nlet integer u64(2.0)\nlet negative i64(-2.0)\nlet parsed u64(\"0xFF\")").unwrap();
    assert_eq!(
        result.values["computed"],
        ScriptValue::Float {
            value: "3.25".into()
        }
    );
    assert_eq!(result.values["integer"], unsigned(2));
    assert_eq!(result.values["negative"], signed(-2));
    assert_eq!(result.values["parsed"], unsigned(255));
    for expression in [
        "f64(9007199254740993)",
        "f64(18446744073709551615)",
        "u64(18446744073709551616.0)",
        "i64(9223372036854775808.0)",
        "i64(2.5)",
        "u64(-1)",
        "1.0 / 0.0",
        "1e308 * 2.0",
        "1e999",
        "f64(\"NaN\")",
        "(1.0 & 2)",
    ] {
        invalid(expression);
    }
}
#[test]
fn f32_reads_preserve_the_binary_value_when_promoted_to_f64() {
    let doc = document(&0.1_f32.to_le_bytes());
    let result = execute_script_request(&doc, &request("let ratio read_f32le"), None).unwrap();
    assert_eq!(
        result.values["ratio"],
        ScriptValue::Float {
            value: f64::from(0.1_f32).to_string()
        }
    );
}
#[test]
fn nonfinite_scalar_observations_roundtrip_without_json_null() {
    let mut raw = f32::NAN.to_le_bytes().to_vec();
    raw.extend(f64::INFINITY.to_be_bytes());
    let doc = document(&raw);
    let result = execute_script_request(
        &doc,
        &request("let nan read_f32le\nfield infinity f64be\npublish_value observed $nan"),
        None,
    )
    .unwrap();
    let json = serde_json::to_value(result.plan()).unwrap();
    assert_eq!(json["values"]["nan"]["value"], "NaN");
    assert_eq!(json["values"]["infinity"]["value"], "inf");
    assert_eq!(
        serde_json::from_value::<ScriptPlan>(json).unwrap(),
        result.plan()
    );
    for command in [
        "let bad $nan + 1",
        "let bad f64($nan)",
        "if_eq $nan $nan\ntell\nendif",
        "write_f64le 0 $nan",
    ] {
        assert!(
            execute_script_request(
                &doc,
                &request(&format!("let nan read_f32le\n{command}")),
                None
            )
            .is_err()
        );
    }
}
#[test]
fn unicode_text_and_binary_builtins_have_explicit_index_units() {
    let result = run("let label \"A猫🦀Z\"\nlet joined $label + \"!\"\nlet length len($label)\nlet count chars($label)\nlet middle substr($label, 1, 2)\nlet binary bytes($middle)\nlet second at($binary, 1)\nlet part slice($binary, 0, 3)\nlet encoded hex($binary)\nlet decoded unhex($encoded)\nlet label_again text($decoded)").unwrap();
    assert_eq!(result.values["length"], unsigned(9));
    assert_eq!(result.values["count"], unsigned(4));
    assert_eq!(result.values["middle"], text("猫🦀"));
    assert_eq!(result.values["part"], bytes("猫".as_bytes()));
    assert_eq!(result.values["second"], unsigned(0x8C));
    assert_eq!(result.values["decoded"], bytes("猫🦀".as_bytes()));
    assert_eq!(result.values["label_again"], text("猫🦀"));
}
#[test]
fn invalid_builtin_arguments_and_cross_kind_operations_are_rejected() {
    for expression in [
        "len(1)",
        "chars(bytes(\"x\"))",
        "at(bytes(\"x\"), 1)",
        "slice(bytes(\"x\"), 0, 2)",
        "substr(\"猫\", 0, 2)",
        "substr(\"x\", -1, 1)",
        "text(unhex(\"FF\"))",
        "unhex(\"A\")",
        "unhex(\"GG\")",
        "bytes(1)",
        "\"x\" + 1",
        "bytes(\"x\") + \"y\"",
        "unknown(1)",
        "len()",
        "at(bytes(\"x\"))",
        "len(1,2,3,4,5,6,7,8,9)",
    ] {
        invalid(expression);
    }
}
#[test]
fn typed_comparisons_are_exact_and_support_strings_and_bytes() {
    let result = run("if_lt -1 18446744073709551615\nmessage signed\nendif\nif_gt 18446744073709551615 9223372036854775807\nmessage exact\nendif\nif_eq \"hello world\" (\"hello \" + \"world\")\nmessage text\nendif\nif_lt unhex(\"00FF\") unhex(\"0100\")\nmessage binary\nendif\nif_gt 1.5 1\nmessage float\nendif").unwrap();
    assert_eq!(result.output, "signed\nexact\ntext\nbinary\nfloat");
    assert!(run("if_eq \"1\" 1\ntell\nendif").is_err());
    assert!(run("if_eq 9007199254740993 9007199254740992.0\ntell\nendif").is_err());
}
#[test]
fn functions_accept_quoted_grouped_typed_arguments_and_restore_caller_scope() {
    let result = run("function combine label delta raw\nlet private \"hidden\"\nreturn $label + text($delta) + hex($raw)\nendfunction\nlet private 7\ncall result combine \"hello world \" (-2 + 1) unhex(\"FF\")\nlet fallback 9\nfunction empty text\nlet temp $text\nendfunction\ncall fallback empty \"unused\"").unwrap();
    assert_eq!(result.values["result"], text("hello world -1FF"));
    assert_eq!(result.values["private"], unsigned(7));
    assert_eq!(result.values["fallback"], unsigned(0));
    assert!(!result.values.contains_key("label"));
    assert!(!result.values.contains_key("temp"));
}
#[test]
fn recursive_typed_returns_share_statement_and_call_depth_limits() {
    let source = "function repeat_label label count\nif_eq $count 0\nreturn $label\nendif\ncall next repeat_label ($label + \"!\") ($count - 1)\nreturn $next\nendfunction\ncall result repeat_label \"x\" 3";
    assert_eq!(run(source).unwrap().values["result"], text("x!!!"));
    let mut req = request(source);
    req.limits.statements = 5;
    assert!(matches!(
        execute_script_request(&document(&[]), &req, None),
        Err(ScriptError::StatementLimit { .. })
    ));
    assert!(matches!(
        run(
            "function forever text\ncall result forever $text\nreturn $result\nendfunction\ncall result forever \"x\""
        ),
        Err(ScriptError::CallDepthLimit { .. })
    ));
}
#[test]
fn reassignment_removes_stale_legacy_unsigned_values() {
    let result = run("let x 1\nlet x \"changed\"\nlet y 2\nlet y -2\nlet z 3\nlet z 1.5").unwrap();
    assert!(result.variables.is_empty());
    assert_eq!(result.values["x"], text("changed"));
    assert_eq!(result.values["y"], signed(-2));
    assert_eq!(result.values["z"].type_name(), "f64");
}
#[test]
fn variable_memory_is_shared_across_suspended_callers() {
    let large = "x".repeat(22_000);
    let source = format!(
        "function echo arg\nreturn $arg\nendfunction\nlet text \"{large}\"\nlet other $text\ncall result echo $text"
    );
    assert!(matches!(
        run(&source),
        Err(ScriptError::ValueBytesLimit { .. })
    ));
}
#[test]
fn returned_locals_release_the_shared_budget_and_reassignment_refunds_memory() {
    let large = "x".repeat(20_000);
    let source = format!(
        "function echo arg\nreturn $arg\nendfunction\nlet data \"{large}\"\nrepeat 15 index\ncall result echo $data\nlet result \"small\"\nendrepeat"
    );
    assert_eq!(run(&source).unwrap().values["result"], text("small"));
}
#[test]
fn expression_copy_work_and_concatenation_have_separate_limits() {
    let large = "x".repeat(32_000);
    let source = format!(
        "let data \"{large}\"\nlet copy {}",
        std::iter::repeat_n("substr($data,0,0)", 40)
            .collect::<Vec<_>>()
            .join(" + ")
    );
    assert!(
        matches!(run(&source), Err(ScriptError::Syntax { message, .. }) if message.contains("work exceeds"))
    );
    let source = format!("let data \"{large}\"\nlet bigger $data + $data + $data");
    assert!(run(&source).is_err());
}
#[test]
fn expression_nesting_and_argument_syntax_are_bounded() {
    invalid(&format!("{}1{}", "(".repeat(70), ")".repeat(70)));
    for source in [
        "function f arg\nreturn $arg\nendfunction\ncall result f (1",
        "function f arg\nreturn $arg\nendfunction\ncall result f \"unterminated",
        "let x \"bad\\q\"",
    ] {
        assert!(run(source).is_err());
    }
}
#[test]
fn typed_reads_use_strict_decoding_ranges_and_overlay_values() {
    let doc = document(b"\xFE\xFF\xFE\xFFHi\0Z\0\0\0");
    let result = execute_script_request(&doc, &request("let signed read_i16le\nlet other read_i16be_at 2\nlet position tell\nseek 4\nlet label read_utf8_z_next 3\nlet wide read_utf16le_z_next 2\nlet raw read_bytes 0 2"), None).unwrap();
    assert_eq!(result.values["signed"], signed(-2));
    assert_eq!(result.values["other"], signed(-257));
    // The random-access scalar does not advance the cursor.
    assert_eq!(result.values["position"], unsigned(2));
    assert_eq!(result.values["label"], text("Hi"));
    assert_eq!(result.values["wide"], text("Z"));
    assert_eq!(result.values["raw"], bytes(&[0xFE, 0xFF]));
    assert_eq!(result.cursor, 11);
}
#[test]
fn typed_text_and_bytes_reads_reject_invalid_encodings_and_truncation() {
    let doc = document(&[0xFF, 0x00, 0xD8]);
    for source in [
        "let x read_utf8 0 1",
        "let x read_ascii 0 1",
        "let x read_utf16le 1 1",
        "let x read_bytes 0 4",
        "let x read_i32le",
        "let x read_utf8_z 0 1",
    ] {
        assert!(
            execute_script_request(&doc, &request(source), None).is_err(),
            "{source}"
        );
    }
}
#[test]
fn byte_variable_reads_are_not_limited_by_hex_publication_expansion() {
    let doc = document(&vec![0xFF; 40_000]);
    let result = execute_script_request(
        &doc,
        &request("let raw read_bytes_next 40000\nlet length len($raw)"),
        None,
    )
    .unwrap();
    assert_eq!(result.values["length"], unsigned(40_000));
    assert_eq!(result.cursor, 40_000);
    assert!(result.results.is_empty());
}
#[test]
fn typed_reads_share_access_limits_and_do_not_mutate_the_document() {
    let doc = document(b"Hello");
    let mut req = request("let label read_utf8_next 5");
    req.limits.bytes_accessed = 4;
    assert!(matches!(
        execute_script_request(&doc, &req, None),
        Err(ScriptError::AccessLimit { .. })
    ));
    assert!(!doc.can_undo());
}
#[test]
fn computed_text_bytes_signed_and_float_writes_form_one_undo_transaction() {
    let mut doc = document(&[0; 32]);
    let source = "let label \"猫\"\nwrite_value_utf8 0 $label\nwrite_value_utf16le (1 + 3) $label\nwrite_value_bytes 6 (unhex(\"FF\") + bytes(\"!\"))\nlet negative -2\nwrite_i16be 8 $negative\nlet ratio 1.5\nwrite_f32le 12 $ratio\nwrite_f64be 16 ($ratio + 0.5)\nlet readback read_bytes 6 2\nmessage_value hex($readback)";
    let result = execute_script_request(&doc, &request(source), None).unwrap();
    assert_eq!(result.output, "FF21");
    assert_eq!(doc.read(0, 32).unwrap(), [0; 32]);
    apply_script_execution(&mut doc, &result).unwrap();
    assert_eq!(doc.read(0, 3).unwrap(), "猫".as_bytes());
    assert_eq!(doc.read(8, 2).unwrap(), (-2_i16).to_be_bytes());
    assert_eq!(doc.read(12, 4).unwrap(), 1.5_f32.to_le_bytes());
    assert_eq!(doc.read(16, 8).unwrap(), 2.0_f64.to_be_bytes());
    doc.undo().unwrap();
    assert_eq!(doc.read(0, 32).unwrap(), [0; 32]);
    assert!(!doc.can_undo());
}
#[test]
fn old_literal_commands_do_not_interpolate_variables() {
    let result =
        run("let name \"expanded\"\nwrite_utf8 0 $name\nmessage $name\nlet raw read_utf8 0 5")
            .unwrap();
    assert_eq!(result.output, "$name");
    assert_eq!(result.values["raw"], text("$name"));
}
#[test]
fn invalid_typed_writes_fail_before_any_commit() {
    let doc = document(&[0; 32]);
    for command in [
        "write_value_ascii 0 \"猫\"",
        "write_value_utf8 0 bytes(\"x\")",
        "write_value_bytes 0 \"x\"",
        "write_f32le 0 1e300",
        "write_f32be 0 1e-300",
        "write_f64le 0 18446744073709551615",
        "write_value_utf8 31 \"long\"",
        "write_i8 0 -129",
    ] {
        assert!(
            execute_script_request(&doc, &request(&format!("write 0 AA\n{command}")), None)
                .is_err(),
            "{command}"
        );
        assert!(!doc.can_undo());
        assert_eq!(doc.read(0, 1).unwrap(), [0]);
    }
}
#[test]
fn typed_writes_obey_access_budget_and_readonly_permissions() {
    let doc = document(&[0; 128]);
    let env = environment(&doc, ScriptPermissions::READ_ONLY);
    for source in [
        "write_value_ascii 0 \"x\"",
        "write_value_utf8 0 \"x\"",
        "write_value_utf16le 0 \"x\"",
        "write_value_bytes 0 bytes(\"x\")",
        "write_f32le 0 1.5",
        "write_f32be 0 1.5",
        "write_f64le 0 1.5",
        "write_f64be 0 1.5",
    ] {
        assert!(
            matches!(
                execute_script_request_in_environment(&doc, &request(source), &env, None),
                Err(ScriptError::PermissionDenied {
                    capability: "edit_overlay",
                    ..
                })
            ),
            "{source}"
        );
    }
    let mut req = request("write_value_utf16le 0 \"abc\"");
    req.limits.bytes_accessed = 5;
    assert!(matches!(
        execute_script_request(&doc, &req, None),
        Err(ScriptError::AccessLimit { .. })
    ));
}
#[test]
fn denying_byte_reads_covers_all_typed_assignments() {
    let doc = document(&[0; 128]);
    let env = environment(
        &doc,
        ScriptPermissions {
            read_bytes: false,
            ..ScriptPermissions::DESKTOP
        },
    );
    for source in [
        "let x read_i8",
        "let x read_f32le",
        "let x read_f64be_at 0",
        "let x read_utf8_next 1",
        "let x read_utf16le_z_next 1",
        "let x read_bytes 0 1",
    ] {
        assert!(
            matches!(
                execute_script_request_in_environment(&doc, &request(source), &env, None),
                Err(ScriptError::PermissionDenied {
                    capability: "read_bytes",
                    ..
                })
            ),
            "{source}"
        );
    }
    assert!(
        execute_script_request_in_environment(
            &doc,
            &request("let x bytes(\"pure\")\npublish_value result $x"),
            &env,
            None
        )
        .is_ok()
    );
}
#[test]
fn typed_output_and_publications_obey_their_retained_budget() {
    let mut req = request("message_value \"long\"");
    req.limits.output_bytes = 3;
    assert!(matches!(
        execute_script_request(&document(&[]), &req, None),
        Err(ScriptError::OutputLimit { .. })
    ));
    let large = "x".repeat(32_000);
    assert!(matches!(
        run(&format!(
            "let x \"{large}\"\nrepeat 3 index\npublish_value copy $x\nendrepeat"
        )),
        Err(ScriptError::ResultBytesLimit { .. })
    ));
}
#[test]
fn typed_cancellation_and_stale_bindings_never_apply_partial_edits() {
    let mut doc = document(&[0; 32]);
    let flag = AtomicBool::new(false);
    let result = execute_script_with_progress(
        &doc,
        "write_value_utf8 0 \"ok\"\nmessage_value \"done\"",
        0,
        ScriptLimits::default(),
        Some(&flag),
        |count, _| {
            if count == 1 {
                flag.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(matches!(result, Err(ScriptError::Cancelled)));
    assert!(!doc.can_undo());
    let result = execute_script_request(&doc, &request("write_value_utf8 0 \"ok\""), None).unwrap();
    doc.overwrite(0, &[1]).unwrap();
    assert!(matches!(
        apply_script_execution(&mut doc, &result),
        Err(ScriptError::StaleDocument)
    ));
}
#[test]
fn typed_frame_watches_use_observed_values_and_reject_host_operations() {
    let doc = document(&[0; 32]);
    let env = environment(&doc, ScriptPermissions::DESKTOP);
    let source = "function decorate label delta\nlet local $label + text($delta)\nreturn $local\nendfunction\nlet label \"caller\"\ncall result decorate \"callee \" -2\npublish_value output $result";
    let mut seen = false;
    debug_script_with_progress_in_environment(
        &doc,
        &request(source),
        &env,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                if state.line == 3 {
                    seen = true;
                    assert_eq!(
                        state.evaluate_value_watch("$local").unwrap(),
                        text("callee -2")
                    );
                    assert_eq!(
                        state.evaluate_frame_value_watch(0, "$label").unwrap(),
                        text("caller")
                    );
                    assert_eq!(
                        state.evaluate_frame_value_watch(1, "$delta").unwrap(),
                        signed(-2)
                    );
                    assert!(state.evaluate_watch("$delta").is_err());
                    for expression in ["read_u8(0)", "write(0,1)", "session()", "$missing"] {
                        assert!(state.evaluate_value_watch(expression).is_err());
                    }
                    let json = serde_json::to_value(&state).unwrap();
                    let restored: ScriptDebugState = serde_json::from_value(json).unwrap();
                    assert_eq!(restored, state);
                }
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert!(seen);
}
#[test]
fn legacy_debug_json_and_plan_json_without_typed_values_remain_valid() {
    let doc = document(&[]);
    let env = environment(&doc, ScriptPermissions::DESKTOP);
    let mut seen = false;
    debug_script_with_progress_in_environment(
        &doc,
        &request("let n 4\ntell"),
        &env,
        None,
        ScriptDebugControl {
            options: &ScriptDebugOptions::default(),
            pause_requested: None,
            on_pause: &mut |state| {
                if state.line == 2 {
                    let mut json = serde_json::to_value(&state).unwrap();
                    json.as_object_mut().unwrap().remove("values");
                    for frame in json["frames"].as_array_mut().unwrap() {
                        frame.as_object_mut().unwrap().remove("values");
                    }
                    let restored: ScriptDebugState = serde_json::from_value(json).unwrap();
                    assert_eq!(
                        restored.evaluate_value_watch("$n + 1").unwrap(),
                        unsigned(5)
                    );
                    seen = true;
                }
                Ok(ScriptDebugCommand::Step)
            },
        },
        |_, _| {},
    )
    .unwrap();
    assert!(seen);
    let mut json = serde_json::to_value(run("let n 4").unwrap().plan()).unwrap();
    json.as_object_mut().unwrap().remove("values");
    let restored: ScriptPlan = serde_json::from_value(json).unwrap();
    assert_eq!(restored.variables["n"], 4);
    assert!(restored.values.is_empty());
}
#[test]
fn value_previews_bound_multibyte_strings_and_escape_controls() {
    assert_eq!(text("猫\n猫").preview(2), "\"猫\\n\"…");
    let preview = bytes(&[255; 100]).preview(12);
    assert!(preview.len() < 60);
    assert!(preview.contains("100 bytes"));
    assert!(text(&"猫".repeat(10_000)).preview(120).len() < 400);
}
