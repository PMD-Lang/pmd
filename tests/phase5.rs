//! Phase 5: MCP server, package manager, formatter/LSP, Lambda runtime.
//! MCP/LSP/Lambda tests talk to the real binary over stdio / TCP.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use pmd::formatter::{format_source, is_formatted};
use pmd::pkg::{
    install_project, load_program_file, parse_manifest, resolve_project, sha256_hex, verify_lock,
    Lockfile,
};
use pmd::{parse_json, run, JsonValue};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("pmd-phase5-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, content).unwrap();
}

fn json(text: &str) -> JsonValue {
    parse_json(text).unwrap()
}

fn get<'a>(value: &'a JsonValue, key: &str) -> &'a JsonValue {
    value
        .get(key)
        .unwrap_or_else(|| panic!("missing {key} in {value:?}"))
}

// ---------------------------------------------------------------------
// Formatter
// ---------------------------------------------------------------------

#[test]
fn formatter_canonicalizes_and_is_idempotent() {
    let messy = "cap   stdio,random\n\n\nfn f( i64 , i64 )->i64{\n%a=param 0\n%b = param 1\n%sum=add_i %a %b   #  keep   this comment\n%s = const_str \"a # not comment { }\"\n%r = return %sum\n}\n%x=const_i64 1\n%y = const_i64 2\n%z = call f %x %y\n%p=print_i %z\n";
    let formatted = format_source(messy).unwrap();
    let expected = "cap stdio, random\n\nfn f(i64, i64) -> i64 {\n  %a = param 0\n  %b = param 1\n  %sum = add_i %a %b  #  keep   this comment\n  %s = const_str \"a # not comment { }\"\n  %r = return %sum\n}\n%x = const_i64 1\n%y = const_i64 2\n%z = call f %x %y\n%p = print_i %z\n";
    assert_eq!(formatted, expected);
    // Idempotent, and the formatted program still runs.
    assert_eq!(format_source(&formatted).unwrap(), formatted);
    assert!(is_formatted(&formatted).unwrap());
    let prog = pmd::assemble(&formatted).unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["3".to_string()]);
}

#[test]
fn formatter_indents_loops_and_labels() {
    let src = "cap stdio\nfn g(i64) -> i64 {\n%x = param 0\n%t = const_bool true\n%j = jump_if_false %t done\nlabel done:\n%r = return %x\n}\n%n = const_i64 3\nloop %n {\n%i = loop_index\n%p = print_i %i\n}\n";
    let formatted = format_source(src).unwrap();
    assert!(formatted.contains("fn g(i64) -> i64 {\n  %x = param 0\n"));
    assert!(formatted.contains("  label done:\n  %r = return %x\n}\n"));
    assert!(formatted.contains("loop %n {\n  %i = loop_index\n  %p = print_i %i\n}\n"));
    assert_eq!(format_source(&formatted).unwrap(), formatted);
    // Unbalanced braces are an error, never silently formatted.
    assert!(format_source("fn f(i64) -> i64 {\n%x = param 0\n").is_err());
    assert!(format_source("}\n").is_err());
}

#[test]
fn formatter_examples_are_canonical() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut files = Vec::new();
    collect_pds(&root, &mut files);
    assert!(
        files.len() >= 12,
        "expected example .pds files, got {files:?}"
    );
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        assert!(
            is_formatted(&source).unwrap(),
            "{} is not fmt-clean",
            file.display()
        );
    }
}

fn collect_pds(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_pds(&path, out);
        } else if path.extension().map(|e| e == "pds").unwrap_or(false) {
            out.push(path);
        }
    }
}

#[test]
fn cli_fmt_check_and_rewrite() {
    let dir = temp_dir("fmt");
    let file = dir.join("messy.pds");
    write(&file, "cap stdio\n%x=const_i64 7\n%p = print_i %x\n");
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let check = Command::new(pmd)
        .args(["fmt", "--check"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(
        !check.status.success(),
        "fmt --check must fail on messy input"
    );
    let fmt = Command::new(pmd).arg("fmt").arg(&file).output().unwrap();
    assert!(
        fmt.status.success(),
        "{}",
        String::from_utf8_lossy(&fmt.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "cap stdio\n%x = const_i64 7\n%p = print_i %x\n"
    );
    let check2 = Command::new(pmd)
        .args(["fmt", "--check"])
        .arg(&file)
        .output()
        .unwrap();
    assert!(check2.status.success());
    // stdin -> stdout
    let mut child = Command::new(pmd)
        .arg("fmt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"%x=const_i64 1\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "%x = const_i64 1\n");
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------
// Package manager
// ---------------------------------------------------------------------

#[test]
fn sha256_known_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    // Streaming across block boundaries (1,000,000 x 'a').
    assert_eq!(
        sha256_hex(&vec![b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

fn make_package_tree(root: &Path) {
    write(
        &root.join("base/pmd.toml"),
        "name = \"base\"\nversion = \"0.1.0\"\nentry = \"src/lib.pds\"\n",
    );
    write(
        &root.join("base/src/lib.pds"),
        "fn inc(i64) -> i64 {\n  %x = param 0\n  %one = const_i64 1\n  %out = add_i %x %one\n  %r = return %out\n}\n",
    );
    write(
        &root.join("mathlib/pmd.toml"),
        "name = \"mathlib\"\nversion = \"0.2.0\"\nentry = \"src/lib.pds\"\n\n[dependencies]\nbase = { path = \"../base\", version = \"0.1.0\" }\n",
    );
    write(
        &root.join("mathlib/src/lib.pds"),
        "use base\n\nfn square_plus_one(i64) -> i64 {\n  %x = param 0\n  %sq = mul_i %x %x\n  %out = call inc %sq\n  %r = return %out\n}\n",
    );
    write(
        &root.join("app/pmd.toml"),
        "name = \"app\"\nversion = \"0.1.0\"\nentry = \"src/main.pds\"\n\n[dependencies]\nmathlib = { path = \"../mathlib\" }\n",
    );
    write(
        &root.join("app/src/main.pds"),
        "use mathlib\ncap stdio\n\n%three = const_i64 3\n%v = call square_plus_one %three\n%p = print_i %v\n",
    );
}

#[test]
fn packages_resolve_lock_and_run_transitively() {
    let root = temp_dir("pkg");
    make_package_tree(&root);
    let app = root.join("app");

    let lock = install_project(&app, false).unwrap();
    assert_eq!(lock.packages.len(), 2, "mathlib + transitive base");
    let names: Vec<&str> = lock.packages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, vec!["base", "mathlib"]);
    assert_eq!(lock.packages[0].version, "0.1.0");
    assert_eq!(lock.packages[0].path, "../base");
    assert_eq!(lock.packages[1].version, "0.2.0");
    assert!(lock
        .packages
        .iter()
        .all(|p| p.checksum.starts_with("sha256:") && p.checksum.len() == 71));

    // Lockfile on disk parses back to the same value.
    let on_disk = std::fs::read_to_string(app.join("pmd.lock")).unwrap();
    assert_eq!(Lockfile::parse(&on_disk).unwrap(), lock);
    // --locked verification passes, resolution is deterministic.
    assert_eq!(install_project(&app, true).unwrap(), lock);
    assert_eq!(resolve_project(&app).unwrap(), lock);

    // The program uses mathlib, which uses base: 3*3+1 = 10.
    let prog = load_program_file(&app.join("src/main.pds")).unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["10".to_string()]);

    // Tampering with a dependency breaks the lock with a clear error,
    // both for verification and for loading the program.
    write(
        &root.join("base/src/lib.pds"),
        "fn inc(i64) -> i64 {\n  %x = param 0\n  %two = const_i64 2\n  %out = add_i %x %two\n  %r = return %out\n}\n",
    );
    let err = verify_lock(&app).unwrap_err();
    assert!(
        err.contains("checksum mismatch") && err.contains("base"),
        "{err}"
    );
    let err = load_program_file(&app.join("src/main.pds")).unwrap_err();
    assert!(err.contains("checksum mismatch"), "{err}");
    // Re-locking accepts the new contents.
    install_project(&app, false).unwrap();
    let prog = load_program_file(&app.join("src/main.pds")).unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["11".to_string()]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn packages_errors_are_clear() {
    let root = temp_dir("pkg-err");

    // Missing dependency directory.
    write(
        &root.join("app/pmd.toml"),
        "name = \"app\"\n\n[dependencies]\nghost = { path = \"../ghost\" }\n",
    );
    let err = resolve_project(&root.join("app")).unwrap_err();
    assert!(err.contains("ghost") && err.contains("not found"), "{err}");

    // Dependency cycle.
    write(
        &root.join("a/pmd.toml"),
        "name = \"a\"\n\n[dependencies]\nb = \"../b\"\n",
    );
    write(
        &root.join("a/src/lib.pds"),
        "use b\n\nfn fa(i64) -> i64 {\n  %x = param 0\n  %r = return %x\n}\n",
    );
    write(
        &root.join("b/pmd.toml"),
        "name = \"b\"\n\n[dependencies]\na = \"../a\"\n",
    );
    write(
        &root.join("b/src/lib.pds"),
        "use a\n\nfn fb(i64) -> i64 {\n  %x = param 0\n  %r = return %x\n}\n",
    );
    write(
        &root.join("cyc/pmd.toml"),
        "name = \"cyc\"\n\n[dependencies]\na = \"../a\"\n",
    );
    let err = resolve_project(&root.join("cyc")).unwrap_err();
    assert!(err.contains("cycle"), "{err}");

    // Version pin mismatch.
    write(
        &root.join("lib/pmd.toml"),
        "name = \"lib\"\nversion = \"1.0.0\"\n",
    );
    write(
        &root.join("lib/src/lib.pds"),
        "fn fl(i64) -> i64 {\n  %x = param 0\n  %r = return %x\n}\n",
    );
    write(
        &root.join("pin/pmd.toml"),
        "name = \"pin\"\n\n[dependencies]\nlib = { path = \"../lib\", version = \"2.0.0\" }\n",
    );
    let err = resolve_project(&root.join("pin")).unwrap_err();
    assert!(err.contains("pins version"), "{err}");

    // use of an undeclared package.
    write(
        &root.join("undecl/pmd.toml"),
        "name = \"undecl\"\n\n[dependencies]\nlib = \"../lib\"\n",
    );
    write(
        &root.join("undecl/main.pds"),
        "use other\ncap stdio\n%x = const_i64 1\n%p = print_i %x\n",
    );
    let err = load_program_file(&root.join("undecl/main.pds")).unwrap_err();
    assert!(err.contains("does not declare"), "{err}");

    // Library entry with main code.
    write(&root.join("badlib/pmd.toml"), "name = \"badlib\"\n");
    write(
        &root.join("badlib/src/lib.pds"),
        "cap stdio\n%x = const_i64 1\n%p = print_i %x\n",
    );
    write(
        &root.join("usebad/pmd.toml"),
        "name = \"usebad\"\n\n[dependencies]\nbadlib = \"../badlib\"\n",
    );
    write(
        &root.join("usebad/main.pds"),
        "use badlib\ncap stdio\n%x = const_i64 1\n%p = print_i %x\n",
    );
    let err = load_program_file(&root.join("usebad/main.pds")).unwrap_err();
    assert!(err.contains("main code"), "{err}");

    // Phase 8: a version-only dependency is a registry dependency;
    // resolving it without any registry configured is the error.
    let manifest = parse_manifest("[dependencies]\nfoo = { version = \"1.0\" }\n").unwrap();
    assert_eq!(manifest.dependencies.len(), 1);
    write(
        &root.join("regapp/pmd.toml"),
        "name = \"regapp\"\n\n[dependencies]\nfoo = { version = \"1.0\" }\n",
    );
    let err = resolve_project(&root.join("regapp")).unwrap_err();
    assert!(err.contains("no registry configured"), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn packages_example_in_repo_runs() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/packages/app");
    // The checked-in lockfile must verify against the checked-in tree.
    let lock = verify_lock(&app).unwrap();
    assert_eq!(lock.packages.len(), 2);
    let prog = load_program_file(&app.join("src/main.pds")).unwrap();
    assert_eq!(
        run(&prog).unwrap().lines,
        vec![
            "81".to_string(),
            "10".to_string(),
            "hello, Pmd packages".to_string()
        ]
    );
}

#[test]
fn cli_install_and_run_with_packages() {
    let root = temp_dir("pkg-cli");
    make_package_tree(&root);
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let out = Command::new(pmd)
        .arg("install")
        .arg(root.join("app"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("mathlib 0.2.0"));
    let out = Command::new(pmd)
        .args(["install", "--locked"])
        .arg(root.join("app"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = Command::new(pmd)
        .arg("run")
        .arg(root.join("app/src/main.pds"))
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "10");
    let _ = std::fs::remove_dir_all(&root);
}

// ---------------------------------------------------------------------
// MCP
// ---------------------------------------------------------------------

#[test]
fn mcp_protocol_and_tools() {
    use pmd::mcp::handle_message;

    // initialize echoes a known protocol version.
    let resp = handle_message(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#,
    )
    .unwrap();
    let resp = json(&resp);
    let result = get(&resp, "result");
    assert_eq!(get(result, "protocolVersion").as_str(), Some("2025-03-26"));
    assert_eq!(get(get(result, "serverInfo"), "name").as_str(), Some("pmd"));
    assert_eq!(
        get(get(result, "serverInfo"), "version").as_str(),
        Some(env!("CARGO_PKG_VERSION"))
    );

    // Notifications get no response.
    assert!(handle_message(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    assert!(handle_message("").is_none());

    // ping + tools/list
    let resp = json(&handle_message(r#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#).unwrap());
    assert_eq!(get(&resp, "result"), &JsonValue::Obj(vec![]));
    let resp = json(&handle_message(r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#).unwrap());
    let tools = match get(get(&resp, "result"), "tools") {
        JsonValue::Arr(items) => items.clone(),
        other => panic!("tools not an array: {other:?}"),
    };
    let names: Vec<&str> = tools
        .iter()
        .map(|t| get(t, "name").as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        vec![
            "check",
            "run",
            "inspect",
            "fmt",
            "decompile",
            "new",
            "benchmark",
            "explain",
            "repair",
            "audit",
            "diff",
            "budget",
            "certify",
            "verify_cert",
            "record",
            "replay",
            "difftest",
            "autotune",
            "ownership",
            "columnar",
            "formal",
            "telemetry"
        ]
    );
    for tool in &tools {
        assert!(get(tool, "inputSchema").get("type").is_some());
        assert!(get(tool, "description").as_str().is_some());
    }

    let call = |id: i64, name: &str, arguments: &str| -> JsonValue {
        let msg = format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"tools/call","params":{{"name":"{name}","arguments":{arguments}}}}}"#
        );
        json(&handle_message(&msg).unwrap())
    };

    // run with inline source (JSON-escaped by construction).
    let resp = call(
        4,
        "run",
        r#"{"source":"cap stdio\n%x = const_i64 42\n%p = print_i %x\n"}"#,
    );
    let result = get(&resp, "result");
    assert_eq!(get(result, "isError"), &JsonValue::Bool(false));
    let structured = get(result, "structuredContent");
    assert_eq!(
        get(structured, "lines"),
        &JsonValue::Arr(vec![JsonValue::Str("42".into())])
    );

    // check reports frames/capabilities/functions.
    let resp = call(
        5,
        "check",
        r#"{"source":"cap stdio\nfn f(i64) -> i64 {\n  %x = param 0\n  %r = return %x\n}\n%one = const_i64 1\n%v = call f %one\n%p = print_i %v\n"}"#,
    );
    let structured = get(get(&resp, "result"), "structuredContent");
    assert_eq!(get(structured, "ok"), &JsonValue::Bool(true));
    assert!(matches!(get(structured, "frames"), JsonValue::Num(n) if *n > 0.0));

    // inspect by path (repo example).
    let hello = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/hello.pds");
    let resp = call(
        6,
        "inspect",
        &format!(r#"{{"path":{}}}"#, json_string(&hello.to_string_lossy())),
    );
    let structured = get(get(&resp, "result"), "structuredContent");
    assert_eq!(get(structured, "ok"), &JsonValue::Bool(true));

    // fmt tool.
    let resp = call(7, "fmt", r#"{"source":"%x=const_i64 1\n"}"#);
    let structured = get(get(&resp, "result"), "structuredContent");
    assert_eq!(get(structured, "changed"), &JsonValue::Bool(true));
    assert_eq!(
        get(structured, "formatted").as_str(),
        Some("%x = const_i64 1\n")
    );

    // Tool failure: isError result, not a protocol error.
    let resp = call(
        8,
        "run",
        r#"{"source":"%x = const_i64 1\n%p = print_i %x\n"}"#,
    );
    let result = get(&resp, "result");
    assert_eq!(get(result, "isError"), &JsonValue::Bool(true));
    assert!(get(get(result, "structuredContent"), "error")
        .as_str()
        .unwrap()
        .contains("capability"));

    // Both source and path is a tool error with guidance.
    let resp = call(9, "check", r#"{"source":"cap stdio\n","path":"x.pds"}"#);
    assert_eq!(get(get(&resp, "result"), "isError"), &JsonValue::Bool(true));

    // Unknown tool / method / malformed JSON: JSON-RPC errors.
    let resp = call(10, "nope", "{}");
    assert_eq!(get(get(&resp, "error"), "code"), &JsonValue::Num(-32602.0));
    // resources/list exists since Phase 8; sampling does not.
    let resp = json(
        &handle_message(r#"{"jsonrpc":"2.0","id":11,"method":"sampling/createMessage"}"#).unwrap(),
    );
    assert_eq!(get(get(&resp, "error"), "code"), &JsonValue::Num(-32601.0));
    let resp = json(&handle_message("{not json").unwrap());
    assert_eq!(get(get(&resp, "error"), "code"), &JsonValue::Num(-32700.0));
    assert_eq!(get(&resp, "id"), &JsonValue::Null);
}

fn json_string(s: &str) -> String {
    pmd::stringify_json(&JsonValue::Str(s.to_string())).unwrap()
}

#[test]
fn mcp_over_real_stdio() {
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let mut child = Command::new(pmd)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let requests = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2024-11-05\",\"capabilities\":{},\"clientInfo\":{\"name\":\"test\",\"version\":\"0\"}}}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"run\",\"arguments\":{\"source\":\"cap stdio\\n%x = const_i64 6\\n%y = const_i64 7\\n%z = mul_i %x %y\\n%p = print_i %z\\n\"}}}\n",
    );
    child
        .stdin
        .take()
        .unwrap()
        .write_all(requests.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let lines: Vec<&str> = std::str::from_utf8(&out.stdout).unwrap().lines().collect();
    assert_eq!(
        lines.len(),
        2,
        "notification must not produce a line: {lines:?}"
    );
    let run_resp = json(lines[1]);
    let structured = get(get(&run_resp, "result"), "structuredContent");
    assert_eq!(
        get(structured, "lines"),
        &JsonValue::Arr(vec![JsonValue::Str("42".into())])
    );
}

// ---------------------------------------------------------------------
// LSP
// ---------------------------------------------------------------------

#[test]
fn lsp_diagnostics_formatting_lifecycle() {
    use pmd::lsp::LspServer;
    let mut server = LspServer::new();

    let (out, exit) = server.handle(&json(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
    ));
    assert!(!exit);
    let caps = get(get(&out[0], "result"), "capabilities");
    assert_eq!(
        get(caps, "documentFormattingProvider"),
        &JsonValue::Bool(true)
    );
    assert_eq!(get(caps, "textDocumentSync"), &JsonValue::Num(1.0));

    // Opening a broken document publishes a diagnostic on the right line.
    let (out, _) = server.handle(&json(
        r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///tmp/a.pds","languageId":"pmd","version":1,"text":"cap stdio\n%x = const_i64 1\n%p = print_i %missing\n"}}}"#,
    ));
    assert_eq!(out.len(), 1);
    assert_eq!(
        get(&out[0], "method").as_str(),
        Some("textDocument/publishDiagnostics")
    );
    let diags = match get(get(&out[0], "params"), "diagnostics") {
        JsonValue::Arr(items) => items.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(diags.len(), 1);
    let start = get(get(&diags[0], "range"), "start");
    assert_eq!(get(start, "line"), &JsonValue::Num(2.0));

    // Fixing it via didChange clears diagnostics.
    let (out, _) = server.handle(&json(
        r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///tmp/a.pds","version":2},"contentChanges":[{"text":"cap stdio\n%x=const_i64 1\n%p = print_i %x\n"}]}}"#,
    ));
    let diags = get(get(&out[0], "params"), "diagnostics");
    assert_eq!(diags, &JsonValue::Arr(vec![]));

    // Formatting returns one full-document edit.
    let (out, _) = server.handle(&json(
        r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///tmp/a.pds"},"options":{"tabSize":2,"insertSpaces":true}}}"#,
    ));
    let edits = match get(&out[0], "result") {
        JsonValue::Arr(items) => items.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(edits.len(), 1);
    assert_eq!(
        get(&edits[0], "newText").as_str(),
        Some("cap stdio\n%x = const_i64 1\n%p = print_i %x\n")
    );

    // Unknown request: method not found. (Hover exists since
    // Phase 8; rename does not.)
    let (out, _) = server.handle(&json(
        r#"{"jsonrpc":"2.0","id":3,"method":"textDocument/rename","params":{}}"#,
    ));
    assert_eq!(
        get(get(&out[0], "error"), "code"),
        &JsonValue::Num(-32601.0)
    );

    // shutdown + exit: code 0. exit without shutdown: code 1.
    let (_, _) = server.handle(&json(r#"{"jsonrpc":"2.0","id":4,"method":"shutdown"}"#));
    let (_, exit) = server.handle(&json(r#"{"jsonrpc":"2.0","method":"exit"}"#));
    assert!(exit);
    assert_eq!(server.exit_code, 0);
    let mut server2 = LspServer::new();
    let (_, exit) = server2.handle(&json(r#"{"jsonrpc":"2.0","method":"exit"}"#));
    assert!(exit);
    assert_eq!(server2.exit_code, 1);
}

#[test]
fn lsp_over_real_stdio() {
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let mut child = Command::new(pmd)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let frame = |msg: &str| format!("Content-Length: {}\r\n\r\n{}", msg.len(), msg);
    let input = format!(
        "{}{}{}",
        frame(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#),
        frame(r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#),
        frame(r#"{"jsonrpc":"2.0","method":"exit"}"#),
    );
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "lsp exit code: {:?}", out.status);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Content-Length:"), "{text}");
    assert!(text.contains("documentFormattingProvider"), "{text}");
}

// ---------------------------------------------------------------------
// Lambda
// ---------------------------------------------------------------------

struct MockRuntime {
    addr: String,
    posts: Arc<Mutex<Vec<(String, String)>>>,
    join: Option<std::thread::JoinHandle<()>>,
}

/// Minimal mock of the Lambda Runtime API: serves queued events on
/// GET .../invocation/next, records POSTs, answers 202.
fn start_mock(events: Vec<(String, String)>) -> MockRuntime {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let posts: Arc<Mutex<Vec<(String, String)>>> = Arc::new(Mutex::new(Vec::new()));
    let queue: Arc<Mutex<VecDeque<(String, String)>>> =
        Arc::new(Mutex::new(events.into_iter().collect()));
    let posts_thread = posts.clone();
    let join = std::thread::spawn(move || {
        // One connection per request (client sends Connection: close).
        // The test knows how many requests to expect; the listener is
        // dropped with the thread when the queue and posts are done —
        // here we simply handle connections until the process ends the
        // test or the queue is empty and a POST arrives for the last
        // event. To keep it simple and bounded, handle at most 64.
        listener.set_nonblocking(false).unwrap();
        for _ in 0..64 {
            let (mut stream, _) = match listener.accept() {
                Ok(pair) => pair,
                Err(_) => break,
            };
            let mut raw: Vec<u8> = Vec::new();
            let mut buf = [0u8; 4096];
            let header_end = loop {
                if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break raw.len(),
                    Ok(n) => raw.extend_from_slice(&buf[..n]),
                }
            };
            let head = String::from_utf8_lossy(&raw[..header_end.min(raw.len())]).to_string();
            let mut parts = head.split_whitespace();
            let method = parts.next().unwrap_or("").to_string();
            let path = parts.next().unwrap_or("").to_string();
            let content_length: usize = head
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        v.trim().parse().ok()
                    } else {
                        None
                    }
                })
                .unwrap_or(0);
            let mut body = raw[header_end.min(raw.len())..].to_vec();
            while body.len() < content_length {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => body.extend_from_slice(&buf[..n]),
                }
            }
            body.truncate(content_length);
            if method == "GET" && path.ends_with("/invocation/next") {
                let (request_id, event) = queue
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("mock ran out of events");
                let response = format!(
                    "HTTP/1.1 200 OK\r\nLambda-Runtime-Aws-Request-Id: {request_id}\r\nLambda-Runtime-Deadline-Ms: 1893456000000\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    event.len(),
                    event
                );
                let _ = stream.write_all(response.as_bytes());
            } else if method == "POST" {
                posts_thread
                    .lock()
                    .unwrap()
                    .push((path.clone(), String::from_utf8_lossy(&body).to_string()));
                let _ = stream.write_all(
                    b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                if queue.lock().unwrap().is_empty() {
                    // Last event answered; one more accept would block,
                    // so stop after a short grace via dropping listener.
                    // The client exits on its own (max invocations).
                    break;
                }
            } else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    });
    MockRuntime {
        addr,
        posts,
        join: Some(join),
    }
}

impl MockRuntime {
    fn finish(mut self) -> Vec<(String, String)> {
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        self.posts.lock().unwrap().clone()
    }
}

#[test]
fn lambda_runtime_against_mock_api() {
    let dir = temp_dir("lambda");
    // Handler: {"n": 41} -> {"n_plus_one": 42}; missing n is a
    // handler error (json_as_i64 on null), exercising the error path.
    write(
        &dir.join("handler.pds"),
        "cap stdio\n\nfn handle(str, str) -> str {\n  %event = param 0\n  %context = param 1\n  %parsed = json_parse %event\n  %key = const_str \"n\"\n  %n_json = json_get %parsed %key\n  %n = json_as_i64 %n_json\n  %one = const_i64 1\n  %next = add_i %n %one\n  %resp0 = json_null\n  %out_key = const_str \"n_plus_one\"\n  %next_json = json_from_i64 %next\n  %resp1 = json_set %resp0 %out_key %next_json\n  %ctx = json_parse %context\n  %rid_key = const_str \"request_id\"\n  %rid = json_get %ctx %rid_key\n  %resp2 = json_set %resp1 %rid_key %rid\n  %response = json_stringify %resp2\n  %out = return %response\n}\n",
    );
    let mock = start_mock(vec![
        ("req-1".into(), "{\"n\":41}".into()),
        ("req-2".into(), "{}".into()),
    ]);
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let out = Command::new(pmd)
        .arg("lambda-run")
        .arg(dir.join("handler.pds"))
        .env("AWS_LAMBDA_RUNTIME_API", &mock.addr)
        .env("PMD_LAMBDA_MAX_INVOCATIONS", "2")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lambda-run failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let posts = mock.finish();
    assert_eq!(posts.len(), 2, "{posts:?}");
    assert_eq!(posts[0].0, "/2018-06-01/runtime/invocation/req-1/response");
    assert_eq!(
        json(&posts[0].1),
        json(r#"{"n_plus_one":42,"request_id":"req-1"}"#)
    );
    assert_eq!(posts[1].0, "/2018-06-01/runtime/invocation/req-2/error");
    let error = json(&posts[1].1);
    assert_eq!(get(&error, "errorType").as_str(), Some("Pmd.HandlerError"));
    assert!(get(&error, "errorMessage").as_str().is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lambda_scaffold_and_bootstrap_against_mock_api() {
    let dir = temp_dir("lambda-scaffold");
    let project = dir.join("myfn");
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let out = Command::new(pmd)
        .args(["new", "--lambda"])
        .arg(&project)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for rel in [
        "bootstrap",
        "src/handler.pds",
        "pmd.toml",
        "event.json",
        "README.md",
    ] {
        assert!(project.join(rel).is_file(), "missing {rel}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(project.join("bootstrap"))
            .unwrap()
            .permissions()
            .mode();
        assert!(mode & 0o111 != 0, "bootstrap must be executable");
    }
    // Scaffold handler matches the checked-in example handler.
    let example = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/lambda/src/handler.pds");
    assert_eq!(
        std::fs::read_to_string(project.join("src/handler.pds")).unwrap(),
        std::fs::read_to_string(&example).unwrap()
    );
    // --web and --lambda conflict.
    let out = Command::new(pmd)
        .args(["new", "--web", "--lambda"])
        .arg(dir.join("nope"))
        .output()
        .unwrap();
    assert!(!out.status.success());

    // Run the scaffolded bootstrap against the mock; pmd is found via
    // PATH (the deployment package would ship ./pmd next to it).
    let mock = start_mock(vec![
        ("req-a".into(), "{\"name\":\"Pmd\"}".into()),
        ("req-b".into(), "not json".into()),
    ]);
    let pmd_dir = Path::new(pmd).parent().unwrap().to_path_buf();
    let mut paths = vec![pmd_dir];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let path_env = std::env::join_paths(paths).unwrap();
    // Windows cannot execute the POSIX #!/bin/sh bootstrap (OS error
    // 193); the scaffold ships bootstrap.cmd for local testing there.
    let bootstrap = if cfg!(windows) {
        project.join("bootstrap.cmd")
    } else {
        project.join("bootstrap")
    };
    let out = Command::new(bootstrap)
        .env("AWS_LAMBDA_RUNTIME_API", &mock.addr)
        .env("PMD_LAMBDA_MAX_INVOCATIONS", "2")
        .env("PATH", path_env)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "bootstrap failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let posts = mock.finish();
    assert_eq!(posts.len(), 2, "{posts:?}");
    assert_eq!(
        json(&posts[0].1),
        json(r#"{"message":"hello, Pmd!","request_id":"req-a","input":{"name":"Pmd"}}"#)
    );
    // Invalid JSON event: the handler itself returns an error object.
    assert_eq!(posts[1].0, "/2018-06-01/runtime/invocation/req-b/response");
    assert_eq!(
        json(&posts[1].1),
        json(r#"{"error":"event is not valid JSON"}"#)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lambda_handler_validation() {
    let dir = temp_dir("lambda-validate");
    write(
        &dir.join("nohandle.pds"),
        "cap stdio\n%x = const_i64 1\n%p = print_i %x\n",
    );
    let err = pmd::lambda::load_handler(&dir.join("nohandle.pds")).unwrap_err();
    assert!(err.contains("no fn handle"), "{err}");
    write(
        &dir.join("wrong.pds"),
        "fn handle(i64) -> i64 {\n  %x = param 0\n  %r = return %x\n}\n",
    );
    let err = pmd::lambda::load_handler(&dir.join("wrong.pds")).unwrap_err();
    assert!(err.contains("handle(str)"), "{err}");
    // One-argument form is accepted and invoked.
    write(
        &dir.join("one.pds"),
        "fn handle(str) -> str {\n  %event = param 0\n  %r = return %event\n}\n",
    );
    let prog = pmd::lambda::load_handler(&dir.join("one.pds")).unwrap();
    assert_eq!(
        pmd::lambda::invoke_handler(&prog, "{\"a\":1}", "{}").unwrap(),
        "{\"a\":1}"
    );
    // Non-JSON return is an invocation error, not a response.
    write(
        &dir.join("badjson.pds"),
        "fn handle(str) -> str {\n  %event = param 0\n  %s = const_str \"hello\"\n  %r = return %s\n}\n",
    );
    let prog = pmd::lambda::load_handler(&dir.join("badjson.pds")).unwrap();
    let err = pmd::lambda::invoke_handler(&prog, "{}", "{}").unwrap_err();
    assert!(err.contains("invalid JSON"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cli_version_is_phase8() {
    let out = Command::new(env!("CARGO_BIN_EXE_pmd"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout)
        .contains(&format!("pmd {}", env!("CARGO_PKG_VERSION"))));
}
