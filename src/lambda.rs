//! AWS Lambda custom runtime (Phase 5), written from scratch against
//! the public Lambda Runtime API. No external dependencies; the HTTP
//! client is a minimal `std::net` implementation.
//!
//! A Lambda program is a `.pds` file defining:
//!
//! ```text
//! fn handle(str, str) -> str
//!   params: event JSON text, context JSON text
//!   return: response JSON text
//! ```
//!
//! The one-argument form `fn handle(str) -> str` (event only) is also
//! accepted. The context object carries `request_id`, `deadline_ms`,
//! `function_name`, `function_version`, `memory_limit_mb`, and
//! `trace_id` (when the platform provides them). The handler runs in
//! the interpreter with the program's declared call limits; package
//! imports (`use <name>`) resolve against the nearest `pmd.toml`.
//! Handler print output needs `cap stdio` and goes to stderr (Lambda
//! logs), never into the response.
//!
//! Runtime loop (the standard custom-runtime contract):
//!
//! 1. `GET  http://$AWS_LAMBDA_RUNTIME_API/2018-06-01/runtime/invocation/next`
//!    — long-poll for the next event; the request id arrives in the
//!    `Lambda-Runtime-Aws-Request-Id` header.
//! 2. `POST .../runtime/invocation/{id}/response` with the handler's
//!    JSON return value, or `POST .../runtime/invocation/{id}/error`
//!    with `{errorMessage, errorType, stackTrace}` when the handler
//!    fails or returns non-JSON.
//! 3. Startup failures are reported to `POST .../runtime/init/error`
//!    before exiting nonzero.
//!
//! Limits, stated plainly: event and response payloads are capped at
//! 6 MiB (Lambda's synchronous payload limit); the handler sees the
//! event as JSON text (no binary payloads, no streaming responses);
//! one invocation at a time per process, as Lambda requires; there is
//! no wall-clock handler timeout beyond the interpreter's step/call
//! bounds and the platform deadline. `PMD_LAMBDA_MAX_INVOCATIONS=N`
//! exits cleanly after N invocations — a local-testing aid for mock
//! Runtime APIs, not something to set in production.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::pkg::load_program_file;
use crate::{call_function, parse_json, stringify_json, verify, JsonValue, Lane, Program, Value};

/// Lambda's synchronous invocation payload limit (6 MiB).
pub const MAX_PAYLOAD_BYTES: usize = 6 * 1024 * 1024;
const API_PREFIX: &str = "/2018-06-01/runtime";

#[derive(Clone, Debug)]
pub struct LambdaConfig {
    /// `host:port` of the Runtime API (from `AWS_LAMBDA_RUNTIME_API`).
    pub runtime_api: String,
    /// Handler `.pds` file.
    pub handler_path: PathBuf,
    /// Stop after this many invocations (local testing aid).
    pub max_invocations: Option<u64>,
}

impl LambdaConfig {
    pub fn from_env(handler_path: PathBuf) -> Result<LambdaConfig, String> {
        let runtime_api = std::env::var("AWS_LAMBDA_RUNTIME_API").map_err(|_| {
            "AWS_LAMBDA_RUNTIME_API is not set (Lambda sets it for custom runtimes; \
             for local testing point it at a mock Runtime API, e.g. 127.0.0.1:9001)"
                .to_string()
        })?;
        let max_invocations = match std::env::var("PMD_LAMBDA_MAX_INVOCATIONS") {
            Ok(v) => Some(
                v.parse::<u64>()
                    .map_err(|_| format!("PMD_LAMBDA_MAX_INVOCATIONS must be a number, got {v:?}"))?,
            ),
            Err(_) => None,
        };
        Ok(LambdaConfig {
            runtime_api,
            handler_path,
            max_invocations,
        })
    }
}

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn error_payload(error_type: &str, message: &str) -> String {
    let value = obj(vec![
        ("errorMessage", JsonValue::Str(message.to_string())),
        ("errorType", JsonValue::Str(error_type.to_string())),
        ("stackTrace", JsonValue::Arr(vec![])),
    ]);
    stringify_json(&value).unwrap_or_else(|_| {
        "{\"errorMessage\":\"unknown error\",\"errorType\":\"Pmd.Error\",\"stackTrace\":[]}"
            .to_string()
    })
}

struct HttpResponse {
    status: u16,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

/// One HTTP/1.1 request to the Runtime API. `read_timeout: None` for
/// the `/next` long-poll (the platform freezes the process between
/// invocations, so a timeout would be wrong).
fn http_request(
    runtime_api: &str,
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    extra_headers: &[(&str, &str)],
    read_timeout: Option<Duration>,
) -> Result<HttpResponse, String> {
    let authority = runtime_api
        .strip_prefix("http://")
        .unwrap_or(runtime_api)
        .trim_end_matches('/');
    let mut stream = TcpStream::connect(authority)
        .map_err(|e| format!("cannot connect to Runtime API at {authority}: {e}"))?;
    stream
        .set_read_timeout(read_timeout)
        .map_err(|e| format!("Runtime API socket: {e}"))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| format!("Runtime API socket: {e}"))?;
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n"
    );
    if let Some(body) = body {
        request.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    for (name, value) in extra_headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    stream
        .write_all(request.as_bytes())
        .and_then(|_| match body {
            Some(body) => stream.write_all(body),
            None => Ok(()),
        })
        .map_err(|e| format!("cannot send Runtime API request: {e}"))?;

    // Read the header block first, then the body per its framing.
    let mut raw: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let header_end = loop {
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
        if raw.len() > 64 * 1024 {
            return Err("Runtime API response headers too large".into());
        }
        let n = stream
            .read(&mut chunk)
            .map_err(|e| format!("cannot read Runtime API response: {e}"))?;
        if n == 0 {
            return Err("Runtime API closed the connection without a response".into());
        }
        raw.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&raw[..header_end]).to_string();
    let mut lines = head.lines();
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("bad Runtime API status line: {status_line:?}"))?;
    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.insert(
                name.trim().to_ascii_lowercase(),
                value.trim().to_string(),
            );
        }
    }
    let mut body_bytes: Vec<u8> = raw[header_end..].to_vec();
    let chunked = headers
        .get("transfer-encoding")
        .map(|v| v.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);
    if chunked {
        // Read to EOF (Connection: close), then de-chunk.
        loop {
            let n = stream
                .read(&mut chunk)
                .map_err(|e| format!("cannot read Runtime API response: {e}"))?;
            if n == 0 {
                break;
            }
            body_bytes.extend_from_slice(&chunk[..n]);
            if body_bytes.len() > MAX_PAYLOAD_BYTES + 64 * 1024 {
                return Err("Runtime API response exceeds the payload limit".into());
            }
        }
        body_bytes = dechunk(&body_bytes)?;
    } else if let Some(len) = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        if len > MAX_PAYLOAD_BYTES {
            return Err(format!(
                "event payload is {len} bytes, over the 6 MiB Lambda limit"
            ));
        }
        while body_bytes.len() < len {
            let n = stream
                .read(&mut chunk)
                .map_err(|e| format!("cannot read Runtime API response: {e}"))?;
            if n == 0 {
                return Err("Runtime API response body truncated".into());
            }
            body_bytes.extend_from_slice(&chunk[..n]);
        }
        body_bytes.truncate(len);
    } else {
        loop {
            let n = stream
                .read(&mut chunk)
                .map_err(|e| format!("cannot read Runtime API response: {e}"))?;
            if n == 0 {
                break;
            }
            body_bytes.extend_from_slice(&chunk[..n]);
            if body_bytes.len() > MAX_PAYLOAD_BYTES {
                return Err("Runtime API response exceeds the payload limit".into());
            }
        }
    }
    Ok(HttpResponse {
        status,
        headers,
        body: body_bytes,
    })
}

fn dechunk(data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    loop {
        let line_end = data[pos..]
            .windows(2)
            .position(|w| w == b"\r\n")
            .map(|p| pos + p)
            .ok_or("malformed chunked Runtime API response")?;
        let size_text = String::from_utf8_lossy(&data[pos..line_end]).to_string();
        let size = usize::from_str_radix(size_text.trim().split(';').next().unwrap_or(""), 16)
            .map_err(|_| "malformed chunk size in Runtime API response")?;
        pos = line_end + 2;
        if size == 0 {
            break;
        }
        if pos + size > data.len() {
            return Err("truncated chunk in Runtime API response".into());
        }
        out.extend_from_slice(&data[pos..pos + size]);
        pos += size + 2; // chunk + CRLF
        if out.len() > MAX_PAYLOAD_BYTES {
            return Err("Runtime API response exceeds the payload limit".into());
        }
    }
    Ok(out)
}

/// Load and validate the handler program: it must define
/// `fn handle(str) -> str` or `fn handle(str, str) -> str`.
pub fn load_handler(path: &Path) -> Result<Program, String> {
    let prog = load_program_file(path)?;
    verify(&prog)?;
    let func = prog
        .functions
        .iter()
        .find(|f| prog.function_name(f) == "handle")
        .ok_or_else(|| {
            format!(
                "{} defines no fn handle; a Lambda handler is fn handle(str, str) -> str \
                 (event JSON, context JSON) or fn handle(str) -> str (event JSON)",
                path.display()
            )
        })?;
    let ok = func.ret == Lane::Str
        && (func.params == [Lane::Str] || func.params == [Lane::Str, Lane::Str]);
    if !ok {
        return Err(format!(
            "fn handle in {} must be handle(str) -> str or handle(str, str) -> str",
            path.display()
        ));
    }
    Ok(prog)
}

fn context_json(headers: &HashMap<String, String>, request_id: &str) -> String {
    let mut pairs: Vec<(String, JsonValue)> = vec![(
        "request_id".to_string(),
        JsonValue::Str(request_id.to_string()),
    )];
    if let Some(deadline) = headers.get("lambda-runtime-deadline-ms") {
        if let Ok(ms) = deadline.parse::<f64>() {
            pairs.push(("deadline_ms".to_string(), JsonValue::Num(ms)));
        }
    }
    if let Some(trace) = headers.get("lambda-runtime-trace-id") {
        pairs.push((
            "trace_id".to_string(),
            JsonValue::Str(trace.clone()),
        ));
    }
    for (env, key) in [
        ("AWS_LAMBDA_FUNCTION_NAME", "function_name"),
        ("AWS_LAMBDA_FUNCTION_VERSION", "function_version"),
        ("AWS_LAMBDA_FUNCTION_MEMORY_SIZE", "memory_limit_mb"),
    ] {
        if let Ok(value) = std::env::var(env) {
            let value = if key == "memory_limit_mb" {
                value
                    .parse::<f64>()
                    .map(JsonValue::Num)
                    .unwrap_or(JsonValue::Str(value))
            } else {
                JsonValue::Str(value)
            };
            pairs.push((key.to_string(), value));
        }
    }
    stringify_json(&JsonValue::Obj(pairs)).unwrap_or_else(|_| "{}".to_string())
}

/// Invoke the handler once. Returns the response JSON text, or an
/// error message for the invocation error endpoint.
pub fn invoke_handler(
    prog: &Program,
    event: &str,
    context: &str,
) -> Result<String, String> {
    let arity = prog
        .functions
        .iter()
        .find(|f| prog.function_name(f) == "handle")
        .map(|f| f.params.len())
        .unwrap_or(0);
    let args: Vec<Value> = if arity == 2 {
        vec![
            Value::Str(event.to_string()),
            Value::Str(context.to_string()),
        ]
    } else {
        vec![Value::Str(event.to_string())]
    };
    let (value, printed) = call_function(prog, "handle", &args)?;
    for line in printed {
        eprintln!("{line}");
    }
    let response = match value {
        Value::Str(s) => s,
        other => {
            return Err(format!(
                "handler returned {}, expected str (response JSON text)",
                other.lane()
            ))
        }
    };
    if response.len() > MAX_PAYLOAD_BYTES {
        return Err(format!(
            "handler response is {} bytes, over the 6 MiB Lambda limit",
            response.len()
        ));
    }
    parse_json(&response).map_err(|e| {
        format!("handler returned invalid JSON ({e}); return response JSON text")
    })?;
    Ok(response)
}

fn post_error(runtime_api: &str, path: &str, error_type: &str, message: &str) {
    let payload = error_payload(error_type, message);
    let _ = http_request(
        runtime_api,
        "POST",
        path,
        Some(payload.as_bytes()),
        &[("Lambda-Runtime-Function-Error-Type", error_type)],
        Some(Duration::from_secs(10)),
    );
}

/// Run the Lambda runtime loop until the platform stops the process
/// (or `max_invocations` is reached, for local testing).
pub fn run_lambda(config: &LambdaConfig) -> Result<(), String> {
    let prog = match load_handler(&config.handler_path) {
        Ok(p) => p,
        Err(e) => {
            post_error(
                &config.runtime_api,
                &format!("{API_PREFIX}/init/error"),
                "Pmd.InitError",
                &e,
            );
            return Err(e);
        }
    };
    let mut handled: u64 = 0;
    loop {
        if let Some(max) = config.max_invocations {
            if handled >= max {
                return Ok(());
            }
        }
        let next = http_request(
            &config.runtime_api,
            "GET",
            &format!("{API_PREFIX}/invocation/next"),
            None,
            &[],
            None, // long-poll: no read timeout
        )?;
        if next.status != 200 {
            return Err(format!(
                "Runtime API /invocation/next returned HTTP {}: {}",
                next.status,
                String::from_utf8_lossy(&next.body)
            ));
        }
        let request_id = next
            .headers
            .get("lambda-runtime-aws-request-id")
            .cloned()
            .ok_or("Runtime API response has no Lambda-Runtime-Aws-Request-Id header")?;
        if let Some(trace) = next.headers.get("lambda-runtime-trace-id") {
            std::env::set_var("_X_AMZN_TRACE_ID", trace);
        }
        let event = match String::from_utf8(next.body) {
            Ok(s) => s,
            Err(_) => {
                post_error(
                    &config.runtime_api,
                    &format!("{API_PREFIX}/invocation/{request_id}/error"),
                    "Pmd.HandlerError",
                    "event payload is not valid UTF-8 JSON text",
                );
                handled += 1;
                continue;
            }
        };
        let context = context_json(&next.headers, &request_id);
        match invoke_handler(&prog, &event, &context) {
            Ok(response) => {
                let posted = http_request(
                    &config.runtime_api,
                    "POST",
                    &format!("{API_PREFIX}/invocation/{request_id}/response"),
                    Some(response.as_bytes()),
                    &[],
                    Some(Duration::from_secs(10)),
                )?;
                if !(200..300).contains(&posted.status) {
                    return Err(format!(
                        "Runtime API rejected the invocation response with HTTP {}: {}",
                        posted.status,
                        String::from_utf8_lossy(&posted.body)
                    ));
                }
            }
            Err(message) => {
                eprintln!("handler error (request {request_id}): {message}");
                post_error(
                    &config.runtime_api,
                    &format!("{API_PREFIX}/invocation/{request_id}/error"),
                    "Pmd.HandlerError",
                    &message,
                );
            }
        }
        handled += 1;
    }
}

/// Default handler locations, in order: `$PMD_HANDLER`, then
/// `src/handler.pds` / `handler.pds` relative to the working directory
/// and to the executable's directory (the Lambda task root).
pub fn default_handler_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PMD_HANDLER") {
        if !p.is_empty() {
            return Some(PathBuf::from(p));
        }
    }
    let mut candidates = vec![
        PathBuf::from("src/handler.pds"),
        PathBuf::from("handler.pds"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("src/handler.pds"));
            candidates.push(dir.join("handler.pds"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}
