//! Phase 8: package registry + git dependencies, MCP
//! resources/prompts, LSP completion/hover/definition, and the
//! frame debugger/tracer. Subprocess tests drive the real `pmd`
//! binary over stdio; git tests use the system git with `file://`
//! repositories.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use pmd::pkg::{
    checksum_dir, install_project, load_program_file, parse_manifest, parse_registry_index,
    publish_package, read_registry_index, verify_lock, DepSource,
};
use pmd::{parse_json, run, JsonValue};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "pmd-phase8-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    // Canonicalize so paths match what the package manager derives
    // internally (e.g. /var -> /private/var on macOS). On Windows
    // canonicalize yields a verbatim-prefixed path; strip that
    // prefix so the git CLI and child processes get a plain path
    // (file_url below also handles the verbatim form).
    let canon = std::fs::canonicalize(&dir).unwrap();
    let text = canon.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        canon
    }
}

/// Canonical `file://` URL for a filesystem path on any host:
/// `file:///C:/...` for a Windows drive path (verbatim prefix
/// stripped, backslashes converted), `file://server/share/...` for
/// UNC, `file:///srv/...` for POSIX. Building the URL as
/// `format!("file://{}", path.display())` is invalid on Windows
/// (git reads the drive letter as a host; LSP clients cannot open
/// backslash URIs).
fn file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let path = if let Some(rest) = raw.strip_prefix("//?/UNC/") {
        format!("//{rest}")
    } else if let Some(rest) = raw.strip_prefix("//?/") {
        rest.to_string()
    } else {
        raw
    };
    let encode = |s: &str| {
        let mut out = String::new();
        for byte in s.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(byte as char)
                }
                _ => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    };
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        format!("file:///{}{}", &path[..2], encode(&path[2..]))
    } else if let Some(unc) = path.strip_prefix("//") {
        format!("file://{}", encode(unc))
    } else {
        format!("file://{}", encode(&path))
    }
}

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn cli(args: &[&str], stdin_text: &str) -> (bool, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pmd"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin_text.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn get<'a>(value: &'a JsonValue, key: &str) -> &'a JsonValue {
    value
        .get(key)
        .unwrap_or_else(|| panic!("missing key {key} in {value:?}"))
}

fn as_arr(value: &JsonValue) -> &[JsonValue] {
    match value {
        JsonValue::Arr(items) => items,
        other => panic!("expected array, got {other:?}"),
    }
}

const STRLIB: &str = "fn hello_name(str) -> str {\n  %name = param 0\n  %prefix = const_str \"hello, \"\n  %msg = str_concat %prefix %name\n  %r = return %msg\n}\nfn double_i(i64) -> i64 {\n  %x = param 0\n  %two = const_i64 2\n  %out = mul_i %x %two\n  %r = return %out\n}\n";

#[test]
fn manifest_dependency_forms_and_rejections() {
    let manifest = parse_manifest(
        "name = \"app\"\nregistry = \"../reg\"\n\n[dependencies]\n\
         a = { path = \"../a\", version = \"0.1.0\" }\n\
         b = { version = \"1.2.3\" }\n\
         c = { git = \"file:///srv/c.git\", rev = \"main\" }\n\
         d = \"../d\"\n",
    )
    .unwrap();
    assert_eq!(manifest.registry.as_deref(), Some("../reg"));
    assert!(matches!(
        manifest.dependencies[0].source,
        DepSource::Path(_)
    ));
    assert!(matches!(
        manifest.dependencies[1].source,
        DepSource::Registry { .. }
    ));
    assert!(matches!(
        manifest.dependencies[2].source,
        DepSource::Git { .. }
    ));
    assert!(matches!(
        manifest.dependencies[3].source,
        DepSource::Path(_)
    ));

    for (text, needle) in [
        (
            "[dependencies]\nx = { path = \"../x\", git = \"file:///x\" }\n",
            "exactly one",
        ),
        (
            "[dependencies]\nx = { rev = \"main\" }\n",
            "rev needs a git",
        ),
        (
            "[dependencies]\nx = { registry = \"../reg\" }\n",
            "pin an exact version",
        ),
        (
            "[dependencies]\nx = { git = \"ext::sh -c evil\" }\n",
            "not allowed",
        ),
        (
            "[dependencies]\nx = { git = \"-oProxyCommand=evil\" }\n",
            "invalid git url",
        ),
        (
            "[dependencies]\nx = { version = \"../1.0\" }\n",
            "invalid version",
        ),
        (
            "[dependencies]\nx = { path = \"../x\", rev = \"main\" }\n",
            "only apply to git/registry",
        ),
    ] {
        let err = parse_manifest(text).unwrap_err();
        assert!(err.contains(needle), "{text:?} -> {err}");
    }
}

#[test]
fn registry_publish_install_run_and_tamper() {
    let root = temp_dir("registry");
    let lib = root.join("strlib");
    write(
        &lib.join("pmd.toml"),
        "name = \"strlib\"\nversion = \"0.1.0\"\nentry = \"src/lib.pds\"\n",
    );
    write(&lib.join("src/lib.pds"), STRLIB);
    let registry = root.join("registry");

    // Publish via the CLI; re-publishing identical contents is
    // idempotent, different contents under the same version is not.
    let (ok, stdout, stderr) = cli(
        &[
            "publish",
            lib.to_str().unwrap(),
            "--registry",
            registry.to_str().unwrap(),
        ],
        "",
    );
    assert!(ok, "{stdout} {stderr}");
    assert!(stdout.contains("Published strlib 0.1.0"), "{stdout}");
    let entry = publish_package(&lib, &registry).unwrap();
    assert_eq!(entry.path, "packages/strlib/0.1.0");
    assert_eq!(
        entry.checksum,
        checksum_dir(&registry.join("packages/strlib/0.1.0")).unwrap()
    );
    write(&lib.join("src/lib.pds"), &STRLIB.replace("hello, ", "hi, "));
    let err = publish_package(&lib, &registry).unwrap_err();
    assert!(err.contains("immutable"), "{err}");
    write(&lib.join("src/lib.pds"), STRLIB);

    // The index parses and round-trips through the public parser.
    let index_text = std::fs::read_to_string(registry.join("index.toml")).unwrap();
    assert_eq!(parse_registry_index(&index_text).unwrap().len(), 1);
    assert_eq!(read_registry_index(&registry).unwrap()[0], entry);

    // An app with an exact registry pin installs, locks, and runs.
    let app = root.join("app");
    write(
        &app.join("pmd.toml"),
        "name = \"app\"\nversion = \"0.1.0\"\nentry = \"src/main.pds\"\nregistry = \"../registry\"\n\n[dependencies]\nstrlib = { version = \"0.1.0\" }\n",
    );
    write(
        &app.join("src/main.pds"),
        "use strlib\ncap stdio\n\n%who = const_str \"registry\"\n%msg = call hello_name %who\n%p1 = print_str %msg\n%n = const_i64 21\n%d = call double_i %n\n%p2 = print_i %d\n",
    );
    let lock = install_project(&app, false).unwrap();
    assert_eq!(lock.packages.len(), 1);
    assert_eq!(lock.packages[0].source, "registry+strlib@0.1.0");
    assert_eq!(lock.packages[0].path, ".pmd/packages/strlib");
    assert_eq!(lock.packages[0].checksum, entry.checksum);
    assert!(app.join(".pmd/packages/strlib/src/lib.pds").is_file());
    assert_eq!(install_project(&app, true).unwrap(), lock);
    let prog = load_program_file(&app.join("src/main.pds")).unwrap();
    assert_eq!(
        run(&prog).unwrap().lines,
        vec!["hello, registry".to_string(), "42".to_string()]
    );

    // Tampering with the installed copy is caught, not repaired,
    // by --locked verification; `pmd install` refreshes it.
    write(
        &app.join(".pmd/packages/strlib/src/lib.pds"),
        &STRLIB.replace("hello, ", "pwned, "),
    );
    let err = verify_lock(&app).unwrap_err();
    assert!(err.contains("checksum mismatch"), "{err}");
    install_project(&app, false).unwrap();
    assert_eq!(install_project(&app, true).unwrap(), lock);

    // A missing installed copy is re-fetched at the locked version.
    std::fs::remove_dir_all(app.join(".pmd")).unwrap();
    assert_eq!(verify_lock(&app).unwrap(), lock);
    assert!(app.join(".pmd/packages/strlib/src/lib.pds").is_file());

    // Tampering with the registry payload breaks the index checksum.
    write(
        &registry.join("packages/strlib/0.1.0/src/lib.pds"),
        &STRLIB.replace("hello, ", "evil, "),
    );
    let err = install_project(&app, false).unwrap_err();
    assert!(err.contains("registry checksum mismatch"), "{err}");
    write(&registry.join("packages/strlib/0.1.0/src/lib.pds"), STRLIB);

    // A version that is not published names the available ones.
    write(
        &app.join("pmd.toml"),
        "name = \"app\"\nregistry = \"../registry\"\n\n[dependencies]\nstrlib = { version = \"9.9.9\" }\n",
    );
    let err = install_project(&app, false).unwrap_err();
    assert!(err.contains("9.9.9") && err.contains("0.1.0"), "{err}");

    // An index entry escaping the registry root is rejected.
    let evil = root.join("evil-registry");
    write(
        &evil.join("index.toml"),
        &format!(
            "version = 1\n\n[[package]]\nname = \"strlib\"\nversion = \"0.1.0\"\nchecksum = {:?}\npath = \"../strlib\"\n",
            entry.checksum
        ),
    );
    write(
        &app.join("pmd.toml"),
        "name = \"app\"\nregistry = \"../evil-registry\"\n\n[dependencies]\nstrlib = { version = \"0.1.0\" }\n",
    );
    let err = install_project(&app, false).unwrap_err();
    assert!(err.contains("path traversal"), "{err}");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn git_dependency_clone_lock_tamper_and_update() {
    let root = temp_dir("git");
    let lib = root.join("gitlib");
    write(
        &lib.join("pmd.toml"),
        "name = \"gitlib\"\nversion = \"0.3.0\"\nentry = \"src/lib.pds\"\n",
    );
    let lib_v1 = "fn scale_i(i64) -> i64 {\n  %x = param 0\n  %k = const_i64 3\n  %out = mul_i %x %k\n  %r = return %out\n}\n";
    write(&lib.join("src/lib.pds"), lib_v1);
    git(&lib, &["init", "-q", "-b", "main"]);
    git(&lib, &["add", "-A"]);
    git(
        &lib,
        &[
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-qm",
            "v1",
        ],
    );
    let commit1 = git(&lib, &["rev-parse", "HEAD"]);
    let url = file_url(&lib);

    let app = root.join("app");
    write(
        &app.join("pmd.toml"),
        &format!(
            "name = \"app\"\nversion = \"0.1.0\"\nentry = \"src/main.pds\"\n\n[dependencies]\ngitlib = {{ git = {url:?}, rev = \"main\" }}\n"
        ),
    );
    write(
        &app.join("src/main.pds"),
        "use gitlib\ncap stdio\n\n%n = const_i64 14\n%v = call scale_i %n\n%p = print_i %v\n",
    );
    let (ok, stdout, stderr) = cli(&["install", app.to_str().unwrap()], "");
    assert!(ok, "{stdout} {stderr}");
    assert!(stdout.contains(&format!("git+{url}#{commit1}")), "{stdout}");
    let lock_text = std::fs::read_to_string(app.join("pmd.lock")).unwrap();
    assert!(lock_text.contains(&commit1), "{lock_text}");
    let (ok, stdout, _) = cli(&["run", app.join("src/main.pds").to_str().unwrap()], "");
    assert!(ok && stdout.contains("42"), "{stdout}");

    // Upstream moves: --locked does not fetch, the old commit keeps
    // running; a plain install fetches and re-pins.
    write(
        &lib.join("src/lib.pds"),
        &lib_v1.replace("const_i64 3", "const_i64 4"),
    );
    git(&lib, &["add", "-A"]);
    git(
        &lib,
        &[
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-qm",
            "v2",
        ],
    );
    let commit2 = git(&lib, &["rev-parse", "HEAD"]);
    assert_ne!(commit1, commit2);
    let (ok, stdout, stderr) = cli(&["install", app.to_str().unwrap(), "--locked"], "");
    assert!(ok, "{stdout} {stderr}");
    let prog = load_program_file(&app.join("src/main.pds")).unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["42".to_string()]);
    let lock = install_project(&app, false).unwrap();
    assert_eq!(lock.packages[0].source, format!("git+{url}#{commit2}"));
    let prog = load_program_file(&app.join("src/main.pds")).unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["56".to_string()]);

    // Tampering with the checkout is caught by --locked; install
    // restores it (fetch + reset).
    write(
        &app.join(".pmd/packages/gitlib/src/lib.pds"),
        &lib_v1.replace("const_i64 3", "const_i64 99"),
    );
    let err = verify_lock(&app).unwrap_err();
    assert!(err.contains("checksum mismatch"), "{err}");
    install_project(&app, false).unwrap();
    assert_eq!(verify_lock(&app).unwrap(), lock);

    // Deleting the cache re-clones exactly the locked commit.
    std::fs::remove_dir_all(app.join(".pmd")).unwrap();
    assert_eq!(verify_lock(&app).unwrap(), lock);
    let prog = load_program_file(&app.join("src/main.pds")).unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["56".to_string()]);

    // A second app pinning the first commit by SHA gets v1.
    let app2 = root.join("app2");
    write(
        &app2.join("pmd.toml"),
        &format!(
            "name = \"app2\"\nentry = \"src/main.pds\"\n\n[dependencies]\ngitlib = {{ git = {url:?}, rev = {commit1:?} }}\n"
        ),
    );
    write(
        &app2.join("src/main.pds"),
        "use gitlib\ncap stdio\n\n%n = const_i64 14\n%v = call scale_i %n\n%p = print_i %v\n",
    );
    let lock2 = install_project(&app2, false).unwrap();
    assert_eq!(lock2.packages[0].source, format!("git+{url}#{commit1}"));
    let prog = load_program_file(&app2.join("src/main.pds")).unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["42".to_string()]);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn registry_example_in_repo_installs_and_runs() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    // The checked-in index checksum matches the checked-in payload.
    let entries = read_registry_index(&examples.join("registry")).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "strlib");
    assert_eq!(
        entries[0].checksum,
        checksum_dir(&examples.join("registry").join(&entries[0].path)).unwrap()
    );
    // Install + run in a temp copy so the repo tree stays clean.
    let root = temp_dir("registry-example");
    let copy = |from: &Path, to: &Path| {
        let status = Command::new("cp")
            .arg("-r")
            .arg(from)
            .arg(to)
            .status()
            .unwrap();
        assert!(status.success());
    };
    copy(&examples.join("packages"), &root.join("packages"));
    copy(&examples.join("registry"), &root.join("registry"));
    let app = root.join("packages/registry-app");
    let (ok, stdout, stderr) = cli(&["install", app.to_str().unwrap()], "");
    assert!(ok, "{stdout} {stderr}");
    assert!(stdout.contains("registry+strlib@0.1.0"), "{stdout}");
    let (ok, stdout, stderr) = cli(&["install", app.to_str().unwrap(), "--locked"], "");
    assert!(ok, "{stdout} {stderr}");
    let (ok, stdout, _) = cli(&["run", app.join("src/main.pds").to_str().unwrap()], "");
    assert!(ok, "{stdout}");
    assert_eq!(stdout, "hello, Pmd registry\n42\n");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn mcp_resources_and_prompts_over_stdio() {
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"pmd://spec"}}"#,
        r#"{"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"pmd://opcodes"}}"#,
        r#"{"jsonrpc":"2.0","id":5,"method":"resources/read","params":{"uri":"pmd://examples/closures"}}"#,
        r#"{"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"pmd://nope"}}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"resources/templates/list"}"#,
        r#"{"jsonrpc":"2.0","id":8,"method":"prompts/list"}"#,
        r#"{"jsonrpc":"2.0","id":9,"method":"prompts/get","params":{"name":"write-program","arguments":{"task":"print the 10th Fibonacci number"}}}"#,
        r#"{"jsonrpc":"2.0","id":10,"method":"prompts/get","params":{"name":"fix-program","arguments":{"source":"cap stdio"}}}"#,
        r#"{"jsonrpc":"2.0","id":11,"method":"prompts/get","params":{"name":"nope"}}"#,
        r#"{"jsonrpc":"2.0","id":12,"method":"tools/list"}"#,
    ];
    let input = requests.join("\n") + "\n";
    let (ok, stdout, stderr) = cli(&["mcp"], &input);
    assert!(ok, "{stderr}");
    let responses: Vec<JsonValue> = stdout
        .lines()
        .map(|line| parse_json(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 12, "notification gets no response");
    let by_id = |id: f64| {
        responses
            .iter()
            .find(|r| get(r, "id") == &JsonValue::Num(id))
            .unwrap()
    };

    let caps = get(get(by_id(1.0), "result"), "capabilities");
    assert!(caps.get("tools").is_some());
    assert!(caps.get("resources").is_some());
    assert!(caps.get("prompts").is_some());

    let resources = as_arr(get(get(by_id(2.0), "result"), "resources"));
    let uris: Vec<&str> = resources
        .iter()
        .filter_map(|r| get(r, "uri").as_str())
        .collect();
    for expected in [
        "pmd://spec",
        "pmd://readme",
        "pmd://opcodes",
        "pmd://examples/hello",
        "pmd://examples/functions",
        "pmd://examples/closures",
    ] {
        assert!(uris.contains(&expected), "{uris:?}");
    }
    let read_text = |id: f64| {
        let contents = as_arr(get(get(by_id(id), "result"), "contents"));
        get(&contents[0], "text").as_str().unwrap().to_string()
    };
    assert!(read_text(3.0).contains("116"), "spec mentions opcodes");
    let opcodes = read_text(4.0);
    assert!(opcodes.contains("ffi_call_i64") && opcodes.contains("116 opcodes"));
    assert!(read_text(5.0).contains("closure_new"));
    let error = get(by_id(6.0), "error");
    assert_eq!(get(error, "code"), &JsonValue::Num(-32002.0));
    let templates = as_arr(get(get(by_id(7.0), "result"), "resourceTemplates"));
    assert_eq!(
        get(&templates[0], "uriTemplate").as_str(),
        Some("pmd://examples/{name}")
    );

    let prompts = as_arr(get(get(by_id(8.0), "result"), "prompts"));
    let names: Vec<&str> = prompts
        .iter()
        .filter_map(|p| get(p, "name").as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "write-program",
            "review-program",
            "explain-program",
            "fix-program"
        ]
    );
    let messages = as_arr(get(get(by_id(9.0), "result"), "messages"));
    let body = get(get(&messages[0], "content"), "text").as_str().unwrap();
    assert!(body.contains("10th Fibonacci"), "{body}");
    assert!(body.contains("pmd://spec"), "{body}");
    // Missing required argument and unknown prompt are -32602.
    for id in [10.0, 11.0] {
        assert_eq!(
            get(get(by_id(id), "error"), "code"),
            &JsonValue::Num(-32602.0)
        );
    }
    // Tools still work alongside resources/prompts.
    let tools = as_arr(get(get(by_id(12.0), "result"), "tools"));
    assert_eq!(tools.len(), 18);
}

fn lsp_exchange(messages: &[String]) -> Vec<JsonValue> {
    let mut input = Vec::new();
    for message in messages {
        input.extend_from_slice(
            format!("Content-Length: {}\r\n\r\n{}", message.len(), message).as_bytes(),
        );
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_pmd"))
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "lsp exited {:?}: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let mut responses = Vec::new();
    let mut rest = text.as_str();
    while let Some(idx) = rest.find("\r\n\r\n") {
        let header = &rest[..idx];
        let len: usize = header
            .lines()
            .find_map(|l| l.strip_prefix("Content-Length:"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let body = &rest[idx + 4..idx + 4 + len];
        responses.push(parse_json(body).unwrap());
        rest = &rest[idx + 4 + len..];
    }
    responses
}

fn json_escape(s: &str) -> String {
    pmd::stringify_json(&JsonValue::Str(s.to_string())).unwrap()
}

#[test]
fn lsp_completion_hover_definition_with_package() {
    let root = temp_dir("lsp");
    write(
        &root.join("mathlib/pmd.toml"),
        "name = \"mathlib\"\nversion = \"0.2.0\"\nentry = \"src/lib.pds\"\n",
    );
    write(
        &root.join("mathlib/src/lib.pds"),
        "fn square_plus_one(i64) -> i64 {\n  %x = param 0\n  %sq = mul_i %x %x\n  %one = const_i64 1\n  %out = add_i %sq %one\n  %r = return %out\n}\n",
    );
    let app = root.join("app");
    write(
        &app.join("pmd.toml"),
        "name = \"app\"\nentry = \"src/main.pds\"\n\n[dependencies]\nmathlib = { path = \"../mathlib\" }\n",
    );
    let source = "use mathlib\ncap stdio\n\nfn local_double(i64) -> i64 {\n  %x = param 0\n  %out = add_i %x %x\n  %r = return %out\n}\n%three = const_i64 3\n%v = call square_plus_one %three\n%w = call local_double %v\n%p = print_i %w\n";
    write(&app.join("src/main.pds"), source);
    let uri = file_url(&app.join("src/main.pds"));

    let pos = |id: u32, method: &str, line: u32, character: u32| {
        format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{{"textDocument":{{"uri":{}}},"position":{{"line":{line},"character":{character}}}}}}}"#,
            json_escape(&uri)
        )
    };
    let messages = vec![
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":{},"languageId":"pds","version":1,"text":{}}}}}}}"#,
            json_escape(&uri),
            json_escape(source)
        ),
        pos(2, "textDocument/completion", 9, 10),
        pos(3, "textDocument/hover", 9, 12), // square_plus_one (package)
        pos(4, "textDocument/hover", 5, 10), // add_i (opcode)
        pos(5, "textDocument/hover", 10, 12), // local_double (this file)
        pos(6, "textDocument/definition", 9, 12), // -> mathlib entry
        pos(7, "textDocument/definition", 9, 28), // %three slot
        pos(8, "textDocument/definition", 0, 5), // use mathlib
        pos(9, "textDocument/definition", 10, 12), // local_double def
        r#"{"jsonrpc":"2.0","id":10,"method":"shutdown"}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"exit"}"#.to_string(),
    ];
    let responses = lsp_exchange(&messages);
    let by_id = |id: f64| {
        responses
            .iter()
            .find(|r| r.get("id") == Some(&JsonValue::Num(id)))
            .unwrap_or_else(|| panic!("no response id {id} in {responses:?}"))
    };

    let caps = get(get(by_id(1.0), "result"), "capabilities");
    assert_eq!(get(caps, "hoverProvider"), &JsonValue::Bool(true));
    assert_eq!(get(caps, "definitionProvider"), &JsonValue::Bool(true));
    assert!(caps.get("completionProvider").is_some());
    assert_eq!(
        get(caps, "documentFormattingProvider"),
        &JsonValue::Bool(true)
    );

    // didOpen published empty diagnostics (the `use` resolved).
    let diagnostics = responses
        .iter()
        .find(|r| {
            r.get("method").and_then(|m| m.as_str()) == Some("textDocument/publishDiagnostics")
        })
        .expect("diagnostics notification");
    assert!(as_arr(get(get(diagnostics, "params"), "diagnostics")).is_empty());

    let items = as_arr(get(get(by_id(2.0), "result"), "items"));
    let labels: Vec<&str> = items
        .iter()
        .filter_map(|i| get(i, "label").as_str())
        .collect();
    for expected in [
        "add_i",
        "ffi_call_i64",
        "cap",
        "stdio",
        "i64",
        "local_double",
        "square_plus_one",
        "mathlib",
        "%three",
    ] {
        assert!(labels.contains(&expected), "missing {expected}");
    }
    let square = items
        .iter()
        .find(|i| get(i, "label").as_str() == Some("square_plus_one"))
        .unwrap();
    assert!(
        get(square, "detail")
            .as_str()
            .unwrap()
            .contains("package mathlib"),
        "{square:?}"
    );

    let hover_text = |id: f64| {
        get(get(get(by_id(id), "result"), "contents"), "value")
            .as_str()
            .unwrap()
            .to_string()
    };
    let hover = hover_text(3.0);
    assert!(hover.contains("fn square_plus_one(i64) -> i64"), "{hover}");
    assert!(hover.contains("package `mathlib`"), "{hover}");
    let hover = hover_text(4.0);
    assert!(hover.contains("add_i") && hover.contains("0x18"), "{hover}");
    assert!(hover_text(5.0).contains("fn local_double(i64) -> i64"));

    let def_uri = |id: f64| {
        get(get(by_id(id), "result"), "uri")
            .as_str()
            .unwrap()
            .to_string()
    };
    let def_line =
        |id: f64| get(get(get(get(by_id(id), "result"), "range"), "start"), "line").clone();
    assert!(
        def_uri(6.0).ends_with("mathlib/src/lib.pds"),
        "{}",
        def_uri(6.0)
    );
    assert_eq!(def_line(6.0), JsonValue::Num(0.0));
    assert_eq!(def_uri(7.0), uri);
    assert_eq!(def_line(7.0), JsonValue::Num(8.0)); // %three definition
    assert!(def_uri(8.0).ends_with("mathlib/src/lib.pds"));
    assert_eq!(def_line(9.0), JsonValue::Num(3.0)); // fn local_double

    let _ = std::fs::remove_dir_all(&root);
}

const FACT: &str = "cap stdio\n\nfn fact(i64) -> i64 {\n  %n = param 0\n  %one = const_i64 1\n  %two = const_i64 2\n  %is_base = cmp_lt_i %n %two\n  %j = jump_if_false %is_base recurse\n  %r = return %one\n  label recurse:\n  %n1 = sub_i %n %one\n  %rec = call fact %n1\n  %res = mul_i %n %rec\n  %out = return %res\n}\n%ten = const_i64 10\n%f = call fact %ten\n%p = print_i %f\n";

#[test]
fn debugger_script_breakpoints_step_and_inspect() {
    let root = temp_dir("debug");
    let prog = root.join("fact.pds");
    write(&prog, FACT);
    let script =
        "break fn fact\ncontinue\nwhere\nstep\nslots\nprint %0\nglobals\nclear\ncontinue\n";
    let (ok, stdout, stderr) = cli(&["debug", prog.to_str().unwrap()], script);
    assert!(ok, "{stdout} {stderr}");
    for needle in [
        "Pmd debugger:",
        "fact@0",
        "breakpoint at fn fact (frame 0)",
        "Stopped at frame 0:",
        "call stack: main > fact (depth 1)",
        "args: 10 (i64)",
        "%0 = 10 (i64)",
        "(no globals)",
        "3628800",
        "Program finished.",
    ] {
        assert!(stdout.contains(needle), "missing {needle:?} in:\n{stdout}");
    }

    // Frame breakpoint + next + quit: the program never prints.
    let script = "breakpoints\nnext\nframe\nquit\n";
    let (ok, stdout, _) = cli(&["debug", prog.to_str().unwrap()], script);
    assert!(ok, "{stdout}");
    assert!(stdout.contains("breakpoints: frames []"), "{stdout}");
    assert!(stdout.contains("Debugger quit."), "{stdout}");
    assert!(!stdout.contains("3628800"), "{stdout}");

    // EOF on stdin continues to completion.
    let (ok, stdout, _) = cli(&["debug", prog.to_str().unwrap()], "");
    assert!(ok, "{stdout}");
    assert!(stdout.contains("3628800"), "{stdout}");
    assert!(stdout.contains("Program finished."), "{stdout}");

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn tracer_prints_every_frame() {
    let root = temp_dir("trace");
    let prog = root.join("fact.pds");
    write(&prog, FACT);
    let (ok, stdout, stderr) = cli(&["trace", prog.to_str().unwrap()], "");
    assert!(ok, "{stdout} {stderr}");
    assert!(stdout.contains("Pmd trace:"), "{stdout}");
    assert!(stdout.contains("= call a="), "{stdout}");
    assert!(stdout.contains("in fact, depth 10"), "{stdout}");
    assert!(stdout.contains("3628800"), "{stdout}");
    assert!(stdout.contains("Trace finished."), "{stdout}");
    // Recursion executes far more frames than the program has.
    let traced = stdout
        .lines()
        .filter(|l| l.starts_with("trace frame"))
        .count();
    assert!(traced >= 100, "only {traced} traced frames");
    let _ = std::fs::remove_dir_all(&root);
}
