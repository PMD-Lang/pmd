//! LSP server over stdio (Phase 5 diagnostics/formatting; Phase 8
//! completion/hover/definition), written from scratch on the public
//! Language Server Protocol wire format (`Content-Length`-framed
//! JSON-RPC 2.0).
//!
//! Run it with `pmd lsp`. What is implemented, and only this:
//!
//! - `initialize` / `initialized` — capabilities: full document sync,
//!   document formatting, completion, hover, definition.
//! - `textDocument/didOpen` / `didChange` (full sync) / `didClose` —
//!   documents are tracked and checked on every change; assemble /
//!   verify failures are published as `textDocument/publishDiagnostics`
//!   (the line is taken from the assembler's `line N:` prefix when
//!   present, else line 0). `use <package>` imports resolve against
//!   the nearest `pmd.toml`, as with `pmd check`.
//! - `textDocument/formatting` — one full-document edit with the
//!   canonical formatter output (empty when already formatted or when
//!   the document does not format, e.g. unbalanced braces).
//! - `textDocument/completion` — keywords, capabilities, lanes, all
//!   opcodes, functions/globals/labels/slots defined in the document,
//!   and functions from `use`d packages (resolved through the project
//!   manifest; git/registry packages must already be installed — the
//!   LSP never fetches).
//! - `textDocument/hover` — function signatures (document or
//!   package), opcode docs with byte code and required capability,
//!   slot/global/label definitions, keyword/capability/lane docs.
//! - `textDocument/definition` — function definitions in the document
//!   or in a package entry file, slot/global/label definitions, and
//!   `use <package>` jumps to the package entry.
//! - `shutdown` / `exit` — the standard lifecycle; `exit` before
//!   `shutdown` exits nonzero, per the protocol.
//!
//! Positions follow the LSP convention (UTF-16 code units).
//! Package info is resolved once per project root per server session
//! (restart the server after `pmd install` changes dependencies).
//! Not implemented (roadmap): rename, references, incremental sync,
//! workspace symbols, signature help.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use crate::formatter::format_source;
use crate::pkg::{
    assemble_source, file_url_to_path_string, find_project_root, has_imports,
    path_string_to_file_url, resolved_package_entries,
};
use crate::{assemble, cap, parse_json, stringify_json, JsonValue, Lane, Op};

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn text(s: impl Into<String>) -> JsonValue {
    JsonValue::Str(s.into())
}

fn num(n: usize) -> JsonValue {
    JsonValue::Num(n as f64)
}

fn range(line: usize, start: usize, end: usize) -> JsonValue {
    obj(vec![
        (
            "start",
            obj(vec![("line", num(line)), ("character", num(start))]),
        ),
        (
            "end",
            obj(vec![("line", num(line)), ("character", num(end))]),
        ),
    ])
}

/// Diagnostics for one document: empty when it assembles and verifies.
pub fn diagnostics_for(source: &str) -> Vec<JsonValue> {
    diagnostics_inner(source, None)
}

fn diagnostics_inner(source: &str, uri: Option<&str>) -> Vec<JsonValue> {
    let result = if has_imports(source) {
        match uri.and_then(uri_to_path).and_then(|path| {
            path.parent()
                .and_then(find_project_root)
                .map(|root| (root, ()))
        }) {
            Some((root, ())) => assemble_source(source, Some(&root)),
            None => assemble(source),
        }
    } else {
        assemble(source)
    };
    match result {
        Ok(_) => Vec::new(),
        Err(message) => {
            // Assembler errors look like "line 12: ..."; verifier
            // errors name a frame and, when the frame came from this
            // source, carry "(source line 12)".
            let diag = crate::diagnose_error(&message);
            let line = diag.line.map(|n| n.saturating_sub(1)).unwrap_or(0);
            let line_len = source
                .lines()
                .nth(line)
                .map(|l| l.encode_utf16().count())
                .unwrap_or(0);
            vec![obj(vec![
                ("range", range(line, 0, line_len)),
                ("severity", num(1)), // Error
                ("code", text(diag.code)),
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
                    JsonValue::Arr(diagnostics_inner(source, Some(uri))),
                ),
            ]),
        ),
    ])
}

// ---------------------------------------------------------------------
// Source scanning (functions, globals, labels, slots, uses)
// ---------------------------------------------------------------------

#[derive(Clone, Debug)]
struct FnDef {
    name: String,
    /// e.g. `fn fact(i64) -> i64`
    signature: String,
    line: usize,
    name_start: usize, // UTF-16 units
    name_end: usize,
}

#[derive(Clone, Debug)]
struct NamedDef {
    name: String,
    /// The defining line, trimmed.
    detail: String,
    line: usize,
    name_start: usize,
    name_end: usize,
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Code part of a line (comment stripped, strings kept simple: a `#`
/// inside a string literal on a definition line is not expected).
fn code_part(line: &str) -> &str {
    match line.find('#') {
        Some(idx) => &line[..idx],
        None => line,
    }
}

fn parse_fn_defs(source: &str) -> Vec<FnDef> {
    let mut out = Vec::new();
    for (ln, raw) in source.lines().enumerate() {
        let code = code_part(raw).trim();
        let Some(rest) = code.strip_prefix("fn ") else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            continue;
        }
        let signature = code.trim_end_matches('{').trim().to_string();
        let name_byte = raw.find(&name).unwrap_or(0);
        out.push(FnDef {
            name_start: utf16_len(&raw[..name_byte]),
            name_end: utf16_len(&raw[..name_byte]) + utf16_len(&name),
            name,
            signature,
            line: ln,
        });
    }
    out
}

fn parse_named_defs(source: &str, keyword: &str) -> Vec<NamedDef> {
    let mut out = Vec::new();
    for (ln, raw) in source.lines().enumerate() {
        let code = code_part(raw).trim();
        let Some(rest) = code.strip_prefix(keyword).and_then(|r| r.strip_prefix(' ')) else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() {
            continue;
        }
        let name_byte = raw.find(&name).unwrap_or(0);
        out.push(NamedDef {
            name_start: utf16_len(&raw[..name_byte]),
            name_end: utf16_len(&raw[..name_byte]) + utf16_len(&name),
            name,
            detail: code.trim_end_matches(':').trim().to_string(),
            line: ln,
        });
    }
    out
}

/// `%name = ...` slot definitions with their line.
fn parse_slot_defs(source: &str) -> Vec<NamedDef> {
    let mut out = Vec::new();
    for (ln, raw) in source.lines().enumerate() {
        let code = code_part(raw).trim();
        let Some(rest) = code.strip_prefix('%') else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.is_empty() || !rest[name.len()..].trim_start().starts_with('=') {
            continue;
        }
        let name_byte = raw.find('%').unwrap_or(0);
        out.push(NamedDef {
            name_start: utf16_len(&raw[..name_byte]),
            name_end: utf16_len(&raw[..name_byte]) + 1 + utf16_len(&name),
            name,
            detail: code.to_string(),
            line: ln,
        });
    }
    out
}

/// The word at an LSP position, with its UTF-16 range. A leading
/// `%` is included for slot references.
fn word_at(source: &str, line: usize, character: usize) -> Option<(String, usize, usize)> {
    let raw = source.lines().nth(line)?;
    // Convert the UTF-16 offset to a char index.
    let mut utf16 = 0usize;
    let mut char_idx = raw.chars().count();
    for (i, c) in raw.chars().enumerate() {
        if utf16 >= character {
            char_idx = i;
            break;
        }
        utf16 += c.len_utf16();
        if utf16 > character {
            char_idx = i;
            break;
        }
    }
    let chars: Vec<char> = raw.chars().collect();
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut start = char_idx.min(chars.len());
    // If the cursor is just past a word, step into it.
    if start == chars.len() || !is_word(chars[start]) {
        if start > 0 && is_word(chars[start - 1]) {
            start -= 1;
        } else if start < chars.len() && chars[start] == '%' {
            // Cursor on the % itself.
        } else {
            return None;
        }
    }
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    let mut end = start;
    while end < chars.len() && is_word(chars[end]) {
        end += 1;
    }
    if start == end {
        return None;
    }
    let mut word: String = chars[start..end].iter().collect();
    let mut start_utf16 = utf16_len(&chars[..start].iter().collect::<String>());
    if start > 0 && chars[start - 1] == '%' {
        word = format!("%{word}");
        start_utf16 -= 1;
    }
    let end_utf16 = utf16_len(&chars[..end].iter().collect::<String>());
    Some((word, start_utf16, end_utf16))
}

/// LSP document URI -> filesystem path. Canonical drive, UNC, and
/// POSIX file URIs decode to the matching path; malformed Windows
/// spellings (backslashes, verbatim prefix) are accepted too. See
/// `pkg::file_url_to_path_string`.
fn uri_to_path(uri: &str) -> Option<PathBuf> {
    file_url_to_path_string(uri).map(PathBuf::from)
}

/// Filesystem path -> LSP document URI. A canonicalized Windows
/// package path (verbatim prefix, backslashes) becomes a
/// `file:///C:/...` URI with forward slashes and an unencoded
/// drive colon -- never percent-encoded backslashes, which no
/// client can open. See `pkg::path_string_to_file_url`.
fn path_to_uri(path: &Path) -> String {
    path_string_to_file_url(&path.to_string_lossy())
}

#[derive(Clone)]
struct PackageFn {
    package: String,
    entry_uri: String,
    def: FnDef,
}

#[derive(Clone, Default)]
struct PackageInfo {
    functions: Vec<PackageFn>,
    /// package name -> entry file URI
    entries: HashMap<String, String>,
}

const KEYWORDS: &[(&str, &str)] = &[
    ("cap", "declare capabilities, e.g. `cap stdio, random`"),
    (
        "fn",
        "function definition: `fn name(lane, ...) -> lane { ... }`",
    ),
    ("use", "import a package: `use <package>`"),
    ("loop", "counted loop: `loop %count { ... }`"),
    ("label", "jump label: `label name:` (forward jumps only)"),
    ("limit", "`limit call_depth N` / `limit call_budget N`"),
    (
        "arena",
        "vector arena declaration: `arena a0 f64 N gen ...`",
    ),
    ("global", "mutable module global: `global name lane init`"),
    ("const", "module constant: `const name lane init`"),
    (
        "captures",
        "closure capture lanes: `fn f(i64) -> i64 captures(i64)`",
    ),
];

const CAP_DOCS: &[(&str, &str)] = &[
    ("stdio", "capability: print_* ops"),
    ("fs_read", "capability: file_read_str / file_exists"),
    ("fs_write", "capability: file_write_str / file_append_str"),
    ("net", "capability: network (HTTP handler runtime)"),
    ("clock", "capability: time_now_ms"),
    ("random", "capability: seeded random ops"),
    (
        "ffi",
        "capability: C-ABI FFI (ffi_call_i64 / ffi_call_str); full native trust boundary",
    ),
];

fn op_doc(name: &str) -> &'static str {
    match name {
        "const_f64" | "const_i64" | "const_bool" | "const_str" | "const_bytes" => {
            "constant literal"
        }
        "load_arena" => "load an arena as a vec_f64",
        "add_f" | "sub_f" | "mul_f" | "div_f" | "neg_f" => "f64 arithmetic (scalar or vector)",
        "add_i" | "sub_i" | "mul_i" | "div_i" => "checked i64 arithmetic",
        "cmp_gt_f" | "cmp_lt_f" | "cmp_eq_f" => "f64 comparison",
        "cmp_gt_i" | "cmp_lt_i" | "cmp_eq_i" => "i64 comparison",
        "select" => "select by bool mask (scalar or vector)",
        "select_zero" => "zero elements where the mask is false",
        "reduce_sum" => "sum a vec_f64 to an f64",
        "reduce_count" => "count true elements of a vec_bool",
        "assert_finite" => "fail unless the f64 is finite",
        "print_f" | "print_i" | "print_str" | "print_bool" => "print a value (cap stdio)",
        "jump_if_false" => "forward jump to a label when false",
        "loop_start" | "loop_end" => "counted loop bounds (assembler: `loop %n { ... }`)",
        "loop_index" => "current loop index (i64)",
        "param" => "function parameter by index",
        "arg" | "arg_push" => "build a call argument list",
        "call" => "call a function by name",
        "return" => "return a value from the function",
        "str_len" | "bytes_len" => "length in bytes",
        "str_concat" | "bytes_concat" => "concatenate",
        "str_eq" | "bytes_eq" => "equality",
        "str_cmp" => "lexicographic compare (-1/0/1)",
        "str_to_bytes" | "bytes_to_str" => "convert str <-> bytes (UTF-8 checked)",
        "i64_to_str" | "f64_to_str" => "format a number as str",
        "str_to_i64" | "str_to_f64" => "parse a number from str",
        "str_slice" | "bytes_slice" => "slice by byte range",
        "bytes_get" => "byte at index (i64)",
        "str_contains" | "str_starts_with" | "str_ends_with" => "substring test",
        "str_index_of" => "byte index of first occurrence (-1 when absent)",
        "array_i64_new" | "array_f64_new" => "new bounded array",
        "array_len" => "array length",
        "array_i64_get" | "array_f64_get" => "array element (bounds-checked)",
        "array_i64_set" | "array_f64_set" => "copy-on-write array update",
        "i64_to_f64" | "f64_to_i64" => "numeric conversion (f64_to_i64 truncates, range-checked)",
        "not_bool" | "and_bool" | "or_bool" => "bool logic",
        "json_parse" => "parse JSON text",
        "json_stringify" => "serialize JSON to text",
        "json_type" => "JSON value type name",
        "json_get" | "json_at" => "JSON object field / array element",
        "json_len" => "JSON array/object/string length",
        "json_as_i64" | "json_as_f64" | "json_as_str" | "json_as_bool" => {
            "extract a typed value from JSON"
        }
        "json_null" | "json_from_i64" | "json_from_f64" | "json_from_str" | "json_from_bool" => {
            "build a JSON value"
        }
        "json_push" | "json_set" => "copy-on-write JSON array push / object set",
        "json_valid" => "is this text valid JSON?",
        "time_now_ms" => "wall clock milliseconds (cap clock)",
        "random_seed" | "random_next_i64" | "random_range" | "random_f64" => {
            "seeded deterministic random (cap random)"
        }
        "file_read_str" | "file_exists" => "read a file (cap fs_read)",
        "file_write_str" | "file_append_str" => "write a file (cap fs_write)",
        "closure_new" => "make a closure from a capturing function",
        "capture" => "captured value by index (inside a capturing function)",
        "call_closure" => "call a closure value",
        "global_get" | "global_set" => "module global/constant access",
        "result_ok" | "result_err" => "build a result_i64",
        "result_is_ok" | "result_unwrap" | "result_unwrap_or" | "result_err_msg" => {
            "inspect a result_i64"
        }
        "result_try" => "unwrap or propagate the error as this function's return",
        "ffi_call_i64" | "ffi_call_str" => "C-ABI FFI call (cap ffi)",
        _ => "Pmd opcode",
    }
}

pub struct LspServer {
    documents: HashMap<String, String>,
    shutdown_requested: bool,
    pub exit_code: i32,
    /// Package info cached per project root (one resolve per session).
    package_cache: HashMap<PathBuf, PackageInfo>,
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
            package_cache: HashMap::new(),
        }
    }

    fn package_info(&mut self, uri: &str) -> PackageInfo {
        let Some(root) = uri_to_path(uri)
            .and_then(|path| path.parent().map(|d| d.to_path_buf()))
            .and_then(|dir| find_project_root(&dir))
        else {
            return PackageInfo::default();
        };
        if let Some(info) = self.package_cache.get(&root) {
            return info.clone();
        }
        let mut info = PackageInfo::default();
        if let Ok(packages) = resolved_package_entries(&root) {
            for package in packages {
                let entry_uri = path_to_uri(&package.entry);
                info.entries.insert(package.name.clone(), entry_uri.clone());
                if let Ok(source) = std::fs::read_to_string(&package.entry) {
                    for def in parse_fn_defs(&source) {
                        info.functions.push(PackageFn {
                            package: package.name.clone(),
                            entry_uri: entry_uri.clone(),
                            def,
                        });
                    }
                }
            }
        }
        self.package_cache.insert(root, info.clone());
        info
    }

    fn position(params: &JsonValue) -> (String, usize, usize) {
        let uri = params
            .get("textDocument")
            .and_then(|d| d.get("uri"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let pos = params.get("position");
        let get = |key: &str| match pos.and_then(|p| p.get(key)) {
            Some(JsonValue::Num(n)) if *n >= 0.0 => *n as usize,
            _ => 0,
        };
        (uri, get("line"), get("character"))
    }

    fn completion(&mut self, uri: &str) -> JsonValue {
        // CompletionItem kinds: 14 Keyword, 3 Function, 6 Variable,
        // 21 Constant, 9 Module, 11 Unit (lanes/caps).
        let mut items: Vec<JsonValue> = Vec::new();
        let mut seen: HashSet<(String, usize)> = HashSet::new();
        let mut push = |items: &mut Vec<JsonValue>, label: &str, kind: usize, detail: String| {
            if seen.insert((label.to_string(), kind)) {
                items.push(obj(vec![
                    ("label", text(label)),
                    ("kind", num(kind)),
                    ("detail", text(detail)),
                ]));
            }
        };
        for (word, doc) in KEYWORDS {
            push(&mut items, word, 14, doc.to_string());
        }
        for (word, doc) in CAP_DOCS {
            push(&mut items, word, 11, doc.to_string());
        }
        for lane in [
            Lane::F64,
            Lane::I64,
            Lane::Bool,
            Lane::VecF64,
            Lane::VecBool,
            Lane::Str,
            Lane::Bytes,
            Lane::ArrI64,
            Lane::ArrF64,
            Lane::Json,
            Lane::Args,
            Lane::Closure,
            Lane::ResultI64,
        ] {
            push(&mut items, lane.name(), 11, "type lane".to_string());
        }
        for op in Op::ALL {
            let required = op.required_cap();
            let detail = if required == 0 {
                format!("{:#04x} {}", op.code(), op_doc(op.name()))
            } else {
                format!(
                    "{:#04x} {} (cap {})",
                    op.code(),
                    op_doc(op.name()),
                    cap::names(required).join(",")
                )
            };
            push(&mut items, op.name(), 14, detail);
        }
        if let Some(source) = self.documents.get(uri).cloned() {
            for def in parse_fn_defs(&source) {
                push(&mut items, &def.name, 3, def.signature.clone());
            }
            for def in parse_named_defs(&source, "global") {
                push(&mut items, &def.name, 6, def.detail.clone());
            }
            for def in parse_named_defs(&source, "const") {
                push(&mut items, &def.name, 21, def.detail.clone());
            }
            for def in parse_named_defs(&source, "label") {
                push(&mut items, &def.name, 6, format!("label {}", def.name));
            }
            for def in parse_slot_defs(&source) {
                push(&mut items, &format!("%{}", def.name), 6, def.detail.clone());
            }
        }
        let info = self.package_info(uri);
        for package in info.entries.keys() {
            push(&mut items, package, 9, format!("package (use {package})"));
        }
        for func in &info.functions {
            push(
                &mut items,
                &func.def.name,
                3,
                format!("{} (package {})", func.def.signature, func.package),
            );
        }
        obj(vec![
            ("isIncomplete", JsonValue::Bool(false)),
            ("items", JsonValue::Arr(items)),
        ])
    }

    fn hover(&mut self, uri: &str, line: usize, character: usize) -> JsonValue {
        let Some(source) = self.documents.get(uri).cloned() else {
            return JsonValue::Null;
        };
        let Some((word, start, end)) = word_at(&source, line, character) else {
            return JsonValue::Null;
        };
        let markdown = |body: String| {
            obj(vec![
                (
                    "contents",
                    obj(vec![("kind", text("markdown")), ("value", text(body))]),
                ),
                ("range", range(line, start, end)),
            ])
        };
        if let Some(slot) = word.strip_prefix('%') {
            if let Some(def) = parse_slot_defs(&source)
                .into_iter()
                .filter(|d| d.name == slot)
                .min_by_key(|d| (d.line > line, line.abs_diff(d.line)))
            {
                return markdown(format!(
                    "```pds\n{}\n```\nslot `%{}` defined at line {}",
                    def.detail,
                    slot,
                    def.line + 1
                ));
            }
            return JsonValue::Null;
        }
        if let Some(def) = parse_fn_defs(&source).into_iter().find(|d| d.name == word) {
            return markdown(format!(
                "```pds\n{}\n```\nfunction defined in this file at line {}",
                def.signature,
                def.line + 1
            ));
        }
        let info = self.package_info(uri);
        if let Some(func) = info.functions.iter().find(|f| f.def.name == word) {
            return markdown(format!(
                "```pds\n{}\n```\nfunction from package `{}` ({})",
                func.def.signature, func.package, func.entry_uri
            ));
        }
        if let Some(entry) = info.entries.get(&word) {
            return markdown(format!("package `{word}` — entry {entry}"));
        }
        for (keyword, doc) in KEYWORDS {
            if *keyword == word {
                return markdown(format!("**{word}** — {doc}"));
            }
        }
        for (cap_name, doc) in CAP_DOCS {
            if *cap_name == word {
                return markdown(format!("**{word}** — {doc}"));
            }
        }
        if let Some(op) = Op::from_name(&word) {
            let required = op.required_cap();
            let cap_note = if required == 0 {
                String::new()
            } else {
                format!("; requires `cap {}`", cap::names(required).join(", "))
            };
            return markdown(format!(
                "**{}** — {} (opcode {:#04x}{})",
                op.name(),
                op_doc(op.name()),
                op.code(),
                cap_note
            ));
        }
        for (keyword, what) in [("global", "module global"), ("const", "module constant")] {
            if let Some(def) = parse_named_defs(&source, keyword)
                .into_iter()
                .find(|d| d.name == word)
            {
                return markdown(format!(
                    "```pds\n{}\n```\n{} defined at line {}",
                    def.detail,
                    what,
                    def.line + 1
                ));
            }
        }
        if let Some(def) = parse_named_defs(&source, "label")
            .into_iter()
            .find(|d| d.name == word)
        {
            return markdown(format!("label `{word}` at line {}", def.line + 1));
        }
        if [
            "f64",
            "i64",
            "bool",
            "vec_f64",
            "vec_bool",
            "str",
            "bytes",
            "arr_i64",
            "arr_f64",
            "json",
            "args",
            "closure",
            "result_i64",
        ]
        .contains(&word.as_str())
        {
            return markdown(format!("**{word}** — type lane"));
        }
        JsonValue::Null
    }

    fn definition(&mut self, uri: &str, line: usize, character: usize) -> JsonValue {
        let Some(source) = self.documents.get(uri).cloned() else {
            return JsonValue::Null;
        };
        let Some((word, _, _)) = word_at(&source, line, character) else {
            return JsonValue::Null;
        };
        let location = |target_uri: &str, def_line: usize, start: usize, end: usize| {
            obj(vec![
                ("uri", text(target_uri)),
                ("range", range(def_line, start, end)),
            ])
        };
        if let Some(slot) = word.strip_prefix('%') {
            // Prefer the nearest definition at or before the cursor
            // (slot names may repeat across functions).
            let defs: Vec<NamedDef> = parse_slot_defs(&source)
                .into_iter()
                .filter(|d| d.name == slot)
                .collect();
            let chosen = defs
                .iter()
                .filter(|d| d.line <= line)
                .max_by_key(|d| d.line)
                .or_else(|| defs.first());
            return match chosen {
                Some(def) => location(uri, def.line, def.name_start, def.name_end),
                None => JsonValue::Null,
            };
        }
        if let Some(def) = parse_fn_defs(&source).into_iter().find(|d| d.name == word) {
            return location(uri, def.line, def.name_start, def.name_end);
        }
        for keyword in ["global", "const", "label"] {
            if let Some(def) = parse_named_defs(&source, keyword)
                .into_iter()
                .find(|d| d.name == word)
            {
                return location(uri, def.line, def.name_start, def.name_end);
            }
        }
        let info = self.package_info(uri);
        if let Some(func) = info.functions.iter().find(|f| f.def.name == word) {
            return location(
                &func.entry_uri,
                func.def.line,
                func.def.name_start,
                func.def.name_end,
            );
        }
        if let Some(entry) = info.entries.get(&word) {
            return location(entry, 0, 0, 0);
        }
        JsonValue::Null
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
                                    ("documentFormattingProvider", JsonValue::Bool(true)),
                                    (
                                        "completionProvider",
                                        obj(vec![(
                                            "triggerCharacters",
                                            JsonValue::Arr(vec![text("%"), text(" ")]),
                                        )]),
                                    ),
                                    ("hoverProvider", JsonValue::Bool(true)),
                                    ("definitionProvider", JsonValue::Bool(true)),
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
                    if let (Some(uri), Some(source)) = (
                        doc.get("uri").and_then(|v| v.as_str()),
                        doc.get("text").and_then(|v| v.as_str()),
                    ) {
                        self.documents.insert(uri.to_string(), source.to_string());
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
                                let last_char = lines.last().map(|l| utf16_len(l)).unwrap_or(0);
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
                                                obj(vec![("line", num(0)), ("character", num(0))]),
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
            "textDocument/completion" => {
                if let Some(id) = &id {
                    let (uri, _, _) = Self::position(&params);
                    let result = self.completion(&uri);
                    respond(&mut out, id, result);
                }
            }
            "textDocument/hover" => {
                if let Some(id) = &id {
                    let (uri, line, character) = Self::position(&params);
                    let result = self.hover(&uri, line, character);
                    respond(&mut out, id, result);
                }
            }
            "textDocument/definition" => {
                if let Some(id) = &id {
                    let (uri, line, character) = Self::position(&params);
                    let result = self.definition(&uri, line, character);
                    respond(&mut out, id, result);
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
                                ("message", text(format!("method not found: {method}"))),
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
    let text = String::from_utf8(buf).map_err(|_| "lsp: message is not valid UTF-8".to_string())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_uri_round_trip() {
        // Canonical URI from a canonicalized (verbatim) Windows path.
        assert_eq!(
            path_string_to_file_url(r"\\?\C:\Users\runner\mathlib\src\lib.pds"),
            "file:///C:/Users/runner/mathlib/src/lib.pds"
        );
        assert_eq!(
            uri_to_path("file:///C:/Users/runner/app/src/main.pds"),
            Some(PathBuf::from("C:/Users/runner/app/src/main.pds"))
        );
        // Percent-decoding and malformed spellings from older tools.
        assert_eq!(
            uri_to_path("file:///C:/a%20b/main.pds"),
            Some(PathBuf::from("C:/a b/main.pds"))
        );
        assert_eq!(
            uri_to_path(r"file://C:\Users\runner\main.pds"),
            Some(PathBuf::from("C:/Users/runner/main.pds"))
        );
        assert_eq!(
            uri_to_path("file:///srv/app/main.pds"),
            Some(PathBuf::from("/srv/app/main.pds"))
        );
        assert_eq!(uri_to_path("untitled:Untitled-1"), None);
    }
}
