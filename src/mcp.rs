//! MCP server over stdio (Phase 5 tools; Phase 8 resources/prompts),
//! written from scratch on the public Model Context Protocol /
//! JSON-RPC 2.0 wire format: one JSON-RPC message per line on
//! stdin/stdout, no external dependencies.
//!
//! Run it with `pmd mcp`. Supported methods:
//!
//! - `initialize` — protocol negotiation; replies with server info
//!   and the `tools` / `resources` / `prompts` capabilities. Known
//!   protocol versions are echoed back; anything else gets the
//!   newest version this server speaks.
//! - `notifications/initialized` (and any other notification) — no
//!   response, per JSON-RPC.
//! - `ping` — empty result.
//! - `tools/list` / `tools/call` — the tools below.
//! - `resources/list` / `resources/read` /
//!   `resources/templates/list` — the language spec, README, opcode
//!   table, and bundled examples as `pmd://` resources, so a client
//!   can ground itself before writing `.pds` source.
//! - `prompts/list` / `prompts/get` — `write-program`,
//!   `review-program`, `explain-program`, and `fix-program`
//!   prompt templates.
//!
//! Tool failures are results with `isError: true` (the MCP
//! convention), with one deliberate split (1.0.26): execution
//! tools (`run`, `record`, `telemetry`) set `isError: true` on a
//! runtime error but keep the lines printed before it, while
//! analysis tools (`repair`, `audit`, `diff`, `budget`,
//! `replay`, `verify_cert`) return their report with `ok: false`
//! and `isError: false` — the report is the result, not a tool
//! failure.
//! convention); protocol failures (unknown method/tool/prompt,
//! malformed JSON) are JSON-RPC errors with the standard codes, and
//! an unknown resource URI is `-32002` (resource not found).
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
//! - `decompile` — re-assemblable `.pds` listing of a program (the way
//!   back from `.pd` binary to readable source).
//! - `new` — scaffold a project (`hello` / `web` / `lambda` template).
//!   Without `path` nothing is written and the files are returned;
//!   with `path` they are written there.
//! - `benchmark` — run the program repeatedly, timing the interpreter
//!   and (by default) a native AOT build for the host architecture.
//! - `explain` — explain a program's structure, or explain an `error`
//!   string (code, position, fix hint). A program that fails to
//!   assemble/verify gets its failure explained instead.
//! - `repair` — repair loop for a broken program: per-round
//!   diagnostic plus machine-readable, type-aware verified patches;
//!   safe fixes (unambiguous verified opcode/value typo) are applied
//!   and re-checked until the program verifies. Capabilities are
//!   never added by default: `allowCapabilityEscalation` /
//!   `allow` approve, `deny` always wins, decisions are in
//!   `auditTrail`. Returns the repaired source; never executes.
//! - `audit` — capability audit: declared vs used, every effect
//!   site (file/clock/random/FFI/stdio), and a policy verdict
//!   against `allow` / `deny` lists, for CI gating.
//! - `diff` — semantic diff of two programs (`sourceA`/`pathA` vs
//!   `sourceB`/`pathB`): canonical fingerprints, opcode/capability/
//!   signature/frame changes, behavior-risk flags.
//! - `budget` — static budget estimate: executed frames with
//!   constant loops folded, call depth/calls, arena memory, and a
//!   verdict against `max*` budgets.
//! - `certify` — issue a proof certificate: fingerprint, .pd
//!   SHA-256, capabilities declared/used, effect sites, limits,
//!   verifier version, digest-sealed JSON.
//! - `verify_cert` — independently check a certificate against a
//!   program: re-verify and recompute every field; the issuer is
//!   never trusted.
//! - `record` — run recording every capability effect
//!   (clock/random/file/FFI/print) into a hash-chained replay
//!   recording. Executes the program, like `run`.
//! - `replay` — deterministic replay: recorded effect outputs are
//!   fed back (no clock/RNG/file/FFI access); divergence is
//!   reported by effect index.
//! - `difftest` — differential testing engine: seeded
//!   generated programs compared interpreter (and native AOT for a
//!   subset) against an independent oracle; mismatches carry the
//!   reproducing source. Takes no program; generated programs use
//!   only the `stdio` capability.
//! - `ownership` — static versioned-ownership evidence:
//!   owned buffers and snapshot/mutation sites with the live-token
//!   verdict. Analysis only; never executes the program.
//! - `columnar` — columnar execution evidence: convert
//!   JSON/SQLite rows (`json`) or a program's arena buffers
//!   (`source`/`path`, columns `a0`, `a1`, ...) to typed columns and
//!   run a filter+aggregate query in batches with zone-map block
//!   skipping. Executes the query, never the program.
//! - `formal` — formal soundness verification: prove a
//!   program in the 21-opcode i64/bool core fragment and check the
//!   proof with the independent checker, or check a supplied
//!   `proof`; reports the never-stuck guarantee, step bound, and
//!   scope. Outside the fragment is a structured result, not an
//!   error. Never executes the interpreter (`eval: true` runs the
//!   reference semantics, capturing printed lines).
//! - `telemetry` — run with opt-in per-instruction telemetry:
//!   exact execution counts per opcode/frame. Counts
//!   only; no operand values are recorded.
//!
//! Every tool in `tools/list` carries MCP `annotations`
//! (`readOnlyHint` / `destructiveHint` / `idempotentHint` /
//! `openWorldHint`) so clients can gate approvals: analysis tools
//! are read-only, execution tools (`run` / `benchmark` / `record` /
//! `telemetry`) are destructive + open-world, `new` / `autotune`
//! write files/cache. Hints only — capabilities remain the gate.
//!
//! Every tool result carries both human-readable `content` text and a
//! `structuredContent` object for programmatic clients. Tool failures
//! carry `ok: false`, the `error` message, a stable diagnostic `code`
//! (e.g. `PMD_CAPABILITY`), `frame` and/or `line` position when known,
//! and a fix `hint` when one can be derived — see
//! `crate::diagnose_error`.
//!
//! Security note: stdio MCP servers run with the user's privileges and
//! the `run` / `benchmark` / `record` / `telemetry` tools execute the program they
//! are given (benchmark repeatedly, so side effects repeat; replay
//! executes with recorded effects and touches nothing), including any file
//! I/O its capability declarations allow. The `new` tool writes files
//! only when an explicit `path` is given. Only connect trusted local
//! clients, exactly as with any local MCP server. Resources are
//! bundled documents/examples only; `resources/read` never reads
//! arbitrary files from disk.

use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::formatter::format_source;
use crate::pkg::{assemble_source, find_project_root, load_program_file};
use crate::scaffold::{scaffold_files, Template};
use crate::{
    cap, compile_aot, decompile, diagnose_error, inspect, parse_json, run, stringify_json, verify,
    AotTarget, Diagnostic, JsonValue, Op, Program,
};

/// Newest MCP protocol version this server speaks.
pub const PROTOCOL_VERSION: &str = "2025-06-18";
const KNOWN_PROTOCOL_VERSIONS: &[&str] = &["2024-11-05", "2025-03-26", "2025-06-18"];

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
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

/// The diagnostic as a JSON object: stable `code`, position
/// (`frame` and/or `line`) when known, and fix `hint` when derivable.
fn diagnostic_json(diag: &Diagnostic) -> JsonValue {
    let mut fields = vec![
        ("code", text(diag.code)),
        ("message", text(diag.message.clone())),
    ];
    if let Some(frame) = diag.frame {
        fields.push(("frame", JsonValue::Num(frame as f64)));
    }
    if let Some(line) = diag.line {
        fields.push(("line", JsonValue::Num(line as f64)));
    }
    if let Some(hint) = &diag.hint {
        fields.push(("hint", text(hint.clone())));
    }
    obj(fields)
}

fn tool_error(message: String) -> JsonValue {
    let diag = diagnose_error(&message);
    let mut fields = vec![
        ("ok", JsonValue::Bool(false)),
        ("error", text(message.clone())),
        ("code", text(diag.code)),
    ];
    if let Some(frame) = diag.frame {
        fields.push(("frame", JsonValue::Num(frame as f64)));
    }
    if let Some(line) = diag.line {
        fields.push(("line", JsonValue::Num(line as f64)));
    }
    if let Some(hint) = &diag.hint {
        fields.push(("hint", text(hint.clone())));
    }
    fields.push(("diagnostic", diagnostic_json(&diag)));
    // Human text: the message, plus the hint on its own line when the
    // message does not already carry it (assembler/verifier errors do).
    let human = match &diag.hint {
        Some(hint) if !message.contains("; hint:") => format!("{message}\nhint: {hint}"),
        _ => message,
    };
    tool_result(obj(fields), human, true)
}

fn prop(kind: &str, description: &str) -> JsonValue {
    obj(vec![
        ("type", text(kind)),
        ("description", text(description)),
    ])
}

/// Schema for tools taking a program (`source` xor `path`) plus any
/// tool-specific extra properties.
fn program_schema(extra: Vec<(&str, JsonValue)>) -> JsonValue {
    let mut properties = vec![
        (
            "source",
            prop(
                "string",
                "Pmd symbolic source (.pds text). Mutually exclusive with path.",
            ),
        ),
        (
            "path",
            prop(
                "string",
                "Path to a .pds source file or .pd binary. Package imports (use <name>) resolve against the nearest pmd.toml.",
            ),
        ),
    ];
    properties.extend(extra);
    obj(vec![
        ("type", text("object")),
        ("properties", obj(properties)),
        ("additionalProperties", JsonValue::Bool(false)),
    ])
}

fn source_or_path_schema() -> JsonValue {
    program_schema(vec![])
}

/// MCP tool annotations (1.0.28): tell clients which tools only
/// read/analyse, which execute the program they are given (and can
/// therefore mutate the outside world through its declared
/// capabilities), and which are safe to retry. Clients use these
/// hints for approval UX; they are hints, not a security boundary —
/// the capability declarations in the program remain the gate.
///
/// - Analysis tools (`check`, `inspect`, `fmt`, `decompile`,
///   `explain`, `repair`, `audit`, `diff`, `budget`, `certify`,
///   `verify_cert`, `ownership`, `formal`, `columnar`) never execute
///   the program and never write files: read-only + idempotent.
/// - `replay` re-executes with recorded effects only (no clock/RNG,
///   no file access, no FFI): read-only + idempotent.
/// - `difftest` executes only generated stdio-only programs (plus a
///   native build of a subset in a temp file): not read-only in the
///   strict sense, but not destructive and not open-world.
/// - `run`, `benchmark`, `record`, `telemetry` execute the given
///   program with its declared capabilities: not read-only,
///   potentially destructive, open-world, not idempotent.
/// - `new` writes files when `path` is given; `autotune` writes its
///   per-CPU cache. Neither is read-only or idempotent.
fn tool_annotations(name: &str) -> JsonValue {
    let (read_only, destructive, idempotent, open_world) = match name {
        "check" | "inspect" | "fmt" | "decompile" | "explain" | "repair" | "audit" | "diff"
        | "budget" | "certify" | "verify_cert" | "ownership" | "formal" | "columnar" | "replay" => {
            (true, false, true, false)
        }
        "difftest" => (false, false, true, false),
        "run" | "benchmark" | "record" | "telemetry" => (false, true, false, true),
        // "new" (writes scaffold files) and "autotune" (writes cache)
        _ => (false, false, false, false),
    };
    obj(vec![
        ("readOnlyHint", JsonValue::Bool(read_only)),
        ("destructiveHint", JsonValue::Bool(destructive)),
        ("idempotentHint", JsonValue::Bool(idempotent)),
        ("openWorldHint", JsonValue::Bool(open_world)),
    ])
}

fn tools_list() -> JsonValue {
    let tool = |name: &str, description: &str, schema: JsonValue| {
        obj(vec![
            ("name", text(name)),
            ("description", text(description)),
            ("inputSchema", schema),
            ("annotations", tool_annotations(name)),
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
                "Verify and execute a Pmd program in the interpreter. Returns the lines it prints; on a runtime error the lines printed before the error are kept (structuredContent lines + error + diagnostic, isError true), matching CLI streamed stdout and the telemetry/record tools. Capabilities declared in the source gate its effects, as with `pmd run`.",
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
            tool(
                "decompile",
                "Decompile a Pmd program to a re-assemblable .pds listing (the way back from .pd binary to readable source). Returns the listing text, frame count, capabilities, and function signatures.",
                source_or_path_schema(),
            ),
            tool(
                "new",
                "Scaffold a new Pmd project from a template (hello, web, or lambda — same files as `pmd new [--web|--lambda]`). Without `path`, nothing is written and the files (relative path + content) are returned; with `path`, they are written there, refusing a non-empty directory unless overwrite is true.",
                obj(vec![
                    ("type", text("object")),
                    (
                        "properties",
                        obj(vec![
                            (
                                "template",
                                obj(vec![
                                    ("type", text("string")),
                                    (
                                        "enum",
                                        JsonValue::Arr(vec![
                                            text("hello"),
                                            text("web"),
                                            text("lambda"),
                                        ]),
                                    ),
                                    (
                                        "description",
                                        text("Project template. Default: hello."),
                                    ),
                                ]),
                            ),
                            (
                                "name",
                                prop(
                                    "string",
                                    "Project name used in pmd.toml, page titles, and READMEs. Default: the basename of path, or a template default.",
                                ),
                            ),
                            (
                                "path",
                                prop(
                                    "string",
                                    "Directory to write the project into. Omit to only return the files without writing anything.",
                                ),
                            ),
                            (
                                "overwrite",
                                prop(
                                    "boolean",
                                    "Allow writing into a non-empty existing directory (existing files with the same relative paths are replaced). Default: false.",
                                ),
                            ),
                        ]),
                    ),
                    ("additionalProperties", JsonValue::Bool(false)),
                ]),
            ),
            tool(
                "benchmark",
                "Benchmark a Pmd program: run it repeatedly (iterations, default 5, max 50) timing the interpreter, and unless native is false also compile it natively for the host architecture and time the native binary (process startup included). Returns min/median/mean milliseconds for both, compile time, binary size, output lines, and whether the outputs match. The program executes repeatedly, so its side effects repeat, exactly as with `run`.",
                program_schema(vec![
                    (
                        "iterations",
                        prop(
                            "integer",
                            "Timed repetitions per engine, 1..=50. Default: 5.",
                        ),
                    ),
                    (
                        "native",
                        prop(
                            "boolean",
                            "Also compile and time a native AOT binary for the host architecture. Default: true.",
                        ),
                    ),
                ]),
            ),
            tool(
                "explain",
                "Explain a Pmd program (functions, capabilities, limits, opcode mix) or an error. Pass source/path to explain a program — if it fails to assemble or verify, the failure is explained instead — and/or pass `error` (an assembler/verifier/runtime error message) to get its stable code, frame/line position, and fix hint.",
                program_schema(vec![(
                    "error",
                    prop(
                        "string",
                        "An error message to explain (from check/run or the CLI). May be combined with source/path for context.",
                    ),
                )]),
            ),
            tool(
                "repair",
                "Repair a broken Pmd program: returns the structured diagnostic for each round plus concrete machine-readable, type-aware verified patches (add_capability, fix_opcode, swap_lane_opcode, insert_conversion, fix_value_name, ...). Safe, unambiguous fixes (opcode/value typo with a single verified candidate) are applied automatically and re-checked until the program verifies or maxRounds is reached; other patches are suggestions to apply yourself. Repair NEVER adds a capability by default: pass allowCapabilityEscalation=true or allow=[...] to approve capability additions (deny=[...] always wins); every capability decision is returned in auditTrail. Returns repairedSource and ok. Does not execute the program and does not write files.",
                program_schema(vec![
                    (
                        "maxRounds",
                        prop(
                            "integer",
                            "Maximum repair rounds, 1..=32. Default: 8.",
                        ),
                    ),
                    (
                        "allowCapabilityEscalation",
                        prop(
                            "boolean",
                            "Approve repair adding missing capability declarations. Default false: add_capability is only suggested.",
                        ),
                    ),
                    (
                        "allow",
                        obj(vec![
                            ("type", text("array")),
                            ("items", obj(vec![("type", text("string"))])),
                            (
                                "description",
                                text("Pre-approved capabilities repair may add; anything else is blocked."),
                            ),
                        ]),
                    ),
                    (
                        "deny",
                        obj(vec![
                            ("type", text("array")),
                            ("items", obj(vec![("type", text("string"))])),
                            (
                                "description",
                                text("Capabilities repair must never add (wins over allow/escalation)."),
                            ),
                        ]),
                    ),
                ]),
            ),
            tool(
                "audit",
                "Capability audit of a Pmd program: capabilities declared vs actually used, unused declarations, every effect site (file/clock/random/FFI/stdio with frame and literal path or library:symbol when known), and a policy verdict. Pass allow and/or deny as arrays of capability names (stdio, fs_read, fs_write, net, clock, random, ffi, db) to gate CI; ok/verdict is fail on any violation. Does not execute the program.",
                program_schema(vec![
                    (
                        "allow",
                        obj(vec![
                            ("type", text("array")),
                            (
                                "items",
                                obj(vec![("type", text("string"))]),
                            ),
                            (
                                "description",
                                text("Allow list: any declared/used capability outside it is a violation."),
                            ),
                        ]),
                    ),
                    (
                        "deny",
                        obj(vec![
                            ("type", text("array")),
                            (
                                "items",
                                obj(vec![("type", text("string"))]),
                            ),
                            (
                                "description",
                                text("Deny list: any declared/used capability on it is a violation."),
                            ),
                        ]),
                    ),
                    (
                        "failOnUnused",
                        prop(
                            "boolean",
                            "Fail when a declared capability is never used. Default: false (warning only).",
                        ),
                    ),
                ]),
            ),
            tool(
                "diff",
                "Semantic diff of two Pmd programs: canonical SHA-256 fingerprints (comments, source lines, SSA names, and pool ordering are invisible; values, operands, effects, capabilities, signatures, and limits are not), opcode-mix delta, capability/function/signature/global changes, frames added/removed by canonical frame hash, and behavior-risk flags (capability widened, new effect site, limits raised). Pass sourceA or pathA, and sourceB or pathB. Does not execute either program.",
                obj(vec![
                    ("type", text("object")),
                    (
                        "properties",
                        obj(vec![
                            ("sourceA", prop("string", "First program (.pds text). Mutually exclusive with pathA.")),
                            ("pathA", prop("string", "First program file (.pds/.pd). Mutually exclusive with sourceA.")),
                            ("sourceB", prop("string", "Second program (.pds text). Mutually exclusive with pathB.")),
                            ("pathB", prop("string", "Second program file (.pds/.pd). Mutually exclusive with sourceB.")),
                        ]),
                    ),
                    ("additionalProperties", JsonValue::Bool(false)),
                ]),
            ),
            tool(
                "budget",
                "Static budget estimate for a Pmd program: frame counts, estimated executed frames (constant loop counts folded, non-recursive calls expanded; an upper bound when jumps skip frames), estimated calls, static call depth, recursive functions, loop bounds, arena/string/frame memory, and a verdict against optional budgets. Runtime loop counts, recursion, and closure targets are reported as unknown, never as zero; strictUnknown fails when a budgeted estimate is unknown. Does not execute the program.",
                program_schema(vec![
                    ("maxFrames", prop("integer", "Budget: total frame count.")),
                    ("maxExecutedFrames", prop("integer", "Budget: estimated executed frames per run.")),
                    ("maxArenaBytes", prop("integer", "Budget: arena memory in bytes (f64 elements x 8).")),
                    ("maxCallDepth", prop("integer", "Budget: declared limit call_depth.")),
                    ("maxCallBudget", prop("integer", "Budget: declared limit call_budget.")),
                    (
                        "strictUnknown",
                        prop(
                            "boolean",
                            "Fail when an estimate a budget depends on is unknown. Default: false.",
                        ),
                    ),
                ]),
            ),
            tool(
                "certify",
                "Issue a proof certificate for a Pmd program: canonical fingerprint, SHA-256 of the encoded .pd, frame/function counts, capabilities declared vs used vs unused, every effect site, declared call limits, static budget summary, format and verifier versions, sealed with a SHA-256 digest. The program must verify. Anyone can later check it independently with verify_cert without trusting the issuer. Does not execute the program.",
                source_or_path_schema(),
            ),
            tool(
                "verify_cert",
                "Independently verify a proof certificate (from certify) against a Pmd program: the digest seal is checked, the program is re-verified, and every claimed field (fingerprint, .pd hash, capabilities, effect sites, limits, budget) is recomputed from the program itself. Pass `certificate` as the certificate object or its JSON text. ok/verdict is INVALID with named mismatches on any tampering or program change. Does not execute the program.",
                program_schema(vec![(
                    "certificate",
                    obj(vec![
                        ("description", text("The proof certificate object, or its JSON text.")),
                    ]),
                )]),
            ),
            tool(
                "record",
                "Run a Pmd program recording every capability effect in order (clock, random, file read/write/exists, FFI, print) into a hash-chained deterministic replay recording. Returns the recording document plus printed lines. Pass `call` (function name) and `args` (array of strings, or encoded {lane,value} objects) to record one handler/function invocation instead of main. Executes the program with its declared capabilities, exactly like `run`; the recording contains whatever the effects returned (file contents, FFI results), so treat it as sensitive.",
                program_schema(vec![
                    ("call", prop("string", "Record one call of this function instead of main.")),
                    (
                        "args",
                        obj(vec![
                            ("type", text("array")),
                            ("description", text("Call arguments: strings (str lane) or encoded {lane, value} objects as in recordings.")),
                        ]),
                    ),
                ]),
            ),
            tool(
                "replay",
                "Deterministically replay a recording (from record) against a Pmd program: seal, fingerprint, and hash chain are checked, then the program is re-executed with recorded effect outputs fed back — the clock/RNG are never read, no file is touched (writes are matched and counted, not performed), no FFI symbol is called. Pass `recording` as the recording object or its JSON text. ok/verdict is DIVERGED with the first mismatching effect named when execution takes a different path or produces different output.",
                program_schema(vec![(
                    "recording",
                    obj(vec![
                        ("description", text("The replay recording object, or its JSON text.")),
                    ]),
                )]),
            ),
            tool(
                "difftest",
                "Differential testing engine: generate seeded programs (i64 arithmetic, mixed f64/string/array/JSON, control flow, expected-error) and compare the interpreter — and native AOT for the first `native` programs — against an independent oracle. Generated programs use only the stdio capability; floating point is exact binary fractions compared exactly. Returns ok/passed/failed counts and, on mismatch, the index, program seed, family, tier, reproducing source, and expected vs actual output. Defaults: seed 1, count 1000, native 0 (max count 100000, max native 1000).",
                obj(vec![
                    ("type", text("object")),
                    (
                        "properties",
                        obj(vec![
                            ("seed", prop("integer", "Master seed; program i derives its seed from it. Default: 1.")),
                            ("count", prop("integer", "Generated programs, 0..=100000. Default: 1000.")),
                            ("native", prop("integer", "First N programs also run through native AOT for the host target, 0..=1000. Default: 0.")),
                        ]),
                    ),
                    ("additionalProperties", JsonValue::Bool(false)),
                ]),
            ),
            tool(
                "autotune",
                "Automatic hardware tuning: measure schedule-hint candidates (vector width, chunk size, worker count, locality, fusion strategy) on this CPU within a time budget, verify every candidate's result against a scalar oracle before accepting it, and return the winning schedule per workload size with median/spread timings, speedup vs baseline, break-even runs, and tuning cost. Winners are cached per CPU + compiler version + size unless deterministic mode is on. Hints are advice only and never change program semantics. Defaults: budgetMs 2000, sizes [4096, 65536, 1000000].",
                obj(vec![
                    ("type", text("object")),
                    (
                        "properties",
                        obj(vec![
                            ("budgetMs", prop("integer", "Hard tuning budget in milliseconds, 0..=60000. Default: 2000.")),
                            ("sizes", obj(vec![
                                ("type", text("array")),
                                ("items", obj(vec![("type", text("integer"))])),
                                ("description", text("Workload sizes in elements. Default: [4096, 65536, 1000000].")),
                            ])),
                            ("deterministic", prop("boolean", "Fixed candidate order and repetitions, no cache. Default: false.")),
                            ("off", prop("boolean", "Report the baseline schedule only. Default: false.")),
                        ]),
                    ),
                    ("additionalProperties", JsonValue::Bool(false)),
                ]),
            ),
            tool(
                "ownership",
                "Static versioned memory ownership evidence: verify the program and report owned vec<f64> buffers (declared with `own NAME vec_f64 COUNT gen KIND`) plus every own_snapshot/own_mutate site with its token frame. The verifier tracks the live generation token per buffer and rejects stale-token, alias-conflict, double-mutation, loop-carried, and conditional-merge mutation statically where provable; the runtime generation check always remains enabled. Analysis only; never executes the program.",
                source_or_path_schema(),
            ),
            tool(
                "columnar",
                "Columnar execution: convert a JSON array of row objects (`json`, the sqlite_query shape) or a program's arena/owned buffers (`source`/`path`, f64 columns a0, a1, ...) into typed columns (f64/i64/bool/dictionary-encoded strings, validity bitmaps for nulls), then execute a filter+aggregate query in 1024-row batches with per-column zone-map block skipping. `where` is e.g. `score>90` or `name==ada`; `agg` is `count`, `sum:col`, `min:col`, `max:col`, or `avg:col` (default: schema plus count/sum/min/max/avg per numeric column). Sums accumulate sequentially in row order (bit-identical to a row scan); nulls never match and are skipped by aggregates; mixed-type columns are rejected. Executes the query only, never the program. PMD_COLUMNAR=off selects the row-wise fallback.",
                program_schema(vec![
                    ("json", prop("string", "JSON array of row objects to convert to columns. Mutually exclusive with source/path.")),
                    ("where", prop("string", "Filter spec, e.g. `score>90`, `name==ada`, `active==true`.")),
                    ("agg", prop("string", "Aggregate spec: count, sum:col, min:col, max:col, or avg:col.")),
                ]),
            ),
            tool(
                "formal",
                "Formal soundness verification for the 21-opcode i64/bool core fragment (const_i64, const_bool, param, arg, arg_push, call, return, add_i, sub_i, mul_i, div_i, cmp_gt_i, cmp_lt_i, cmp_eq_i, select, not_bool, and_bool, or_bool, jump_if_false, print_i, print_bool; stdio only, definedness/dominance required, functions end in return): generates a typing-derivation proof object and re-validates it with the independent checker, returning the never-stuck guarantee (reference-semantics evaluation completes or ends in a defined error: overflow, division by zero, call depth, call budget) with its frame-step bound, proof digest, and explicit not-covered scope. Pass `proof` (object or JSON text) to check a supplied proof instead — forged/edited/wrong-program proofs are rejected. `eval: true` also evaluates the reference semantics and returns printed lines/steps. A program outside the fragment returns eligible:false with the precise reason (not an error). The other 95 opcodes, native AOT codegen, and host memory safety are not covered. Never executes the interpreter.",
                program_schema(vec![
                    ("proof", obj(vec![("description", text("A formal proof object (pmd-formal-proof/1), or its JSON text, to check against the program instead of generating one."))])),
                    ("eval", prop("boolean", "Also evaluate the reference semantics and return printed lines, last value, defined error, and step count. Default: false.")),
                ]),
            ),
            tool(
                "telemetry",
                "Run a Pmd program with opt-in per-instruction telemetry: exact execution counts per opcode and per frame (measured, never estimated), plus printed lines and the program error if any. Counts only — no operand values, paths, or program data are recorded. Executes the program with its declared capabilities, exactly like `run`.",
                source_or_path_schema(),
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
                        JsonValue::Arr(f.params.iter().map(|l| text(l.name())).collect()),
                    ),
                    ("returns", text(f.ret.name())),
                    (
                        "captures",
                        JsonValue::Arr(f.captures.iter().map(|l| text(l.name())).collect()),
                    ),
                ])
            })
            .collect(),
    )
}

/// Timing summary of one benchmark engine, in milliseconds.
fn timing_json(samples_ms: &[f64]) -> JsonValue {
    let mut sorted = samples_ms.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let min = sorted.first().copied().unwrap_or(0.0);
    let median = if sorted.is_empty() {
        0.0
    } else if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
    };
    let mean = if sorted.is_empty() {
        0.0
    } else {
        sorted.iter().sum::<f64>() / sorted.len() as f64
    };
    obj(vec![
        ("minMs", JsonValue::Num(min)),
        ("medianMs", JsonValue::Num(median)),
        ("meanMs", JsonValue::Num(mean)),
        (
            "samplesMs",
            JsonValue::Arr(samples_ms.iter().map(|v| JsonValue::Num(*v)).collect()),
        ),
    ])
}

fn median_ms(samples_ms: &[f64]) -> f64 {
    let mut sorted = samples_ms.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if sorted.is_empty() {
        0.0
    } else if sorted.len() % 2 == 1 {
        sorted[sorted.len() / 2]
    } else {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
    }
}

/// The AOT target matching the host this server runs on, if any.
fn host_aot_target() -> Option<AotTarget> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Some(AotTarget::X86_64)
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        Some(AotTarget::AArch64)
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Some(AotTarget::WindowsX86_64)
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        Some(AotTarget::MacosArm64)
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64")
    )))]
    {
        None
    }
}

/// `benchmark`: time repeated interpreter runs, and by default a
/// native AOT build executed as a child process (startup included).
/// The program's side effects repeat per iteration, as with `run`.
fn benchmark_tool(prog: &Program, args: &JsonValue) -> JsonValue {
    let iterations = match args.get("iterations") {
        None => 5usize,
        Some(JsonValue::Num(n)) if *n >= 1.0 && *n <= 50.0 && n.fract() == 0.0 => *n as usize,
        Some(_) => return tool_error("benchmark `iterations` must be an integer in 1..=50".into()),
    };
    let want_native = match args.get("native") {
        None => true,
        Some(JsonValue::Bool(b)) => *b,
        Some(_) => return tool_error("benchmark `native` must be a boolean".into()),
    };
    if let Err(e) = verify(prog) {
        return tool_error(e);
    }

    let mut interp_samples = Vec::with_capacity(iterations);
    let mut interp_lines: Vec<String> = Vec::new();
    for i in 0..iterations {
        let start = Instant::now();
        match run(prog) {
            Ok(out) => {
                interp_samples.push(start.elapsed().as_secs_f64() * 1000.0);
                if i == 0 {
                    interp_lines = out.lines;
                }
            }
            Err(e) => return tool_error(e),
        }
    }
    let interp_median = median_ms(&interp_samples);

    let mut fields = vec![
        ("ok", JsonValue::Bool(true)),
        ("iterations", JsonValue::Num(iterations as f64)),
        ("frames", JsonValue::Num(prog.frames.len() as f64)),
        (
            "capabilities",
            JsonValue::Arr(cap::names(prog.caps).into_iter().map(text).collect()),
        ),
        (
            "lines",
            JsonValue::Arr(interp_lines.iter().cloned().map(text).collect()),
        ),
        ("interpreter", timing_json(&interp_samples)),
    ];
    let mut human = format!("interpreter: median {interp_median:.3} ms over {iterations} run(s)");

    if want_native {
        let native = benchmark_native(prog, iterations, &interp_lines);
        match &native {
            Ok((summary, native_median)) => {
                human.push_str(&format!(
                    "\nnative: median {native_median:.3} ms over {iterations} run(s) (process startup included)"
                ));
                if *native_median > 0.0 {
                    let speedup = interp_median / native_median;
                    human.push_str(&format!(
                        "\nspeedup (interpreter/native median): {speedup:.2}x"
                    ));
                    fields.push(("speedup", JsonValue::Num(speedup)));
                }
                fields.push(("native", summary.clone()));
            }
            Err(reason) => {
                human.push_str(&format!("\nnative: unavailable ({reason})"));
                fields.push((
                    "native",
                    obj(vec![
                        ("available", JsonValue::Bool(false)),
                        ("error", text(reason.clone())),
                    ]),
                ));
            }
        }
    }
    fields.push((
        "note",
        text(
            "interpreter timing includes verification per run; native timing \
             includes process startup. Side effects repeat per iteration.",
        ),
    ));
    tool_result(obj(fields), human, false)
}

/// Compile `prog` for the host and time executing it. On success
/// returns the structured summary and the median milliseconds.
fn benchmark_native(
    prog: &Program,
    iterations: usize,
    interp_lines: &[String],
) -> Result<(JsonValue, f64), String> {
    let target =
        host_aot_target().ok_or_else(|| "no AOT target for this host architecture".to_string())?;
    let compile_start = Instant::now();
    let bytes = compile_aot(prog, target)?;
    let compile_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let unique = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("pmd-mcp-bench-{}-{unique}", std::process::id()));
    let result = (|| -> Result<(JsonValue, f64), String> {
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let exe = dir.join("program");
        std::fs::write(&exe, &bytes).map_err(|e| format!("cannot write {}: {e}", exe.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("cannot chmod {}: {e}", exe.display()))?;
        }
        let mut samples = Vec::with_capacity(iterations);
        let mut native_lines: Vec<String> = Vec::new();
        for i in 0..iterations {
            let start = Instant::now();
            let output = std::process::Command::new(&exe)
                .output()
                .map_err(|e| format!("cannot execute native binary: {e}"))?;
            samples.push(start.elapsed().as_secs_f64() * 1000.0);
            if !output.status.success() {
                return Err(format!(
                    "native binary exited with {}: {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr)
                        .trim()
                        .chars()
                        .take(500)
                        .collect::<String>()
                ));
            }
            if i == 0 {
                native_lines = String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .map(|l| l.to_string())
                    .collect();
            }
        }
        let median = median_ms(&samples);
        let summary = obj(vec![
            ("available", JsonValue::Bool(true)),
            ("target", text(target.name())),
            ("compileMs", JsonValue::Num(compile_ms)),
            ("binaryBytes", JsonValue::Num(bytes.len() as f64)),
            (
                "lines",
                JsonValue::Arr(native_lines.iter().cloned().map(text).collect()),
            ),
            (
                "outputsMatch",
                JsonValue::Bool(native_lines == interp_lines),
            ),
            ("timing", timing_json(&samples)),
        ]);
        Ok((summary, median))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

/// `new`: scaffold a project. Files are returned always; they are
/// written to disk only when an explicit `path` is given.
fn new_tool(args: &JsonValue) -> JsonValue {
    let template = match args.get("template") {
        None => Template::Hello,
        Some(JsonValue::Str(name)) => match Template::parse(name) {
            Some(template) => template,
            None => {
                return tool_error(format!(
                    "unknown template {name:?} (available: hello, web, lambda)"
                ))
            }
        },
        Some(_) => return tool_error("new `template` must be a string".into()),
    };
    let path = match args.get("path") {
        None => None,
        Some(JsonValue::Str(p)) if !p.is_empty() => Some(PathBuf::from(p)),
        Some(_) => return tool_error("new `path` must be a non-empty string".into()),
    };
    let overwrite = match args.get("overwrite") {
        None => false,
        Some(JsonValue::Bool(b)) => *b,
        Some(_) => return tool_error("new `overwrite` must be a boolean".into()),
    };
    let name = match args.get("name") {
        Some(JsonValue::Str(n)) if !n.is_empty() => n.clone(),
        Some(_) => return tool_error("new `name` must be a non-empty string".into()),
        None => path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| template.default_project_name().to_string()),
    };
    let files = scaffold_files(template, &name);

    let mut written_to: Option<String> = None;
    if let Some(root) = &path {
        if root.exists() && !overwrite {
            let non_empty = if root.is_dir() {
                std::fs::read_dir(root)
                    .map(|mut entries| entries.next().is_some())
                    .unwrap_or(true)
            } else {
                true
            };
            if non_empty {
                return tool_error(format!(
                    "{} already exists and is not empty; pass overwrite: true to write into it, or choose another path",
                    root.display()
                ));
            }
        }
        for scaffold_file in &files {
            let dest = root.join(scaffold_file.path);
            if let Some(parent) = dest.parent() {
                if let Err(e) = std::fs::create_dir_all(parent) {
                    return tool_error(format!("cannot create {}: {e}", parent.display()));
                }
            }
            if let Err(e) = std::fs::write(&dest, &scaffold_file.content) {
                return tool_error(format!("cannot write {}: {e}", dest.display()));
            }
            #[cfg(unix)]
            if scaffold_file.executable {
                use std::os::unix::fs::PermissionsExt;
                if let Err(e) =
                    std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755))
                {
                    return tool_error(format!("cannot chmod {}: {e}", dest.display()));
                }
            }
        }
        written_to = Some(root.display().to_string());
    }

    let file_json: Vec<JsonValue> = files
        .iter()
        .map(|f| {
            obj(vec![
                ("path", text(f.path)),
                ("content", text(f.content.clone())),
                ("executable", JsonValue::Bool(f.executable)),
            ])
        })
        .collect();
    let mut fields = vec![
        ("ok", JsonValue::Bool(true)),
        ("template", text(template.name())),
        ("name", text(name.clone())),
        ("written", JsonValue::Bool(written_to.is_some())),
        ("files", JsonValue::Arr(file_json)),
    ];
    let human = match &written_to {
        Some(dir) => {
            fields.push(("path", text(dir.clone())));
            format!(
                "Created {} project {:?} at {} ({} files)",
                template.name(),
                name,
                dir,
                files.len()
            )
        }
        None => format!(
            "{} project {:?}: {} file(s) returned, nothing written (pass `path` to write them): {}",
            template.name(),
            name,
            files.len(),
            files.iter().map(|f| f.path).collect::<Vec<_>>().join(", ")
        ),
    };
    tool_result(obj(fields), human, false)
}

/// Human + structured summary of a verified program's structure.
fn explain_program(prog: &Program) -> (JsonValue, String) {
    let caps = cap::names(prog.caps);
    let main_frames = prog.frames.len().saturating_sub(prog.main_entry);
    let mut counts: HashMap<&'static str, usize> = HashMap::new();
    for frame in &prog.frames {
        *counts.entry(frame.op.name()).or_insert(0) += 1;
    }
    let mut opcode_counts: Vec<(&str, usize)> = counts.into_iter().collect();
    opcode_counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));

    let mut human = format!(
        "Pmd program: {} frame(s) ({} in {} function(s), {} in main), capabilities [{}], \
         limits call_depth {} / call_budget {}.",
        prog.frames.len(),
        prog.main_entry,
        prog.functions.len(),
        main_frames,
        if caps.is_empty() {
            "none".to_string()
        } else {
            caps.join(", ")
        },
        prog.max_call_depth,
        prog.call_budget,
    );
    for f in &prog.functions {
        human.push_str(&format!(
            "\nfn {}({}) -> {}{} ({} frame(s))",
            prog.function_name(f),
            f.params
                .iter()
                .map(|l| l.name())
                .collect::<Vec<_>>()
                .join(", "),
            f.ret.name(),
            if f.captures.is_empty() {
                String::new()
            } else {
                format!(
                    " captures({})",
                    f.captures
                        .iter()
                        .map(|l| l.name())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            f.len,
        ));
    }
    if !prog.globals.is_empty() {
        human.push_str(&format!(
            "\nglobals: {}",
            prog.globals
                .iter()
                .map(|g| format!(
                    "{} {} {}",
                    if g.is_const { "const" } else { "global" },
                    prog.global_name(g),
                    g.lane.name()
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    human.push_str(&format!(
        "\nopcodes used ({} distinct): {}",
        opcode_counts.len(),
        opcode_counts
            .iter()
            .take(12)
            .map(|(op, n)| format!("{op} x{n}"))
            .collect::<Vec<_>>()
            .join(", ")
    ));

    let structured = obj(vec![
        ("ok", JsonValue::Bool(true)),
        ("valid", JsonValue::Bool(true)),
        ("frames", JsonValue::Num(prog.frames.len() as f64)),
        ("mainFrames", JsonValue::Num(main_frames as f64)),
        (
            "capabilities",
            JsonValue::Arr(caps.into_iter().map(text).collect()),
        ),
        ("maxCallDepth", JsonValue::Num(prog.max_call_depth as f64)),
        ("callBudget", JsonValue::Num(prog.call_budget as f64)),
        ("functions", function_summaries(prog)),
        (
            "globals",
            JsonValue::Arr(
                prog.globals
                    .iter()
                    .map(|g| {
                        obj(vec![
                            ("name", text(prog.global_name(g))),
                            ("lane", text(g.lane.name())),
                            ("const", JsonValue::Bool(g.is_const)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("arenas", JsonValue::Num(prog.arenas.len() as f64)),
        (
            "opcodeCounts",
            JsonValue::Arr(
                opcode_counts
                    .iter()
                    .map(|(op, n)| {
                        obj(vec![
                            ("op", text(*op)),
                            ("count", JsonValue::Num(*n as f64)),
                        ])
                    })
                    .collect(),
            ),
        ),
        ("summary", text(human.clone())),
    ]);
    (structured, human)
}

/// `explain`: a program's structure, a failure's diagnostic, or an
/// error string's diagnostic. Explaining always succeeds as a tool
/// call; `valid` in the structured content says whether the program
/// (when given) assembles and verifies.
fn explain_tool(args: &JsonValue) -> JsonValue {
    let error_arg = match args.get("error") {
        None => None,
        Some(JsonValue::Str(e)) => Some(e.clone()),
        Some(_) => return tool_error("explain `error` must be a string".into()),
    };
    let has_program = args.get("source").is_some() || args.get("path").is_some();
    if !has_program && error_arg.is_none() {
        return tool_error(
            "explain needs a program (`source` or `path`) and/or an `error` string".into(),
        );
    }

    // An explicit error string is explained as-is; a program given
    // alongside it is summarized too when it loads.
    if let Some(error) = &error_arg {
        let diag = diagnose_error(error);
        let mut fields = vec![
            ("ok", JsonValue::Bool(true)),
            ("valid", JsonValue::Bool(false)),
            ("diagnostic", diagnostic_json(&diag)),
        ];
        let mut human = format!("{}: {}", diag.code, diag.message);
        if let Some(hint) = &diag.hint {
            if !error.contains("; hint:") {
                human.push_str(&format!("\nhint: {hint}"));
            }
        }
        if has_program {
            if let Ok(prog) = load_from_arguments(args) {
                if verify(&prog).is_ok() {
                    let (summary, summary_human) = explain_program(&prog);
                    fields.push(("program", summary));
                    human.push_str(&format!("\n\n{summary_human}"));
                }
            }
        }
        fields.push(("summary", text(human.clone())));
        return tool_result(obj(fields), human, false);
    }

    match load_from_arguments(args) {
        Err(e) => {
            let diag = diagnose_error(&e);
            let human = format!(
                "This program does not assemble/verify.\n{}: {}",
                diag.code, diag.message
            );
            tool_result(
                obj(vec![
                    ("ok", JsonValue::Bool(true)),
                    ("valid", JsonValue::Bool(false)),
                    ("diagnostic", diagnostic_json(&diag)),
                    ("summary", text(human.clone())),
                ]),
                human,
                false,
            )
        }
        Ok(prog) => match verify(&prog) {
            Err(e) => {
                let diag = diagnose_error(&e);
                let human = format!(
                    "This program does not verify.\n{}: {}",
                    diag.code, diag.message
                );
                tool_result(
                    obj(vec![
                        ("ok", JsonValue::Bool(true)),
                        ("valid", JsonValue::Bool(false)),
                        ("diagnostic", diagnostic_json(&diag)),
                        ("summary", text(human.clone())),
                    ]),
                    human,
                    false,
                )
            }
            Ok(_) => {
                let (structured, human) = explain_program(&prog);
                tool_result(structured, human, false)
            }
        },
    }
}

/// Capability list argument: an array of names, or one
/// comma-separated string. Unknown names are an error, so a typo in
/// a policy cannot silently allow everything.
fn capability_list_arg(args: &JsonValue, key: &str) -> Result<Option<Vec<String>>, String> {
    match args.get(key) {
        None => Ok(None),
        Some(JsonValue::Str(list)) => Ok(Some(crate::agent::parse_capability_list(list)?)),
        Some(JsonValue::Arr(items)) => {
            let mut names = Vec::new();
            for item in items {
                match item {
                    JsonValue::Str(name) => names.push(name.clone()),
                    _ => return Err(format!("`{key}` must be an array of capability names")),
                }
            }
            Ok(Some(crate::agent::parse_capability_list(&names.join(","))?))
        }
        Some(_) => Err(format!(
            "`{key}` must be an array of capability names or a comma-separated string"
        )),
    }
}

fn u64_arg(args: &JsonValue, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        None => Ok(None),
        Some(JsonValue::Num(n))
            if *n >= 0.0 && n.fract() == 0.0 && *n <= 9.007_199_254_740_992e15 =>
        {
            Ok(Some(*n as u64))
        }
        Some(_) => Err(format!("`{key}` must be a non-negative integer")),
    }
}

fn bool_arg(args: &JsonValue, key: &str) -> Result<bool, String> {
    match args.get(key) {
        None => Ok(false),
        Some(JsonValue::Bool(b)) => Ok(*b),
        Some(_) => Err(format!("`{key}` must be a boolean")),
    }
}

/// Source text for `repair`: inline `source`, or a file `path`
/// (`.pds` read as text, `.pd` decompiled first).
fn source_text_from_arguments(args: &JsonValue) -> Result<String, String> {
    match (args.get("source"), args.get("path")) {
        (Some(JsonValue::Str(src)), None) => Ok(src.clone()),
        (None, Some(JsonValue::Str(p))) => {
            let path = PathBuf::from(p);
            if path.extension().map(|e| e == "pd").unwrap_or(false) {
                Ok(decompile(&load_program_file(&path)?))
            } else {
                std::fs::read_to_string(&path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))
            }
        }
        (Some(_), Some(_)) => Err("pass exactly one of `source` and `path`, not both".into()),
        (Some(_), None) => Err("`source` must be a string".into()),
        (None, Some(_)) => Err("`path` must be a string".into()),
        (None, None) => Err("pass one of `source` (.pds text) or `path` (.pds/.pd file)".into()),
    }
}

/// `repair`: the agent repair loop (see `agent::repair_source`).
/// A program that cannot be repaired automatically is still a
/// successful tool call: `ok: false` plus the suggested patches.
fn repair_tool(args: &JsonValue) -> JsonValue {
    let max_rounds = match u64_arg(args, "maxRounds") {
        Ok(Some(n)) if (1..=32).contains(&n) => n as usize,
        Ok(Some(_)) => return tool_error("repair `maxRounds` must be an integer in 1..=32".into()),
        Ok(None) => 8,
        Err(e) => return tool_error(e),
    };
    let source = match source_text_from_arguments(args) {
        Ok(source) => source,
        Err(e) => return tool_error(e),
    };
    let policy = match (|| -> Result<crate::agent::RepairPolicy, String> {
        Ok(crate::agent::RepairPolicy {
            allow: capability_list_arg(args, "allow")?,
            deny: capability_list_arg(args, "deny")?.unwrap_or_default(),
            allow_capability_escalation: bool_arg(args, "allowCapabilityEscalation")?,
        })
    })() {
        Ok(policy) => policy,
        Err(e) => return tool_error(e),
    };
    let report = crate::agent::repair_source_with_policy(&source, max_rounds, &policy);
    let human = report.to_human();
    tool_result(report.to_json(), human, false)
}

/// `audit`: capability audit + policy verdict (see
/// `agent::audit_program`). A failed verdict is `ok: false` in the
/// structured content, not a tool error, so CI clients can read the
/// violations.
fn audit_tool(args: &JsonValue) -> JsonValue {
    let policy = match (|| -> Result<crate::agent::AuditPolicy, String> {
        Ok(crate::agent::AuditPolicy {
            allow: capability_list_arg(args, "allow")?,
            deny: capability_list_arg(args, "deny")?.unwrap_or_default(),
            fail_on_unused: bool_arg(args, "failOnUnused")?,
        })
    })() {
        Ok(policy) => policy,
        Err(e) => return tool_error(e),
    };
    let prog = match load_from_arguments(args) {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    let report = crate::agent::audit_program(&prog, &policy);
    let human = report.to_human();
    tool_result(report.to_json(), human, false)
}

/// One side of `diff`: `sourceA`/`pathA` or `sourceB`/`pathB`.
fn diff_side(args: &JsonValue, source_key: &str, path_key: &str) -> Result<Program, String> {
    match (args.get(source_key), args.get(path_key)) {
        (Some(JsonValue::Str(src)), None) => {
            let root = find_project_root(Path::new("."));
            assemble_source(src, root.as_deref())
        }
        (None, Some(JsonValue::Str(p))) => load_program_file(&PathBuf::from(p)),
        (Some(_), Some(_)) => Err(format!(
            "pass exactly one of `{source_key}` and `{path_key}`, not both"
        )),
        (Some(_), None) => Err(format!("`{source_key}` must be a string")),
        (None, Some(_)) => Err(format!("`{path_key}` must be a string")),
        (None, None) => Err(format!(
            "pass one of `{source_key}` (.pds text) or `{path_key}` (.pds/.pd file)"
        )),
    }
}

/// `diff`: semantic diff (see `agent::diff_programs`).
fn diff_tool(args: &JsonValue) -> JsonValue {
    let prog_a = match diff_side(args, "sourceA", "pathA") {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    let prog_b = match diff_side(args, "sourceB", "pathB") {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    let report = crate::agent::diff_programs(&prog_a, &prog_b);
    let human = report.to_human();
    tool_result(report.to_json(), human, false)
}

/// `budget`: static budget estimate + verdict (see
/// `agent::estimate_budget`).
fn budget_tool(args: &JsonValue) -> JsonValue {
    let limits = match (|| -> Result<crate::agent::BudgetLimits, String> {
        Ok(crate::agent::BudgetLimits {
            max_frames: u64_arg(args, "maxFrames")?,
            max_executed_frames: u64_arg(args, "maxExecutedFrames")?,
            max_arena_bytes: u64_arg(args, "maxArenaBytes")?,
            max_call_depth: u64_arg(args, "maxCallDepth")?,
            max_call_budget: u64_arg(args, "maxCallBudget")?,
            strict_unknown: bool_arg(args, "strictUnknown")?,
        })
    })() {
        Ok(limits) => limits,
        Err(e) => return tool_error(e),
    };
    let prog = match load_from_arguments(args) {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    let report = crate::agent::estimate_budget(&prog, &limits);
    let human = report.to_human();
    tool_result(report.to_json(), human, false)
}

/// A JSON document argument (`certificate` / `recording`): the
/// object itself, or its JSON text.
fn document_arg(args: &JsonValue, key: &str) -> Result<JsonValue, String> {
    match args.get(key) {
        Some(JsonValue::Str(text)) => parse_json(text).map_err(|e| format!("`{key}`: {e}")),
        Some(doc @ JsonValue::Obj(_)) => Ok(doc.clone()),
        Some(_) => Err(format!("`{key}` must be a JSON object or its JSON text")),
        None => Err(format!(
            "pass `{key}` (the document object or its JSON text)"
        )),
    }
}

/// `certify`: issue a proof certificate (see `proof::certify`).
fn certify_tool(args: &JsonValue) -> JsonValue {
    let prog = match load_from_arguments(args) {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    match crate::proof::certify(&prog) {
        Ok(certificate) => {
            let human = crate::proof::certificate_human(&certificate);
            let mut fields = vec![("ok", JsonValue::Bool(true))];
            fields.push(("certificate", certificate));
            tool_result(obj(fields), human, false)
        }
        Err(e) => tool_error(e),
    }
}

/// `verify_cert`: independently check a certificate (see
/// `proof::verify_certificate`). An invalid certificate is
/// `ok: false` structured content, not a tool error.
fn verify_cert_tool(args: &JsonValue) -> JsonValue {
    let certificate = match document_arg(args, "certificate") {
        Ok(doc) => doc,
        Err(e) => return tool_error(e),
    };
    let prog = match load_from_arguments(args) {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    let check = crate::proof::verify_certificate(&prog, &certificate);
    let human = check.to_human();
    tool_result(check.to_json(), human, false)
}

/// `record`: run with effect recording (see `proof::make_recording`
/// / `make_call_recording`). Executes the program, like `run`.
fn record_tool(args: &JsonValue) -> JsonValue {
    let prog = match load_from_arguments(args) {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    let call = match args.get("call") {
        None => None,
        Some(JsonValue::Str(name)) => Some(name.clone()),
        Some(_) => return tool_error("record `call` must be a function name string".into()),
    };
    let mut call_args: Vec<crate::Value> = Vec::new();
    if let Some(items) = args.get("args") {
        let JsonValue::Arr(items) = items else {
            return tool_error("record `args` must be an array".into());
        };
        for item in items {
            match item {
                JsonValue::Str(s) => call_args.push(crate::Value::Str(s.clone())),
                encoded @ JsonValue::Obj(_) => match crate::decode_effect_value(encoded) {
                    Ok(v) => call_args.push(v),
                    Err(e) => return tool_error(format!("record `args`: {e}")),
                },
                _ => {
                    return tool_error(
                        "record `args` items must be strings or encoded {lane, value} objects"
                            .into(),
                    )
                }
            }
        }
    }
    if call.is_none() && !call_args.is_empty() {
        return tool_error("record `args` belongs with `call`".into());
    }
    let (document, run) = match &call {
        Some(function) => crate::proof::make_call_recording(&prog, function, &call_args),
        None => crate::proof::make_recording(&prog),
    };
    let human = format!(
        "recorded {} effect(s){}",
        run.events.len(),
        if run.lines.is_empty() {
            String::new()
        } else {
            format!("\n{}", run.lines.join("\n"))
        }
    );
    tool_result(
        obj(vec![
            ("ok", JsonValue::Bool(run.error.is_none())),
            ("recording", document),
            (
                "lines",
                JsonValue::Arr(run.lines.iter().cloned().map(text).collect()),
            ),
            (
                "error",
                match &run.error {
                    Some(e) => text(e.clone()),
                    None => JsonValue::Null,
                },
            ),
        ]),
        human,
        // Execution tools (run/record/telemetry) report a runtime
        // error as isError true while keeping partial lines;
        // analysis tools (repair/audit/diff/budget/replay) return
        // their report with ok:false and isError false, because
        // the report itself is the successful result (1.0.26).
        run.error.is_some(),
    )
}

/// `replay`: deterministic replay (see `proof::replay_recording`).
/// Divergence is `ok: false` structured content, not a tool error.
fn replay_tool(args: &JsonValue) -> JsonValue {
    let recording = match document_arg(args, "recording") {
        Ok(doc) => doc,
        Err(e) => return tool_error(e),
    };
    let prog = match load_from_arguments(args) {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    let check = crate::proof::replay_recording(&prog, &recording);
    let human = check.to_human();
    tool_result(check.to_json(), human, false)
}

/// `difftest`: seeded differential testing engine (1.0.16, see
/// `crate::difftest`). No program argument; generated programs
/// use only the `stdio` capability.
fn difftest_tool(args: &JsonValue) -> JsonValue {
    let mut config = crate::difftest::DifftestConfig::default();
    let int_arg = |key: &str, max: u64| -> Result<Option<u64>, String> {
        match args.get(key) {
            None => Ok(None),
            Some(JsonValue::Num(n)) if *n >= 0.0 && *n <= max as f64 && n.fract() == 0.0 => {
                Ok(Some(*n as u64))
            }
            Some(_) => Err(format!("difftest `{key}` must be an integer in 0..={max}")),
        }
    };
    match int_arg("seed", u64::MAX) {
        Ok(Some(seed)) => config.seed = seed,
        Ok(None) => {}
        Err(e) => return tool_error(e),
    }
    match int_arg("count", 100_000) {
        Ok(Some(count)) => config.count = count as usize,
        Ok(None) => {}
        Err(e) => return tool_error(e),
    }
    match int_arg("native", 1_000) {
        Ok(Some(native)) => config.native = native as usize,
        Ok(None) => {}
        Err(e) => return tool_error(e),
    }
    let report = crate::difftest::run_difftest(&config);
    let human = report.to_human();
    tool_result(report.to_json(), human, !report.ok())
}

/// `ownership`: static versioned-ownership evidence (1.0.18,
/// see `crate::ownership`). Analysis only.
fn ownership_tool(args: &JsonValue) -> JsonValue {
    let prog = match load_from_arguments(args) {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    match crate::ownership_report(&prog) {
        Ok(report) => {
            let human = format!(
                "ownership: {} owned buffer(s), {} snapshot(s), {} mutation(s); live-token discipline verified",
                report.buffers.len(),
                report.snapshots(),
                report.mutations()
            );
            let structured = obj(vec![
                ("ok", JsonValue::Bool(true)),
                ("ownership", report.to_json()),
            ]);
            tool_result(structured, human, false)
        }
        Err(e) => tool_error(e),
    }
}

/// `formal`: formal soundness verification for the 21-opcode
/// i64/bool core fragment (1.0.23, see `crate::formal`). Without
/// a supplied `proof`, generates a proof and re-validates it with
/// the independent checker; with one, checks it and never trusts
/// it. Outside the fragment is a structured result. Never
/// executes the interpreter; `eval` runs the reference semantics.
fn formal_tool(args: &JsonValue) -> JsonValue {
    let prog = match load_from_arguments(args) {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    let eval = match args.get("eval") {
        None => false,
        Some(JsonValue::Bool(b)) => *b,
        Some(_) => return tool_error("`eval` must be a boolean".into()),
    };
    if let Some(proof_arg) = args.get("proof") {
        let document = match proof_arg {
            JsonValue::Str(text) => match parse_json(text) {
                Ok(doc) => doc,
                Err(e) => return tool_error(format!("`proof` is not valid JSON: {e}")),
            },
            other => other.clone(),
        };
        let verdict = crate::formal::FormalProof::from_json(&document)
            .and_then(|proof| crate::formal::check_proof(&prog, &proof));
        return match verdict {
            Ok(mut report) => {
                match crate::formal::check_progress_lemmas() {
                    Ok(cases) => report.progress_cases_checked = cases,
                    Err(e) => return tool_error(e),
                }
                let mut structured = report.to_json();
                if let JsonValue::Obj(pairs) = &mut structured {
                    pairs.insert(0, ("ok".to_string(), JsonValue::Bool(true)));
                    pairs.push(("suppliedProof".to_string(), text("accepted")));
                }
                let human = format!(
                    "{}  supplied proof: ACCEPTED by the independent checker\n",
                    report.to_text()
                );
                tool_result(structured, human, false)
            }
            Err(e) => {
                let structured = obj(vec![
                    ("ok", JsonValue::Bool(false)),
                    ("eligible", JsonValue::Bool(false)),
                    ("status", text("proof_rejected")),
                    ("reason", text(e.clone())),
                ]);
                tool_result(
                    structured,
                    format!("formal: supplied proof REJECTED\n  reason: {e}\n"),
                    true,
                )
            }
        };
    }
    let assessment = crate::formal::assess(&prog);
    let mut structured = assessment.to_json();
    let mut human = assessment.to_text();
    if let JsonValue::Obj(pairs) = &mut structured {
        pairs.insert(0, ("ok".to_string(), JsonValue::Bool(assessment.eligible)));
        if let Some(proof) = &assessment.proof {
            pairs.push(("proof".to_string(), proof.to_json()));
        }
        if eval && assessment.eligible {
            match crate::formal::eval_core(&prog) {
                Ok(outcome) => {
                    human.push_str(&format!(
                        "  reference-semantics evaluation ({} step(s)):\n",
                        outcome.steps
                    ));
                    for line in &outcome.lines {
                        human.push_str(&format!("    {line}\n"));
                    }
                    if let Some(error) = &outcome.error {
                        human.push_str(&format!("    defined error: {error}\n"));
                    }
                    pairs.push(("evaluation".to_string(), outcome.to_json()));
                }
                Err(e) => return tool_error(e),
            }
        }
    }
    tool_result(structured, human, false)
}

/// `columnar`: columnar execution evidence (1.0.22, see
/// `crate::columnar`). Executes the query, never the program.
fn columnar_tool(args: &JsonValue) -> JsonValue {
    let filter = match args.get("where") {
        None => None,
        Some(JsonValue::Str(spec)) => match crate::parse_filter_spec(spec) {
            Ok(f) => Some(f),
            Err(e) => return tool_error(e),
        },
        Some(_) => return tool_error("`where` must be a string".into()),
    };
    let agg_spec = match args.get("agg") {
        None => None,
        Some(JsonValue::Str(spec)) => Some(spec.clone()),
        Some(_) => return tool_error("`agg` must be a string".into()),
    };
    let mut config = crate::ColumnarConfig::from_env();
    let table = if let Some(json) = args.get("json") {
        if args.get("source").is_some() || args.get("path").is_some() {
            return tool_error("pass exactly one of `json`, `source`, and `path`".into());
        }
        let JsonValue::Str(text) = json else {
            return tool_error("`json` must be a string".into());
        };
        if !config.enabled {
            let rows = match crate::parse_json(text) {
                Ok(rows) => rows,
                Err(e) => return tool_error(e),
            };
            let agg = match &agg_spec {
                Some(spec) => match crate::parse_aggregate_spec(spec) {
                    Ok(a) => a,
                    Err(e) => return tool_error(e),
                },
                None => crate::Aggregate::Count,
            };
            return match crate::query_json_rows(&rows, filter.as_ref(), &agg) {
                Ok(result) => {
                    let human = crate::columnar::query_text(filter.as_ref(), &agg, &result);
                    let structured = obj(vec![
                        ("ok", JsonValue::Bool(true)),
                        (
                            "columnar",
                            obj(vec![(
                                "queries",
                                JsonValue::Arr(vec![crate::columnar::query_json(
                                    filter.as_ref(),
                                    &agg,
                                    &result,
                                )]),
                            )]),
                        ),
                    ]);
                    tool_result(structured, human, false)
                }
                Err(e) => tool_error(e),
            };
        }
        match crate::ColumnTable::from_json_text(text) {
            Ok(t) => t,
            Err(e) => return tool_error(e),
        }
    } else {
        let prog = match load_from_arguments(args) {
            Ok(p) => p,
            Err(e) => return tool_error(e),
        };
        let hinted = crate::ColumnarConfig::from_schedule(&prog.schedule);
        config.batch_size = hinted.batch_size;
        config.workers = hinted.workers;
        crate::ColumnTable::from_program_arenas(&prog)
    };
    let aggregates: Vec<crate::Aggregate> = match &agg_spec {
        Some(spec) => match crate::parse_aggregate_spec(spec) {
            Ok(a) => vec![a],
            Err(e) => return tool_error(e),
        },
        None => {
            let mut all = vec![crate::Aggregate::Count];
            for name in table.column_names() {
                if matches!(
                    table.column_type(name),
                    Some(crate::ColumnType::F64 | crate::ColumnType::I64)
                ) {
                    all.push(crate::Aggregate::Sum(name.to_string()));
                    all.push(crate::Aggregate::Min(name.to_string()));
                    all.push(crate::Aggregate::Max(name.to_string()));
                    all.push(crate::Aggregate::Avg(name.to_string()));
                }
            }
            all
        }
    };
    let mut human = table.schema_text();
    let mut queries = Vec::new();
    for agg in &aggregates {
        match table.query_with_config(filter.as_ref(), agg, &config) {
            Ok(result) => {
                human.push_str(&crate::columnar::query_text(filter.as_ref(), agg, &result));
                queries.push(crate::columnar::query_json(filter.as_ref(), agg, &result));
            }
            Err(e) => return tool_error(e),
        }
    }
    let structured = obj(vec![
        ("ok", JsonValue::Bool(true)),
        (
            "columnar",
            obj(vec![
                ("schema", table.schema_json()),
                ("queries", JsonValue::Arr(queries)),
            ]),
        ),
    ]);
    tool_result(structured, human, false)
}

/// `telemetry`: run with opt-in per-instruction counts (1.0.16,
/// see `crate::run_with_telemetry`).
fn telemetry_tool(args: &JsonValue) -> JsonValue {
    let prog = match load_from_arguments(args) {
        Ok(prog) => prog,
        Err(e) => return tool_error(e),
    };
    let run = crate::run_with_telemetry(&prog);
    let human = format!(
        "{}telemetry: {} frame(s) executed{}",
        if run.lines.is_empty() {
            String::new()
        } else {
            format!("{}\n", run.lines.join("\n"))
        },
        run.telemetry.total_executed,
        match &run.error {
            Some(error) => format!("; error: {error}"),
            None => String::new(),
        }
    );
    let structured = obj(vec![
        ("ok", JsonValue::Bool(run.error.is_none())),
        (
            "lines",
            JsonValue::Arr(run.lines.iter().cloned().map(text).collect()),
        ),
        (
            "error",
            run.error.clone().map(text).unwrap_or(JsonValue::Null),
        ),
        ("telemetry", run.telemetry.to_json(&prog)),
    ]);
    tool_result(structured, human, run.error.is_some())
}

/// `autotune`: automatic hardware tuning (1.0.17, see
/// `crate::schedule`). No program argument; candidates are
/// verified against a scalar oracle before they can win.
fn autotune_tool(args: &JsonValue) -> JsonValue {
    let mut config = crate::schedule::AutotuneConfig::default();
    match args.get("budgetMs") {
        None => {}
        Some(JsonValue::Num(n)) if *n >= 0.0 && *n <= 60_000.0 && n.fract() == 0.0 => {
            config.budget = std::time::Duration::from_millis(*n as u64);
        }
        Some(_) => return tool_error("autotune `budgetMs` must be an integer in 0..=60000".into()),
    }
    match args.get("sizes") {
        None => {}
        Some(JsonValue::Arr(items)) => {
            let mut sizes = Vec::new();
            for item in items {
                match item {
                    JsonValue::Num(n) if *n >= 1.0 && *n <= 16_777_216.0 && n.fract() == 0.0 => {
                        sizes.push(*n as usize)
                    }
                    _ => {
                        return tool_error(
                            "autotune `sizes` entries must be integers in 1..=16777216".into(),
                        )
                    }
                }
            }
            if sizes.is_empty() {
                return tool_error("autotune `sizes` must not be empty".into());
            }
            config.sizes = sizes;
        }
        Some(_) => return tool_error("autotune `sizes` must be an array of integers".into()),
    }
    for (key, slot) in [
        ("deterministic", &mut config.deterministic),
        ("off", &mut config.off),
    ] {
        match args.get(key) {
            None => {}
            Some(JsonValue::Bool(b)) => *slot = *b,
            Some(_) => return tool_error(format!("autotune `{key}` must be a boolean")),
        }
    }
    let report = crate::schedule::run_autotune(&config);
    let human = format!(
        "autotune: cpu {} (width {}), tuning took {:.1} ms; {}",
        report.cpu,
        report.cpu_width,
        report.tuning_ms,
        report
            .sizes
            .iter()
            .map(|s| match &s.best {
                Some(best) => format!(
                    "size {} best [{}] {:.3} ms vs baseline {:.3} ms",
                    s.size,
                    if best.hint.to_spec().is_empty() {
                        "baseline".to_string()
                    } else {
                        best.hint.to_spec()
                    },
                    best.median_ms,
                    s.baseline_median_ms
                ),
                None => format!("size {} baseline {:.3} ms", s.size, s.baseline_median_ms),
            })
            .collect::<Vec<_>>()
            .join("; ")
    );
    tool_result(report.to_json(), human, false)
}

fn call_tool(name: &str, args: &JsonValue) -> Result<JsonValue, (i64, String)> {
    // Accept the pmd_ prefix as an alias; tools/list advertises the
    // short names.
    let name = name.strip_prefix("pmd_").unwrap_or(name);
    match name {
        "check" | "run" | "inspect" | "decompile" | "benchmark" => {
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
                "run" => {
                    let start = Instant::now();
                    let captured = crate::run_capturing(&prog);
                    match captured.result {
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
                                    (
                                        "durationMs",
                                        JsonValue::Num(
                                            start.elapsed().as_secs_f64() * 1000.0,
                                        ),
                                    ),
                                ]),
                                human,
                                false,
                            ))
                        }
                        Err(e) => {
                            // Keep partial stdout (1.0.26), like
                            // telemetry/record and the CLI: lines
                            // printed before the error are in
                            // structuredContent and the human text,
                            // with isError true.
                            let diag = diagnose_error(&e);
                            let mut fields = vec![
                                ("ok", JsonValue::Bool(false)),
                                (
                                    "lines",
                                    JsonValue::Arr(
                                        captured.lines.iter().cloned().map(text).collect(),
                                    ),
                                ),
                                ("error", text(e.clone())),
                                ("code", text(diag.code)),
                            ];
                            if let Some(frame) = diag.frame {
                                fields.push(("frame", JsonValue::Num(frame as f64)));
                            }
                            if let Some(line) = diag.line {
                                fields.push(("line", JsonValue::Num(line as f64)));
                            }
                            if let Some(hint) = &diag.hint {
                                fields.push(("hint", text(hint.clone())));
                            }
                            fields.push(("diagnostic", diagnostic_json(&diag)));
                            fields.push((
                                "durationMs",
                                JsonValue::Num(start.elapsed().as_secs_f64() * 1000.0),
                            ));
                            let human = if captured.lines.is_empty() {
                                e.clone()
                            } else {
                                format!("{}\n{e}", captured.lines.join("\n"))
                            };
                            Ok(tool_result(obj(fields), human, true))
                        }
                    }
                }
                "decompile" => {
                    let listing = decompile(&prog);
                    Ok(tool_result(
                        obj(vec![
                            ("ok", JsonValue::Bool(true)),
                            ("source", text(listing.clone())),
                            ("frames", JsonValue::Num(prog.frames.len() as f64)),
                            (
                                "capabilities",
                                JsonValue::Arr(
                                    cap::names(prog.caps).into_iter().map(text).collect(),
                                ),
                            ),
                            ("functions", function_summaries(&prog)),
                        ]),
                        listing,
                        false,
                    ))
                }
                "benchmark" => Ok(benchmark_tool(&prog, args)),
                _ => {
                    debug_assert_eq!(name, "inspect");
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
        "new" => Ok(new_tool(args)),
        "explain" => Ok(explain_tool(args)),
        "repair" => Ok(repair_tool(args)),
        "audit" => Ok(audit_tool(args)),
        "diff" => Ok(diff_tool(args)),
        "budget" => Ok(budget_tool(args)),
        "certify" => Ok(certify_tool(args)),
        "verify_cert" => Ok(verify_cert_tool(args)),
        "record" => Ok(record_tool(args)),
        "replay" => Ok(replay_tool(args)),
        "difftest" => Ok(difftest_tool(args)),
        "telemetry" => Ok(telemetry_tool(args)),
        "autotune" => Ok(autotune_tool(args)),
        "ownership" => Ok(ownership_tool(args)),
        "columnar" => Ok(columnar_tool(args)),
        "formal" => Ok(formal_tool(args)),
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
            format!(
                "unknown tool {other:?} (available: check, run, inspect, fmt, decompile, new, benchmark, explain, repair, audit, diff, budget, certify, verify_cert, record, replay, difftest, telemetry, autotune, ownership, columnar, formal)"
            ),
        )),
    }
}

// ---------------------------------------------------------------------
// Resources (Phase 8): bundled spec/docs/examples, read-only.
// ---------------------------------------------------------------------

struct Resource {
    uri: &'static str,
    name: &'static str,
    description: &'static str,
    mime: &'static str,
    text: &'static str,
}

const RESOURCES: &[Resource] = &[
    Resource {
        uri: "pmd://spec",
        name: "Pmd specification",
        description: "The full Pmd language specification (SPEC.md): binary format, verifier rules, assembler syntax, opcodes, packages, MCP/LSP/debugger.",
        mime: "text/markdown",
        text: include_str!("../SPEC.md"),
    },
    Resource {
        uri: "pmd://readme",
        name: "Pmd README",
        description: "Pmd overview, quick start, and status (README.md, English + Vietnamese).",
        mime: "text/markdown",
        text: include_str!("../README.md"),
    },
    Resource {
        uri: "pmd://llms",
        name: "Pmd llms.txt",
        description: "Short agent-facing summary of Pmd (llms.txt): language at a glance, CLI, MCP tools, web/Lambda contracts, honest limits.",
        mime: "text/plain",
        text: include_str!("../llms.txt"),
    },
    Resource {
        uri: "pmd://llms-full",
        name: "Pmd llms-full.txt",
        description: "Full agent-facing reference (llms-full.txt): mental model, layout rules, all 116 opcodes with capabilities, CLI, MCP, web/Lambda contracts, runnable examples.",
        mime: "text/plain",
        text: include_str!("../llms-full.txt"),
    },
    Resource {
        uri: "pmd://agents",
        name: "Pmd AGENTS.md",
        description: "How to write correct .pds as an AI agent (AGENTS.md): core syntax, capabilities, check/run/build workflow, common errors and fixes.",
        mime: "text/markdown",
        text: include_str!("../AGENTS.md"),
    },
    Resource {
        uri: "pmd://examples/hello",
        name: "Example: hello",
        description: "A function, a string, and vector dataflow over an arena.",
        mime: "text/plain",
        text: include_str!("../examples/hello.pds"),
    },
    Resource {
        uri: "pmd://examples/functions",
        name: "Example: functions",
        description: "Functions, bounded recursion, and mutual recursion.",
        mime: "text/plain",
        text: include_str!("../examples/functions.pds"),
    },
    Resource {
        uri: "pmd://examples/closures",
        name: "Example: closures, globals, result",
        description: "Closures with captures, module globals/constants, and result_i64 error handling.",
        mime: "text/plain",
        text: include_str!("../examples/closures.pds"),
    },
    Resource {
        uri: "pmd://examples/strings",
        name: "Example: strings",
        description: "String operations.",
        mime: "text/plain",
        text: include_str!("../examples/strings.pds"),
    },
    Resource {
        uri: "pmd://examples/arrays",
        name: "Example: arrays",
        description: "Bounded copy-on-write arrays.",
        mime: "text/plain",
        text: include_str!("../examples/arrays.pds"),
    },
    Resource {
        uri: "pmd://examples/json",
        name: "Example: JSON",
        description: "JSON parse/stringify and field access.",
        mime: "text/plain",
        text: include_str!("../examples/json.pds"),
    },
    Resource {
        uri: "pmd://examples/stdlib",
        name: "Example: stdlib",
        description: "Seeded random and time (capability-gated).",
        mime: "text/plain",
        text: include_str!("../examples/stdlib.pds"),
    },
    Resource {
        uri: "pmd://examples/loop",
        name: "Example: loop",
        description: "Counted loops and loop_index.",
        mime: "text/plain",
        text: include_str!("../examples/loop.pds"),
    },
    Resource {
        uri: "pmd://examples/agent/hello",
        name: "Agent example: hello",
        description: "Function, string building, bounded recursion, counted loop (examples/agent/hello.pds).",
        mime: "text/plain",
        text: include_str!("../examples/agent/hello.pds"),
    },
    Resource {
        uri: "pmd://examples/agent/web_handler",
        name: "Agent example: web handler",
        description: "Pmd Web handle contract: routing, JSON responses, pass-through (examples/agent/web_handler.pds).",
        mime: "text/plain",
        text: include_str!("../examples/agent/web_handler.pds"),
    },
    Resource {
        uri: "pmd://examples/agent/json_api",
        name: "Agent example: JSON API",
        description: "JSON parse/validate, safe field fallbacks, building a response (examples/agent/json_api.pds).",
        mime: "text/plain",
        text: include_str!("../examples/agent/json_api.pds"),
    },
    Resource {
        uri: "pmd://examples/agent/file_io",
        name: "Agent example: file I/O",
        description: "Capability-gated file write/append/read/exists (examples/agent/file_io.pds).",
        mime: "text/plain",
        text: include_str!("../examples/agent/file_io.pds"),
    },
];

fn opcodes_text() -> String {
    let mut out = format!(
        "Pmd opcode table ({} opcodes, toolchain {})\n\n",
        Op::ALL.len(),
        crate::VERSION
    );
    for op in Op::ALL {
        let cap = op.required_cap();
        if cap == 0 {
            out.push_str(&format!("{:#04x} {}\n", op.code(), op.name()));
        } else {
            out.push_str(&format!(
                "{:#04x} {} (requires cap {})\n",
                op.code(),
                op.name(),
                cap::names(cap).join(",")
            ));
        }
    }
    out
}

fn resources_list() -> JsonValue {
    let mut items: Vec<JsonValue> = RESOURCES
        .iter()
        .map(|r| {
            obj(vec![
                ("uri", text(r.uri)),
                ("name", text(r.name)),
                ("description", text(r.description)),
                ("mimeType", text(r.mime)),
            ])
        })
        .collect();
    items.push(obj(vec![
        ("uri", text("pmd://opcodes")),
        ("name", text("Pmd opcode table")),
        (
            "description",
            text("All opcodes with their byte codes and required capabilities, generated from the toolchain."),
        ),
        ("mimeType", text("text/plain")),
    ]));
    obj(vec![("resources", JsonValue::Arr(items))])
}

fn resources_read(params: &JsonValue) -> Result<JsonValue, (i64, String)> {
    let uri = params
        .get("uri")
        .and_then(|v| v.as_str())
        .ok_or((-32602, "resources/read requires a `uri` string".to_string()))?;
    let (mime, body) = if uri == "pmd://opcodes" {
        ("text/plain", opcodes_text())
    } else if let Some(resource) = RESOURCES.iter().find(|r| r.uri == uri) {
        (resource.mime, resource.text.to_string())
    } else {
        return Err((-32002, format!("resource not found: {uri}")));
    };
    Ok(obj(vec![(
        "contents",
        JsonValue::Arr(vec![obj(vec![
            ("uri", text(uri)),
            ("mimeType", text(mime)),
            ("text", text(body)),
        ])]),
    )]))
}

fn resource_templates_list() -> JsonValue {
    obj(vec![(
        "resourceTemplates",
        JsonValue::Arr(vec![obj(vec![
            ("uriTemplate", text("pmd://examples/{name}")),
            ("name", text("Bundled .pds example")),
            (
                "description",
                text("A bundled example program by name: hello, functions, closures, strings, arrays, json, stdlib, loop, agent/hello, agent/web_handler, agent/json_api, agent/file_io. Read it with resources/read."),
            ),
            ("mimeType", text("text/plain")),
        ])]),
    )])
}

// ---------------------------------------------------------------------
// Prompts (Phase 8)
// ---------------------------------------------------------------------

struct PromptArg {
    name: &'static str,
    description: &'static str,
    required: bool,
}

struct Prompt {
    name: &'static str,
    description: &'static str,
    args: &'static [PromptArg],
}

const PROMPTS: &[Prompt] = &[
    Prompt {
        name: "write-program",
        description: "Write a new Pmd (.pds) program for a task, grounded in the spec and examples.",
        args: &[
            PromptArg {
                name: "task",
                description: "What the program should do.",
                required: true,
            },
            PromptArg {
                name: "capabilities",
                description: "Comma-separated capabilities the program may declare (stdio, fs_read, fs_write, clock, random, ffi). Default: stdio.",
                required: false,
            },
        ],
    },
    Prompt {
        name: "review-program",
        description: "Review a Pmd (.pds) program for correctness, capability use, and limits.",
        args: &[PromptArg {
            name: "source",
            description: "The .pds source to review.",
            required: true,
        }],
    },
    Prompt {
        name: "explain-program",
        description: "Explain what a Pmd (.pds) program does, function by function.",
        args: &[PromptArg {
            name: "source",
            description: "The .pds source to explain.",
            required: true,
        }],
    },
    Prompt {
        name: "fix-program",
        description: "Fix a Pmd (.pds) program that fails to assemble, verify, or run.",
        args: &[
            PromptArg {
                name: "source",
                description: "The .pds source that fails.",
                required: true,
            },
            PromptArg {
                name: "error",
                description: "The assembler/verifier/runtime error message.",
                required: true,
            },
        ],
    },
];

fn prompts_list() -> JsonValue {
    obj(vec![(
        "prompts",
        JsonValue::Arr(
            PROMPTS
                .iter()
                .map(|prompt| {
                    obj(vec![
                        ("name", text(prompt.name)),
                        ("description", text(prompt.description)),
                        (
                            "arguments",
                            JsonValue::Arr(
                                prompt
                                    .args
                                    .iter()
                                    .map(|arg| {
                                        obj(vec![
                                            ("name", text(arg.name)),
                                            ("description", text(arg.description)),
                                            ("required", JsonValue::Bool(arg.required)),
                                        ])
                                    })
                                    .collect(),
                            ),
                        ),
                    ])
                })
                .collect(),
        ),
    )])
}

fn prompt_message(role: &str, body: String) -> JsonValue {
    obj(vec![
        ("role", text(role)),
        (
            "content",
            obj(vec![("type", text("text")), ("text", text(body))]),
        ),
    ])
}

fn prompts_get(params: &JsonValue) -> Result<JsonValue, (i64, String)> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or((-32602, "prompts/get requires a prompt `name`".to_string()))?;
    let prompt = PROMPTS.iter().find(|p| p.name == name).ok_or((
        -32602,
        format!(
            "unknown prompt {name:?} (available: {})",
            PROMPTS
                .iter()
                .map(|p| p.name)
                .collect::<Vec<_>>()
                .join(", ")
        ),
    ))?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| obj(vec![]));
    let arg = |key: &str| -> Option<String> {
        args.get(key)
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    };
    for required in prompt.args.iter().filter(|a| a.required) {
        if arg(required.name).is_none() {
            return Err((
                -32602,
                format!(
                    "prompt {name:?} requires argument {:?} ({})",
                    required.name, required.description
                ),
            ));
        }
    }
    let grounding = "Pmd is a fixed-frame binary language for AI agents; programs are \
        written in symbolic .pds source (SSA slots like %x, `fn name(lane) -> lane { ... }`, \
        capability declarations like `cap stdio`). Before writing code, read the MCP \
        resources pmd://agents, pmd://spec, and pmd://opcodes and at least one \
        pmd://examples/* program \
        (pmd://llms-full has the full reference). Verify your result with the `check` \
        tool and run it with the `run` tool; when a call fails, apply the structured \
        error code/position/hint, pass the error to the `explain` tool, or run the \
        `repair` tool for machine-readable patches. Use `audit` to check capability \
        grants against a policy, `budget` for static cost, and `diff` to compare two \
        program versions semantically.";
    let body = match name {
        "write-program" => format!(
            "{grounding}\n\nTask: {}\nAllowed capabilities: {}\n\nWrite the complete .pds \
             program, declare only the capabilities it needs, then check and run it with \
             the tools and show the final source plus its output.",
            arg("task").unwrap_or_default(),
            arg("capabilities").unwrap_or_else(|| "stdio".to_string())
        ),
        "review-program" => format!(
            "{grounding}\n\nReview this Pmd program for correctness, capability grants \
             (least privilege), call depth/budget limits, and error handling. Run `check` \
             on it first.\n\n```pds\n{}\n```",
            arg("source").unwrap_or_default()
        ),
        "explain-program" => format!(
            "{grounding}\n\nExplain what this Pmd program does: each function, the data \
             flow of main, its capabilities, and its expected output. Run `inspect` and \
             `run` to confirm.\n\n```pds\n{}\n```",
            arg("source").unwrap_or_default()
        ),
        _ => format!(
            "{grounding}\n\nThis Pmd program fails with:\n\n{}\n\nFix the program with the \
             smallest change that keeps its intent, then prove it with the `check` and \
             `run` tools and show the corrected source.\n\n```pds\n{}\n```",
            arg("error").unwrap_or_default(),
            arg("source").unwrap_or_default()
        ),
    };
    Ok(obj(vec![
        ("description", text(prompt.description)),
        (
            "messages",
            JsonValue::Arr(vec![prompt_message("user", body)]),
        ),
    ]))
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
            obj(vec![
                ("tools", obj(vec![("listChanged", JsonValue::Bool(false))])),
                (
                    "resources",
                    obj(vec![
                        ("subscribe", JsonValue::Bool(false)),
                        ("listChanged", JsonValue::Bool(false)),
                    ]),
                ),
                (
                    "prompts",
                    obj(vec![("listChanged", JsonValue::Bool(false))]),
                ),
            ]),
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
                "Pmd is a fixed-frame binary language for AI agents. Read pmd://agents, \
                 pmd://opcodes, and pmd://examples/* resources before writing .pds source \
                 (pmd://llms-full is the full reference, pmd://spec the specification). \
                 Use `check` to verify, `run` to execute, `inspect` for structure, `fmt` \
                 to format, `decompile` for the .pds listing of a .pd program, `new` to \
                 scaffold a project, `benchmark` to time interpreter vs native, and \
                 `explain` to explain a program or an error. Failed calls return a \
                 structured error code, frame/line position, and fix hint. Prompts: \
                 write-program, review-program, explain-program, fix-program.",
            ),
        ),
    ])
}

/// Handle one JSON-RPC message. Returns the response line to write, or
/// `None` for notifications. Batch arrays are handled element-wise.
#[cold]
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
        let responses: Vec<JsonValue> = items.iter().filter_map(handle_one).collect();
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
            return Some(error_response(
                id,
                -32600,
                "invalid request: missing method",
            ))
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
        "resources/list" => Ok(resources_list()),
        "resources/read" => resources_read(&params),
        "resources/templates/list" => Ok(resource_templates_list()),
        "prompts/list" => Ok(prompts_list()),
        "prompts/get" => prompts_get(&params),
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
