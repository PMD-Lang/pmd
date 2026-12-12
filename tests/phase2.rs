use pmd::{
    assemble, cap, decompile, inspect, parse_json, run, stringify_json, verify, Frame, JsonValue,
    Op, Program, Value,
};

fn run_src(src: &str) -> Vec<String> {
    let prog = assemble(src).expect("assemble");
    run(&prog).expect("run").lines
}

fn temp_path(name: &str) -> String {
    std::env::temp_dir()
        .join(format!("pmd_phase2_{}_{}.txt", std::process::id(), name))
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}

// ---------- examples ----------

#[test]
fn example_functions() {
    assert_eq!(
        run_src(include_str!("../examples/functions.pds")),
        vec!["3628800", "true", "6"]
    );
}

#[test]
fn example_strings() {
    assert_eq!(
        run_src(include_str!("../examples/strings.pds")),
        vec![
            "hello, Pmd",
            "10",
            "answer=42",
            "124",
            "hello",
            "4",
            "0",
            "1"
        ]
    );
}

#[test]
fn example_arrays() {
    assert_eq!(
        run_src(include_str!("../examples/arrays.pds")),
        vec!["42", "7", "5", "0.5"]
    );
}

#[test]
fn example_json() {
    assert_eq!(
        run_src(include_str!("../examples/json.pds")),
        vec!["Pmd", "3", "20", "object", "{\"lang\":\"Pmd\",\"phase\":2}"]
    );
}

#[test]
fn example_stdlib_deterministic_random() {
    let lines = run_src(include_str!("../examples/stdlib.pds"));
    // Seed 42 with the documented SplitMix64 PRNG: fixed sequence.
    assert_eq!(lines[0], "74");
    assert_eq!(lines[1], "15");
    let unit: f64 = lines[2].parse().expect("random_f64 output");
    assert!((0.0..1.0).contains(&unit));
    assert_eq!(lines[3], "true"); // time_now_ms is after the epoch
}

// ---------- functions / recursion ----------

const COUNTDOWN: &str = "\
fn countdown(i64) -> i64 {
  %n = param 0
  %zero = const_i64 0
  %is_zero = cmp_eq_i %n %zero
  %j = jump_if_false %is_zero step
  %r = return %zero
  label step:
  %one = const_i64 1
  %n1 = sub_i %n %one
  %res = call countdown %n1
  %out = return %res
}
";

#[test]
fn recursion_at_depth_limit_succeeds_and_beyond_fails() {
    // limit call_depth 8: countdown(7) nests 8 calls deep, countdown(8) 9.
    let ok = format!(
        "cap stdio\nlimit call_depth 8\n{COUNTDOWN}%n = const_i64 7\n%r = call countdown %n\n%p = print_i %r\n"
    );
    assert_eq!(run_src(&ok), vec!["0"]);

    let too_deep = format!(
        "cap stdio\nlimit call_depth 8\n{COUNTDOWN}%n = const_i64 8\n%r = call countdown %n\n%p = print_i %r\n"
    );
    let prog = assemble(&too_deep).expect("assemble");
    let err = run(&prog).expect_err("depth limit must stop recursion");
    assert!(err.contains("call depth limit exceeded"), "got: {err}");
}

#[test]
fn deep_recursion_and_unbounded_recursion_are_safe() {
    // 200 nested calls succeed under a 256 depth limit, and truly
    // unbounded recursion stops with an error instead of crashing.
    let ok = format!(
        "cap stdio\nlimit call_depth 256\n{COUNTDOWN}%n = const_i64 200\n%r = call countdown %n\n%p = print_i %r\n"
    );
    assert_eq!(run_src(&ok), vec!["0"]);

    let src = "\
fn spin(i64) -> i64 {
  %n = param 0
  %r = call spin %n
  %out = return %r
}
%one = const_i64 1
%r = call spin %one
";
    let prog = assemble(src).expect("assemble");
    let err = run(&prog).expect_err("unbounded recursion must error, not crash");
    assert!(err.contains("call depth limit exceeded"), "got: {err}");
}

#[test]
fn call_budget_is_enforced() {
    let src = format!(
        "cap stdio\nlimit call_depth 64\nlimit call_budget 3\n{COUNTDOWN}%n = const_i64 10\n%r = call countdown %n\n%p = print_i %r\n"
    );
    let prog = assemble(&src).expect("assemble");
    let err = run(&prog).expect_err("call budget must stop recursion");
    assert!(err.contains("call budget exceeded"), "got: {err}");
}

#[test]
fn verifier_rejects_out_of_range_call_limits() {
    for src in [
        "limit call_depth 0\n%x = const_i64 1\n",
        "limit call_depth 257\n%x = const_i64 1\n",
        "limit call_budget 0\n%x = const_i64 1\n",
        "limit call_budget 1000001\n%x = const_i64 1\n",
    ] {
        assert!(assemble(src).is_err(), "must reject: {src}");
    }
}

#[test]
fn verifier_rejects_bad_calls_and_signatures() {
    // Wrong argument lane.
    let src = "\
fn f(i64) -> i64 {
  %n = param 0
  %r = return %n
}
%s = const_str \"x\"
%r = call f %s
";
    let err = assemble(src).expect_err("arg lane mismatch");
    assert!(err.contains("do not match parameters"), "got: {err}");

    // Wrong arity.
    let src = "\
fn f(i64, i64) -> i64 {
  %n = param 0
  %r = return %n
}
%one = const_i64 1
%r = call f %one
";
    assert!(assemble(src).is_err());

    // Param index out of bounds.
    let src = "\
fn f(i64) -> i64 {
  %n = param 1
  %r = return %n
}
%one = const_i64 1
%r = call f %one
";
    let err = assemble(src).expect_err("param out of bounds");
    assert!(err.contains("param index"), "got: {err}");

    // Return lane mismatch.
    let src = "\
fn f(i64) -> str {
  %n = param 0
  %r = return %n
}
%one = const_i64 1
%r = call f %one
";
    assert!(assemble(src).is_err());

    // Return / param in main.
    assert!(assemble("%x = const_i64 1\n%r = return %x\n").is_err());
    assert!(assemble("%x = param 0\n").is_err());

    // Function without return.
    let src = "\
fn f(i64) -> i64 {
  %n = param 0
}
%one = const_i64 1
%r = call f %one
";
    let err = assemble(src).expect_err("no return");
    assert!(err.contains("no return"), "got: {err}");

    // Unknown function, duplicate function, fn after main.
    assert!(assemble("%one = const_i64 1\n%r = call nope %one\n").is_err());
    let dup = "\
fn f() -> i64 {
  %one = const_i64 1
  %r = return %one
}
fn f() -> i64 {
  %one = const_i64 1
  %r = return %one
}
";
    assert!(assemble(dup).is_err());
    let late = "\
%x = const_i64 1
fn f() -> i64 {
  %one = const_i64 1
  %r = return %one
}
";
    assert!(assemble(late).is_err());
}

#[test]
fn verifier_rejects_cross_segment_references() {
    // Main referencing a function-body frame by number.
    let src = "\
fn f() -> i64 {
  %one = const_i64 1
  %r = return %one
}
%x = add_i %0 %0
";
    let err = assemble(src).expect_err("cross-segment reference");
    assert!(err.contains("SSA order"), "got: {err}");
}

#[test]
fn function_with_loop_and_zero_arg_call() {
    let src = "\
cap stdio
fn greet() -> str {
  %s = const_str \"hi\"
  %r = return %s
}
fn count_to(i64) -> i64 {
  %n = param 0
  loop %n {
    %i = loop_index
    %p = print_i %i
  }
  %r = return %n
}
%g = call greet
%p1 = print_str %g
%three = const_i64 3
%c = call count_to %three
%p2 = print_i %c
";
    assert_eq!(run_src(src), vec!["hi", "0", "1", "2", "3"]);
}

#[test]
fn function_falling_off_end_is_a_deterministic_error() {
    // The only return is skipped by a jump to the end of the body.
    let src = "\
fn f(bool) -> i64 {
  %b = param 0
  %j = jump_if_false %b done
  %one = const_i64 1
  %r = return %one
  label done:
}
%f = const_bool false
%r = call f %f
";
    let prog = assemble(src).expect("assemble");
    let err = run(&prog).expect_err("falling off the end must error");
    assert!(err.contains("ended without a return"), "got: {err}");
}

// ---------- strings / bytes ----------

#[test]
fn string_ops() {
    let src = "\
cap stdio
%a = const_str \"abc\"
%b = const_str \"abd\"
%eq = str_eq %a %a
%p1 = print_bool %eq
%cmp = str_cmp %a %b
%p2 = print_i %cmp
%has = str_contains %a %a
%p3 = print_bool %has
%pi = const_f64 3.5
%pi_s = f64_to_str %pi
%p4 = print_str %pi_s
%f_s = const_str \"2.5\"
%f = str_to_f64 %f_s
%p5 = print_f %f
%bytes = str_to_bytes %a
%back = bytes_to_str %bytes
%p6 = print_str %back
%sel = select %eq %a %b
%p7 = print_str %sel
";
    assert_eq!(
        run_src(src),
        vec!["true", "-1", "true", "3.5", "2.5", "abc", "abc"]
    );
}

#[test]
fn string_negative_cases() {
    // Type mismatch is a verifier error.
    assert!(assemble("%a = const_str \"x\"\n%b = const_i64 1\n%c = str_concat %a %b\n").is_err());
    assert!(assemble("%a = const_i64 1\n%b = str_len %a\n").is_err());

    // Slice out of bounds: statically proven since 1.0.16, so the
    // verifier rejects it before run time.
    let src = "\
%s = const_str \"abc\"
%zero = const_i64 0
%nine = const_i64 9
%part = str_slice %s %zero %nine
";
    let err = assemble(src).unwrap_err();
    assert!(err.contains("out of bounds"), "{err}");

    // Slice not on a char boundary: "é" is two UTF-8 bytes.
    let src = "\
%s = const_str \"éx\"
%zero = const_i64 0
%one = const_i64 1
%part = str_slice %s %zero %one
";
    let prog = assemble(src).expect("assemble");
    assert!(run(&prog).unwrap_err().contains("char boundary"));

    // bytes_to_str with invalid UTF-8.
    let src = "%b = const_bytes \"\\xff\"\n%s = bytes_to_str %b\n";
    let prog = assemble(src).expect("assemble");
    assert!(run(&prog).unwrap_err().contains("not valid UTF-8"));

    // str_to_i64 parse failure.
    let src = "%s = const_str \"12x\"\n%n = str_to_i64 %s\n";
    let prog = assemble(src).expect("assemble");
    assert!(run(&prog).unwrap_err().contains("str_to_i64"));

    // const_str pool entry that is not UTF-8 is rejected by the verifier
    // even when built by hand (not through the assembler).
    let mut prog = Program::default();
    prog.strings.push(vec![0xff, 0xfe]);
    prog.frames.push(Frame::new(Op::ConstStr, -1, -1, 0));
    assert!(verify(&prog).unwrap_err().contains("not valid UTF-8"));

    // bytes_get out of bounds: statically proven since 1.0.16.
    let src = "%b = const_bytes \"ab\"\n%i = const_i64 5\n%v = bytes_get %b %i\n";
    let err = assemble(src).unwrap_err();
    assert!(err.contains("out of bounds"), "{err}");
}

// ---------- arrays ----------

#[test]
fn array_negative_cases() {
    // Get / set out of bounds with a constant index and known
    // length: rejected statically by the verifier (1.0.15,
    // PMD-003) instead of failing at run time.
    for src in [
        "%n = const_i64 3\n%z = const_i64 0\n%a = array_i64_new %n %z\n%i = const_i64 3\n%v = array_i64_get %a %i\n",
        "%n = const_i64 3\n%z = const_i64 0\n%a = array_i64_new %n %z\n%i = const_i64 -1\n%b = array_i64_set %a %i %z\n",
        "%n = const_i64 3\n%z = const_f64 0.0\n%a = array_f64_new %n %z\n%i = const_i64 9\n%v = array_f64_get %a %i\n",
    ] {
        let err = assemble(src).expect_err("statically proven out of bounds");
        assert!(err.contains("out of bounds"), "src: {src}, err: {err}");
        assert!(err.contains("statically proven"), "src: {src}, err: {err}");
    }
    // A dynamic index keeps the runtime bounds check.
    let src = "%n = const_i64 3\n%z = const_i64 0\n%a = array_i64_new %n %z\n\
               %s = const_str \"9\"\n%i = str_to_i64 %s\n%v = array_i64_get %a %i\n";
    let prog = assemble(src).expect("dynamic index assembles");
    assert!(run(&prog).unwrap_err().contains("out of bounds"));
    // Negative / oversized length.
    for src in [
        "%n = const_i64 -1\n%z = const_i64 0\n%a = array_i64_new %n %z\n",
        "%n = const_i64 1000001\n%z = const_i64 0\n%a = array_i64_new %n %z\n",
    ] {
        let prog = assemble(src).expect("assemble");
        assert!(run(&prog).unwrap_err().contains("out of allowed range"));
    }
    // Type mismatch.
    assert!(assemble("%s = const_str \"x\"\n%n = array_len %s\n").is_err());
    assert!(assemble(
        "%n = const_i64 3\n%z = const_i64 0\n%a = array_i64_new %n %z\n%v = array_f64_get %a %z\n"
    )
    .is_err());
}

// ---------- JSON ----------

#[test]
fn json_parse_stringify_roundtrip() {
    let text = "{\"a\":[1,2.5,true,null,\"x\\n\\u00e9\\ud83d\\ude00\"],\"b\":{},\"c\":-3e2}";
    let v = parse_json(text).expect("parse");
    let out = stringify_json(&v).expect("stringify");
    let back = parse_json(&out).expect("reparse");
    assert_eq!(v, back);
    // Duplicate keys: first position, last value.
    let v = parse_json("{\"a\":1,\"b\":2,\"a\":3}").expect("parse dup");
    assert_eq!(stringify_json(&v).unwrap(), "{\"a\":3,\"b\":2}");
    assert_eq!(parse_json("  [ ] ").unwrap(), JsonValue::Arr(vec![]));
    assert_eq!(parse_json("\"hi\"").unwrap(), JsonValue::Str("hi".into()));
}

#[test]
fn json_parse_errors_are_deterministic() {
    for bad in [
        "",
        "{",
        "[1,]",
        "{\"a\":}",
        "{\"a\" 1}",
        "01",
        "1.",
        "1e",
        "tru",
        "\"unterminated",
        "\"bad\\q\"",
        "\"\\ud83d x\"",
        "[1] extra",
        "{'a':1}",
        "1e999",
    ] {
        let err = parse_json(bad).expect_err(&format!("must reject {bad:?}"));
        assert!(err.contains("json parse error"), "got: {err}");
    }
    // Nesting beyond the limit.
    let deep = format!("{}1{}", "[".repeat(200), "]".repeat(200));
    assert!(parse_json(&deep).unwrap_err().contains("too deep"));
    // Control character in a string.
    assert!(parse_json("\"a\u{0001}b\"").is_err());
}

#[test]
fn json_ops_and_negative_cases() {
    let src = "\
cap stdio
%empty = json_null
%one = const_i64 1
%one_j = json_from_i64 %one
%arr = json_push %empty %one_j
%two = const_i64 2
%two_j = json_from_i64 %two
%arr2 = json_push %arr %two_j
%out = json_stringify %arr2
%p1 = print_str %out
%missing_key = const_str \"nope\"
%obj_text = const_str \"{\\\"a\\\":1}\"
%obj = json_parse %obj_text
%missing = json_get %obj %missing_key
%kind = json_type %missing
%p2 = print_str %kind
";
    assert_eq!(run_src(src), vec!["[1,2]", "null"]);

    // json_at out of bounds, json_get on non-object, wrong as_* type,
    // non-integer as_i64, parse error through the interpreter.
    for (src, needle) in [
        (
            "%t = const_str \"[1]\"\n%j = json_parse %t\n%i = const_i64 5\n%v = json_at %j %i\n",
            "out of bounds",
        ),
        (
            "%t = const_str \"[1]\"\n%j = json_parse %t\n%k = const_str \"a\"\n%v = json_get %j %k\n",
            "json_get needs an object",
        ),
        (
            "%t = const_str \"\\\"x\\\"\"\n%j = json_parse %t\n%v = json_as_i64 %j\n",
            "json_as_i64",
        ),
        (
            "%t = const_str \"1.5\"\n%j = json_parse %t\n%v = json_as_i64 %j\n",
            "json_as_i64",
        ),
        (
            "%t = const_str \"{bad\"\n%j = json_parse %t\n",
            "json parse error",
        ),
        (
            "%z = const_f64 0.0\n%o = const_f64 1.0\n%inf = div_f %o %z\n%j = json_from_f64 %inf\n",
            "json_from_f64",
        ),
    ] {
        // The json_at case is statically proven out of bounds
        // since 1.0.16 and is rejected by the verifier; the rest
        // fail at run time. Either way the named error surfaces.
        let err = match assemble(src) {
            Ok(prog) => run(&prog).unwrap_err(),
            Err(e) => e,
        };
        assert!(err.contains(needle), "src {src} err {err}");
    }
    // Verifier type mismatch.
    assert!(assemble("%s = const_str \"x\"\n%j = json_stringify %s\n").is_err());
}

// ---------- stdlib: time / random / file ----------

#[test]
fn stdlib_capabilities_are_required() {
    for src in [
        "%t = time_now_ms\n",
        "%s = const_i64 1\n%r = random_seed %s\n",
        "%r = random_next_i64\n",
        "%p = const_str \"x\"\n%c = file_read_str %p\n",
        "%p = const_str \"x\"\n%c = const_str \"y\"\n%w = file_write_str %p %c\n",
        "%p = const_str \"x\"\n%e = file_exists %p\n",
    ] {
        let err = assemble(src).expect_err(&format!("capability must be required: {src}"));
        assert!(err.contains("capability"), "got: {err}");
    }
}

#[test]
fn random_is_deterministic_per_seed() {
    let src = "\
cap stdio,random
%seed = const_i64 7
%s = random_seed %seed
%a = random_next_i64
%p1 = print_i %a
%b = random_next_i64
%p2 = print_i %b
%s2 = random_seed %seed
%c = random_next_i64
%p3 = print_i %c
";
    let lines = run_src(src);
    assert_eq!(lines[0], lines[2], "reseeding must replay the sequence");
    assert_ne!(lines[0], lines[1]);

    // random_range bound must be positive; values stay in range.
    let prog = assemble("cap random\n%b = const_i64 0\n%r = random_range %b\n").unwrap();
    assert!(run(&prog).unwrap_err().contains("bound must be positive"));
}

#[test]
fn file_io_roundtrip_and_errors() {
    let path = temp_path("roundtrip");
    let src = format!(
        "\
cap stdio,fs_read,fs_write
%path = const_str \"{path}\"
%content = const_str \"line1\\n\"
%w1 = file_write_str %path %content
%more = const_str \"line2\\n\"
%w2 = file_append_str %path %more
%back = file_read_str %path
%p = print_str %back
%exists = file_exists %path
%pe = print_bool %exists
"
    );
    let lines = run_src(&src);
    assert_eq!(lines, vec!["line1\nline2\n", "true"]);
    let _ = std::fs::remove_file(path.replace("\\\\", "\\"));

    // Reading a missing file is a deterministic runtime error.
    let missing = temp_path("missing_xyz");
    let src = format!("cap fs_read\n%path = const_str \"{missing}\"\n%c = file_read_str %path\n");
    let prog = assemble(&src).expect("assemble");
    assert!(run(&prog).unwrap_err().contains("file_read_str"));
}

// ---------- format / decompile / inspect ----------

#[test]
fn binary_roundtrip_and_decompile_reassemble() {
    for src in [
        include_str!("../examples/functions.pds"),
        include_str!("../examples/json.pds"),
        include_str!("../examples/strings.pds"),
        include_str!("../examples/hello.pds"),
    ] {
        let prog = assemble(src).expect("assemble");
        let bytes = prog.encode();
        assert_eq!(&bytes[0..4], b"PMDC");
        assert_eq!(bytes[6], 2, "minor version 2 (Phase 7)");
        let back = Program::decode(&bytes).expect("decode");
        assert_eq!(back, prog);
        assert_eq!(run(&back).unwrap().lines, run(&prog).unwrap().lines);

        let text = decompile(&prog);
        let reassembled = assemble(&text).expect("reassemble decompiled");
        assert_eq!(
            run(&reassembled).unwrap().lines,
            run(&prog).unwrap().lines,
            "decompiled program must behave the same:\n{text}"
        );
    }
}

#[test]
fn v10_binary_still_decodes_and_runs() {
    // Encode a Phase 1 program, then rewrite the header to the v1.0 form
    // (minor 0, zeroed reserved fields). The body is unchanged.
    let prog = assemble(include_str!("../examples/hello.pds")).expect("assemble");
    let mut bytes = prog.encode();
    bytes[6] = 0; // minor version
    bytes[20..24].copy_from_slice(&0u32.to_le_bytes());
    for b in &mut bytes[40..56] {
        *b = 0;
    }
    let back = Program::decode(&bytes).expect("decode v1.0");
    assert_eq!(back.main_entry, 0);
    assert!(back.functions.is_empty());
    assert_eq!(back.max_call_depth, pmd::DEFAULT_CALL_DEPTH);
    assert_eq!(run(&back).unwrap().lines, vec!["46167000"]);
}

#[test]
fn inspect_reports_phase2_metadata() {
    let prog = assemble(include_str!("../examples/functions.pds")).expect("assemble");
    let text = inspect(&prog);
    assert!(text.contains("v1.2"), "got:\n{text}");
    assert!(text.contains("functions: 4"));
    assert!(text.contains("fn fact(i64) -> i64"));
    assert!(text.contains("max_call_depth: 64"));
    assert_eq!(prog.caps & cap::STDIO, cap::STDIO);
}

#[test]
fn opcode_table_is_complete_and_unique() {
    assert_eq!(Op::ALL.len(), 116); // 112 through 1.0.6 + 4 SQLite in 1.0.7
    let mut codes: Vec<u8> = Op::ALL.iter().map(|op| op.code()).collect();
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes.len(), Op::ALL.len(), "opcode codes must be unique");
    for op in Op::ALL {
        assert_eq!(Op::from_code(op.code()), Some(*op));
        assert_eq!(Op::from_name(op.name()), Some(*op));
    }
}

#[test]
fn last_value_and_conversions() {
    let src = "\
%i = const_i64 41
%f = i64_to_f64 %i
%one = const_f64 1.0
%sum = add_f %f %one
%back = f64_to_i64 %sum
";
    let prog = assemble(src).expect("assemble");
    assert_eq!(run(&prog).unwrap().last, Some(Value::I64(42)));

    // f64_to_i64 out of range.
    let src = "%s = const_str \"1e30\"\n%f = str_to_f64 %s\n%i = f64_to_i64 %f\n";
    let prog = assemble(src).expect("assemble");
    assert!(run(&prog).unwrap_err().contains("out of i64 range"));
}
