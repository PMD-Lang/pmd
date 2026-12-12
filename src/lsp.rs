//! Minimal LSP server over stdio (Phase 5), written from scratch on
//! the public Language Server Protocol wire format
//! (`Content-Length`-framed JSON-RPC 2.0).
//!
//! Run it with `pmd lsp`. What is implemented, and only this:
//!
//! - `initialize` / `initialized` — capabilities: full document sync,
//!   document formatting.
//! - `textDocument/didOpen` / `didChange` (full sync) / `didClose` —
//!   documents are tracked and checked on every change; assemble /
//!   verify failures are published as `textDocument/publishDiagnostics`
//!   (the line is taken from the assembler's `line N:` prefix when
//!   present, else line 0).
//! - `textDocument/formatting` — one full-document edit with the
//!   canonical formatter output (empty when already formatted or when
//!   the document does not format, e.g. unbalanced braces).
//! - `shutdown` / `exit` — the standard lifecycle; `exit` before
//!   `shutdown` exits nonzero, per the protocol.
//!
//! Not implemented (roadmap): completion, hover, go-to-definition,
//! rename, incremental sync, workspace symbols. Unknown requests get
//! a JSON-RPC method-not-found error rather than silence.

use std::collections::HashMap;
use std::io::{BufRead, Write};

use crate::formatter::format_source;
use crate::{assemble, parse_json, stringify_json, JsonValue};

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(
        pairs
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn text(s: impl Into<String>) -> JsonValue {
    JsonValue::Str(s.into())
}

fn num(n: usize) -> JsonValue {
    JsonValue::Num(n as f64)
}

/// Diagnostics for one document: empty when it assembles and verifies.
pub fn diagnostics_for(source: &str) -> Vec<JsonValue> {
    match assemble(source) {
        Ok(_) => Vec::new(),
        Err(message) => {
            // Assembler errors look like "line 12: ..." when a line is
            // known; verifier errors name a frame instead.
            let line = message
                .strip_prefix("line ")
                .and_then(|rest| rest.split(':').next())
                .and_then(|n| n.trim().parse::<usize>().ok())
                .map(|n| n.saturating_sub(1))
                .unwrap_or(0);
            let line_len = source
                .lines()
                .nth(line)
                .map(|l| l.chars().count())
                .unwrap_or(0);
            vec![obj(vec![
                (
                    "range",
                    obj(vec![
                        (
                            "start",
                            obj(vec![("line", num(line)), ("character", num(0))]),
                        ),
                        (
                            "end",
                            obj(vec![
                                ("line", num(line)),
                                ("character", num(line_len)),
                            ]),
                        ),
                    ]),
                ),
                ("severity", num(1)), // Error
                ("source", text("pmd")),
                ("message", text(message)),
            ])]
        }
    }
}

fn publish_diagnostics(uri: &str, source: &str) -> JsonValue {
    obj(vec![
        ("jsonrpc", text("2.0")),
        ("method", text("textDocument/publishDiagnostics")),
        (
            "params",
            obj(vec![
                ("uri", text(uri)),
                (
                    "diagnostics",
                    JsonValue::Arr(diagnostics_for(source)),
                ),
            ]),
        ),
    ])
}

pub struct LspServer {
    documents: HashMap<String, String>,
    shutdown_requested: bool,
    pub exit_code: i32,
}

impl Default for LspServer {
    fn default() -> LspServer {
        LspServer::new()
    }
}

impl LspServer {
    pub fn new() -> LspServer {
        LspServer {
            documents: HashMap::new(),
            shutdown_requested: false,
            exit_code: 0,
        }
    }

    /// Handle one message; returns the messages to send back and
    /// whether the server should exit.
    pub fn handle(&mut self, msg: &JsonValue) -> (Vec<JsonValue>, bool) {
        let method = msg.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or(JsonValue::Null);
        let mut out: Vec<JsonValue> = Vec::new();

        let respond = |out: &mut Vec<JsonValue>, id: &JsonValue, result: JsonValue| {
            out.push(obj(vec![
                ("jsonrpc", text("2.0")),
                ("id", id.clone()),
                ("result", result),
            ]));
        };

        match method {
            "initialize" => {
                if let Some(id) = &id {
                    respond(
                        &mut out,
                        id,
                        obj(vec![
                            (
                                "capabilities",
                                obj(vec![
                                    // 1 = Full sync.
                                    ("textDocumentSync", num(1)),
                                    (
                                        "documentFormattingProvider",
                                        JsonValue::Bool(true),
                                    ),
                                ]),
                            ),
                            (
                                "serverInfo",
                                obj(vec![
                                    ("name", text("pmd-lsp")),
                                    ("version", text(crate::VERSION)),
                                ]),
                            ),
                        ]),
                    );
                }
            }
            "initialized" => {}
            "shutdown" => {
                self.shutdown_requested = true;
                if let Some(id) = &id {
                    respond(&mut out, id, JsonValue::Null);
                }
            }
            "exit" => {
                self.exit_code = if self.shutdown_requested { 0 } else { 1 };
                return (out, true);
            }
            "textDocument/didOpen" => {
                if let Some(doc) = params.get("textDocument") {
                    if let (Some(uri), Some(source)) =
                        (doc.get("uri").and_then(|v| v.as_str()), doc.get("text").and_then(|v| v.as_str()))
                    {
                        self.documents
                            .insert(uri.to_string(), source.to_string());
                        out.push(publish_diagnostics(uri, source));
                    }
                }
            }
            "textDocument/didChange" => {
                let uri = params
                    .get("textDocument")
                    .and_then(|d| d.get("uri"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                // Full sync: the last change carries the whole text.
                let source = params
                    .get("contentChanges")
                    .and_then(|c| match c {
                        JsonValue::Arr(items) => items.last(),
                        _ => None,
                    })
                    .and_then(|change| change.get("text"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                if let (Some(uri), Some(source)) = (uri, source) {
                    self.documents.insert(uri.clone(), source.clone());
                    out.push(publish_diagnostics(&uri, &source));
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params
                    .get("textDocument")
                    .and_then(|d| d.get("uri"))
                    .and_then(|v| v.as_str())
                {
                    self.documents.remove(uri);
                    out.push(obj(vec![
                        ("jsonrpc", text("2.0")),
                        ("method", text("textDocument/publishDiagnostics")),
                        (
                            "params",
                            obj(vec![
                                ("uri", text(uri)),
                                ("diagnostics", JsonValue::Arr(vec![])),
                            ]),
                        ),
                    ]));
                }
            }
            "textDocument/formatting" => {
                if let Some(id) = &id {
                    let uri = params
                        .get("textDocument")
                        .and_then(|d| d.get("uri"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let edits = match self.documents.get(uri) {
                        Some(source) => match format_source(source) {
                            Ok(formatted) if formatted != *source => {
                                let lines: Vec<&str> = source.lines().collect();
                                let last_line = lines.len().saturating_sub(1);
                                let last_char = lines
                                    .last()
                                    .map(|l| l.chars().count())
                                    .unwrap_or(0);
                                // A trailing newline means the document
                                // ends at the start of a new line.
                                let (end_line, end_char) = if source.ends_with('\n') {
                                    (lines.len(), 0)
                                } else {
                                    (last_line, last_char)
                                };
                                vec![obj(vec![
                                    (
                                        "range",
                                        obj(vec![
                                            (
                                                "start",
                                                obj(vec![
                                                    ("line", num(0)),
                                                    ("character", num(0)),
                                                ]),
                                            ),
                                            (
                                                "end",
                                                obj(vec![
                                                    ("line", num(end_line)),
                                                    ("character", num(end_char)),
                                                ]),
                                            ),
                                        ]),
                                    ),
                                    ("newText", text(formatted)),
                                ])]
                            }
                            _ => Vec::new(),
                        },
                        None => Vec::new(),
                    };
                    respond(&mut out, id, JsonValue::Arr(edits));
                }
            }
            _ => {
                if let Some(id) = &id {
                    out.push(obj(vec![
                        ("jsonrpc", text("2.0")),
                        ("id", id.clone()),
                        (
                            "error",
                            obj(vec![
                                ("code", JsonValue::Num(-32601.0)),
                                (
                                    "message",
                                    text(format!("method not found: {method}")),
                                ),
                            ]),
                        ),
                    ]));
                }
            }
        }
        (out, false)
    }
}

/// Read one `Content-Length`-framed message. `Ok(None)` on clean EOF.
fn read_message<R: BufRead>(reader: &mut R) -> Result<Option<JsonValue>, String> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("lsp: cannot read stdin: {e}"))?;
        if n == 0 {
            return Ok(None);
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse::<usize>().ok();
            }
        }
    }
    let len = content_length.ok_or("lsp: message without Content-Length")?;
    if len > 16 * 1024 * 1024 {
        return Err("lsp: message exceeds the 16 MiB limit".into());
    }
    let mut buf = vec![0u8; len];
    reader
        .read_exact(&mut buf)
        .map_err(|e| format!("lsp: cannot read message body: {e}"))?;
    let text =
        String::from_utf8(buf).map_err(|_| "lsp: message is not valid UTF-8".to_string())?;
    Ok(Some(parse_json(&text).map_err(|e| {
        format!("lsp: message is not valid JSON: {e}")
    })?))
}

fn write_message<W: Write>(writer: &mut W, msg: &JsonValue) -> Result<(), String> {
    let body = stringify_json(msg)?;
    writer
        .write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
        .and_then(|_| writer.write_all(body.as_bytes()))
        .and_then(|_| writer.flush())
        .map_err(|e| format!("lsp: cannot write stdout: {e}"))
}

/// Serve LSP over stdio until `exit` or EOF. Returns the exit code.
pub fn serve_stdio<R: BufRead, W: Write>(mut reader: R, mut writer: W) -> Result<i32, String> {
    let mut server = LspServer::new();
    while let Some(msg) = read_message(&mut reader)? {
        let (out, should_exit) = server.handle(&msg);
        for response in &out {
            write_message(&mut writer, response)?;
        }
        if should_exit {
            return Ok(server.exit_code);
        }
    }
    Ok(server.exit_code)
}
