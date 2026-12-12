//! MCP server over stdio (Phase 5), written from scratch on the public
//! Model Context Protocol / JSON-RPC 2.0 wire format: one JSON-RPC
//! message per line on stdin/stdout, no external dependencies.
//!
//! Run it with `pmd mcp`. Supported methods:
//!
//! - `initialize` — protocol negotiation; replies with server info and
//!   the `tools` capability. Known protocol versions are echoed back;
//!   anything else gets the newest version this server speaks.
//! - `notifications/initialized` (and any other notification) — no
//!   response, per JSON-RPC.
//! - `ping` — empty result.
//! - `tools/list` — the tools below with JSON input schemas.
//! - `tools/call` — run a tool. Tool failures are reported as a result
//!   with `isError: true` (the MCP convention), while protocol
//!   failures (unknown method/tool, malformed JSON) are JSON-RPC
//!   errors with the standard codes.
//!
//! Tools (each takes `source` — `.pds` text — or `path` — a `.pds` /
//! `.pd` file on disk; exactly one of the two):
//!
//! - `check` — assemble + verify; reports frame count, capabilities,
//!   and function signatures.
//! - `run` — verify and execute; reports printed lines. The program's
//!   own capability declarations gate file/time/random access exactly
//!   as with `pmd run`.
//! - `inspect` — header summary plus function table (same text as
//!   `pmd inspect`, also structured).
//! - `fmt` — format `.pds` source (takes `source` only); reports the
//!   formatted text and whether it changed.
//!
//! Every tool result carries both human-readable `content` text and a
//! `structuredContent` object for programmatic clients.
//!
//! Security note: stdio MCP servers run with the user's privileges and
//! the `run` tool executes the program it is given, including any
//! file I/O its capability declarations allow. Only connect trusted
//! local clients, exactly as with any local MCP server.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use crate::formatter::format_source;
use crate::pkg::{assemble_source, find_project_root, load_program_file};
use crate::{cap, inspect, parse_json, run, stringify_json, verify, JsonValue, Program};

/// Newest MCP protocol version this server speaks.
pub const PROTOCOL_VERSION: &str = "2025-06-18";
const KNOWN_PROTOCOL_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18"];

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

fn result_response(id: JsonValue, result: JsonValue) -> JsonValue {
    obj(vec![
        ("jsonrpc", text("2.0")),
        ("id", id),
        ("result", result),
    ])
}

fn error_response(id: JsonValue, code: i64, message: &str) -> JsonValue {
    obj(vec![
        ("jsonrpc", text("2.0")),
        ("id", id),
        (
            "error",
            obj(vec![
                ("code", JsonValue::Num(code as f64)),
                ("message", text(message)),
            ]),
        ),
    ])
}

fn tool_result(structured: JsonValue, human: String, is_error: bool) -> JsonValue {
    obj(vec![
        (
            "content",
            JsonValue::Arr(vec![obj(vec![
                ("type", text("text")),
                ("text", text(human)),
            ])]),
        ),
        ("structuredContent", structured),
        ("isError", JsonValue::Bool(is_error)),
    ])
}

fn tool_error(message: String) -> JsonValue {
    tool_result(
        obj(vec![("ok", JsonValue::Bool(false)), ("error", text(message.clone()))]),
        message,
        true,
    )
}

fn source_or_path_schema() -> JsonValue {
    obj(vec![
        ("type", text("object")),
        (
            "properties",
            obj(vec![
                (
                    "source",
                    obj(vec![
                        ("type", text("string")),
                        (
                            "description",
                            text("Pmd symbolic source (.pds text). Mutually exclusive with path."),
                        ),
                    ]),
                ),
                (
                    "path",
                    obj(vec![
                        ("type", text("string")),
                        (
                            "description",
                            text("Path to a .pds source file or .pd binary. Package imports (use <name>) resolve against the nearest pmd.toml."),
                        ),
                    ]),
                ),
            ]),
        ),
        ("additionalProperties", JsonValue::Bool(false)),
    ])
}

fn tools_list() -> JsonValue {
    let tool = |name: &str, description: &str, schema: JsonValue| {
        obj(vec![
            ("name", text(name)),
            ("description", text(description)),
            ("inputSchema", schema),
        ])
    };
    obj(vec![(
        "tools",
        JsonValue::Arr(vec![
            tool(
                "check",
                "Assemble and statically verify a Pmd program (SSA order, type lanes, function signatures, capability grants). Returns frame count, capabilities, and function signatures, or the verification error.",
                source_or_path_schema(),
            ),
            tool(
                "run",
                "Verify and execute a Pmd program in the interpreter. Returns the lines it prints. Capabilities declared in the source (stdio, fs_read, fs_write, clock, random) gate its effects, as with `pmd run`.",
                source_or_path_schema(),
            ),
            tool(
                "inspect",
                "Inspect a Pmd program: format version, frame/constant/string/arena counts, call limits, capabilities, and the function table.",
                source_or_path_schema(),
            ),
            tool(
                "fmt",
                "Format .pds source text with the canonical Pmd formatter (idempotent; preserves comments and string literals). Returns the formatted source.",
                obj(vec![
                    ("type", text("object")),
                    (
                        "properties",
                        obj(vec![(
                            "source",
                            obj(vec![
                                ("type", text("string")),
                                ("description", text("Pmd symbolic source (.pds text) to format.")),
                            ]),
                        )]),
                    ),
                    (
                        "required",
                        JsonValue::Arr(vec![text("source")]),
                    ),
                    ("additionalProperties", JsonValue::Bool(false)),
                ]),
            ),
        ]),
    )])
}

/// Load the program a tool call refers to: inline `source` or a file
/// `path`, exactly one of them.
fn load_from_arguments(args: &JsonValue) -> Result<Program, String> {
    let source = args.get("source");
    let path = args.get("path");
    match (source, path) {
        (Some(JsonValue::Str(src)), None) => {
            // Inline source has no file location; package imports
            // resolve against the server's working directory project.
            let root = find_project_root(Path::new("."));
            assemble_source(src, root.as_deref())
        }
        (None, Some(JsonValue::Str(p))) => load_program_file(&PathBuf::from(p)),
        (Some(_), Some(_)) => Err("pass exactly one of `source` and `path`, not both".into()),
        (Some(_), None) => Err("`source` must be a string".into()),
        (None, Some(_)) => Err("`path` must be a string".into()),
        (None, None) => Err("pass one of `source` (.pds text) or `path` (.pds/.pd file)".into()),
    }
}

fn function_summaries(prog: &Program) -> JsonValue {
    JsonValue::Arr(
        prog.functions
            .iter()
            .map(|f| {
                obj(vec![
                    ("name", text(prog.function_name(f))),
                    (
                        "params",
                        JsonValue::Arr(
                            f.params.iter().map(|l| text(l.name())).collect(),
                        ),
                    ),
                    ("returns", text(f.ret.name())),
                ])
            })
            .collect(),
    )
}

fn call_tool(name: &str, args: &JsonValue) -> Result<JsonValue, (i64, String)> {
    // Accept the pmd_ prefix as an alias; tools/list advertises the
    // short names.
    let name = name.strip_prefix("pmd_").unwrap_or(name);
    match name {
        "check" | "run" | "inspect" => {
            let prog = match load_from_arguments(args) {
                Ok(p) => p,
                Err(e) => return Ok(tool_error(e)),
            };
            match name {
                "check" => match verify(&prog) {
                    Ok(lanes) => {
                        let caps: Vec<JsonValue> =
                            cap::names(prog.caps).into_iter().map(text).collect();
                        let human = format!(
                            "OK: {} frames verified, capabilities [{}]",
                            lanes.len(),
                            cap::names(prog.caps).join(",")
                        );
                        Ok(tool_result(
                            obj(vec![
                                ("ok", JsonValue::Bool(true)),
                                ("frames", JsonValue::Num(lanes.len() as f64)),
                                ("capabilities", JsonValue::Arr(caps)),
                                ("functions", function_summaries(&prog)),
                            ]),
                            human,
                            false,
                        ))
                    }
                    Err(e) => Ok(tool_error(e)),
                },
                "run" => match run(&prog) {
                    Ok(out) => {
                        let human = out.lines.join("\n");
                        Ok(tool_result(
                            obj(vec![
                                ("ok", JsonValue::Bool(true)),
                                (
                                    "lines",
                                    JsonValue::Arr(
                                        out.lines.iter().cloned().map(text).collect(),
                                    ),
                                ),
                            ]),
                            human,
                            false,
                        ))
                    }
                    Err(e) => Ok(tool_error(e)),
                },
                _ => {
                    let human = inspect(&prog);
                    Ok(tool_result(
                        obj(vec![
                            ("ok", JsonValue::Bool(true)),
                            ("frames", JsonValue::Num(prog.frames.len() as f64)),
                            ("constants", JsonValue::Num(prog.consts.len() as f64)),
                            ("strings", JsonValue::Num(prog.strings.len() as f64)),
                            ("arenas", JsonValue::Num(prog.arenas.len() as f64)),
                            (
                                "capabilities",
                                JsonValue::Arr(
                                    cap::names(prog.caps).into_iter().map(text).collect(),
                                ),
                            ),
                            ("maxCallDepth", JsonValue::Num(prog.max_call_depth as f64)),
                            ("callBudget", JsonValue::Num(prog.call_budget as f64)),
                            ("functions", function_summaries(&prog)),
                        ]),
                        human,
                        false,
                    ))
                }
            }
        }
        "fmt" => {
            let source = match args.get("source") {
                Some(JsonValue::Str(s)) => s.clone(),
                _ => return Ok(tool_error("fmt requires a `source` string".into())),
            };
            match format_source(&source) {
                Ok(formatted) => {
                    let changed = formatted != source;
                    Ok(tool_result(
                        obj(vec![
                            ("ok", JsonValue::Bool(true)),
                            ("changed", JsonValue::Bool(changed)),
                            ("formatted", text(formatted.clone())),
                        ]),
                        formatted,
                        false,
                    ))
                }
                Err(e) => Ok(tool_error(e)),
            }
        }
        other => Err((
            -32602,
            format!("unknown tool {other:?} (available: check, run, inspect, fmt)"),
        )),
    }
}

fn initialize_result(params: &JsonValue) -> JsonValue {
    let requested = params
        .get("protocolVersion")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let version = if KNOWN_PROTOCOL_VERSIONS.contains(&requested) {
        requested
    } else {
        PROTOCOL_VERSION
    };
    obj(vec![
        ("protocolVersion", text(version)),
        (
            "capabilities",
            obj(vec![(
                "tools",
                obj(vec![("listChanged", JsonValue::Bool(false))]),
            )]),
        ),
        (
            "serverInfo",
            obj(vec![
                ("name", text("pmd")),
                ("version", text(crate::VERSION)),
            ]),
        ),
        (
            "instructions",
            text(
                "Pmd is a fixed-frame binary language for AI agents. Use `check` to verify \
                 .pds source, `run` to execute it, `inspect` for program structure, and \
                 `fmt` to format source.",
            ),
        ),
    ])
}

/// Handle one JSON-RPC message. Returns the response line to write, or
/// `None` for notifications. Batch arrays are handled element-wise.
pub fn handle_message(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let parsed = match parse_json(line) {
        Ok(v) => v,
        Err(e) => {
            return Some(
                stringify_json(&error_response(
                    JsonValue::Null,
                    -32700,
                    &format!("parse error: {e}"),
                ))
                .unwrap_or_else(|_| {
                    "{\"jsonrpc\":\"2.0\",\"id\":null,\"error\":{\"code\":-32700,\"message\":\"parse error\"}}".to_string()
                }),
            )
        }
    };
    if let JsonValue::Arr(items) = &parsed {
        let responses: Vec<JsonValue> = items
            .iter()
            .filter_map(|item| handle_one(item))
            .collect();
        if responses.is_empty() {
            return None;
        }
        return stringify_json(&JsonValue::Arr(responses)).ok();
    }
    handle_one(&parsed).and_then(|v| stringify_json(&v).ok())
}

fn handle_one(msg: &JsonValue) -> Option<JsonValue> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|v| v.as_str());
    let (method, id) = match (method, id) {
        (Some(m), Some(id)) => (m.to_string(), id),
        // No id: a notification. Notifications never get a response,
        // including notifications/initialized and notifications/cancelled.
        (Some(_), None) => return None,
        (None, Some(id)) => {
            return Some(error_response(id, -32600, "invalid request: missing method"))
        }
        (None, None) => {
            return Some(error_response(
                JsonValue::Null,
                -32600,
                "invalid request: missing method and id",
            ))
        }
    };
    let params = msg.get("params").cloned().unwrap_or(JsonValue::Null);
    let result = match method.as_str() {
        "initialize" => Ok(initialize_result(&params)),
        "ping" => Ok(obj(vec![])),
        "tools/list" => Ok(tools_list()),
        "tools/call" => {
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| obj(vec![]));
            if name.is_empty() {
                Err((-32602, "tools/call requires a tool `name`".to_string()))
            } else {
                call_tool(name, &args)
            }
        }
        other => Err((-32601, format!("method not found: {other}"))),
    };
    Some(match result {
        Ok(value) => result_response(id, value),
        Err((code, message)) => error_response(id, code, &message),
    })
}

/// Serve MCP over stdio until EOF: one JSON-RPC message per line.
pub fn serve_stdio<R: BufRead, W: Write>(reader: R, mut writer: W) -> Result<(), String> {
    for line in reader.lines() {
        let line = line.map_err(|e| format!("mcp: cannot read stdin: {e}"))?;
        if let Some(response) = handle_message(&line) {
            writer
                .write_all(response.as_bytes())
                .and_then(|_| writer.write_all(b"\n"))
                .and_then(|_| writer.flush())
                .map_err(|e| format!("mcp: cannot write stdout: {e}"))?;
        }
    }
    Ok(())
}
