//! AI-support surface: MCP decompile/new/benchmark/explain tools,
//! structured diagnostics (code/frame/line/hint), llms/AGENTS
//! resources, and the examples/agent programs. All MCP checks go
//! through real JSON-RPC messages (`handle_message` and a spawned
//! `pmd mcp` over stdio).

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use pmd::mcp::handle_message;
use pmd::{assemble, diagnose_error, parse_json, stringify_json, JsonValue};

fn json(text: &str) -> JsonValue {
    parse_json(text).unwrap()
}

fn get<'a>(value: &'a JsonValue, key: &str) -> &'a JsonValue {
    value
        .get(key)
        .unwrap_or_else(|| panic!("missing key {key} in {value:?}"))
}

fn as_arr(value: &JsonValue) -> Vec<JsonValue> {
    match value {
        JsonValue::Arr(items) => items.clone(),
        other => panic!("not an array: {other:?}"),
    }
}

fn call(id: i64, name: &str, arguments: JsonValue) -> JsonValue {
    let msg = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/call\",\"params\":{{\"name\":{},\"arguments\":{}}}}}",
        stringify_json(&JsonValue::Str(name.to_string())).unwrap(),
        stringify_json(&arguments).unwrap()
    );
    json(&handle_message(&msg).unwrap())
}

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn text(s: &str) -> JsonValue {
    JsonValue::Str(s.to_string())
}

fn structured_of(resp: &JsonValue) -> JsonValue {
    get(get(resp, "result"), "structuredContent").clone()
}

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "pmd_mcp_agent_{}_{}_{}",
        std::process::id(),
        name,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

const HELLO: &str = "cap stdio\n%who = const_str \"Pmd\"\n%p = print_str %who\n";

#[test]
fn mcp_decompile_roundtrip() {
    let resp = call(1, "decompile", obj(vec![("source", text(HELLO))]));
    let structured = structured_of(&resp);
    assert_eq!(get(&structured, "ok"), &JsonValue::Bool(true));
    let listing = get(&structured, "source").as_str().unwrap().to_string();
    assert!(listing.contains("print_str"), "{listing}");
    // The listing re-assembles and runs to the same output.
    let resp = call(2, "run", obj(vec![("source", text(&listing))]));
    let structured = structured_of(&resp);
    assert_eq!(
        get(&structured, "lines"),
        &JsonValue::Arr(vec![text("Pmd")])
    );
}

#[test]
fn mcp_new_returns_files_without_writing_then_writes_with_path() {
    // No path: files returned, nothing written.
    let resp = call(
        1,
        "new",
        obj(vec![("template", text("web")), ("name", text("demo"))]),
    );
    let structured = structured_of(&resp);
    assert_eq!(get(&structured, "ok"), &JsonValue::Bool(true));
    assert_eq!(get(&structured, "written"), &JsonValue::Bool(false));
    let files = as_arr(get(&structured, "files"));
    let paths: Vec<&str> = files
        .iter()
        .map(|f| get(f, "path").as_str().unwrap())
        .collect();
    assert!(paths.contains(&"src/main.pds"), "{paths:?}");
    assert!(paths.contains(&"public/index.html"), "{paths:?}");
    let handler = files
        .iter()
        .find(|f| get(f, "path").as_str() == Some("src/main.pds"))
        .unwrap();
    assert!(get(handler, "content")
        .as_str()
        .unwrap()
        .contains("fn handle"));

    // With path: written, handler verifies, second write refused.
    let root = temp_dir("new-web");
    let app = root.join("myapp");
    let resp = call(
        2,
        "new",
        obj(vec![
            ("template", text("web")),
            ("path", text(&app.to_string_lossy())),
        ]),
    );
    let structured = structured_of(&resp);
    assert_eq!(get(&structured, "written"), &JsonValue::Bool(true));
    assert_eq!(get(&structured, "name").as_str(), Some("myapp"));
    assert!(app.join("src/main.pds").is_file());
    let resp = call(
        3,
        "check",
        obj(vec![(
            "path",
            text(&app.join("src/main.pds").to_string_lossy()),
        )]),
    );
    assert_eq!(get(&structured_of(&resp), "ok"), &JsonValue::Bool(true));

    let resp = call(
        4,
        "new",
        obj(vec![
            ("template", text("web")),
            ("path", text(&app.to_string_lossy())),
        ]),
    );
    assert_eq!(
        get(get(&resp, "result"), "isError"),
        &JsonValue::Bool(true),
        "non-empty dir without overwrite must be refused"
    );
    let resp = call(
        5,
        "new",
        obj(vec![
            ("template", text("lambda")),
            ("path", text(&app.to_string_lossy())),
            ("overwrite", JsonValue::Bool(true)),
        ]),
    );
    assert_eq!(
        get(&structured_of(&resp), "written"),
        &JsonValue::Bool(true)
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(app.join("bootstrap"))
            .unwrap()
            .permissions()
            .mode();
        assert!(mode & 0o111 != 0, "bootstrap must be executable");
    }
    let _ = std::fs::remove_dir_all(&root);

    // Unknown template is a tool error naming the options.
    let resp = call(6, "new", obj(vec![("template", text("rails"))]));
    let structured = structured_of(&resp);
    assert_eq!(get(&structured, "ok"), &JsonValue::Bool(false));
    assert!(get(&structured, "error")
        .as_str()
        .unwrap()
        .contains("hello, web, lambda"));
}

#[test]
fn mcp_benchmark_interpreter_and_native() {
    let source =
        "cap stdio\n%x = const_i64 6\n%y = const_i64 7\n%z = mul_i %x %y\n%p = print_i %z\n";
    let resp = call(
        1,
        "benchmark",
        obj(vec![
            ("source", text(source)),
            ("iterations", JsonValue::Num(3.0)),
        ]),
    );
    let structured = structured_of(&resp);
    assert_eq!(
        get(&structured, "ok"),
        &JsonValue::Bool(true),
        "{structured:?}"
    );
    assert_eq!(get(&structured, "lines"), &JsonValue::Arr(vec![text("42")]));
    let interp = get(&structured, "interpreter");
    assert!(matches!(get(interp, "medianMs"), JsonValue::Num(n) if *n >= 0.0));
    assert_eq!(as_arr(get(interp, "samplesMs")).len(), 3);
    // Native is available on the supported Linux hosts; when it is,
    // outputs must match the interpreter exactly.
    let native = get(&structured, "native");
    if get(native, "available") == &JsonValue::Bool(true) {
        assert_eq!(get(native, "outputsMatch"), &JsonValue::Bool(true));
        assert!(matches!(get(native, "binaryBytes"), JsonValue::Num(n) if *n > 0.0));
        assert!(structured.get("speedup").is_some());
    }

    // native: false skips the native engine entirely.
    let resp = call(
        2,
        "benchmark",
        obj(vec![
            ("source", text(source)),
            ("iterations", JsonValue::Num(2.0)),
            ("native", JsonValue::Bool(false)),
        ]),
    );
    let structured = structured_of(&resp);
    assert_eq!(get(&structured, "ok"), &JsonValue::Bool(true));
    assert!(structured.get("native").is_none());

    // Out-of-range iterations are a structured tool error.
    let resp = call(
        3,
        "benchmark",
        obj(vec![
            ("source", text(source)),
            ("iterations", JsonValue::Num(0.0)),
        ]),
    );
    assert_eq!(get(get(&resp, "result"), "isError"), &JsonValue::Bool(true));
}

#[test]
fn mcp_explain_program_error_and_broken_program() {
    // Explain a valid program.
    let resp = call(1, "explain", obj(vec![("source", text(HELLO))]));
    let structured = structured_of(&resp);
    assert_eq!(get(&structured, "valid"), &JsonValue::Bool(true));
    assert_eq!(
        get(&structured, "capabilities"),
        &JsonValue::Arr(vec![text("stdio")])
    );
    assert!(!as_arr(get(&structured, "opcodeCounts")).is_empty());

    // Explain an error string.
    let resp = call(
        2,
        "explain",
        obj(vec![(
            "error",
            text("frame 1: print_i requires capability [\"stdio\"], not granted in header"),
        )]),
    );
    let structured = structured_of(&resp);
    let diag = get(&structured, "diagnostic");
    assert_eq!(get(diag, "code").as_str(), Some("PMD_CAPABILITY"));
    assert_eq!(get(diag, "frame"), &JsonValue::Num(1.0));
    assert!(get(diag, "hint").as_str().unwrap().contains("cap stdio"));

    // Explain a broken program: valid=false, diagnostic with line.
    let resp = call(
        3,
        "explain",
        obj(vec![(
            "source",
            text("%x = const_i64 1\n%p = print_i %x\n"),
        )]),
    );
    let structured = structured_of(&resp);
    assert_eq!(get(&structured, "valid"), &JsonValue::Bool(false));
    let diag = get(&structured, "diagnostic");
    assert_eq!(get(diag, "code").as_str(), Some("PMD_CAPABILITY"));
    assert_eq!(get(diag, "line"), &JsonValue::Num(2.0));

    // Neither program nor error is a tool error.
    let resp = call(4, "explain", obj(vec![]));
    assert_eq!(get(get(&resp, "result"), "isError"), &JsonValue::Bool(true));
}

#[test]
fn mcp_structured_errors_carry_code_position_and_hint() {
    // Missing capability: code + frame + source line + hint.
    let resp = call(
        1,
        "check",
        obj(vec![(
            "source",
            text("%x = const_i64 1\n%p = print_i %x\n"),
        )]),
    );
    let structured = structured_of(&resp);
    assert_eq!(get(&structured, "ok"), &JsonValue::Bool(false));
    assert_eq!(get(&structured, "code").as_str(), Some("PMD_CAPABILITY"));
    assert_eq!(get(&structured, "frame"), &JsonValue::Num(1.0));
    assert_eq!(get(&structured, "line"), &JsonValue::Num(2.0));
    assert!(get(&structured, "hint")
        .as_str()
        .unwrap()
        .contains("cap stdio"));

    // Lane mismatch.
    let resp = call(
        2,
        "check",
        obj(vec![(
            "source",
            text("cap stdio\n%x = const_i64 1\n%y = add_f %x %x\n"),
        )]),
    );
    let structured = structured_of(&resp);
    assert_eq!(get(&structured, "code").as_str(), Some("PMD_LANE_MISMATCH"));
    assert_eq!(get(&structured, "line"), &JsonValue::Num(3.0));
    assert!(get(&structured, "hint")
        .as_str()
        .unwrap()
        .contains("i64_to_f64"));

    // Unknown opcode suggests the closest match.
    let resp = call(
        3,
        "check",
        obj(vec![(
            "source",
            text("cap stdio\n%x = const_i64 1\n%p = printt_i %x\n"),
        )]),
    );
    let structured = structured_of(&resp);
    assert_eq!(
        get(&structured, "code").as_str(),
        Some("PMD_UNKNOWN_OPCODE")
    );
    assert!(get(&structured, "hint")
        .as_str()
        .unwrap()
        .contains("print_i"));
}

#[test]
fn diagnostics_classify_common_errors() {
    let cases = [
        (
            "frame 3: add_f needs f64 operands, got i64 and i64",
            "PMD_LANE_MISMATCH",
        ),
        (
            "frame 2: operand references %5, which is not an earlier frame of the same function/main segment (SSA order / bounds)",
            "PMD_SSA_ORDER",
        ),
        ("line 4: unknown value %nope", "PMD_UNKNOWN_VALUE"),
        ("line 1: unknown function nope", "PMD_UNKNOWN_NAME"),
        ("frame 0: param index 3 out of bounds (function takes 1)", "PMD_PARAM_INDEX"),
        ("function f: body has no return", "PMD_RETURN"),
        (
            "frame 1: jump target 0 must be a later frame in the same segment (forward jumps only)",
            "PMD_JUMP",
        ),
    ];
    for (message, code) in cases {
        let diag = diagnose_error(message);
        assert_eq!(diag.code, code, "{message}");
        assert!(diag.hint.is_some(), "{message} should carry a hint");
    }

    // Assembler/verifier plain-text errors carry position + hint.
    let err = assemble("%x = const_i64 1\n%p = print_i %x\n").unwrap_err();
    assert!(err.contains("(source line 2)"), "{err}");
    assert!(err.contains("; hint: add `cap stdio`"), "{err}");
}

#[test]
fn mcp_llms_agents_and_agent_example_resources() {
    let read = |id: i64, uri: &str| -> String {
        let msg = format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"resources/read\",\"params\":{{\"uri\":{}}}}}",
            stringify_json(&text(uri)).unwrap()
        );
        let resp = json(&handle_message(&msg).unwrap());
        let contents = as_arr(get(get(&resp, "result"), "contents"));
        get(&contents[0], "text").as_str().unwrap().to_string()
    };
    let llms = read(1, "pmd://llms");
    assert!(
        llms.contains("Pmd") && llms.contains("116 opcodes"),
        "{llms:.200}"
    );
    assert!(llms.contains(pmd::VERSION), "llms.txt records the release");
    let full = read(2, "pmd://llms-full");
    assert!(full.contains("0xd2 ffi_call_str"), "full opcode table");
    assert!(
        full.contains("benchmark"),
        "full reference documents MCP tools"
    );
    let agents = read(3, "pmd://agents");
    assert!(agents.contains("cap stdio") && agents.contains("PMD_CAPABILITY"));
    for name in ["hello", "web_handler", "json_api", "file_io"] {
        let example = read(4, &format!("pmd://examples/agent/{name}"));
        assert!(example.contains("cap "), "{name}: {example:.100}");
    }
}

#[test]
fn agent_examples_check_and_run() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/agent");
    let pmd = env!("CARGO_BIN_EXE_pmd");
    for name in ["hello", "web_handler", "json_api", "file_io"] {
        let file = root.join(format!("{name}.pds"));
        let out = Command::new(pmd).arg("check").arg(&file).output().unwrap();
        assert!(
            out.status.success(),
            "{name} check: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        // Canonical formatting, so agents copy a clean style.
        let out = Command::new(pmd)
            .args(["fmt", "--check"])
            .arg(&file)
            .output()
            .unwrap();
        assert!(out.status.success(), "{name} fmt --check");
    }
    let run = |name: &str, cwd: Option<&PathBuf>| -> String {
        let mut cmd = Command::new(pmd);
        cmd.arg("run").arg(root.join(format!("{name}.pds")));
        if let Some(cwd) = cwd {
            cmd.current_dir(cwd);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "{name} run: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    };
    assert_eq!(run("hello", None), "hello, agent!\n120\n0\n1\n2\n");
    assert_eq!(
        run("json_api", None),
        "{\"ok\":true,\"hello\":\"Pmd\",\"count\":3}\n\
         {\"ok\":true,\"hello\":\"world\",\"count\":0}\n\
         {\"ok\":false,\"error\":\"request body is not valid JSON\"}\n"
    );
    assert!(run("web_handler", None).contains("pmd serve"));
    // file_io writes into its working directory; run it in a temp dir.
    let dir = temp_dir("file-io");
    let out = run("file_io", Some(&dir));
    assert!(out.contains("hello from Pmd\nsecond line"), "{out}");
    assert!(dir.join("pmd_agent_example.txt").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mcp_new_tools_over_real_stdio() {
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let mut child = Command::new(pmd)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"new","arguments":{"template":"hello","name":"demo"}}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"explain","arguments":{"error":"line 2: unknown opcode printt_i"}}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"benchmark","arguments":{"source":"cap stdio\n%x = const_i64 42\n%p = print_i %x\n","iterations":2,"native":false}}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"decompile","arguments":{"source":"cap stdio\n%x = const_i64 42\n%p = print_i %x\n"}}}"#,
    ];
    child
        .stdin
        .take()
        .unwrap()
        .write_all((requests.join("\n") + "\n").as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let responses: Vec<JsonValue> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(json)
        .collect();
    assert_eq!(responses.len(), 6, "notification gets no response");
    let by_id = |id: f64| {
        responses
            .iter()
            .find(|r| get(r, "id") == &JsonValue::Num(id))
            .unwrap()
    };
    let tools = as_arr(get(get(by_id(2.0), "result"), "tools"));
    assert_eq!(tools.len(), 22);
    let tool_names: Vec<&str> = tools
        .iter()
        .filter_map(|t| t.get("name").and_then(|n| n.as_str()))
        .collect();
    for expected in [
        "repair",
        "audit",
        "diff",
        "budget",
        "certify",
        "verify_cert",
        "record",
        "replay",
        "difftest",
        "telemetry",
        "autotune",
    ] {
        assert!(tool_names.contains(&expected), "{tool_names:?}");
    }
    let new_structured = structured_of(by_id(3.0));
    assert_eq!(get(&new_structured, "written"), &JsonValue::Bool(false));
    // hello template: main.pds + pmd.toml + README.md + AGENTS.md
    // + .mcp.json (agent files added to every scaffold).
    assert_eq!(as_arr(get(&new_structured, "files")).len(), 5);
    let explain_structured = structured_of(by_id(4.0));
    assert_eq!(
        get(get(&explain_structured, "diagnostic"), "code").as_str(),
        Some("PMD_UNKNOWN_OPCODE")
    );
    let bench_structured = structured_of(by_id(5.0));
    assert_eq!(get(&bench_structured, "ok"), &JsonValue::Bool(true));
    let decompile_structured = structured_of(by_id(6.0));
    assert!(get(&decompile_structured, "source")
        .as_str()
        .unwrap()
        .contains("const_i64 42"));
}
