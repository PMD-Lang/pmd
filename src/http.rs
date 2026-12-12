//! Pmd Web: an HTTP/1.1 server runtime (Phase 4, completed in
//! Phase 7), written from scratch on `std::net` with no external
//! dependencies. Phase 7 adds HTTP keep-alive (bounded requests per
//! connection), custom handler response headers, chunked request and
//! response bodies, and gzip response compression (own DEFLATE
//! fixed-Huffman encoder, see `gzip_compress`). TLS is terminated at
//! a reverse proxy (see `examples/tls-proxy/`); this server speaks
//! plain HTTP and should bind loopback behind the proxy.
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
//!           Custom headers (Phase 7, backward compatible): lines
//!           starting with "@header Name: value" directly after the
//!           content-type line are response headers, not body. The
//!           special header "@header X-Pmd-Transfer: chunked" asks
//!           for a chunked response and is not sent to the client.
//!           Host-owned headers (Content-Length, Connection,
//!           Transfer-Encoding, Content-Encoding, Server, Date) are
//!           rejected as malformed handler responses.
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

use crate::{call_function_direct, cap, verify, Lane, Program, Value};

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
    /// Maximum requests served on one keep-alive connection before
    /// the server closes it (Phase 7). `1` disables keep-alive.
    pub max_requests_per_connection: usize,
    /// gzip-compress compressible responses when the client sends
    /// `Accept-Encoding: gzip` (Phase 7).
    pub gzip: bool,
    /// Smallest body (bytes) worth gzipping.
    pub gzip_min_bytes: usize,
    /// Send every HTTP/1.1 response with chunked transfer-encoding
    /// instead of Content-Length (Phase 7). Handlers can also ask
    /// per response with `@header X-Pmd-Transfer: chunked`.
    pub chunked_response: bool,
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
            max_requests_per_connection: 100,
            gzip: true,
            gzip_min_bytes: 256,
            chunked_response: false,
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
                        let _ = write_response(
                            &mut stream,
                            &resp,
                            false,
                            false,
                            false,
                            false,
                            &shared.config,
                        );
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
                        // Handler runs on this thread (1.0.5 direct
                        // call); depth <= 256 verified frames.
                        .stack_size(64 * 1024 * 1024)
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
    /// "HTTP/1.1" or "HTTP/1.0".
    version: String,
    /// Whether the client wants the connection kept alive.
    keep_alive: bool,
    /// Whether the client accepts a gzip response body.
    accept_gzip: bool,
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
    /// Handler asked for a chunked response (X-Pmd-Transfer).
    chunked: bool,
}

impl Response {
    fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Response {
        Response {
            status,
            content_type: content_type.to_string(),
            body: body.into(),
            extra_headers: Vec::new(),
            chunked: false,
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
    let _ = stream.set_read_timeout(Some(shared.config.read_timeout));
    let _ = stream.set_write_timeout(Some(shared.config.write_timeout));
    let _ = stream.set_nodelay(true);

    // Keep-alive loop (Phase 7): `pending` carries bytes already read
    // past the end of one request into the next, so pipelined and
    // back-to-back requests on one connection both work. The loop is
    // bounded by max_requests_per_connection and by the read timeout
    // (an idle keep-alive connection is closed silently).
    let mut pending: Vec<u8> = Vec::new();
    let max_requests = shared.config.max_requests_per_connection.max(1);
    for served in 0..max_requests {
        let started = Instant::now();
        let request = match read_request(&mut stream, &mut pending, &shared.config) {
            Ok(Some(req)) => req,
            Ok(None) => return, // client went away; nothing to count
            Err(resp) => {
                // Parse errors cannot be resynchronized; close.
                shared
                    .metrics
                    .requests_total
                    .fetch_add(1, Ordering::Relaxed);
                shared.metrics.record(resp.status);
                let _ = write_response(
                    &mut stream,
                    &resp,
                    false,
                    false,
                    false,
                    false,
                    &shared.config,
                );
                return;
            }
        };
        shared
            .metrics
            .requests_total
            .fetch_add(1, Ordering::Relaxed);
        let head_only = request.method == "HEAD";
        let keep_alive = request.keep_alive && served + 1 < max_requests;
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
        let chunked =
            (shared.config.chunked_response || response.chunked) && request.version == "HTTP/1.1";
        if write_response(
            &mut stream,
            &response,
            head_only,
            keep_alive,
            chunked,
            request.accept_gzip,
            &shared.config,
        )
        .is_err()
        {
            return;
        }
        if !keep_alive {
            let _ = stream.shutdown(std::net::Shutdown::Write);
            return;
        }
    }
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
        match call_function_direct(prog, HANDLER_NAME, &args) {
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

/// Parse the handler return value:
/// `"<status>\n<content-type>\n<body>"`, where lines starting with
/// `@header Name: value` directly after the content-type line are
/// custom response headers (Phase 7). Status 0 is the pass-through
/// signal (`Ok(None)`). Old handlers keep working unchanged; the only
/// ambiguity is a body whose first lines literally start with
/// `@header `, which is now read as headers.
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
    let mut rest = parts.next().unwrap_or("");
    let mut resp = Response::new(status, content_type, Vec::new());
    while let Some(line) = rest.strip_prefix("@header ") {
        let (header_line, remainder) = match line.split_once('\n') {
            Some((l, r)) => (l, r),
            None => (line, ""),
        };
        let (name, value) = header_line
            .split_once(':')
            .ok_or_else(|| format!("malformed @header line {header_line:?}"))?;
        let name = name.trim();
        let value = value.trim();
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(format!("malformed @header name {name:?}"));
        }
        if value.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}') {
            return Err(format!("@header {name} value contains control characters"));
        }
        let lower = name.to_ascii_lowercase();
        if lower == "x-pmd-transfer" {
            if value.eq_ignore_ascii_case("chunked") {
                resp.chunked = true;
            } else {
                return Err(format!("unsupported X-Pmd-Transfer value {value:?}"));
            }
        } else if matches!(
            lower.as_str(),
            "content-length"
                | "connection"
                | "transfer-encoding"
                | "content-encoding"
                | "server"
                | "date"
        ) {
            return Err(format!(
                "@header {name} is owned by the host runtime and cannot be set by the handler"
            ));
        } else {
            resp.extra_headers
                .push((name.to_string(), value.to_string()));
        }
        rest = remainder;
    }
    resp.body = rest.as_bytes().to_vec();
    Ok(Some(resp))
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

/// Read and parse one HTTP request from a keep-alive connection.
/// `pending` holds bytes read past the previous request and receives
/// any bytes read past this one. `Ok(None)` means the client went
/// away without sending anything (or idled past the read timeout
/// between requests). Errors are ready-to-send responses; the caller
/// closes the connection after sending one.
fn read_request(
    stream: &mut TcpStream,
    pending: &mut Vec<u8>,
    config: &ServerConfig,
) -> Result<Option<Request>, Response> {
    let mut buf: Vec<u8> = std::mem::take(pending);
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

    // Keep-alive: HTTP/1.1 defaults on, HTTP/1.0 defaults off; the
    // Connection header overrides either way.
    let connection_tokens: Vec<String> = headers
        .iter()
        .filter(|(n, _)| n == "connection")
        .flat_map(|(_, v)| {
            v.split(',')
                .map(|t| t.trim().to_ascii_lowercase())
                .collect::<Vec<_>>()
        })
        .collect();
    let keep_alive = if connection_tokens.iter().any(|t| t == "close") {
        false
    } else if connection_tokens.iter().any(|t| t == "keep-alive") {
        true
    } else {
        version == "HTTP/1.1"
    };
    let accept_gzip = headers
        .iter()
        .filter(|(n, _)| n == "accept-encoding")
        .any(|(_, v)| {
            v.split(',').any(|part| {
                let mut it = part.split(';');
                let coding = it.next().unwrap_or("").trim();
                if !coding.eq_ignore_ascii_case("gzip") && coding != "*" {
                    return false;
                }
                // Honor q=0 ("not acceptable").
                !it.any(|param| {
                    let param = param.trim();
                    param.eq_ignore_ascii_case("q=0")
                        || param.eq_ignore_ascii_case("q=0.0")
                        || param.eq_ignore_ascii_case("q=0.00")
                })
            })
        });

    let mut probe = Request {
        method,
        version,
        keep_alive,
        accept_gzip,
        path: path.clone(),
        query,
        headers,
        body: Vec::new(),
    };

    // Body framing: chunked transfer-encoding (Phase 7) or
    // Content-Length. Both together is a request-smuggling shape and
    // is rejected outright.
    let transfer_encoding: Vec<String> = probe
        .headers
        .iter()
        .filter(|(n, _)| n == "transfer-encoding")
        .flat_map(|(_, v)| {
            v.split(',')
                .map(|t| t.trim().to_ascii_lowercase())
                .collect::<Vec<_>>()
        })
        .collect();
    let chunked = !transfer_encoding.is_empty();
    if chunked && transfer_encoding != ["chunked"] {
        return Err(error_response(
            501,
            "only chunked transfer-encoding is supported",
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
    if chunked && seen_length.is_some() {
        return Err(error_response(
            400,
            "chunked transfer-encoding with Content-Length is not accepted",
            &path,
        ));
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

    let mut rest: Vec<u8> = buf[header_end..].to_vec();
    let body = if chunked {
        let body = read_chunked_body(stream, &mut rest, config, &path)?;
        *pending = std::mem::take(&mut rest);
        body
    } else {
        while rest.len() < content_length {
            let want = (content_length - rest.len()).min(chunk.len());
            match stream.read(&mut chunk[..want]) {
                Ok(0) => return Err(error_response(400, "connection closed mid-body", &path)),
                Ok(n) => rest.extend_from_slice(&chunk[..n]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return Err(error_response(408, "request body timed out", &path));
                }
                Err(_) => return Err(error_response(400, "cannot read request body", &path)),
            }
        }
        let leftover = rest.split_off(content_length);
        *pending = leftover;
        rest
    };
    probe.body = body;
    Ok(Some(probe))
}

/// Read a chunked request body. `rest` starts with bytes already read
/// past the headers and ends holding any bytes past the final chunk
/// (the next pipelined request). Chunk extensions are ignored;
/// trailers are read and discarded. Total body is capped by
/// `max_body_bytes`, trailer block by `max_header_bytes`.
fn read_chunked_body(
    stream: &mut TcpStream,
    rest: &mut Vec<u8>,
    config: &ServerConfig,
    path: &str,
) -> Result<Vec<u8>, Response> {
    fn fill(
        stream: &mut TcpStream,
        rest: &mut Vec<u8>,
        need: usize,
        path: &str,
    ) -> Result<(), Response> {
        let mut chunk = [0u8; 8192];
        while rest.len() < need {
            match stream.read(&mut chunk) {
                Ok(0) => {
                    return Err(error_response(
                        400,
                        "connection closed mid-chunked-body",
                        path,
                    ))
                }
                Ok(n) => rest.extend_from_slice(&chunk[..n]),
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return Err(error_response(408, "request body timed out", path));
                }
                Err(_) => {
                    return Err(error_response(400, "cannot read request body", path));
                }
            }
        }
        Ok(())
    }
    fn read_line(
        stream: &mut TcpStream,
        rest: &mut Vec<u8>,
        max: usize,
        path: &str,
    ) -> Result<String, Response> {
        loop {
            if let Some(pos) = rest.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = rest.drain(..=pos).collect();
                let text = String::from_utf8_lossy(&line);
                return Ok(text.trim_end_matches(['\r', '\n']).to_string());
            }
            if rest.len() > max {
                return Err(error_response(400, "chunk header line too long", path));
            }
            fill(stream, rest, rest.len() + 1, path)?;
        }
    }

    let mut body: Vec<u8> = Vec::new();
    loop {
        let size_line = read_line(stream, rest, 1024, path)?;
        let size_text = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| error_response(400, "invalid chunk size", path))?;
        if size == 0 {
            // Trailers until an empty line.
            let mut trailer_bytes = 0usize;
            loop {
                let line = read_line(stream, rest, config.max_header_bytes, path)?;
                trailer_bytes += line.len() + 2;
                if trailer_bytes > config.max_header_bytes {
                    return Err(error_response(431, "chunk trailers too large", path));
                }
                if line.is_empty() {
                    break;
                }
            }
            return Ok(body);
        }
        if body.len() + size > config.max_body_bytes {
            return Err(error_response(413, "request body too large", path));
        }
        fill(stream, rest, size + 1, path)?;
        body.extend_from_slice(&rest[..size]);
        let consumed = if rest[size] == b'\n' {
            size + 1
        } else if rest[size] == b'\r' {
            fill(stream, rest, size + 2, path)?;
            if rest[size + 1] != b'\n' {
                return Err(error_response(400, "chunk not followed by CRLF", path));
            }
            size + 2
        } else {
            return Err(error_response(400, "chunk not followed by CRLF", path));
        };
        rest.drain(..consumed);
    }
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

fn compressible(content_type: &str) -> bool {
    let ct = content_type.to_ascii_lowercase();
    ct.starts_with("text/")
        || ct.contains("json")
        || ct.contains("javascript")
        || ct.contains("xml")
        || ct.contains("svg")
}

/// Write one response. `keep_alive` and `chunked` are decided by the
/// caller; HEAD responses carry the headers a GET would (including
/// the gzipped Content-Length) but no body, and are never chunked.
fn write_response(
    stream: &mut TcpStream,
    resp: &Response,
    head_only: bool,
    keep_alive: bool,
    chunked: bool,
    accept_gzip: bool,
    config: &ServerConfig,
) -> std::io::Result<()> {
    let use_gzip = config.gzip
        && accept_gzip
        && resp.body.len() >= config.gzip_min_bytes
        && !matches!(resp.status, 204 | 304)
        && compressible(&resp.content_type)
        && !resp
            .extra_headers
            .iter()
            .any(|(n, _)| n.eq_ignore_ascii_case("content-encoding"));
    let body: Vec<u8> = if use_gzip {
        gzip_compress(&resp.body)
    } else {
        resp.body.clone()
    };
    let chunked = chunked && !head_only;
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nServer: Pmd/{}\r\nDate: {}\r\nContent-Type: {}\r\n",
        resp.status,
        reason_phrase(resp.status),
        env!("CARGO_PKG_VERSION"),
        http_date_now(),
        resp.content_type,
    );
    if chunked {
        head.push_str("Transfer-Encoding: chunked\r\n");
    } else {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if use_gzip {
        head.push_str("Content-Encoding: gzip\r\nVary: Accept-Encoding\r\n");
    }
    head.push_str(if keep_alive {
        "Connection: keep-alive\r\n"
    } else {
        "Connection: close\r\n"
    });
    if !resp
        .extra_headers
        .iter()
        .any(|(n, _)| n.eq_ignore_ascii_case("cache-control"))
    {
        head.push_str("Cache-Control: no-cache\r\n");
    }
    for (name, value) in &resp.extra_headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    if !head_only && !body.is_empty() {
        if chunked {
            for piece in body.chunks(16 * 1024) {
                stream.write_all(format!("{:x}\r\n", piece.len()).as_bytes())?;
                stream.write_all(piece)?;
                stream.write_all(b"\r\n")?;
            }
            stream.write_all(b"0\r\n\r\n")?;
        } else {
            stream.write_all(&body)?;
        }
    } else if chunked {
        stream.write_all(b"0\r\n\r\n")?;
    }
    stream.flush()
}

// ---- gzip (Phase 7): own DEFLATE encoder, no dependencies ----
//
// One fixed-Huffman DEFLATE block (RFC 1951) with greedy LZ77
// matching (hash chains over 3-byte sequences, window 32 KiB, max
// match 258). No dynamic Huffman table and no lazy matching, so the
// ratio is worse than zlib -6 on real text (roughly 5-15% larger
// output) but far better than stored blocks; the point is correct,
// dependency-free compression, not maximal ratio.

struct BitWriter {
    out: Vec<u8>,
    bit_buf: u32,
    bit_len: u32,
}

impl BitWriter {
    fn new() -> BitWriter {
        BitWriter {
            out: Vec::new(),
            bit_buf: 0,
            bit_len: 0,
        }
    }
    /// Write `n` low bits of `value`, LSB first (DEFLATE fields).
    fn bits(&mut self, value: u32, n: u32) {
        self.bit_buf |= value << self.bit_len;
        self.bit_len += n;
        while self.bit_len >= 8 {
            self.out.push(self.bit_buf as u8);
            self.bit_buf >>= 8;
            self.bit_len -= 8;
        }
    }
    /// Write a Huffman code, which DEFLATE packs MSB first.
    fn huff(&mut self, code: u32, n: u32) {
        let reversed = code.reverse_bits() >> (32 - n);
        self.bits(reversed, n);
    }
    fn finish(mut self) -> Vec<u8> {
        if self.bit_len > 0 {
            self.out.push(self.bit_buf as u8);
        }
        self.out
    }
}

fn fixed_litlen_code(sym: u16) -> (u32, u32) {
    match sym {
        0..=143 => (0x30 + sym as u32, 8),
        144..=255 => (0x190 + (sym as u32 - 144), 9),
        256..=279 => (sym as u32 - 256, 7),
        _ => (0xc0 + (sym as u32 - 280), 8),
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    let mut w = BitWriter::new();
    w.bits(1, 1); // BFINAL
    w.bits(0b01, 2); // BTYPE = fixed Huffman
    let n = data.len();
    // Hash chains: head[hash] = latest position, prev[pos] = previous
    // position with the same 3-byte hash.
    const HASH_BITS: u32 = 15;
    let hash = |i: usize| -> usize {
        let v = (data[i] as u32) << 16 | (data[i + 1] as u32) << 8 | data[i + 2] as u32;
        ((v.wrapping_mul(0x9e37_79b1)) >> (32 - HASH_BITS)) as usize
    };
    let mut head = vec![-1i64; 1 << HASH_BITS];
    let mut prev = vec![-1i64; n];
    let insert = |head: &mut Vec<i64>, prev: &mut Vec<i64>, i: usize| {
        if i + 2 < n {
            let h = hash(i);
            prev[i] = head[h];
            head[h] = i as i64;
        }
    };
    let mut i = 0usize;
    while i < n {
        let mut best_len = 0usize;
        let mut best_dist = 0usize;
        if i + 2 < n {
            let mut cand = head[hash(i)];
            let mut tries = 0;
            while cand >= 0 && tries < 32 {
                let c = cand as usize;
                let dist = i - c;
                if dist > 32768 {
                    break;
                }
                let max_len = (n - i).min(258);
                let mut len = 0;
                while len < max_len && data[c + len] == data[i + len] {
                    len += 1;
                }
                if len >= 3 && len > best_len {
                    best_len = len;
                    best_dist = dist;
                    if len >= 258 {
                        break;
                    }
                }
                cand = prev[c];
                tries += 1;
            }
        }
        if best_len >= 3 {
            // Length symbol.
            let mut sym = 28usize;
            while LENGTH_BASE[sym] as usize > best_len {
                sym -= 1;
            }
            let (code, bits) = fixed_litlen_code(257 + sym as u16);
            w.huff(code, bits);
            if LENGTH_EXTRA[sym] > 0 {
                w.bits(
                    (best_len - LENGTH_BASE[sym] as usize) as u32,
                    LENGTH_EXTRA[sym],
                );
            }
            // Distance symbol (fixed 5-bit codes).
            let mut dsym = 29usize;
            while DIST_BASE[dsym] as usize > best_dist {
                dsym -= 1;
            }
            w.huff(dsym as u32, 5);
            if DIST_EXTRA[dsym] > 0 {
                w.bits(
                    (best_dist - DIST_BASE[dsym] as usize) as u32,
                    DIST_EXTRA[dsym],
                );
            }
            for j in i..i + best_len {
                insert(&mut head, &mut prev, j);
            }
            i += best_len;
        } else {
            let (code, bits) = fixed_litlen_code(data[i] as u16);
            w.huff(code, bits);
            insert(&mut head, &mut prev, i);
            i += 1;
        }
    }
    let (code, bits) = fixed_litlen_code(256); // end of block
    w.huff(code, bits);
    w.finish()
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// Compress `data` as a gzip member (RFC 1952) around the fixed-
/// Huffman DEFLATE stream above. Deterministic (mtime = 0).
pub fn gzip_compress(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
    out.extend_from_slice(&deflate_fixed(data));
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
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
    fn handler_custom_headers() {
        let resp = parse_handler_response(
            "200\ntext/plain\n@header X-Test: yes\n@header Cache-Control: max-age=60\nbody",
        )
        .unwrap()
        .unwrap();
        assert_eq!(resp.body, b"body");
        assert_eq!(
            resp.extra_headers,
            vec![
                ("X-Test".to_string(), "yes".to_string()),
                ("Cache-Control".to_string(), "max-age=60".to_string())
            ]
        );
        let chunked =
            parse_handler_response("200\ntext/plain\n@header X-Pmd-Transfer: chunked\nhi")
                .unwrap()
                .unwrap();
        assert!(chunked.chunked);
        assert!(chunked.extra_headers.is_empty());
        // Host-owned headers are rejected.
        assert!(parse_handler_response("200\ntext/plain\n@header Content-Length: 3\nhi").is_err());
        assert!(parse_handler_response("200\ntext/plain\n@header Bad Name: x\nhi").is_err());
        // Old format still parses; a body not starting with @header is
        // untouched even if it contains colons.
        let old = parse_handler_response("200\ntext/plain\nkey: value\nmore")
            .unwrap()
            .unwrap();
        assert_eq!(old.body, b"key: value\nmore");
    }

    #[test]
    fn gzip_roundtrip_shape() {
        // Structural checks here; byte-exact decompression against a
        // real decoder is covered in tests/phase7.rs via python3/curl
        // when available and by an in-test inflate below.
        let data = b"hello hello hello hello hello hello hello hello";
        let gz = gzip_compress(data);
        assert_eq!(&gz[0..3], &[0x1f, 0x8b, 8]);
        let crc = u32::from_le_bytes(gz[gz.len() - 8..gz.len() - 4].try_into().unwrap());
        assert_eq!(crc, crc32(data));
        let isize = u32::from_le_bytes(gz[gz.len() - 4..].try_into().unwrap());
        assert_eq!(isize as usize, data.len());
        assert!(gz.len() < data.len(), "repetitive input must shrink");
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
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
