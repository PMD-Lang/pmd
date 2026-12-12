//! Phase 4: HTTP server + Pmd Web. Tests run a real server on an
//! ephemeral loopback port and talk to it over real TCP.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use pmd::http::{HttpServer, ServerConfig, ServerHandle};
use pmd::{assemble, call_function, compile_aot, decompile, run, AotTarget, Value};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("pmd-phase4-{name}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Fixture {
    handle: Option<ServerHandle>,
    addr: SocketAddr,
    root: PathBuf,
}

impl Fixture {
    fn addr(&self) -> SocketAddr {
        self.addr
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.shutdown();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Docroot with a small site plus secrets that must never be served,
/// and the example web handler from examples/web_server.
fn start_example_server() -> Fixture {
    let root = temp_dir("site");
    let public = root.join("public");
    std::fs::create_dir_all(public.join("sub")).unwrap();
    std::fs::write(public.join("index.html"), "<h1>home</h1>").unwrap();
    std::fs::write(public.join("style.css"), "body { color: red; }").unwrap();
    std::fs::write(public.join("app.js"), "console.log(1);").unwrap();
    std::fs::write(public.join("data.json"), "{\"a\":1}").unwrap();
    std::fs::write(public.join("logo.svg"), "<svg></svg>").unwrap();
    std::fs::write(public.join("img.png"), [0x89u8, b'P', b'N', b'G']).unwrap();
    std::fs::write(public.join("note.txt"), "plain text").unwrap();
    std::fs::write(public.join("404.html"), "<h1>custom 404</h1>").unwrap();
    std::fs::write(public.join(".env"), "SECRET=dotfile").unwrap();
    std::fs::create_dir_all(public.join(".well-known")).unwrap();
    std::fs::write(public.join(".well-known/mcp.json"), "{\"mcpServers\":{}}").unwrap();
    std::fs::write(public.join(".well-known/.env"), "SECRET=wellknown").unwrap();
    std::fs::create_dir_all(public.join("sub/.well-known")).unwrap();
    std::fs::write(public.join("sub/.well-known/mcp.json"), "SECRET=nested").unwrap();
    std::fs::write(public.join("sub/index.html"), "<h1>sub</h1>").unwrap();
    std::fs::write(root.join("secret.txt"), "SECRET=outside").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("secret.txt"), public.join("link.txt")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.join("secret.txt"), public.join(".well-known/link.txt"))
        .unwrap();

    let handler_src = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/web_server/src/main.pds"),
    )
    .unwrap();
    let prog = assemble(&handler_src).unwrap();
    let config = ServerConfig {
        port: 0, // ephemeral
        docroot: public,
        max_body_bytes: 64,
        ..ServerConfig::default()
    };
    let server = HttpServer::bind(config, Some(prog)).unwrap();
    let handle = server.start_background().unwrap();
    let addr = handle.local_addr();
    Fixture {
        handle: Some(handle),
        addr,
        root,
    }
}

struct HttpResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
    fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).to_string()
    }
}

fn raw_request(addr: SocketAddr, request: &str) -> HttpResponse {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("response has a header terminator");
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("bad status line: {status_line}"));
    let headers = lines
        .filter_map(|line| {
            line.split_once(':')
                .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
        })
        .collect();
    HttpResponse {
        status,
        headers,
        body: raw[split + 4..].to_vec(),
    }
}

fn get(addr: SocketAddr, path: &str) -> HttpResponse {
    raw_request(
        addr,
        &format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"),
    )
}

#[test]
fn static_files_and_content_types() {
    let fx = start_example_server();
    let addr = fx.addr();

    let home = get(addr, "/");
    assert_eq!(home.status, 200);
    assert_eq!(
        home.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert!(home.body_text().contains("<h1>home</h1>"));

    for (path, ctype) in [
        ("/style.css", "text/css; charset=utf-8"),
        ("/app.js", "text/javascript; charset=utf-8"),
        ("/data.json", "application/json; charset=utf-8"),
        ("/logo.svg", "image/svg+xml"),
        ("/img.png", "image/png"),
        ("/note.txt", "text/plain; charset=utf-8"),
        // Prefix route onto the docroot root.
        ("/static/style.css", "text/css; charset=utf-8"),
        ("/sub/", "text/html; charset=utf-8"),
    ] {
        let resp = get(addr, path);
        assert_eq!(resp.status, 200, "{path}");
        assert_eq!(resp.header("content-type"), Some(ctype), "{path}");
    }
    assert!(get(addr, "/sub/").body_text().contains("<h1>sub</h1>"));
}

#[test]
fn handler_routing_json_api_and_methods() {
    let fx = start_example_server();
    let addr = fx.addr();

    let hello = get(addr, "/api/hello");
    assert_eq!(hello.status, 200);
    assert_eq!(
        hello.header("content-type"),
        Some("application/json; charset=utf-8")
    );
    assert_eq!(
        hello.body_text(),
        "{\"message\":\"hello from Pmd\",\"service\":\"pmd-web\"}"
    );

    // Query string does not break exact-path routing in the handler.
    assert_eq!(get(addr, "/api/hello?x=1").status, 200);

    let echo = raw_request(
        addr,
        "POST /api/echo HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 7\r\nConnection: close\r\n\r\n{\"x\":1}",
    );
    assert_eq!(echo.status, 200);
    assert_eq!(echo.body_text(), "{\"x\":1}");

    let bad_json = raw_request(
        addr,
        "POST /api/echo HTTP/1.1\r\nHost: x\r\nContent-Length: 4\r\nConnection: close\r\n\r\nnope",
    );
    assert_eq!(bad_json.status, 400);
    assert!(bad_json.body_text().contains("not valid JSON"));

    // Wrong method on a known API route: 405 decided by the .pds handler.
    let del = raw_request(
        addr,
        "DELETE /api/hello HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(del.status, 405);
    assert!(del.body_text().contains("method not allowed"));

    // Unknown /api/* route: JSON 404 from the handler, not the HTML page.
    let unknown = get(addr, "/api/nope");
    assert_eq!(unknown.status, 404);
    assert_eq!(
        unknown.header("content-type"),
        Some("application/json; charset=utf-8")
    );

    // POST to a static file: host 405 with Allow.
    let post_static = raw_request(
        addr,
        "POST /style.css HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(post_static.status, 405);
    assert_eq!(post_static.header("allow"), Some("GET, HEAD"));

    // Unsupported method token: host 405.
    let brew = raw_request(
        addr,
        "BREW / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(brew.status, 405);
    assert!(brew.header("allow").unwrap().contains("GET"));
}

#[test]
fn health_metrics_404_and_head() {
    let fx = start_example_server();
    let addr = fx.addr();

    let health = get(addr, "/health");
    assert_eq!(health.status, 200);
    assert!(health.body_text().contains("\"status\":\"ok\""));

    let missing = get(addr, "/no-such-page");
    assert_eq!(missing.status, 404);
    assert!(missing.body_text().contains("custom 404"));

    let head = raw_request(
        addr,
        "HEAD /style.css HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty(), "HEAD must not return a body");
    let len: usize = head.header("content-length").unwrap().parse().unwrap();
    assert!(len > 0, "HEAD keeps the GET Content-Length");

    let head_api = raw_request(
        addr,
        "HEAD /api/hello HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(head_api.status, 200);
    assert!(head_api.body.is_empty());

    let metrics = get(addr, "/metrics");
    assert_eq!(metrics.status, 200);
    let text = metrics.body_text();
    assert!(text.contains("pmd_up 1"), "{text}");
    assert!(text.contains("pmd_http_requests_total "), "{text}");
    assert!(text.contains("pmd_http_uptime_seconds "), "{text}");
    let total: u64 = text
        .lines()
        .find(|l| l.starts_with("pmd_http_requests_total "))
        .and_then(|l| l.rsplit(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap();
    assert!(total >= 5, "metrics count earlier requests, got {total}");
}

#[test]
fn traversal_and_dotfiles_are_blocked() {
    let fx = start_example_server();
    let addr = fx.addr();
    for path in [
        "/../secret.txt",
        "/%2e%2e/secret.txt",
        "/%2e%2e%2fsecret.txt",
        "/sub/../../secret.txt",
        "/.env",
        "/static/../secret.txt",
    ] {
        let resp = get(addr, path);
        assert_eq!(resp.status, 403, "{path}");
        assert!(!resp.body_text().contains("SECRET"), "{path}");
    }
    #[cfg(unix)]
    {
        // Symlink inside the docroot pointing outside it.
        let resp = get(addr, "/link.txt");
        assert_eq!(resp.status, 403);
        assert!(!resp.body_text().contains("SECRET"));
    }
}

#[test]
fn well_known_first_segment_is_served() {
    // 1.0.14: exactly `.well-known` as the first segment is the
    // one dot-segment exception (MCP discovery etc.); every other
    // dot-segment stays 403, including inside `.well-known/`.
    let fx = start_example_server();
    let addr = fx.addr();
    let mcp = get(addr, "/.well-known/mcp.json");
    assert_eq!(mcp.status, 200);
    assert_eq!(
        mcp.header("content-type"),
        Some("application/json; charset=utf-8")
    );
    assert!(mcp.body_text().contains("mcpServers"));
    // The /static/ alias maps onto the same docroot file.
    assert_eq!(get(addr, "/static/.well-known/mcp.json").status, 200);
    #[cfg(unix)]
    {
        // Symlink escape through .well-known is still blocked.
        let resp = get(addr, "/.well-known/link.txt");
        assert_eq!(resp.status, 403);
        assert!(!resp.body_text().contains("SECRET"));
    }
    for path in [
        "/.well-known/.env",
        "/.well-known/../.env",
        "/.well-knownx/mcp.json",
        "/sub/.well-known/mcp.json",
        "/.env",
    ] {
        let resp = get(addr, path);
        assert_eq!(resp.status, 403, "{path}");
        assert!(!resp.body_text().contains("SECRET"), "{path}");
    }
}

#[test]
fn request_limits_and_malformed_requests() {
    let fx = start_example_server();
    let addr = fx.addr();

    // Body limit is 64 bytes in this fixture; declaring more is a 413
    // before the body is read.
    let too_big = raw_request(
        addr,
        "POST /api/echo HTTP/1.1\r\nHost: x\r\nContent-Length: 1000\r\n\r\n",
    );
    assert_eq!(too_big.status, 413);

    let malformed = raw_request(addr, "GARBAGE\r\n\r\n");
    assert_eq!(malformed.status, 400);

    // Phase 7: chunked request bodies are decoded and reach the
    // handler like Content-Length bodies.
    let chunked = raw_request(
        addr,
        "POST /api/echo HTTP/1.1\r\nHost: x\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n7\r\n{\"x\":1}\r\n0\r\n\r\n",
    );
    assert_eq!(chunked.status, 200);

    // Server is still alive after all of that.
    assert_eq!(get(addr, "/health").status, 200);
}

#[test]
fn concurrent_requests() {
    let fx = start_example_server();
    let addr = fx.addr();
    let mut joins = Vec::new();
    for _ in 0..8 {
        joins.push(std::thread::spawn(move || {
            let resp = get(addr, "/api/hello");
            assert_eq!(resp.status, 200);
            assert!(resp.body_text().contains("hello from Pmd"));
        }));
    }
    for join in joins {
        join.join().unwrap();
    }
}

#[test]
fn handler_receives_query_and_headers() {
    let root = temp_dir("custom");
    let public = root.join("public");
    std::fs::create_dir_all(&public).unwrap();
    std::fs::write(public.join("index.html"), "hi").unwrap();
    let prog = assemble(
        r##"
cap net
fn handle(str, str, str, str, str) -> str {
  %path = param 1
  %query = param 2
  %headers = param 4
  %want = const_str "/api/inspect"
  %is = str_eq %path %want
  %j = jump_if_false %is pass
  %head = const_str "200\ntext/plain; charset=utf-8\nquery="
  %a = str_concat %head %query
  %nl = const_str "\n"
  %b = str_concat %a %nl
  %resp = str_concat %b %headers
  %out = return %resp
  label pass:
  %pass_resp = const_str "0\ntext/plain\n"
  %out2 = return %pass_resp
}
"##,
    )
    .unwrap();
    let config = ServerConfig {
        port: 0,
        docroot: public,
        ..ServerConfig::default()
    };
    let handle = HttpServer::bind(config, Some(prog))
        .unwrap()
        .start_background()
        .unwrap();
    let addr = handle.local_addr();
    let resp = raw_request(
        addr,
        "GET /api/inspect?a=1&b=two HTTP/1.1\r\nHost: example.test\r\nX-Custom: yes\r\nConnection: close\r\n\r\n",
    );
    assert_eq!(resp.status, 200);
    let body = resp.body_text();
    assert!(body.contains("query=a=1&b=two"), "{body}");
    assert!(body.contains("host: example.test"), "{body}");
    assert!(body.contains("x-custom: yes"), "{body}");
    handle.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn bind_validation_errors() {
    let root = temp_dir("validate");
    let public = root.join("public");
    std::fs::create_dir_all(&public).unwrap();
    let cfg = || ServerConfig {
        port: 0,
        docroot: public.clone(),
        ..ServerConfig::default()
    };

    // No net capability.
    let prog = assemble(
        "fn handle(str, str, str, str, str) -> str {\n  %r = const_str \"0\\ntext/plain\\n\"\n  %o = return %r\n}\n",
    )
    .unwrap();
    let err = HttpServer::bind(cfg(), Some(prog)).err().unwrap();
    assert!(err.contains("net capability"), "{err}");

    // No handle function.
    let prog = assemble("cap net\n%x = const_i64 1\n").unwrap();
    let err = HttpServer::bind(cfg(), Some(prog)).err().unwrap();
    assert!(err.contains("handle"), "{err}");

    // Wrong signature.
    let prog = assemble(
        "cap net\nfn handle(str) -> str {\n  %r = const_str \"0\\ntext/plain\\n\"\n  %o = return %r\n}\n",
    )
    .unwrap();
    let err = HttpServer::bind(cfg(), Some(prog)).err().unwrap();
    assert!(err.contains("signature"), "{err}");

    // Missing docroot.
    let bad = ServerConfig {
        port: 0,
        docroot: root.join("missing"),
        ..ServerConfig::default()
    };
    assert!(HttpServer::bind(bad, None).is_err());

    // Static-only mode works without a program.
    std::fs::write(public.join("index.html"), "static only").unwrap();
    let handle = HttpServer::bind(cfg(), None)
        .unwrap()
        .start_background()
        .unwrap();
    let resp = get(handle.local_addr(), "/");
    assert_eq!(resp.status, 200);
    assert_eq!(resp.body_text(), "static only");
    handle.shutdown();
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn routing_helper_opcodes() {
    let prog = assemble(
        r##"
cap stdio
%s = const_str "/api/hello"
%prefix = const_str "/api/"
%a = str_starts_with %s %prefix
%p1 = print_bool %a
%suffix = const_str "hello"
%b = str_ends_with %s %suffix
%p2 = print_bool %b
%needle = const_str "hello"
%idx = str_index_of %s %needle
%p3 = print_i %idx
%absent = const_str "zzz"
%none = str_index_of %s %absent
%p4 = print_i %none
%good = const_str "{\"a\":1}"
%ok = json_valid %good
%p5 = print_bool %ok
%bad = const_str "{nope"
%not_ok = json_valid %bad
%p6 = print_bool %not_ok
"##,
    )
    .unwrap();
    let out = run(&prog).unwrap();
    assert_eq!(out.lines, vec!["true", "true", "5", "-1", "true", "false"]);

    // Decompile round-trips the new opcodes.
    let listing = decompile(&prog);
    assert!(listing.contains("str_starts_with"), "{listing}");
    assert!(listing.contains("json_valid"), "{listing}");
    let again = assemble(&listing).unwrap();
    assert_eq!(run(&again).unwrap().lines, out.lines);
}

#[test]
fn call_function_and_aot_compilation() {
    let handler_src = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/web_server/src/main.pds"),
    )
    .unwrap();
    let prog = assemble(&handler_src).unwrap();
    let args = vec![
        Value::Str("GET".into()),
        Value::Str("/api/hello".into()),
        Value::Str(String::new()),
        Value::Str(String::new()),
        Value::Str(String::new()),
    ];
    let (value, _lines) = call_function(&prog, "handle", &args).unwrap();
    match value {
        Value::Str(spec) => assert!(spec.starts_with("200\napplication/json"), "{spec}"),
        other => panic!("expected str, got {}", other.lane()),
    }
    assert!(call_function(&prog, "missing", &args).is_err());

    // Since Phase 6 the handler program (strings/JSON/routing)
    // compiles to native binaries for both targets. Web *serving*
    // still runs on the interpreter/host runtime; AOT compiles the
    // program's main and handler frames like any other program.
    for target in [AotTarget::X86_64, AotTarget::AArch64] {
        let bytes = compile_aot(&prog, target).expect("handler must compile natively");
        assert_eq!(&bytes[0..4], b"\x7fELF");
    }
}

#[test]
fn cli_scaffold_and_serve() {
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let root = temp_dir("cli");
    let app = root.join("myapp");
    let out = std::process::Command::new(pmd)
        .args(["new", "--web"])
        .arg(&app)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for rel in [
        "src/main.pds",
        "public/index.html",
        "public/style.css",
        "public/app.js",
        "public/404.html",
        "pmd.toml",
        "README.md",
    ] {
        assert!(app.join(rel).is_file(), "missing {rel}");
    }
    // The scaffolded handler verifies as-is.
    let check = std::process::Command::new(pmd)
        .arg("check")
        .arg(app.join("src/main.pds"))
        .output()
        .unwrap();
    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stderr)
    );

    // Serve on an ephemeral port and read the bound address from stdout.
    let mut child = std::process::Command::new(pmd)
        .arg("serve")
        .arg(&app)
        .args(["--port", "0"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut first_line = String::new();
    reader.read_line(&mut first_line).unwrap();
    let addr: SocketAddr = first_line
        .trim()
        .strip_prefix("Pmd Web listening on http://")
        .and_then(|s| s.strip_suffix('/'))
        .unwrap_or_else(|| panic!("unexpected serve banner: {first_line}"))
        .parse()
        .unwrap();

    let hello = get(addr, "/api/hello");
    assert_eq!(hello.status, 200);
    assert!(hello.body_text().contains("hello from Pmd"));
    let home = get(addr, "/");
    assert_eq!(home.status, 200);
    assert!(home.body_text().contains("myapp"));

    child.kill().unwrap();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&root);
}
