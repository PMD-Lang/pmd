//! Pmd Web: an HTTP/1.1 server runtime (Phase 4), written from scratch
//! on `std::net` with no external dependencies.
//!
//! Design: the host runtime owns the sockets, request parsing, static
//! files, and the reserved `/health` + `/metrics` endpoints. Routing and
//! handler logic live in the Pmd program itself. A web program declares
//! the `net` capability and defines:
//!
//! ```text
//! fn handle(str, str, str, str, str) -> str
//!   params: method, path (percent-decoded, query removed), query
//!           (raw, not decoded), body (UTF-8), headers
//!           ("name: value" lines, names lower-cased)
//!   return: "<status>\n<content-type>\n<body>"
//!           status 0 means "pass": fall through to static files / 404
//! ```
//!
//! `HEAD` is dispatched to the handler as `GET` and the body is
//! suppressed on the wire, so handlers only implement `GET`.
//! The handler runs in the interpreter with the program's declared call
//! limits; web serving is interpreter/host-runtime only in this phase
//! (AOT does not cover strings/JSON/HTTP yet).

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{call_function, cap, verify, Lane, Program, Value};

pub const DEFAULT_PORT: u16 = 8080;
pub const DEFAULT_BIND: &str = "127.0.0.1";
pub const HANDLER_NAME: &str = "handle";
const ALLOWED_METHODS: &[&str] = &["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

#[derive(Clone, Debug)]
pub struct ServerConfig {
    /// Bind address. Default `127.0.0.1` (loopback only); pass
    /// `0.0.0.0` explicitly to expose the server on the LAN.
    pub bind: String,
    /// TCP port. `0` asks the OS for an ephemeral port (used in tests).
    pub port: u16,
    /// Static file root. Must exist; it is canonicalized at startup and
    /// every served file must canonicalize inside it.
    pub docroot: PathBuf,
    pub max_header_bytes: usize,
    pub max_body_bytes: usize,
    pub max_static_bytes: u64,
    pub read_timeout: Duration,
    pub write_timeout: Duration,
    pub max_connections: usize,
    /// Log one line per request (and handler print output) to stderr.
    pub log: bool,
}

impl Default for ServerConfig {
    fn default() -> ServerConfig {
        ServerConfig {
            bind: DEFAULT_BIND.to_string(),
            port: DEFAULT_PORT,
            docroot: PathBuf::from("public"),
            max_header_bytes: 16 * 1024,
            max_body_bytes: 1024 * 1024,
            max_static_bytes: 16 * 1024 * 1024,
            read_timeout: Duration::from_secs(5),
            write_timeout: Duration::from_secs(5),
            max_connections: 128,
            log: false,
        }
    }
}

/// Parsed `pmd.toml` project file. The format is deliberately a flat
/// subset: `key = "string"` / `key = 1234` lines and `#` comments.
/// Only top-level (or `[package]`) keys are read; other sections such
/// as `[dependencies]` (package manager) and `[lambda]` belong to
/// other tools and are skipped. Unknown keys are ignored so newer
/// files stay readable.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectConfig {
    pub name: Option<String>,
    pub port: Option<u16>,
    pub host: Option<String>,
    pub docroot: Option<String>,
    pub entry: Option<String>,
}

pub fn parse_project_config(text: &str) -> Result<ProjectConfig, String> {
    let mut cfg = ProjectConfig::default();
    let mut section = String::new();
    for (ln, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        if !section.is_empty() && section != "package" {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("pmd.toml line {}: expected key = value", ln + 1))?;
        let key = key.trim();
        let value = value.trim();
        let as_string = |v: &str| -> Result<String, String> {
            let inner = v
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .or_else(|| v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
                .ok_or_else(|| {
                    format!("pmd.toml line {}: {key} must be a quoted string", ln + 1)
                })?;
            Ok(inner.to_string())
        };
        match key {
            "name" => cfg.name = Some(as_string(value)?),
            "host" => cfg.host = Some(as_string(value)?),
            "docroot" => cfg.docroot = Some(as_string(value)?),
            "entry" => cfg.entry = Some(as_string(value)?),
            "port" => {
                cfg.port = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| format!("pmd.toml line {}: port must be 0..=65535", ln + 1))?,
                )
            }
            _ => {}
        }
    }
    Ok(cfg)
}

#[derive(Default)]
struct Metrics {
    requests_total: AtomicU64,
    responses_2xx: AtomicU64,
    responses_3xx: AtomicU64,
    responses_4xx: AtomicU64,
    responses_5xx: AtomicU64,
}

impl Metrics {
    fn record(&self, status: u16) {
        let counter = match status {
            200..=299 => &self.responses_2xx,
            300..=399 => &self.responses_3xx,
            400..=499 => &self.responses_4xx,
            _ => &self.responses_5xx,
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }
    fn render(&self, uptime_secs: u64, active: usize) -> String {
        format!(
            "# HELP pmd_http_requests_total Total HTTP requests received.\n\
             # TYPE pmd_http_requests_total counter\n\
             pmd_http_requests_total {}\n\
             # HELP pmd_http_responses_total HTTP responses by status class.\n\
             # TYPE pmd_http_responses_total counter\n\
             pmd_http_responses_total{{class=\"2xx\"}} {}\n\
             pmd_http_responses_total{{class=\"3xx\"}} {}\n\
             pmd_http_responses_total{{class=\"4xx\"}} {}\n\
             pmd_http_responses_total{{class=\"5xx\"}} {}\n\
             # HELP pmd_http_active_connections Connections currently being handled.\n\
             # TYPE pmd_http_active_connections gauge\n\
             pmd_http_active_connections {}\n\
             # HELP pmd_http_uptime_seconds Seconds since the server started.\n\
             # TYPE pmd_http_uptime_seconds gauge\n\
             pmd_http_uptime_seconds {}\n\
             # HELP pmd_up 1 while the server is up.\n\
             # TYPE pmd_up gauge\n\
             pmd_up 1\n",
            self.requests_total.load(Ordering::Relaxed),
            self.responses_2xx.load(Ordering::Relaxed),
            self.responses_3xx.load(Ordering::Relaxed),
            self.responses_4xx.load(Ordering::Relaxed),
            self.responses_5xx.load(Ordering::Relaxed),
            active,
            uptime_secs,
        )
    }
}

struct Shared {
    config: ServerConfig,
    /// Canonicalized docroot.
    docroot: PathBuf,
    program: Option<Arc<Program>>,
    metrics: Metrics,
    started: Instant,
    active: AtomicUsize,
}

pub struct HttpServer {
    listener: TcpListener,
    shared: Arc<Shared>,
    shutdown: Arc<AtomicBool>,
}

/// Handle to a server running on a background thread (tests, embedding).
pub struct ServerHandle {
    addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl ServerHandle {
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }
    pub fn shutdown(mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }
}

impl HttpServer {
    /// Bind the listener and validate configuration. When a program is
    /// supplied it must verify, grant the `net` capability, and define
    /// `fn handle(str, str, str, str, str) -> str`. With no program the
    /// server is static-files + `/health` + `/metrics` only.
    pub fn bind(config: ServerConfig, program: Option<Program>) -> Result<HttpServer, String> {
        let docroot = config
            .docroot
            .canonicalize()
            .map_err(|e| format!("docroot {}: {e}", config.docroot.display()))?;
        if !docroot.is_dir() {
            return Err(format!(
                "docroot {} is not a directory",
                config.docroot.display()
            ));
        }
        let program = match program {
            Some(prog) => {
                verify(&prog)?;
                if prog.caps & cap::NET == 0 {
                    return Err(
                        "web program must declare the net capability (add `cap net`)".to_string(),
                    );
                }
                let handler = prog
                    .functions
                    .iter()
                    .find(|f| prog.function_name(f) == HANDLER_NAME)
                    .ok_or_else(|| {
                        format!(
                            "web program must define fn {HANDLER_NAME}(str, str, str, str, str) -> str"
                        )
                    })?;
                if handler.params != vec![Lane::Str; 5] || handler.ret != Lane::Str {
                    return Err(format!(
                        "fn {HANDLER_NAME} must have signature (str, str, str, str, str) -> str"
                    ));
                }
                Some(Arc::new(prog))
            }
            None => None,
        };
        let listener = TcpListener::bind((config.bind.as_str(), config.port))
            .map_err(|e| format!("cannot bind {}:{}: {e}", config.bind, config.port))?;
        Ok(HttpServer {
            listener,
            shared: Arc::new(Shared {
                config,
                docroot,
                program,
                metrics: Metrics::default(),
                started: Instant::now(),
                active: AtomicUsize::new(0),
            }),
            shutdown: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.listener
            .local_addr()
            .unwrap_or_else(|_| SocketAddr::from(([127, 0, 0, 1], 0)))
    }

    pub fn has_handler(&self) -> bool {
        self.shared.program.is_some()
    }

    /// Accept loop; blocks until the process is stopped (Ctrl-C).
    /// Thread-per-connection, capped by `max_connections`.
    pub fn serve_forever(self) -> Result<(), String> {
        self.accept_loop()
    }

    /// Run the accept loop on a background thread. The listener is set
    /// non-blocking so `ServerHandle::shutdown` can stop it promptly.
    pub fn start_background(self) -> Result<ServerHandle, String> {
        let addr = self.local_addr();
        self.listener
            .set_nonblocking(true)
            .map_err(|e| format!("cannot set listener non-blocking: {e}"))?;
        let shutdown = self.shutdown.clone();
        let join = std::thread::Builder::new()
            .name("pmd-http-accept".to_string())
            .spawn(move || {
                let _ = self.accept_loop();
            })
            .map_err(|e| format!("cannot spawn accept thread: {e}"))?;
        Ok(ServerHandle {
            addr,
            shutdown,
            join: Some(join),
        })
    }

    fn accept_loop(self) -> Result<(), String> {
        loop {
            if self.shutdown.load(Ordering::Relaxed) {
                return Ok(());
            }
            match self.listener.accept() {
                Ok((stream, _peer)) => {
                    let shared = self.shared.clone();
                    if shared.active.load(Ordering::Relaxed) >= shared.config.max_connections {
                        let mut stream = stream;
                        let resp = error_response(503, "server busy", "/");
                        let _ =
                            write_response(&mut stream, &resp, false, shared.config.write_timeout);
                        shared
                            .metrics
                            .requests_total
                            .fetch_add(1, Ordering::Relaxed);
                        shared.metrics.record(503);
                        continue;
                    }
                    shared.active.fetch_add(1, Ordering::Relaxed);
                    let spawned = std::thread::Builder::new()
                        .name("pmd-http-conn".to_string())
                        .spawn(move || {
                            handle_connection(stream, &shared);
                            shared.active.fetch_sub(1, Ordering::Relaxed);
                        });
                    if spawned.is_err() {
                        self.shared.active.fetch_sub(1, Ordering::Relaxed);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("accept failed: {e}")),
            }
        }
    }
}

struct Request {
    method: String,
    /// Percent-decoded path, query removed. Always starts with `/`.
    path: String,
    /// Raw query string (not percent-decoded), empty when absent.
    query: String,
    /// Header names lower-cased, values trimmed.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
    fn headers_text(&self) -> String {
        self.headers
            .iter()
            .map(|(n, v)| format!("{n}: {v}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

struct Response {
    status: u16,
    content_type: String,
    body: Vec<u8>,
    extra_headers: Vec<(String, String)>,
}

impl Response {
    fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Response {
        Response {
            status,
            content_type: content_type.to_string(),
            body: body.into(),
            extra_headers: Vec::new(),
        }
    }
    fn with_header(mut self, name: &str, value: &str) -> Response {
        self.extra_headers
            .push((name.to_string(), value.to_string()));
        self
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        505 => "HTTP Version Not Supported",
        _ => "Status",
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// Error body: JSON under `/api/`, plain text elsewhere.
fn error_response(status: u16, message: &str, path: &str) -> Response {
    if path.starts_with("/api/") {
        Response::new(
            status,
            "application/json; charset=utf-8",
            format!("{{\"error\":\"{}\"}}", json_escape(message)),
        )
    } else {
        Response::new(
            status,
            "text/plain; charset=utf-8",
            format!("{status} {}\n{message}\n", reason_phrase(status)),
        )
    }
}

fn handle_connection(mut stream: TcpStream, shared: &Shared) {
    let started = Instant::now();
    let _ = stream.set_read_timeout(Some(shared.config.read_timeout));
    let _ = stream.set_write_timeout(Some(shared.config.write_timeout));
    let _ = stream.set_nodelay(true);

    let request = match read_request(&mut stream, &shared.config) {
        Ok(Some(req)) => req,
        Ok(None) => return, // client connected and went away; nothing to count
        Err(resp) => {
            shared
                .metrics
                .requests_total
                .fetch_add(1, Ordering::Relaxed);
            shared.metrics.record(resp.status);
            let _ = write_response(&mut stream, &resp, false, shared.config.write_timeout);
            return;
        }
    };
    shared
        .metrics
        .requests_total
        .fetch_add(1, Ordering::Relaxed);
    let head_only = request.method == "HEAD";
    let response = dispatch(&request, shared);
    shared.metrics.record(response.status);
    if shared.config.log {
        eprintln!(
            "{} {} -> {} ({} ms)",
            request.method,
            request.path,
            response.status,
            started.elapsed().as_millis()
        );
    }
    let _ = write_response(
        &mut stream,
        &response,
        head_only,
        shared.config.write_timeout,
    );
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

fn dispatch(req: &Request, shared: &Shared) -> Response {
    if !ALLOWED_METHODS.contains(&req.method.as_str()) {
        return error_response(405, "method not allowed", &req.path)
            .with_header("Allow", &ALLOWED_METHODS.join(", "));
    }
    // HEAD is dispatched as GET everywhere; the body is suppressed when
    // the response is written.
    let method = if req.method == "HEAD" {
        "GET"
    } else {
        req.method.as_str()
    };

    // Reserved endpoints, answered by the host before the handler so
    // they stay available even if handler code is broken.
    if req.path == "/health" || req.path == "/metrics" {
        if method != "GET" {
            return error_response(405, "method not allowed", &req.path)
                .with_header("Allow", "GET, HEAD");
        }
        if req.path == "/health" {
            return Response::new(
                200,
                "application/json; charset=utf-8",
                format!(
                    "{{\"status\":\"ok\",\"uptime_seconds\":{}}}",
                    shared.started.elapsed().as_secs()
                ),
            );
        }
        return Response::new(
            200,
            "text/plain; version=0.0.4; charset=utf-8",
            shared.metrics.render(
                shared.started.elapsed().as_secs(),
                shared.active.load(Ordering::Relaxed),
            ),
        );
    }

    // The Pmd handler decides routing for everything else. Returning
    // status 0 passes the request to static files / 404 below.
    if let Some(prog) = &shared.program {
        let body = match std::str::from_utf8(&req.body) {
            Ok(s) => s.to_string(),
            Err(_) => {
                return error_response(
                    400,
                    "request body must be UTF-8 text for the Pmd handler",
                    &req.path,
                )
            }
        };
        let args = vec![
            Value::Str(method.to_string()),
            Value::Str(req.path.clone()),
            Value::Str(req.query.clone()),
            Value::Str(body),
            Value::Str(req.headers_text()),
        ];
        match call_function(prog, HANDLER_NAME, &args) {
            Ok((Value::Str(spec), lines)) => {
                if shared.config.log {
                    for line in lines {
                        eprintln!("[{HANDLER_NAME}] {line}");
                    }
                }
                match parse_handler_response(&spec) {
                    Ok(Some(resp)) => return resp,
                    Ok(None) => {} // pass through to static / 404
                    Err(e) => {
                        if shared.config.log {
                            eprintln!("[{HANDLER_NAME}] bad response: {e}");
                        }
                        return error_response(
                            500,
                            "handler returned a malformed response",
                            &req.path,
                        );
                    }
                }
            }
            Ok((other, _)) => {
                if shared.config.log {
                    eprintln!("[{HANDLER_NAME}] returned {}, expected str", other.lane());
                }
                return error_response(500, "handler returned a malformed response", &req.path);
            }
            Err(e) => {
                if shared.config.log {
                    eprintln!("[{HANDLER_NAME}] error: {e}");
                }
                return error_response(500, "handler error", &req.path);
            }
        }
    }

    serve_static(req, method, shared)
}

/// Parse the handler return value: `"<status>\n<content-type>\n<body>"`.
/// Status 0 is the pass-through signal (`Ok(None)`).
fn parse_handler_response(spec: &str) -> Result<Option<Response>, String> {
    let mut parts = spec.splitn(3, '\n');
    let status_line = parts.next().unwrap_or("").trim();
    let status: u16 = status_line
        .parse()
        .map_err(|_| format!("first line must be a status code, got {status_line:?}"))?;
    if status == 0 {
        return Ok(None);
    }
    if !(100..=599).contains(&status) {
        return Err(format!("status {status} out of range 100..=599"));
    }
    let content_type = parts.next().map(|s| s.trim()).unwrap_or("");
    let content_type = if content_type.is_empty() {
        "text/plain; charset=utf-8"
    } else {
        content_type
    };
    if content_type.chars().any(|c| (c as u32) < 0x20) {
        return Err("content-type contains control characters".to_string());
    }
    let body = parts.next().unwrap_or("");
    Ok(Some(Response::new(
        status,
        content_type,
        body.as_bytes().to_vec(),
    )))
}

enum StaticResult {
    File(PathBuf),
    Forbidden,
    NotFound,
}

/// Resolve a decoded URL path inside the docroot. `/static/<rest>` is a
/// prefix route onto the docroot root; any other path maps directly.
/// Segments starting with `.` (dotfiles, `.`, `..`) are forbidden, and
/// the canonicalized file must stay inside the canonicalized docroot,
/// which also blocks symlink escapes.
fn resolve_static(docroot: &Path, path: &str) -> StaticResult {
    let rel = if let Some(rest) = path.strip_prefix("/static/") {
        rest
    } else if path == "/static" {
        ""
    } else {
        path.trim_start_matches('/')
    };
    let mut candidate = docroot.to_path_buf();
    for segment in rel.split('/') {
        if segment.is_empty() {
            continue;
        }
        if segment.starts_with('.') {
            return StaticResult::Forbidden;
        }
        // A decoded segment must be a single normal component.
        let mut comps = Path::new(segment).components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(_)), None) => candidate.push(segment),
            _ => return StaticResult::Forbidden,
        }
    }
    if candidate.is_dir() {
        candidate.push("index.html");
    }
    if !candidate.is_file() {
        return StaticResult::NotFound;
    }
    match candidate.canonicalize() {
        Ok(real) if real.starts_with(docroot) => StaticResult::File(real),
        _ => StaticResult::Forbidden,
    }
}

fn serve_static(req: &Request, method: &str, shared: &Shared) -> Response {
    match resolve_static(&shared.docroot, &req.path) {
        StaticResult::Forbidden => error_response(403, "forbidden", &req.path),
        StaticResult::NotFound => not_found(req, shared),
        StaticResult::File(file) => {
            if method == "OPTIONS" {
                return Response::new(204, "text/plain; charset=utf-8", Vec::new())
                    .with_header("Allow", "GET, HEAD, OPTIONS");
            }
            if method != "GET" {
                return error_response(405, "method not allowed", &req.path)
                    .with_header("Allow", "GET, HEAD");
            }
            match std::fs::metadata(&file) {
                Ok(meta) if meta.len() > shared.config.max_static_bytes => {
                    error_response(413, "static file too large", &req.path)
                }
                Ok(_) => match std::fs::read(&file) {
                    Ok(bytes) => Response::new(200, content_type_for(&file), bytes),
                    Err(_) => error_response(500, "cannot read static file", &req.path),
                },
                Err(_) => not_found(req, shared),
            }
        }
    }
}

fn not_found(req: &Request, shared: &Shared) -> Response {
    if !req.path.starts_with("/api/") {
        let custom = shared.docroot.join("404.html");
        if let Ok(real) = custom.canonicalize() {
            if real.starts_with(&shared.docroot) {
                if let Ok(bytes) = std::fs::read(&real) {
                    return Response::new(404, "text/html; charset=utf-8", bytes);
                }
            }
        }
    }
    error_response(404, "not found", &req.path)
}

pub fn content_type_for(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        "md" => "text/markdown; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Read and parse one HTTP request. `Ok(None)` means the client went
/// away without sending anything. Errors are ready-to-send responses.
/// One request per connection: responses carry `Connection: close`.
fn read_request(
    stream: &mut TcpStream,
    config: &ServerConfig,
) -> Result<Option<Request>, Response> {
    let mut buf: Vec<u8> = Vec::with_capacity(8192);
    let mut chunk = [0u8; 8192];
    let header_end;
    loop {
        if let Some(end) = find_header_end(&buf) {
            if end > config.max_header_bytes {
                return Err(error_response(431, "request headers too large", "/"));
            }
            header_end = end;
            break;
        }
        if buf.len() > config.max_header_bytes {
            return Err(error_response(431, "request headers too large", "/"));
        }
        match stream.read(&mut chunk) {
            Ok(0) => {
                if buf.is_empty() {
                    return Ok(None);
                }
                return Err(error_response(400, "connection closed mid-request", "/"));
            }
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                if buf.is_empty() {
                    return Ok(None);
                }
                return Err(error_response(408, "request timed out", "/"));
            }
            Err(_) => {
                if buf.is_empty() {
                    return Ok(None);
                }
                return Err(error_response(400, "cannot read request", "/"));
            }
        }
    }

    let header_text = match std::str::from_utf8(&buf[..header_end]) {
        Ok(t) => t.to_string(),
        Err(_) => {
            return Err(error_response(
                400,
                "request headers are not valid UTF-8",
                "/",
            ))
        }
    };
    let mut lines = header_text.split('\n').map(|l| l.trim_end_matches('\r'));
    let request_line = lines.next().unwrap_or("").trim();
    let mut parts = request_line.split_whitespace();
    let (method, target, version) = match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(m), Some(t), Some(v), None) => (m.to_string(), t.to_string(), v.to_string()),
        _ => return Err(error_response(400, "malformed request line", "/")),
    };
    if method.is_empty()
        || !method
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(error_response(400, "malformed method", "/"));
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(error_response(
            505,
            "only HTTP/1.0 and HTTP/1.1 are supported",
            "/",
        ));
    }
    if !target.starts_with('/') {
        return Err(error_response(
            400,
            "only origin-form request targets starting with / are supported",
            "/",
        ));
    }
    let (raw_path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (target.clone(), String::new()),
    };
    let path = match percent_decode(&raw_path) {
        Ok(p) => p,
        Err(msg) => return Err(error_response(400, msg, "/")),
    };
    if path.chars().any(|c| (c as u32) < 0x20 || c == '\\') {
        return Err(error_response(
            400,
            "path contains control characters or backslash",
            "/",
        ));
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(error_response(
                400,
                "folded headers are not supported",
                &path,
            ));
        }
        let (name, value) = match line.split_once(':') {
            Some((n, v)) => (n.trim().to_ascii_lowercase(), v.trim().to_string()),
            None => return Err(error_response(400, "malformed header line", &path)),
        };
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(error_response(400, "malformed header name", &path));
        }
        headers.push((name, value));
    }

    let mut probe = Request {
        method,
        path: path.clone(),
        query,
        headers,
        body: Vec::new(),
    };
    if probe.header("transfer-encoding").is_some() {
        return Err(error_response(
            501,
            "chunked transfer-encoding is not supported; send Content-Length",
            &path,
        ));
    }
    let mut content_length: usize = 0;
    let mut seen_length: Option<usize> = None;
    for (name, value) in &probe.headers {
        if name == "content-length" {
            let parsed: usize = value
                .parse()
                .map_err(|_| error_response(400, "invalid Content-Length", &path))?;
            if let Some(prev) = seen_length {
                if prev != parsed {
                    return Err(error_response(
                        400,
                        "conflicting Content-Length headers",
                        &path,
                    ));
                }
            }
            seen_length = Some(parsed);
            content_length = parsed;
        }
    }
    if content_length > config.max_body_bytes {
        return Err(error_response(413, "request body too large", &path));
    }
    if probe
        .header("expect")
        .map(|v| v.eq_ignore_ascii_case("100-continue"))
        .unwrap_or(false)
    {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }

    let mut body: Vec<u8> = buf[header_end..].to_vec();
    while body.len() < content_length {
        let want = (content_length - body.len()).min(chunk.len());
        match stream.read(&mut chunk[..want]) {
            Ok(0) => return Err(error_response(400, "connection closed mid-body", &path)),
            Ok(n) => body.extend_from_slice(&chunk[..n]),
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Err(error_response(408, "request body timed out", &path));
            }
            Err(_) => return Err(error_response(400, "cannot read request body", &path)),
        }
    }
    body.truncate(content_length);
    probe.body = body;
    Ok(Some(probe))
}

/// Byte offset just past the header terminator (`\r\n\r\n` or `\n\n`).
fn find_header_end(buf: &[u8]) -> Option<usize> {
    let crlf = buf.windows(4).position(|w| w == b"\r\n\r\n").map(|i| i + 4);
    let lf = buf.windows(2).position(|w| w == b"\n\n").map(|i| i + 2);
    match (crlf, lf) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

/// Percent-decode a path. `+` stays a literal plus (it only means space
/// in query strings). Invalid escapes and non-UTF-8 results are errors.
fn percent_decode(s: &str) -> Result<String, &'static str> {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("truncated percent-escape in path");
            }
            let hex = |b: u8| -> Result<u8, &'static str> {
                match b {
                    b'0'..=b'9' => Ok(b - b'0'),
                    b'a'..=b'f' => Ok(b - b'a' + 10),
                    b'A'..=b'F' => Ok(b - b'A' + 10),
                    _ => Err("invalid percent-escape in path"),
                }
            };
            out.push(hex(bytes[i + 1])? * 16 + hex(bytes[i + 2])?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "path is not valid UTF-8 after percent-decoding")
}

fn write_response(
    stream: &mut TcpStream,
    resp: &Response,
    head_only: bool,
    _write_timeout: Duration,
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nServer: Pmd/{}\r\nDate: {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-cache\r\n",
        resp.status,
        reason_phrase(resp.status),
        env!("CARGO_PKG_VERSION"),
        http_date_now(),
        resp.content_type,
        resp.body.len(),
    );
    for (name, value) in &resp.extra_headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    if !head_only && !resp.body.is_empty() {
        stream.write_all(&resp.body)?;
    }
    stream.flush()
}

fn http_date_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_http_date(secs)
}

/// IMF-fixdate, e.g. `Sun, 06 Nov 1994 08:49:37 GMT`. Civil-date
/// conversion is the standard days-from-epoch algorithm.
fn format_http_date(secs: u64) -> String {
    const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = (secs / 86_400) as i64;
    let day_secs = secs % 86_400;
    let (hh, mm, ss) = (day_secs / 3600, (day_secs % 3600) / 60, day_secs % 60);
    let weekday = WEEKDAYS[days.rem_euclid(7) as usize];
    // Civil from days (Howard Hinnant's algorithm, public domain math).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!(
        "{weekday}, {d:02} {} {year:04} {hh:02}:{mm:02}:{ss:02} GMT",
        MONTHS[(m - 1) as usize]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_date_known_values() {
        assert_eq!(format_http_date(0), "Thu, 01 Jan 1970 00:00:00 GMT");
        assert_eq!(
            format_http_date(784_111_777),
            "Sun, 06 Nov 1994 08:49:37 GMT"
        );
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(percent_decode("/a%20b").unwrap(), "/a b");
        assert_eq!(percent_decode("/%2e%2e/x").unwrap(), "/../x");
        assert_eq!(percent_decode("/a+b").unwrap(), "/a+b");
        assert!(percent_decode("/%zz").is_err());
        assert!(percent_decode("/%2").is_err());
    }

    #[test]
    fn handler_response_parsing() {
        assert!(parse_handler_response("0\ntext/plain\n").unwrap().is_none());
        let resp = parse_handler_response("201\napplication/json\n{\"ok\":true}")
            .unwrap()
            .unwrap();
        assert_eq!(resp.status, 201);
        assert_eq!(resp.body, b"{\"ok\":true}");
        assert!(parse_handler_response("hello").is_err());
        assert!(parse_handler_response("999\ntext/plain\nx").is_err());
    }

    #[test]
    fn project_config_parsing() {
        let cfg = parse_project_config(
            "# comment\nname = \"demo\"\nport = 3000\nhost = \"0.0.0.0\"\ndocroot = \"public\"\nentry = \"src/main.pds\"\nunknown = 1\n",
        )
        .unwrap();
        assert_eq!(cfg.name.as_deref(), Some("demo"));
        assert_eq!(cfg.port, Some(3000));
        assert_eq!(cfg.host.as_deref(), Some("0.0.0.0"));
        assert!(parse_project_config("port = \"x\"\n").is_err());
    }
}
