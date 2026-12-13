//! Pmd clean-room core (Phase 2).
//!
//! An original, from-scratch design by Pham Van Thuong: fixed 16-byte
//! instruction frames forming an SSA graph, a static verifier, a symbolic
//! assembler, and an interpreter. The binary layout, opcode numbering,
//! assembler syntax, and implementation in this crate were designed for
//! this project; only general computer-science concepts are used
//! (SSA form, static verification, capability masks, linear dataflow).
//!
//! Phase 2 adds functions with parameters/returns and bounded recursion,
//! strings/bytes, bounded arrays, and a core stdlib (JSON, time, seeded
//! random, capability-gated file I/O). Phase 3 adds AOT native code
//! generation for Linux x86_64 and AArch64 (see `aot`). Phase 4 adds an
//! HTTP/1.1 server runtime (see `http`) whose routing/handler logic is a
//! `handle` function written in Pmd itself. Phase 5 adds the ecosystem:
//! an MCP server over stdio (see `mcp`), a local-path package manager
//! with a checksum lockfile (see `pkg`), a `.pds` formatter and a
//! minimal LSP server (see `formatter`, `lsp`), and an AWS Lambda custom
//! runtime (see `lambda`). Phase 6 completes the AOT compiler: all
//! 98 opcodes compile to native code on x86_64 and AArch64, with the
//! 50 host-operation opcodes (strings/bytes, JSON, file/time/random,
//! `print_str`, routing helpers) calling an embedded native runtime
//! library (see `aot` and `runtime/pmd_rt.rs`). Phase 7 adds closures
//! with captures, module globals/constants, structured `result_i64`
//! error handling with `result_try` propagation, and capability-gated
//! C-ABI FFI (`ffi` capability); the HTTP runtime gains keep-alive,
//! custom handler headers, chunked bodies, and gzip. Phase 8 grows
//! the ecosystem without new opcodes (AOT coverage stays 116/116):
//! a package registry (index + immutable published versions) and git
//! dependencies beside path dependencies (see `pkg`), MCP resources
//! and prompts (see `mcp`), LSP completion/hover/definition (see
//! `lsp`), and an interactive frame debugger/tracer (see `debug`).
//! 1.0.3 adds agent-facing program analysis (see `agent`): a repair
//! loop that returns machine-readable patches for broken programs, a
//! capability audit with policy verdicts for CI, a canonical semantic
//! fingerprint/diff of the frame graph, and static budget estimation
//! — each exposed as a CLI subcommand and an MCP tool. See SPEC.md.

pub mod agent;
pub mod aot;
pub mod columnar;
pub mod debug;
pub mod difftest;
pub mod formal;
#[path = "fmt.rs"]
pub mod formatter;
pub mod http;
pub mod lambda;
pub mod lsp;
pub mod mcp;
pub mod ownership;
pub mod pkg;
pub mod proof;
pub mod scaffold;
pub mod schedule;
pub mod zonemap;

/// Toolchain version (the crate version), reported by `pmd --version`,
/// the MCP server, and the LSP server.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use aot::{aot_supported_op, compile_aot, regalloc_stats, AotTarget, RegAllocStats};
pub use columnar::{
    parse_aggregate_spec, parse_filter_spec, query_json_rows, AggValue, Aggregate, ColumnTable,
    ColumnType, ColumnarConfig, ColumnarStats, Filter, QueryResult, Scalar,
};
pub use ownership::{ownership_report, OwnedVec, OwnershipReport, OwnershipToken};
pub use schedule::{EffectiveSchedule, Fusion, Locality, ScheduleHint};
pub use zonemap::{zonemap_report, Predicate, ScanStats, ZoneBlock, ZoneMap, ZoneMapReport};

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

pub const MAGIC: &[u8; 4] = b"PMDC";
pub const VERSION_MAJOR: u16 = 1;
/// Format 1.1 adds a string pool, a function table, and call limits in
/// previously reserved header fields. Format 1.2 (Phase 7) uses the
/// function-descriptor reserved bytes for capture lanes, adds a globals
/// table (count in the last header field), and new opcodes/lanes.
/// Decoders accept 1.0, 1.1, and 1.2; older bodies decode with empty
/// captures/globals.
pub const VERSION_MINOR: u16 = 2;
pub const HEADER_LEN: usize = 64;
pub const FRAME_LEN: usize = 16;

pub const MAX_PARAMS: usize = 8;
pub const DEFAULT_CALL_DEPTH: u32 = 64;
pub const MAX_CALL_DEPTH_LIMIT: u32 = 256;
pub const DEFAULT_CALL_BUDGET: u32 = 10_000;
pub const MAX_CALL_BUDGET: u32 = 1_000_000;
pub const MAX_STRING_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ARRAY_ELEMENTS: usize = 1_000_000;
pub const MAX_ARENA_ELEMENTS: u64 = 16_777_216;
pub const MAX_JSON_DEPTH: usize = 128;
pub const MAX_CAPTURES: usize = 8;
pub const MAX_GLOBALS: usize = 128;
pub const MAX_FFI_ARGS: usize = 4;

pub mod cap {
    pub const STDIO: u64 = 1 << 0;
    pub const FS_READ: u64 = 1 << 1;
    pub const FS_WRITE: u64 = 1 << 2;
    pub const NET: u64 = 1 << 3;
    pub const CLOCK: u64 = 1 << 4;
    pub const RANDOM: u64 = 1 << 5;
    /// C-ABI FFI: full native-code trust boundary (dlopen/dlsym).
    pub const FFI: u64 = 1 << 6;
    /// SQLite database access through the system libsqlite3 (1.0.7).
    pub const DB: u64 = 1 << 7;
    pub const ALL: u64 = STDIO | FS_READ | FS_WRITE | NET | CLOCK | RANDOM | FFI | DB;

    pub fn parse(name: &str) -> Option<u64> {
        match name {
            "stdio" => Some(STDIO),
            "fs_read" => Some(FS_READ),
            "fs_write" => Some(FS_WRITE),
            "net" => Some(NET),
            "clock" => Some(CLOCK),
            "random" => Some(RANDOM),
            "ffi" => Some(FFI),
            "db" => Some(DB),
            _ => None,
        }
    }

    pub fn names(mask: u64) -> Vec<&'static str> {
        let mut out = Vec::new();
        if mask & STDIO != 0 {
            out.push("stdio");
        }
        if mask & FS_READ != 0 {
            out.push("fs_read");
        }
        if mask & FS_WRITE != 0 {
            out.push("fs_write");
        }
        if mask & NET != 0 {
            out.push("net");
        }
        if mask & CLOCK != 0 {
            out.push("clock");
        }
        if mask & RANDOM != 0 {
            out.push("random");
        }
        if mask & FFI != 0 {
            out.push("ffi");
        }
        if mask & DB != 0 {
            out.push("db");
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lane {
    F64,
    I64,
    Bool,
    VecF64,
    VecBool,
    Str,
    Bytes,
    ArrI64,
    ArrF64,
    Json,
    /// A call argument list built by `arg` / `arg_push` (max 8 entries).
    Args,
    /// A closure value: a function `fn(i64) -> i64` plus captured
    /// values (Phase 7). The fixed signature is what makes closures
    /// passable as parameters/returns with static verification.
    Closure,
    /// Structured error value: `Ok(i64)` or `Err(str)` (Phase 7).
    ResultI64,
}

impl Lane {
    pub fn code(self) -> u8 {
        match self {
            Lane::F64 => 0,
            Lane::I64 => 1,
            Lane::Bool => 2,
            Lane::VecF64 => 3,
            Lane::VecBool => 4,
            Lane::Str => 5,
            Lane::Bytes => 6,
            Lane::ArrI64 => 7,
            Lane::ArrF64 => 8,
            Lane::Json => 9,
            Lane::Args => 10,
            Lane::Closure => 11,
            Lane::ResultI64 => 12,
        }
    }
    pub fn from_code(c: u8) -> Option<Lane> {
        match c {
            0 => Some(Lane::F64),
            1 => Some(Lane::I64),
            2 => Some(Lane::Bool),
            3 => Some(Lane::VecF64),
            4 => Some(Lane::VecBool),
            5 => Some(Lane::Str),
            6 => Some(Lane::Bytes),
            7 => Some(Lane::ArrI64),
            8 => Some(Lane::ArrF64),
            9 => Some(Lane::Json),
            10 => Some(Lane::Args),
            11 => Some(Lane::Closure),
            12 => Some(Lane::ResultI64),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Lane::F64 => "f64",
            Lane::I64 => "i64",
            Lane::Bool => "bool",
            Lane::VecF64 => "vec<f64>",
            Lane::VecBool => "vec<bool>",
            Lane::Str => "str",
            Lane::Bytes => "bytes",
            Lane::ArrI64 => "arr_i64",
            Lane::ArrF64 => "arr_f64",
            Lane::Json => "json",
            Lane::Args => "args",
            Lane::Closure => "closure",
            Lane::ResultI64 => "result_i64",
        }
    }
    /// Lane names accepted in `fn` signatures in the assembler.
    pub fn from_name(s: &str) -> Option<Lane> {
        match s {
            "f64" => Some(Lane::F64),
            "i64" => Some(Lane::I64),
            "bool" => Some(Lane::Bool),
            "vec_f64" | "vec<f64>" => Some(Lane::VecF64),
            "vec_bool" | "vec<bool>" => Some(Lane::VecBool),
            "str" => Some(Lane::Str),
            "bytes" => Some(Lane::Bytes),
            "arr_i64" => Some(Lane::ArrI64),
            "arr_f64" => Some(Lane::ArrF64),
            "json" => Some(Lane::Json),
            "closure" => Some(Lane::Closure),
            "result_i64" => Some(Lane::ResultI64),
            _ => None,
        }
    }
    pub fn is_vec(self) -> bool {
        matches!(self, Lane::VecF64 | Lane::VecBool)
    }
}

impl fmt::Display for Lane {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Opcode numbering is original to this design.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    // Phase 1 core
    ConstF64,
    ConstI64,
    LoadArena,
    AddF,
    SubF,
    MulF,
    DivF,
    NegF,
    AddI,
    SubI,
    MulI,
    DivI,
    CmpGtF,
    CmpLtF,
    CmpEqF,
    CmpGtI,
    CmpLtI,
    CmpEqI,
    Select,
    SelectZero,
    ReduceSum,
    ReduceCount,
    AssertFinite,
    PrintF,
    PrintI,
    JumpIfFalse,
    LoopStart,
    LoopEnd,
    LoopIndex,
    // Phase 2: functions
    ConstBool,
    ConstStr,
    ConstBytes,
    Param,
    Arg,
    ArgPush,
    Call,
    Return,
    // Phase 2: strings / bytes
    StrLen,
    BytesLen,
    StrConcat,
    BytesConcat,
    StrEq,
    StrCmp,
    BytesEq,
    StrToBytes,
    BytesToStr,
    I64ToStr,
    F64ToStr,
    StrToI64,
    StrToF64,
    PrintStr,
    StrSlice,
    BytesSlice,
    BytesGet,
    StrContains,
    PrintBool,
    // Phase 2: arrays
    ArrayI64New,
    ArrayF64New,
    ArrayLen,
    ArrayI64Get,
    ArrayI64Set,
    ArrayF64Get,
    ArrayF64Set,
    // Phase 2: conversions / logic
    I64ToF64,
    F64ToI64,
    NotBool,
    AndBool,
    OrBool,
    // Phase 2: JSON
    JsonParse,
    JsonStringify,
    JsonType,
    JsonGet,
    JsonAt,
    JsonLen,
    JsonAsI64,
    JsonAsF64,
    JsonAsStr,
    JsonAsBool,
    JsonNull,
    JsonFromI64,
    JsonFromF64,
    JsonFromStr,
    JsonFromBool,
    JsonPush,
    JsonSet,
    // Phase 2: stdlib (time / random / file)
    TimeNowMs,
    RandomSeed,
    RandomNextI64,
    RandomRange,
    RandomF64,
    FileReadStr,
    FileWriteStr,
    FileAppendStr,
    FileExists,
    // Phase 4: routing helpers (used by HTTP handlers written in Pmd)
    StrStartsWith,
    StrEndsWith,
    StrIndexOf,
    JsonValid,
    // Phase 7: closures / globals / result / FFI
    ClosureNew,
    Capture,
    CallClosure,
    GlobalGet,
    GlobalSet,
    ResultOk,
    ResultErr,
    ResultIsOk,
    ResultUnwrap,
    ResultUnwrapOr,
    ResultErrMsg,
    ResultTry,
    FfiCallI64,
    FfiCallStr,
    // 1.0.7: SQLite stdlib (system libsqlite3, capability `db`)
    SqliteOpen,
    SqliteExec,
    SqliteQuery,
    SqliteClose,
}

impl Op {
    pub const ALL: &'static [Op] = &[
        Op::ConstF64,
        Op::ConstI64,
        Op::LoadArena,
        Op::AddF,
        Op::SubF,
        Op::MulF,
        Op::DivF,
        Op::NegF,
        Op::AddI,
        Op::SubI,
        Op::MulI,
        Op::DivI,
        Op::CmpGtF,
        Op::CmpLtF,
        Op::CmpEqF,
        Op::CmpGtI,
        Op::CmpLtI,
        Op::CmpEqI,
        Op::Select,
        Op::SelectZero,
        Op::ReduceSum,
        Op::ReduceCount,
        Op::AssertFinite,
        Op::PrintF,
        Op::PrintI,
        Op::JumpIfFalse,
        Op::LoopStart,
        Op::LoopEnd,
        Op::LoopIndex,
        Op::ConstBool,
        Op::ConstStr,
        Op::ConstBytes,
        Op::Param,
        Op::Arg,
        Op::ArgPush,
        Op::Call,
        Op::Return,
        Op::StrLen,
        Op::BytesLen,
        Op::StrConcat,
        Op::BytesConcat,
        Op::StrEq,
        Op::StrCmp,
        Op::BytesEq,
        Op::StrToBytes,
        Op::BytesToStr,
        Op::I64ToStr,
        Op::F64ToStr,
        Op::StrToI64,
        Op::StrToF64,
        Op::PrintStr,
        Op::StrSlice,
        Op::BytesSlice,
        Op::BytesGet,
        Op::StrContains,
        Op::PrintBool,
        Op::ArrayI64New,
        Op::ArrayF64New,
        Op::ArrayLen,
        Op::ArrayI64Get,
        Op::ArrayI64Set,
        Op::ArrayF64Get,
        Op::ArrayF64Set,
        Op::I64ToF64,
        Op::F64ToI64,
        Op::NotBool,
        Op::AndBool,
        Op::OrBool,
        Op::JsonParse,
        Op::JsonStringify,
        Op::JsonType,
        Op::JsonGet,
        Op::JsonAt,
        Op::JsonLen,
        Op::JsonAsI64,
        Op::JsonAsF64,
        Op::JsonAsStr,
        Op::JsonAsBool,
        Op::JsonNull,
        Op::JsonFromI64,
        Op::JsonFromF64,
        Op::JsonFromStr,
        Op::JsonFromBool,
        Op::JsonPush,
        Op::JsonSet,
        Op::TimeNowMs,
        Op::RandomSeed,
        Op::RandomNextI64,
        Op::RandomRange,
        Op::RandomF64,
        Op::FileReadStr,
        Op::FileWriteStr,
        Op::FileAppendStr,
        Op::FileExists,
        Op::StrStartsWith,
        Op::StrEndsWith,
        Op::StrIndexOf,
        Op::JsonValid,
        Op::ClosureNew,
        Op::Capture,
        Op::CallClosure,
        Op::GlobalGet,
        Op::GlobalSet,
        Op::ResultOk,
        Op::ResultErr,
        Op::ResultIsOk,
        Op::ResultUnwrap,
        Op::ResultUnwrapOr,
        Op::ResultErrMsg,
        Op::ResultTry,
        Op::FfiCallI64,
        Op::FfiCallStr,
        Op::SqliteOpen,
        Op::SqliteExec,
        Op::SqliteQuery,
        Op::SqliteClose,
    ];

    pub fn code(self) -> u8 {
        match self {
            Op::ConstF64 => 0x01,
            Op::ConstI64 => 0x02,
            Op::LoadArena => 0x03,
            Op::ConstBool => 0x04,
            Op::ConstStr => 0x05,
            Op::ConstBytes => 0x06,
            Op::Param => 0x07,
            Op::Arg => 0x08,
            Op::ArgPush => 0x09,
            Op::Call => 0x0a,
            Op::Return => 0x0b,
            Op::AddF => 0x10,
            Op::SubF => 0x11,
            Op::MulF => 0x12,
            Op::DivF => 0x13,
            Op::NegF => 0x14,
            Op::AddI => 0x18,
            Op::SubI => 0x19,
            Op::MulI => 0x1a,
            Op::DivI => 0x1b,
            Op::CmpGtF => 0x20,
            Op::CmpLtF => 0x21,
            Op::CmpEqF => 0x22,
            Op::CmpGtI => 0x23,
            Op::CmpLtI => 0x24,
            Op::CmpEqI => 0x25,
            Op::Select => 0x30,
            Op::SelectZero => 0x31,
            Op::ReduceSum => 0x40,
            Op::ReduceCount => 0x41,
            Op::AssertFinite => 0x50,
            Op::PrintF => 0x51,
            Op::PrintI => 0x52,
            Op::JumpIfFalse => 0x60,
            Op::LoopStart => 0x61,
            Op::LoopEnd => 0x62,
            Op::LoopIndex => 0x63,
            Op::StrLen => 0x70,
            Op::BytesLen => 0x71,
            Op::StrConcat => 0x72,
            Op::BytesConcat => 0x73,
            Op::StrEq => 0x74,
            Op::StrCmp => 0x75,
            Op::BytesEq => 0x76,
            Op::StrToBytes => 0x77,
            Op::BytesToStr => 0x78,
            Op::I64ToStr => 0x79,
            Op::F64ToStr => 0x7a,
            Op::StrToI64 => 0x7b,
            Op::StrToF64 => 0x7c,
            Op::PrintStr => 0x7d,
            Op::StrSlice => 0x7e,
            Op::BytesSlice => 0x7f,
            Op::BytesGet => 0x80,
            Op::StrContains => 0x81,
            Op::PrintBool => 0x82,
            Op::ArrayI64New => 0x88,
            Op::ArrayF64New => 0x89,
            Op::ArrayLen => 0x8a,
            Op::ArrayI64Get => 0x8b,
            Op::ArrayI64Set => 0x8c,
            Op::ArrayF64Get => 0x8d,
            Op::ArrayF64Set => 0x8e,
            Op::I64ToF64 => 0x90,
            Op::F64ToI64 => 0x91,
            Op::NotBool => 0x92,
            Op::AndBool => 0x93,
            Op::OrBool => 0x94,
            Op::JsonParse => 0xa0,
            Op::JsonStringify => 0xa1,
            Op::JsonType => 0xa2,
            Op::JsonGet => 0xa3,
            Op::JsonAt => 0xa4,
            Op::JsonLen => 0xa5,
            Op::JsonAsI64 => 0xa6,
            Op::JsonAsF64 => 0xa7,
            Op::JsonAsStr => 0xa8,
            Op::JsonAsBool => 0xa9,
            Op::JsonNull => 0xaa,
            Op::JsonFromI64 => 0xab,
            Op::JsonFromF64 => 0xac,
            Op::JsonFromStr => 0xad,
            Op::JsonFromBool => 0xae,
            Op::JsonPush => 0xaf,
            Op::JsonSet => 0xb0,
            Op::TimeNowMs => 0xb8,
            Op::RandomSeed => 0xb9,
            Op::RandomNextI64 => 0xba,
            Op::RandomRange => 0xbb,
            Op::RandomF64 => 0xbc,
            Op::FileReadStr => 0xbd,
            Op::FileWriteStr => 0xbe,
            Op::FileAppendStr => 0xbf,
            Op::FileExists => 0xc0,
            Op::StrStartsWith => 0xc1,
            Op::StrEndsWith => 0xc2,
            Op::StrIndexOf => 0xc3,
            Op::JsonValid => 0xc4,
            Op::ClosureNew => 0xc5,
            Op::Capture => 0xc6,
            Op::CallClosure => 0xc7,
            Op::GlobalGet => 0xc8,
            Op::GlobalSet => 0xc9,
            Op::ResultOk => 0xca,
            Op::ResultErr => 0xcb,
            Op::ResultIsOk => 0xcc,
            Op::ResultUnwrap => 0xcd,
            Op::ResultUnwrapOr => 0xce,
            Op::ResultErrMsg => 0xcf,
            Op::ResultTry => 0xd0,
            Op::FfiCallI64 => 0xd1,
            Op::FfiCallStr => 0xd2,
            Op::SqliteOpen => 0xd3,
            Op::SqliteExec => 0xd4,
            Op::SqliteQuery => 0xd5,
            Op::SqliteClose => 0xd6,
        }
    }
    pub fn from_code(c: u8) -> Option<Op> {
        Op::ALL.iter().cloned().find(|op| op.code() == c)
    }
    pub fn name(self) -> &'static str {
        match self {
            Op::ConstF64 => "const_f64",
            Op::ConstI64 => "const_i64",
            Op::LoadArena => "load_arena",
            Op::AddF => "add_f",
            Op::SubF => "sub_f",
            Op::MulF => "mul_f",
            Op::DivF => "div_f",
            Op::NegF => "neg_f",
            Op::AddI => "add_i",
            Op::SubI => "sub_i",
            Op::MulI => "mul_i",
            Op::DivI => "div_i",
            Op::CmpGtF => "cmp_gt_f",
            Op::CmpLtF => "cmp_lt_f",
            Op::CmpEqF => "cmp_eq_f",
            Op::CmpGtI => "cmp_gt_i",
            Op::CmpLtI => "cmp_lt_i",
            Op::CmpEqI => "cmp_eq_i",
            Op::Select => "select",
            Op::SelectZero => "select_zero",
            Op::ReduceSum => "reduce_sum",
            Op::ReduceCount => "reduce_count",
            Op::AssertFinite => "assert_finite",
            Op::PrintF => "print_f",
            Op::PrintI => "print_i",
            Op::JumpIfFalse => "jump_if_false",
            Op::LoopStart => "loop_start",
            Op::LoopEnd => "loop_end",
            Op::LoopIndex => "loop_index",
            Op::ConstBool => "const_bool",
            Op::ConstStr => "const_str",
            Op::ConstBytes => "const_bytes",
            Op::Param => "param",
            Op::Arg => "arg",
            Op::ArgPush => "arg_push",
            Op::Call => "call",
            Op::Return => "return",
            Op::StrLen => "str_len",
            Op::BytesLen => "bytes_len",
            Op::StrConcat => "str_concat",
            Op::BytesConcat => "bytes_concat",
            Op::StrEq => "str_eq",
            Op::StrCmp => "str_cmp",
            Op::BytesEq => "bytes_eq",
            Op::StrToBytes => "str_to_bytes",
            Op::BytesToStr => "bytes_to_str",
            Op::I64ToStr => "i64_to_str",
            Op::F64ToStr => "f64_to_str",
            Op::StrToI64 => "str_to_i64",
            Op::StrToF64 => "str_to_f64",
            Op::PrintStr => "print_str",
            Op::StrSlice => "str_slice",
            Op::BytesSlice => "bytes_slice",
            Op::BytesGet => "bytes_get",
            Op::StrContains => "str_contains",
            Op::PrintBool => "print_bool",
            Op::ArrayI64New => "array_i64_new",
            Op::ArrayF64New => "array_f64_new",
            Op::ArrayLen => "array_len",
            Op::ArrayI64Get => "array_i64_get",
            Op::ArrayI64Set => "array_i64_set",
            Op::ArrayF64Get => "array_f64_get",
            Op::ArrayF64Set => "array_f64_set",
            Op::I64ToF64 => "i64_to_f64",
            Op::F64ToI64 => "f64_to_i64",
            Op::NotBool => "not_bool",
            Op::AndBool => "and_bool",
            Op::OrBool => "or_bool",
            Op::JsonParse => "json_parse",
            Op::JsonStringify => "json_stringify",
            Op::JsonType => "json_type",
            Op::JsonGet => "json_get",
            Op::JsonAt => "json_at",
            Op::JsonLen => "json_len",
            Op::JsonAsI64 => "json_as_i64",
            Op::JsonAsF64 => "json_as_f64",
            Op::JsonAsStr => "json_as_str",
            Op::JsonAsBool => "json_as_bool",
            Op::JsonNull => "json_null",
            Op::JsonFromI64 => "json_from_i64",
            Op::JsonFromF64 => "json_from_f64",
            Op::JsonFromStr => "json_from_str",
            Op::JsonFromBool => "json_from_bool",
            Op::JsonPush => "json_push",
            Op::JsonSet => "json_set",
            Op::TimeNowMs => "time_now_ms",
            Op::RandomSeed => "random_seed",
            Op::RandomNextI64 => "random_next_i64",
            Op::RandomRange => "random_range",
            Op::RandomF64 => "random_f64",
            Op::FileReadStr => "file_read_str",
            Op::FileWriteStr => "file_write_str",
            Op::FileAppendStr => "file_append_str",
            Op::FileExists => "file_exists",
            Op::StrStartsWith => "str_starts_with",
            Op::StrEndsWith => "str_ends_with",
            Op::StrIndexOf => "str_index_of",
            Op::JsonValid => "json_valid",
            Op::ClosureNew => "closure_new",
            Op::Capture => "capture",
            Op::CallClosure => "call_closure",
            Op::GlobalGet => "global_get",
            Op::GlobalSet => "global_set",
            Op::ResultOk => "result_ok",
            Op::ResultErr => "result_err",
            Op::ResultIsOk => "result_is_ok",
            Op::ResultUnwrap => "result_unwrap",
            Op::ResultUnwrapOr => "result_unwrap_or",
            Op::ResultErrMsg => "result_err_msg",
            Op::ResultTry => "result_try",
            Op::FfiCallI64 => "ffi_call_i64",
            Op::FfiCallStr => "ffi_call_str",
            Op::SqliteOpen => "sqlite_open",
            Op::SqliteExec => "sqlite_exec",
            Op::SqliteQuery => "sqlite_query",
            Op::SqliteClose => "sqlite_close",
        }
    }
    pub fn from_name(s: &str) -> Option<Op> {
        // Assembler also accepts a few short aliases.
        let s = match s {
            "cmp_gt" => "cmp_gt_f",
            "cmp_lt" => "cmp_lt_f",
            "cmp_eq" => "cmp_eq_f",
            other => other,
        };
        Op::ALL.iter().cloned().find(|op| op.name() == s)
    }
    pub fn required_cap(self) -> u64 {
        match self {
            Op::PrintF | Op::PrintI | Op::PrintStr | Op::PrintBool => cap::STDIO,
            Op::FileReadStr | Op::FileExists => cap::FS_READ,
            Op::FileWriteStr | Op::FileAppendStr => cap::FS_WRITE,
            Op::TimeNowMs => cap::CLOCK,
            Op::RandomSeed | Op::RandomNextI64 | Op::RandomRange | Op::RandomF64 => cap::RANDOM,
            Op::FfiCallI64 | Op::FfiCallStr => cap::FFI,
            Op::SqliteOpen | Op::SqliteExec | Op::SqliteQuery | Op::SqliteClose => cap::DB,
            _ => 0,
        }
    }
}

/// One 16-byte instruction frame.
/// Layout: [0]=opcode [1]=lane [2]=flags [3]=reserved
///         [4..8]=src_a i32 [8..12]=src_b i32 [12..16]=imm i32
/// The destination slot is the frame's own index (SSA form).
/// `imm` is an index/immediate for most ops; for the three-operand ops
/// (`select`, `str_slice`, `bytes_slice`, `array_*_set`, `json_set`) it
/// holds the third operand's frame index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Frame {
    pub op: Op,
    pub lane: Lane,
    pub flags: u8,
    pub a: i32,
    pub b: i32,
    pub imm: i32,
}

impl Frame {
    pub fn new(op: Op, a: i32, b: i32, imm: i32) -> Frame {
        Frame {
            op,
            lane: Lane::F64,
            flags: 0,
            a,
            b,
            imm,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArenaDesc {
    pub count: u64,
    /// 0 = plain f64 arena, 1 = owned buffer (1.0.18, see
    /// `ownership`); older verifiers reject kind 1 fail-closed.
    pub kind: u8,
    /// 0=zeros, 1=sequence i, 2=i mod param, 3=constant param
    pub gen: u8,
    pub gen_param: i32,
}

impl ArenaDesc {
    pub fn generate(&self) -> Vec<f64> {
        (0..self.count)
            .map(|i| match self.gen {
                1 => i as f64,
                2 => {
                    let p = self.gen_param.max(1) as u64;
                    (i % p) as f64
                }
                3 => self.gen_param as f64,
                _ => 0.0,
            })
            .collect()
    }
}

/// A function: a contiguous frame range `[entry, entry + len)` plus a
/// typed signature. Functions are isolated: frames inside a function may
/// only reference frames of the same function (parameters arrive via the
/// `param` op, captured values via the `capture` op), and main frames
/// may only reference main frames. A function with captures can only be
/// invoked through a closure value (`closure_new` + `call_closure`),
/// never by a plain `call` (verifier-enforced).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FunctionDesc {
    /// Index into the string pool holding the function name.
    pub name_idx: u32,
    pub entry: u32,
    pub len: u32,
    pub params: Vec<Lane>,
    pub ret: Lane,
    /// Lanes of values captured when this function is turned into a
    /// closure (Phase 7, max 8). Empty for plain functions.
    pub captures: Vec<Lane>,
}

/// A module-level global or constant (Phase 7). Lanes are restricted to
/// `i64` / `f64` / `bool` / `str` with a literal initializer. Mutable
/// globals are shared by every function in one run; each `run` /
/// `call_function` (hence each HTTP request) starts from the
/// initializer again. Constants reject `global_set` in the verifier.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GlobalDesc {
    pub name_idx: u32,
    pub lane: Lane,
    pub is_const: bool,
    /// Initializer bits for i64/f64/bool lanes.
    pub init_bits: u64,
    /// String-pool index of the initializer for the str lane.
    pub init_str_idx: u32,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub caps: u64,
    /// Constant pool entries as raw 64-bit patterns (f64 bits or i64).
    pub consts: Vec<u64>,
    pub arenas: Vec<ArenaDesc>,
    /// String/bytes pool: raw bytes per entry. `const_str` entries must be
    /// valid UTF-8 (verifier-checked); `const_bytes` entries are arbitrary.
    pub strings: Vec<Vec<u8>>,
    /// Function table. Function bodies occupy the first frames of the
    /// program, contiguously and in table order; main code follows.
    pub functions: Vec<FunctionDesc>,
    /// Module globals/constants (Phase 7, max 128).
    pub globals: Vec<GlobalDesc>,
    /// First frame of main code (== total length of all function bodies).
    pub main_entry: usize,
    /// Maximum call-stack depth (verifier-checked, 1..=256).
    pub max_call_depth: u32,
    /// Maximum total number of calls per run (verifier-checked).
    pub call_budget: u32,
    pub frames: Vec<Frame>,
    /// 1-based `.pds` source line per frame (0 = unknown, e.g. decoded
    /// from `.pd`). Assembler-populated diagnostic metadata only; it is
    /// not encoded in the `.pd` format and does not affect execution.
    pub frame_lines: Vec<u32>,
    /// Hardware schedule hint (1.0.17): optimization advice only,
    /// packed into the reserved header word at bytes 60..64.
    /// Never affects semantics or capabilities; older decoders
    /// ignore those bytes and run the same program unscheduled.
    pub schedule: ScheduleHint,
}

/// Equality compares the program itself, not diagnostic metadata:
/// `frame_lines` is assembler-populated source mapping that the `.pd`
/// format does not carry, so an assembled program equals its
/// encode/decode roundtrip.
impl PartialEq for Program {
    fn eq(&self, other: &Self) -> bool {
        self.caps == other.caps
            && self.consts == other.consts
            && self.arenas == other.arenas
            && self.strings == other.strings
            && self.functions == other.functions
            && self.globals == other.globals
            && self.main_entry == other.main_entry
            && self.max_call_depth == other.max_call_depth
            && self.call_budget == other.call_budget
            && self.frames == other.frames
            && self.schedule == other.schedule
    }
}

impl Default for Program {
    fn default() -> Program {
        Program {
            caps: 0,
            consts: Vec::new(),
            arenas: Vec::new(),
            strings: Vec::new(),
            functions: Vec::new(),
            globals: Vec::new(),
            main_entry: 0,
            max_call_depth: DEFAULT_CALL_DEPTH,
            call_budget: DEFAULT_CALL_BUDGET,
            frames: Vec::new(),
            frame_lines: Vec::new(),
            schedule: ScheduleHint::default(),
        }
    }
}

impl Program {
    pub fn function_name(&self, f: &FunctionDesc) -> &str {
        self.strings
            .get(f.name_idx as usize)
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or("<unnamed>")
    }

    pub fn global_name(&self, g: &GlobalDesc) -> &str {
        self.strings
            .get(g.name_idx as usize)
            .and_then(|b| std::str::from_utf8(b).ok())
            .unwrap_or("<unnamed>")
    }

    /// Fresh initializer values for all globals, in table order.
    pub fn global_inits(&self) -> Vec<Value> {
        self.globals
            .iter()
            .map(|g| match g.lane {
                Lane::F64 => Value::F64(f64::from_bits(g.init_bits)),
                Lane::Bool => Value::Bool(g.init_bits != 0),
                Lane::Str => Value::Str(
                    self.strings
                        .get(g.init_str_idx as usize)
                        .and_then(|b| String::from_utf8(b.clone()).ok())
                        .unwrap_or_default(),
                ),
                _ => Value::I64(g.init_bits as i64),
            })
            .collect()
    }

    /// Encode to the .pd binary format described in SPEC.md (v1.1).
    pub fn encode(&self) -> Vec<u8> {
        let mut body = Vec::new();
        for c in &self.consts {
            body.extend_from_slice(&c.to_le_bytes());
        }
        for a in &self.arenas {
            body.extend_from_slice(&a.count.to_le_bytes());
            body.push(a.kind);
            body.push(a.gen);
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(&a.gen_param.to_le_bytes());
        }
        for s in &self.strings {
            body.extend_from_slice(&(s.len() as u32).to_le_bytes());
            body.extend_from_slice(s);
            let pad = (4 - (s.len() % 4)) % 4;
            body.extend(std::iter::repeat_n(0u8, pad));
        }
        for f in &self.functions {
            body.extend_from_slice(&f.name_idx.to_le_bytes());
            body.extend_from_slice(&f.entry.to_le_bytes());
            body.extend_from_slice(&f.len.to_le_bytes());
            body.push(f.params.len() as u8);
            body.push(f.ret.code());
            for i in 0..MAX_PARAMS {
                body.push(f.params.get(i).map(|l| l.code()).unwrap_or(0));
            }
            // Format 1.2: capture count + up to 8 capture lanes +
            // one reserved byte (was 10 reserved bytes in 1.1).
            body.push(f.captures.len() as u8);
            for i in 0..MAX_CAPTURES {
                body.push(f.captures.get(i).map(|l| l.code()).unwrap_or(0));
            }
            body.push(0); // reserved
        }
        for g in &self.globals {
            body.extend_from_slice(&g.name_idx.to_le_bytes());
            body.push(g.lane.code());
            body.push(g.is_const as u8);
            body.extend_from_slice(&0u16.to_le_bytes());
            body.extend_from_slice(&g.init_bits.to_le_bytes());
            body.extend_from_slice(&g.init_str_idx.to_le_bytes());
            body.extend_from_slice(&0u32.to_le_bytes()); // reserved
        }
        for f in &self.frames {
            body.push(f.op.code());
            body.push(f.lane.code());
            body.push(f.flags);
            body.push(0);
            body.extend_from_slice(&f.a.to_le_bytes());
            body.extend_from_slice(&f.b.to_le_bytes());
            body.extend_from_slice(&f.imm.to_le_bytes());
        }
        let mut out = vec![0u8; HEADER_LEN];
        out[0..4].copy_from_slice(MAGIC);
        out[4..6].copy_from_slice(&VERSION_MAJOR.to_le_bytes());
        out[6..8].copy_from_slice(&VERSION_MINOR.to_le_bytes());
        out[8..12].copy_from_slice(&(self.frames.len() as u32).to_le_bytes());
        out[12..16].copy_from_slice(&(self.consts.len() as u32).to_le_bytes());
        out[16..20].copy_from_slice(&(self.arenas.len() as u32).to_le_bytes());
        out[20..24].copy_from_slice(&(self.strings.len() as u32).to_le_bytes());
        out[24..32].copy_from_slice(&self.caps.to_le_bytes());
        out[32..40].copy_from_slice(&fnv1a(&body).to_le_bytes());
        out[40..44].copy_from_slice(&(self.functions.len() as u32).to_le_bytes());
        out[44..48].copy_from_slice(&(self.main_entry as u32).to_le_bytes());
        out[48..52].copy_from_slice(&self.max_call_depth.to_le_bytes());
        out[52..56].copy_from_slice(&self.call_budget.to_le_bytes());
        out[56..60].copy_from_slice(&(self.globals.len() as u32).to_le_bytes());
        // Bytes 60..64 were reserved (zero) before 1.0.17; they now
        // carry the packed schedule hint. The format stays 1.2:
        // older decoders ignore the word, and the body checksum
        // does not cover the header, so old and new tools read
        // each other's files.
        out[60..64].copy_from_slice(&self.schedule.pack().to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Program, String> {
        if bytes.len() < HEADER_LEN {
            return Err("file too small for .pd header".into());
        }
        if &bytes[0..4] != MAGIC {
            return Err("bad magic: not a Pmd clean-room .pd file".into());
        }
        let major = u16::from_le_bytes(bytes[4..6].try_into().unwrap());
        let minor = u16::from_le_bytes(bytes[6..8].try_into().unwrap());
        if major != VERSION_MAJOR || minor > VERSION_MINOR {
            return Err(format!("unsupported .pd version {major}.{minor}"));
        }
        let rd32 = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as usize;
        let frame_count = rd32(8);
        let const_count = rd32(12);
        let arena_count = rd32(16);
        // v1.0 stored 0 flags at offset 20 and zeroes at 40..64.
        let string_count = if minor >= 1 { rd32(20) } else { 0 };
        let function_count = if minor >= 1 { rd32(40) } else { 0 };
        let main_entry = if minor >= 1 { rd32(44) } else { 0 };
        let max_call_depth = if minor >= 1 && rd32(48) != 0 {
            rd32(48) as u32
        } else {
            DEFAULT_CALL_DEPTH
        };
        let call_budget = if minor >= 1 && rd32(52) != 0 {
            rd32(52) as u32
        } else {
            DEFAULT_CALL_BUDGET
        };
        let global_count = if minor >= 2 { rd32(56) } else { 0 };
        let caps = u64::from_le_bytes(bytes[24..32].try_into().unwrap());
        let checksum = u64::from_le_bytes(bytes[32..40].try_into().unwrap());
        let body = &bytes[HEADER_LEN..];
        if fnv1a(body) != checksum {
            return Err("checksum mismatch: file is corrupted or tampered".into());
        }
        let mut off = 0usize;
        let need = |off: usize, n: usize| -> Result<(), String> {
            if off.checked_add(n).map(|e| e > body.len()).unwrap_or(true) {
                Err("truncated .pd body".into())
            } else {
                Ok(())
            }
        };
        need(
            off,
            const_count.checked_mul(8).ok_or("const count overflow")?,
        )?;
        let mut consts = Vec::with_capacity(const_count);
        for _ in 0..const_count {
            consts.push(u64::from_le_bytes(body[off..off + 8].try_into().unwrap()));
            off += 8;
        }
        need(
            off,
            arena_count.checked_mul(16).ok_or("arena count overflow")?,
        )?;
        let mut arenas = Vec::with_capacity(arena_count);
        for _ in 0..arena_count {
            let count = u64::from_le_bytes(body[off..off + 8].try_into().unwrap());
            let kind = body[off + 8];
            let gen = body[off + 9];
            let gen_param = i32::from_le_bytes(body[off + 12..off + 16].try_into().unwrap());
            arenas.push(ArenaDesc {
                count,
                kind,
                gen,
                gen_param,
            });
            off += 16;
        }
        let mut strings = Vec::with_capacity(string_count.min(1_000_000));
        for i in 0..string_count {
            need(off, 4)?;
            let len = u32::from_le_bytes(body[off..off + 4].try_into().unwrap()) as usize;
            off += 4;
            if len > MAX_STRING_BYTES {
                return Err(format!("string {i}: length {len} exceeds limit"));
            }
            need(off, len)?;
            strings.push(body[off..off + len].to_vec());
            off += len;
            let pad = (4 - (len % 4)) % 4;
            need(off, pad)?;
            off += pad;
        }
        need(
            off,
            function_count
                .checked_mul(32)
                .ok_or("function count overflow")?,
        )?;
        let mut functions = Vec::with_capacity(function_count);
        for i in 0..function_count {
            let f = &body[off..off + 32];
            let param_count = f[12] as usize;
            if param_count > MAX_PARAMS {
                return Err(format!("function {i}: too many parameters ({param_count})"));
            }
            let ret = Lane::from_code(f[13])
                .ok_or_else(|| format!("function {i}: unknown return lane {}", f[13]))?;
            let mut params = Vec::with_capacity(param_count);
            for p in 0..param_count {
                params.push(
                    Lane::from_code(f[14 + p])
                        .ok_or_else(|| format!("function {i}: unknown parameter lane"))?,
                );
            }
            let capture_count = if minor >= 2 { f[22] as usize } else { 0 };
            if capture_count > MAX_CAPTURES {
                return Err(format!("function {i}: too many captures ({capture_count})"));
            }
            let mut captures = Vec::with_capacity(capture_count);
            for c in 0..capture_count {
                captures.push(
                    Lane::from_code(f[23 + c])
                        .ok_or_else(|| format!("function {i}: unknown capture lane"))?,
                );
            }
            functions.push(FunctionDesc {
                name_idx: u32::from_le_bytes(f[0..4].try_into().unwrap()),
                entry: u32::from_le_bytes(f[4..8].try_into().unwrap()),
                len: u32::from_le_bytes(f[8..12].try_into().unwrap()),
                params,
                ret,
                captures,
            });
            off += 32;
        }
        need(
            off,
            global_count
                .checked_mul(24)
                .ok_or("global count overflow")?,
        )?;
        let mut globals = Vec::with_capacity(global_count.min(MAX_GLOBALS + 1));
        for i in 0..global_count {
            let g = &body[off..off + 24];
            let lane = Lane::from_code(g[4])
                .ok_or_else(|| format!("global {i}: unknown lane {}", g[4]))?;
            globals.push(GlobalDesc {
                name_idx: u32::from_le_bytes(g[0..4].try_into().unwrap()),
                lane,
                is_const: g[5] != 0,
                init_bits: u64::from_le_bytes(g[8..16].try_into().unwrap()),
                init_str_idx: u32::from_le_bytes(g[16..20].try_into().unwrap()),
            });
            off += 24;
        }
        need(
            off,
            frame_count
                .checked_mul(FRAME_LEN)
                .ok_or("frame count overflow")?,
        )?;
        let mut frames = Vec::with_capacity(frame_count);
        for i in 0..frame_count {
            let f = &body[off + i * FRAME_LEN..off + (i + 1) * FRAME_LEN];
            let op = Op::from_code(f[0])
                .ok_or_else(|| format!("frame {i}: unknown opcode {:#04x}", f[0]))?;
            let lane =
                Lane::from_code(f[1]).ok_or_else(|| format!("frame {i}: unknown lane {}", f[1]))?;
            frames.push(Frame {
                op,
                lane,
                flags: f[2],
                a: i32::from_le_bytes(f[4..8].try_into().unwrap()),
                b: i32::from_le_bytes(f[8..12].try_into().unwrap()),
                imm: i32::from_le_bytes(f[12..16].try_into().unwrap()),
            });
        }
        off += frame_count * FRAME_LEN;
        if off != body.len() {
            return Err(format!(
                "trailing data: body {} bytes, consumed {}",
                body.len(),
                off
            ));
        }
        Ok(Program {
            caps,
            consts,
            arenas,
            strings,
            functions,
            globals,
            main_entry,
            max_call_depth,
            call_budget,
            frame_lines: vec![0; frames.len()],
            frames,
            // Schedule hint word (1.0.17); zero in older files.
            schedule: ScheduleHint::unpack(u32::from_le_bytes(bytes[60..64].try_into().unwrap())),
        })
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Parsed FFI call specification, stored in the string pool as
/// `library\0symbol\0ret:args` where `ret` is one kind byte
/// (`i` = i64/size_t, `w` = i32 sign-extended, `u` = u32
/// zero-extended, `s` = `char*` copied to a Pmd string) and `args`
/// is 0..=4 kind bytes (`i` = i64 passed by value, `s` = str passed
/// as a NUL-terminated `char*`). This is the whole C-ABI surface:
/// integer/pointer-sized arguments and returns only, no floats,
/// structs, or callbacks.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FfiSpec {
    pub library: String,
    pub symbol: String,
    pub ret: u8,
    pub args: Vec<u8>,
}

pub fn ffi_spec(prog: &Program, imm: i32) -> Result<FfiSpec, String> {
    if imm < 0 || imm as usize >= prog.strings.len() {
        return Err(format!("ffi spec index {imm} out of bounds"));
    }
    parse_ffi_spec(&prog.strings[imm as usize])
}

pub fn parse_ffi_spec(bytes: &[u8]) -> Result<FfiSpec, String> {
    let parts: Vec<&[u8]> = bytes.split(|b| *b == 0).collect();
    if parts.len() != 3 {
        return Err("ffi spec must be library\\0symbol\\0ret:args".into());
    }
    let library = std::str::from_utf8(parts[0])
        .map_err(|_| "ffi library name is not valid UTF-8".to_string())?;
    let symbol = std::str::from_utf8(parts[1])
        .map_err(|_| "ffi symbol name is not valid UTF-8".to_string())?;
    if library.is_empty() || symbol.is_empty() {
        return Err("ffi library and symbol names must not be empty".into());
    }
    let sig = parts[2];
    if sig.len() < 2 || sig[1] != b':' || !matches!(sig[0], b'i' | b'w' | b'u' | b's') {
        return Err("ffi signature must be ret:args with ret in i/w/u/s".into());
    }
    let args = &sig[2..];
    if args.len() > MAX_FFI_ARGS || !args.iter().all(|k| matches!(k, b'i' | b's')) {
        return Err(format!(
            "ffi signature args must be 0..={MAX_FFI_ARGS} kinds of i/s"
        ));
    }
    Ok(FfiSpec {
        library: library.to_string(),
        symbol: symbol.to_string(),
        ret: sig[0],
        args: args.to_vec(),
    })
}

/// A structured diagnostic for an assembler / verifier / runtime error
/// message: a stable machine-readable `code`, the frame and/or source
/// line when the message carries one, and a concrete fix `hint` when
/// one can be derived. This is what the MCP `explain` tool and the
/// `structuredContent` of failed MCP tool calls expose to agents; the
/// plain-text errors from `assemble` / `verify` carry the same hint
/// appended after `; hint: `.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diagnostic {
    /// Stable error code, e.g. `PMD_CAPABILITY` (see `diagnose_error`).
    pub code: &'static str,
    /// The original error message, unchanged.
    pub message: String,
    /// Frame index named by the message (`frame N: ...`), if any.
    pub frame: Option<usize>,
    /// 1-based source line named by the message (`line N: ...` or
    /// `(source line N)`), if any.
    pub line: Option<usize>,
    /// How to fix it, when a specific fix can be derived.
    pub hint: Option<String>,
}

fn parse_prefixed_usize(message: &str, prefix: &str) -> Option<usize> {
    let rest = message.strip_prefix(prefix)?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            cur.push(
                (prev[j] + usize::from(ca != cb))
                    .min(prev[j + 1] + 1)
                    .min(cur[j] + 1),
            );
        }
        prev = cur;
    }
    prev[b.len()]
}

/// Closest opcode name to `name`, when one is plausibly a typo of it.
fn closest_opcode(name: &str) -> Option<&'static str> {
    let mut best: Option<(usize, &'static str)> = None;
    for op in Op::ALL {
        let d = edit_distance(name, op.name());
        if best.map(|(bd, _)| d < bd).unwrap_or(true) {
            best = Some((d, op.name()));
        }
    }
    match best {
        Some((d, candidate)) if d <= 3 && candidate != name => Some(candidate),
        _ => None,
    }
}

/// Classify an assembler / verifier / runtime error message into a
/// [`Diagnostic`] with a stable code and, where derivable, a fix hint.
///
/// Codes: `PMD_CAPABILITY`, `PMD_SSA_ORDER`, `PMD_LANE_MISMATCH`,
/// `PMD_CALL_SIGNATURE`, `PMD_UNKNOWN_OPCODE`, `PMD_UNKNOWN_VALUE`,
/// `PMD_UNKNOWN_NAME`, `PMD_ARG_COUNT`, `PMD_PARAM_INDEX`,
/// `PMD_RETURN`, `PMD_JUMP`, `PMD_LOOP`, `PMD_BOUNDS`, `PMD_LIMIT`,
/// `PMD_DUPLICATE`, `PMD_SYNTAX`, `PMD_RUNTIME`, `PMD_ERROR`.
#[cold]
#[inline(never)]
pub fn diagnose_error(message: &str) -> Diagnostic {
    let frame = parse_prefixed_usize(message, "frame ");
    let line = parse_prefixed_usize(message, "line ").or_else(|| {
        message.split("(source line ").nth(1).and_then(|rest| {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse().ok()
        })
    });
    // Classify on the message head only: the embedded "; hint:"
    // suffix mentions other constructs (e.g. the bounds hint
    // mentions jump_if_false) and must not drive classification
    // (1.0.25: statically-proven bounds errors were PMD_JUMP).
    let head = message.split("; hint:").next().unwrap_or(message);
    let has = |needle: &str| head.contains(needle);
    let (code, hint): (&'static str, Option<String>) = if has("capability policy") {
        (
            "PMD_POLICY",
            Some(
                "repair does not widen capabilities by default; approve with \
                 --allow-capability-escalation or --allow <cap>, or remove the \
                 denied/non-allowed capability (denylist always wins)"
                    .into(),
            ),
        )
    } else if has("requires capability") {
        // `frame N: print_i requires capability ["stdio"], not granted...`
        let caps = message
            .split("capability [")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .map(|inner| inner.replace('"', ""))
            .unwrap_or_default();
        let hint = if caps.is_empty() {
            "declare the missing capability with a top-level `cap ...` line \
             (stdio, fs_read, fs_write, net, clock, random, ffi, db)"
                .to_string()
        } else {
            format!(
                "add `cap {}` at the top of the program (capabilities are \
                 declared once, outside any function)",
                caps.replace(',', ", ")
            )
        };
        ("PMD_CAPABILITY", Some(hint))
    } else if has("unknown capability") {
        (
            "PMD_CAPABILITY",
            Some(
                "valid capabilities are: stdio, fs_read, fs_write, net, \
                 clock, random, ffi, db"
                    .into(),
            ),
        )
    } else if has("SSA order") || has("not an earlier frame") {
        (
            "PMD_SSA_ORDER",
            Some(
                "operands must be values defined by earlier lines of the \
                 same function/main segment; move the definition above this \
                 line, or pass the value in as a function parameter / \
                 capture / global instead of referencing another segment"
                    .into(),
            ),
        )
    } else if has("unknown opcode") {
        let name = message
            .split("unknown opcode ")
            .nth(1)
            .map(|rest| rest.split([' ', ';', ':']).next().unwrap_or(""))
            .unwrap_or("");
        let hint = match closest_opcode(name) {
            Some(candidate) => format!(
                "did you mean `{candidate}`? opcode names are exact; see \
                 the opcode table (MCP resource pmd://opcodes)"
            ),
            None => "opcode names are exact; see the opcode table \
                     (MCP resource pmd://opcodes)"
                .into(),
        };
        ("PMD_UNKNOWN_OPCODE", Some(hint))
    } else if has("unknown value") {
        (
            "PMD_UNKNOWN_VALUE",
            Some(
                "check the spelling, and that the value is defined by an \
                 earlier line in the same function/main segment (names do \
                 not cross function boundaries; use param/capture/global)"
                    .into(),
            ),
        )
    } else if has("unknown function")
        || has("unknown label")
        || has("unknown global")
        || has("unknown arena")
        || has("unknown lane")
        || has("unknown limit")
    {
        (
            "PMD_UNKNOWN_NAME",
            Some(
                "check the spelling and that the name is declared before \
                 use (functions/globals/arenas are declared at top level; \
                 labels with `label name:` inside the same function)"
                    .into(),
            ),
        )
    } else if has("do not match parameters")
        || has("do not match captures")
        || has("argument lanes")
        || has("capture lanes")
    {
        (
            "PMD_CALL_SIGNATURE",
            Some(
                "argument lanes must match the callee signature exactly, \
                 in order; convert first (i64_to_f64, f64_to_i64, \
                 i64_to_str, json_from_*, json_as_*) or fix the signature"
                    .into(),
            ),
        )
    } else if has("needs") && (has("operand") || has("operands"))
        || has("branches differ")
        || has("mask") && has("does not match")
        || has("expected i64")
        || has("expected f64")
        || has("expected bool")
        || has("expected str")
    {
        (
            "PMD_LANE_MISMATCH",
            Some(
                "lanes must match the opcode exactly (no implicit \
                 conversion); convert explicitly: i64_to_f64 / f64_to_i64 \
                 for numbers, i64_to_str / f64_to_str / str_to_i64 / \
                 str_to_f64 for text, json_as_* / json_from_* for JSON"
                    .into(),
            ),
        )
    } else if has("takes") && has("argument(s)") {
        (
            "PMD_ARG_COUNT",
            Some(
                "check the opcode's operand count in the opcode table \
                 (MCP resource pmd://opcodes); every line is \
                 `%name = opcode operands...`"
                    .into(),
            ),
        )
    } else if has("param index") || has("capture index") || has("param outside") {
        (
            "PMD_PARAM_INDEX",
            Some(
                "`param N` / `capture N` are 0-based and must exist in \
                 the enclosing function's signature / captures list"
                    .into(),
            ),
        )
    } else if has("no return") || has("return outside") || has("without a return") {
        (
            "PMD_RETURN",
            Some(
                "every function body needs at least one \
                 `%out = return %value` whose lane matches the declared \
                 return lane; main code has no return"
                    .into(),
            ),
        )
    } else if has("call depth") || has("call budget") || has("call_depth") || has("call_budget") {
        (
            "PMD_LIMIT",
            Some(
                "recursion is bounded by `limit call_depth N` (1..=256, \
                 default 64) and `limit call_budget N` (1..=1000000, \
                 default 10000); raise the limit at top level or reduce \
                 the recursion"
                    .into(),
            ),
        )
    } else if has("out of bounds") || has("out of allowed range") || has("exceeds") {
        (
            "PMD_BOUNDS",
            Some(
                "indices and sizes are bounds-checked; guard with a \
                 comparison + jump_if_false (or json_len / array_len / \
                 str_len) before indexing"
                    .into(),
            ),
        )
    } else if has("jump") {
        (
            "PMD_JUMP",
            Some(
                "jumps are forward-only within the same function/main \
                 segment and cannot land inside a loop body; use \
                 `label name:` ahead of the jump, and `loop %count { }` \
                 for repetition"
                    .into(),
            ),
        )
    } else if has("loop") {
        (
            "PMD_LOOP",
            Some(
                "loops are counted: `loop %count { ... }` with \
                 `%i = loop_index` inside; loop_start/loop_end pairs must \
                 nest inside one segment"
                    .into(),
            ),
        )
    } else if has("duplicate") {
        (
            "PMD_DUPLICATE",
            Some("rename one of the two declarations; names must be unique".into()),
        )
    } else if has("expected") || has("must come before") || has("inside a function") {
        (
            "PMD_SYNTAX",
            Some(
                "program layout: `cap` / `limit` / `arena` / `global` / \
                 `const` directives first, then `fn` definitions, then \
                 main code; one `%name = opcode operands` per line"
                    .into(),
            ),
        )
    } else if frame.is_some() {
        ("PMD_RUNTIME", None)
    } else {
        ("PMD_ERROR", None)
    };
    Diagnostic {
        code,
        message: message.to_string(),
        frame,
        line,
        hint,
    }
}

/// Append the source line (when `prog` knows it for the named frame)
/// and the fix hint to an error message, unless already present. The
/// original message stays a prefix, so existing substring checks on
/// error text keep working.
fn enrich_error(message: &str, prog: Option<&Program>) -> String {
    let diag = diagnose_error(message);
    let mut out = message.to_string();
    if diag.line.is_none() {
        if let (Some(frame), Some(prog)) = (diag.frame, prog) {
            if let Some(&line) = prog.frame_lines.get(frame) {
                if line > 0 {
                    out.push_str(&format!(" (source line {line})"));
                }
            }
        }
    }
    if let Some(hint) = &diag.hint {
        if !out.contains("; hint:") {
            out.push_str(&format!("; hint: {hint}"));
        }
    }
    out
}

/// Static verifier. Checks, in one forward pass:
/// - SSA order within each segment (function body or main): operands only
///   reference earlier frames of the same segment
/// - bounds: constant / string / arena / function / jump / loop indices,
///   plus statically proven array index errors (1.0.15, PMD-003): when
///   constant propagation knows both the index and the array length
///   (or the index is a negative constant, which is out of bounds for
///   every array), the program is rejected here instead of failing at
///   run time. Anything not provable statically keeps its runtime
///   bounds check in the interpreter and native code, unchanged.
/// - capabilities: every frame's required capability is granted
/// - type lanes: operand lanes match the opcode, scalar broadcast allowed;
///   call argument lanes match the callee signature; `param`/`return`
///   match the enclosing function signature
/// - control flow: forward jumps only, inside the same segment; loops are
///   properly nested and jumps never land inside a loop body from outside
/// - call limits declared in the header are in the allowed range, so
///   recursion is always bounded by depth and by total call budget
///
/// Returns the inferred lane of every frame.
pub fn verify(prog: &Program) -> Result<Vec<Lane>, String> {
    verify_inner(prog)
        .map(|(lanes, _)| lanes)
        .map_err(|e| enrich_error(&e, Some(prog)))
}

/// One bounds-checked access site and what the verifier proved
/// about it statically (1.0.16 static bounds evidence).
#[derive(Clone, Debug, PartialEq)]
pub struct BoundsSite {
    pub frame: usize,
    pub op: &'static str,
    /// True when constant/interval analysis proves every execution
    /// of this access is in bounds; false when the runtime bounds
    /// check is the deciding check (it always remains enabled).
    pub proven_safe: bool,
    /// Proven index interval `[lo, hi]` when known.
    pub index_interval: Option<(i64, i64)>,
    /// Proven container length when known.
    pub length: Option<i64>,
}

/// Static bounds evidence for a verified program: every
/// array/bytes/string-slice/JSON-array access site, classified as
/// proven safe by constant + interval analysis or left to the
/// runtime check. This is evidence about these access sites only;
/// it is not a whole-program memory-safety proof.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoundsEvidence {
    pub sites: Vec<BoundsSite>,
}

impl BoundsEvidence {
    pub fn total(&self) -> usize {
        self.sites.len()
    }
    pub fn proven_safe(&self) -> usize {
        self.sites.iter().filter(|s| s.proven_safe).count()
    }
    pub fn runtime_checked(&self) -> usize {
        self.total() - self.proven_safe()
    }
}

/// Verify and also return the static bounds evidence collected
/// during the same forward pass (used by proof certificates).
pub fn verify_with_bounds(prog: &Program) -> Result<(Vec<Lane>, BoundsEvidence), String> {
    verify_inner(prog).map_err(|e| enrich_error(&e, Some(prog)))
}

fn verify_inner(prog: &Program) -> Result<(Vec<Lane>, BoundsEvidence), String> {
    if prog.caps & !cap::ALL != 0 {
        return Err(format!(
            "unknown capability bits {:#x}",
            prog.caps & !cap::ALL
        ));
    }
    if prog.max_call_depth == 0 || prog.max_call_depth > MAX_CALL_DEPTH_LIMIT {
        return Err(format!(
            "max_call_depth {} out of allowed range 1..={MAX_CALL_DEPTH_LIMIT}",
            prog.max_call_depth
        ));
    }
    if prog.call_budget == 0 || prog.call_budget > MAX_CALL_BUDGET {
        return Err(format!(
            "call_budget {} out of allowed range 1..={MAX_CALL_BUDGET}",
            prog.call_budget
        ));
    }
    for (i, s) in prog.strings.iter().enumerate() {
        if s.len() > MAX_STRING_BYTES {
            return Err(format!("string {i}: length {} exceeds limit", s.len()));
        }
    }
    for (i, a) in prog.arenas.iter().enumerate() {
        // Fail closed on generator descriptors the assembler would
        // never emit (1.0.26): a hand-crafted .pd with seq_mod
        // parameter <= 0 previously generated zeros silently.
        if a.gen > 3 {
            return Err(format!("arena {i}: unknown generator {}", a.gen));
        }
        if a.gen == 2 && a.gen_param <= 0 {
            return Err(format!(
                "arena {i}: seq_mod parameter must be positive, got {}",
                a.gen_param
            ));
        }
        if a.count > MAX_ARENA_ELEMENTS {
            return Err(format!(
                "arena {i}: element count {} exceeds limit",
                a.count
            ));
        }
    }
    if prog.globals.len() > MAX_GLOBALS {
        return Err(format!(
            "too many globals ({}, max {MAX_GLOBALS})",
            prog.globals.len()
        ));
    }
    {
        let mut seen: HashSet<String> = HashSet::new();
        for (gi, g) in prog.globals.iter().enumerate() {
            if !matches!(g.lane, Lane::I64 | Lane::F64 | Lane::Bool | Lane::Str) {
                return Err(format!(
                    "global {gi}: lane {} is not allowed (i64/f64/bool/str only)",
                    g.lane
                ));
            }
            let name = prog
                .strings
                .get(g.name_idx as usize)
                .ok_or_else(|| format!("global {gi}: name index out of bounds"))?;
            let name = std::str::from_utf8(name)
                .map_err(|_| format!("global {gi}: name is not valid UTF-8"))?;
            if name.is_empty()
                || name
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_digit())
                    .unwrap_or(false)
                || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Err(format!("global {gi}: invalid name {name:?}"));
            }
            if !seen.insert(name.to_string()) {
                return Err(format!("duplicate global name {name}"));
            }
            if g.lane == Lane::Str {
                let init = prog
                    .strings
                    .get(g.init_str_idx as usize)
                    .ok_or_else(|| format!("global {name}: initializer index out of bounds"))?;
                if std::str::from_utf8(init).is_err() {
                    return Err(format!("global {name}: initializer is not valid UTF-8"));
                }
            }
            if g.lane == Lane::Bool && g.init_bits > 1 {
                return Err(format!("global {name}: bool initializer must be 0 or 1"));
            }
        }
    }
    let n = prog.frames.len();

    // Segments: each function body, then main. Function bodies must be
    // contiguous from frame 0 in table order, and main follows them.
    let mut segments: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let mut expect_entry = 0usize;
    let mut seen_names: HashSet<String> = HashSet::new();
    for (fi, f) in prog.functions.iter().enumerate() {
        if f.entry as usize != expect_entry {
            return Err(format!(
                "function {fi}: entry {} is not contiguous (expected {expect_entry})",
                f.entry
            ));
        }
        if f.len == 0 {
            return Err(format!("function {fi}: empty body"));
        }
        let end = f.entry as usize + f.len as usize;
        if end > n {
            return Err(format!("function {fi}: body extends past end of program"));
        }
        if f.params.len() > MAX_PARAMS {
            return Err(format!("function {fi}: too many parameters"));
        }
        if f.ret == Lane::Args || f.params.contains(&Lane::Args) {
            return Err(format!(
                "function {fi}: args lane is not allowed in a signature"
            ));
        }
        if f.captures.len() > MAX_CAPTURES || f.captures.contains(&Lane::Args) {
            return Err(format!(
                "function {fi}: invalid captures (max {MAX_CAPTURES}, no args lane)"
            ));
        }
        let name = prog
            .strings
            .get(f.name_idx as usize)
            .ok_or_else(|| format!("function {fi}: name index out of bounds"))?;
        let name = std::str::from_utf8(name)
            .map_err(|_| format!("function {fi}: name is not valid UTF-8"))?;
        if name.is_empty()
            || name
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false)
            || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(format!("function {fi}: invalid name {name:?}"));
        }
        if !seen_names.insert(name.to_string()) {
            return Err(format!("duplicate function name {name}"));
        }
        if !prog.frames[f.entry as usize..end]
            .iter()
            .any(|fr| fr.op == Op::Return)
        {
            return Err(format!("function {name}: body has no return"));
        }
        segments.push((f.entry as usize, end, Some(fi)));
        expect_entry = end;
    }
    if prog.main_entry != expect_entry {
        return Err(format!(
            "main_entry {} does not follow function bodies (expected {expect_entry})",
            prog.main_entry
        ));
    }
    if prog.main_entry > n {
        return Err("main_entry past end of program".into());
    }
    segments.push((prog.main_entry, n, None));
    let segment_of = |pc: usize| -> (usize, usize, Option<usize>) {
        for &(s, e, f) in &segments {
            if pc >= s && pc < e {
                return (s, e, f);
            }
        }
        // pc == n (empty main) or unreachable; treat as main segment.
        (prog.main_entry, n, None)
    };

    // First pass: match loop pairs (within one segment).
    let mut loop_ranges: Vec<(usize, usize)> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (i, f) in prog.frames.iter().enumerate() {
        match f.op {
            Op::LoopStart => {
                if f.imm < 0 || f.imm as usize >= n {
                    return Err(format!(
                        "frame {i}: loop_start target {} out of bounds",
                        f.imm
                    ));
                }
                stack.push(i);
            }
            Op::LoopEnd => {
                let start = stack
                    .pop()
                    .ok_or_else(|| format!("frame {i}: loop_end without loop_start"))?;
                if prog.frames[start].imm as usize != i || f.imm as usize != start {
                    return Err(format!(
                        "frame {i}: loop_start/loop_end do not reference each other"
                    ));
                }
                if segment_of(start) != segment_of(i) {
                    return Err(format!("frame {i}: loop crosses a function boundary"));
                }
                loop_ranges.push((start, i));
            }
            _ => {}
        }
    }
    if let Some(start) = stack.pop() {
        return Err(format!(
            "frame {start}: loop_start without matching loop_end"
        ));
    }
    let inside_loop = |pc: usize, ranges: &[(usize, usize)]| -> Vec<(usize, usize)> {
        ranges
            .iter()
            .cloned()
            .filter(|&(s, e)| pc > s && pc < e)
            .collect()
    };

    let mut lanes: Vec<Lane> = Vec::with_capacity(n);
    // For frames producing an argument list, the lanes of its entries.
    let mut arg_types: Vec<Option<Vec<Lane>>> = Vec::with_capacity(n);
    // PMD-003 static bounds analysis: the constant i64 value of each
    // frame when constant propagation can prove it, and the known
    // length of each array-valued frame. `None` means "not provable
    // statically" and the runtime check decides, exactly as before.
    // Soundness: array lengths never change (set is copy-on-write and
    // returns an array of the same length), constants are immutable
    // SSA values, and every propagation rule below only fires on
    // operands whose values are already proven. Overflow in a folded
    // operation yields `None`, never a wrapped "constant".
    let mut const_i64: Vec<Option<i64>> = Vec::with_capacity(n);
    let mut array_len_known: Vec<Option<i64>> = Vec::with_capacity(n);
    // 1.0.16 interval + length analysis for bounds evidence:
    // proven inclusive i64 interval per frame, and proven
    // string/bytes/JSON-array lengths. `None` = not provable;
    // the runtime check decides, exactly as before.
    let mut interval_i64: Vec<Option<(i64, i64)>> = Vec::with_capacity(n);
    let mut str_len_known: Vec<Option<i64>> = Vec::with_capacity(n);
    let mut bytes_len_known: Vec<Option<i64>> = Vec::with_capacity(n);
    let mut json_len_known: Vec<Option<i64>> = Vec::with_capacity(n);
    let mut bounds_sites: Vec<BoundsSite> = Vec::new();

    for (pc, f) in prog.frames.iter().enumerate() {
        let (seg_start, seg_end, seg_fn) = segment_of(pc);
        if f.flags != 0 && f.op != Op::LoadArena {
            return Err(format!(
                "frame {pc}: flags {} are only defined on load_arena ownership frames",
                f.flags
            ));
        }
        let need = f.op.required_cap();
        if need != 0 && prog.caps & need == 0 {
            return Err(format!(
                "frame {pc}: {} requires capability {:?}, not granted in header",
                f.op.name(),
                cap::names(need)
            ));
        }
        // Operand lane with SSA + segment isolation check.
        let src = |idx: i32, what: &str| -> Result<Lane, String> {
            if idx < seg_start as i32 || idx as usize >= pc {
                return Err(format!(
                    "frame {pc}: {what} references %{idx}, which is not an earlier frame of the same function/main segment (SSA order / bounds)"
                ));
            }
            Ok(lanes[idx as usize])
        };
        let expect = |idx: i32, what: &str, want: Lane| -> Result<Lane, String> {
            let got = src(idx, what)?;
            if got != want {
                return Err(format!(
                    "frame {pc}: {} needs {want} operand ({what}), got {got}",
                    f.op.name()
                ));
            }
            Ok(got)
        };
        let mut this_arg_types: Option<Vec<Lane>> = None;

        let lane = match f.op {
            Op::ConstF64 | Op::ConstI64 => {
                if f.imm < 0 || f.imm as usize >= prog.consts.len() {
                    return Err(format!("frame {pc}: const index {} out of bounds", f.imm));
                }
                if f.op == Op::ConstF64 {
                    Lane::F64
                } else {
                    Lane::I64
                }
            }
            Op::ConstBool => {
                if f.imm != 0 && f.imm != 1 {
                    return Err(format!("frame {pc}: const_bool immediate must be 0 or 1"));
                }
                Lane::Bool
            }
            Op::ConstStr | Op::ConstBytes => {
                if f.imm < 0 || f.imm as usize >= prog.strings.len() {
                    return Err(format!("frame {pc}: string index {} out of bounds", f.imm));
                }
                if f.op == Op::ConstStr
                    && std::str::from_utf8(&prog.strings[f.imm as usize]).is_err()
                {
                    return Err(format!("frame {pc}: const_str entry is not valid UTF-8"));
                }
                if f.op == Op::ConstStr {
                    Lane::Str
                } else {
                    Lane::Bytes
                }
            }
            Op::LoadArena => {
                if f.imm < 0 || f.imm as usize >= prog.arenas.len() {
                    return Err(format!("frame {pc}: arena index {} out of bounds", f.imm));
                }
                let kind = prog.arenas[f.imm as usize].kind;
                match (kind, f.flags) {
                    (0, 0) => {}
                    (ownership::OWNED_ARENA_KIND, ownership::OWN_SNAPSHOT) => {}
                    (ownership::OWNED_ARENA_KIND, ownership::OWN_MUTATE) => {
                        // Token snapshot + new value, both vec<f64>;
                        // token liveness is checked by the ownership
                        // analysis after this pass.
                        let _ = src(f.a, "src_a")?;
                        let _ = src(f.b, "src_b")?;
                    }
                    (ownership::OWNED_ARENA_KIND, 0) => {
                        return Err(format!(
                            "frame {pc}: owned buffer a{} must be read with own_snapshot, not load_arena",
                            f.imm
                        ));
                    }
                    _ => {
                        return Err(format!(
                            "frame {pc}: unsupported arena kind {kind} / flags {}",
                            f.flags
                        ));
                    }
                }
                Lane::VecF64
            }
            Op::Param => {
                let fi = seg_fn.ok_or_else(|| format!("frame {pc}: param outside a function"))?;
                let params = &prog.functions[fi].params;
                if f.imm < 0 || f.imm as usize >= params.len() {
                    return Err(format!(
                        "frame {pc}: param index {} out of bounds (function takes {})",
                        f.imm,
                        params.len()
                    ));
                }
                params[f.imm as usize]
            }
            Op::Arg => {
                let la = src(f.a, "src_a")?;
                if la == Lane::Args {
                    return Err(format!("frame {pc}: arg cannot wrap an argument list"));
                }
                this_arg_types = Some(vec![la]);
                Lane::Args
            }
            Op::ArgPush => {
                let la = src(f.a, "src_a")?;
                if la != Lane::Args {
                    return Err(format!(
                        "frame {pc}: arg_push needs an argument list, got {la}"
                    ));
                }
                let lb = src(f.b, "src_b")?;
                if lb == Lane::Args {
                    return Err(format!(
                        "frame {pc}: arg_push cannot append an argument list"
                    ));
                }
                let mut types = arg_types[f.a as usize].clone().unwrap_or_default();
                types.push(lb);
                if types.len() > MAX_PARAMS {
                    return Err(format!(
                        "frame {pc}: too many call arguments (max {MAX_PARAMS})"
                    ));
                }
                this_arg_types = Some(types);
                Lane::Args
            }
            Op::Call => {
                if f.imm < 0 || f.imm as usize >= prog.functions.len() {
                    return Err(format!(
                        "frame {pc}: function index {} out of bounds",
                        f.imm
                    ));
                }
                let callee = &prog.functions[f.imm as usize];
                if !callee.captures.is_empty() {
                    return Err(format!(
                        "frame {pc}: {} captures values; call it through a closure (closure_new + call_closure), not call",
                        prog.function_name(callee)
                    ));
                }
                if callee.params.is_empty() {
                    if f.a != -1 {
                        return Err(format!(
                            "frame {pc}: call to {} takes no arguments",
                            prog.function_name(callee)
                        ));
                    }
                } else {
                    let la = src(f.a, "arguments")?;
                    if la != Lane::Args {
                        return Err(format!(
                            "frame {pc}: call needs an argument list (arg/arg_push), got {la}"
                        ));
                    }
                    let types = arg_types[f.a as usize].clone().unwrap_or_default();
                    if types != callee.params {
                        return Err(format!(
                            "frame {pc}: call to {} argument lanes {:?} do not match parameters {:?}",
                            prog.function_name(callee),
                            types.iter().map(|l| l.name()).collect::<Vec<_>>(),
                            callee.params.iter().map(|l| l.name()).collect::<Vec<_>>()
                        ));
                    }
                }
                callee.ret
            }
            Op::Return => {
                let fi = seg_fn.ok_or_else(|| format!("frame {pc}: return outside a function"))?;
                let want = prog.functions[fi].ret;
                expect(f.a, "return value", want)?;
                want
            }
            Op::AddF | Op::SubF | Op::MulF | Op::DivF => {
                let la = src(f.a, "src_a")?;
                let lb = src(f.b, "src_b")?;
                match (la, lb) {
                    (Lane::F64, Lane::F64) => Lane::F64,
                    (Lane::VecF64, Lane::F64)
                    | (Lane::F64, Lane::VecF64)
                    | (Lane::VecF64, Lane::VecF64) => Lane::VecF64,
                    _ => {
                        return Err(format!(
                            "frame {pc}: {} needs f64 operands, got {la} and {lb}",
                            f.op.name()
                        ))
                    }
                }
            }
            Op::NegF => {
                let la = src(f.a, "src_a")?;
                if la != Lane::F64 && la != Lane::VecF64 {
                    return Err(format!("frame {pc}: neg_f needs f64 operand, got {la}"));
                }
                la
            }
            Op::AddI | Op::SubI | Op::MulI | Op::DivI => {
                let la = src(f.a, "src_a")?;
                let lb = src(f.b, "src_b")?;
                if la != Lane::I64 || lb != Lane::I64 {
                    return Err(format!(
                        "frame {pc}: {} needs i64 operands, got {la} and {lb}",
                        f.op.name()
                    ));
                }
                Lane::I64
            }
            Op::CmpGtF | Op::CmpLtF | Op::CmpEqF => {
                let la = src(f.a, "src_a")?;
                let lb = src(f.b, "src_b")?;
                match (la, lb) {
                    (Lane::F64, Lane::F64) => Lane::Bool,
                    (Lane::VecF64, Lane::F64)
                    | (Lane::F64, Lane::VecF64)
                    | (Lane::VecF64, Lane::VecF64) => Lane::VecBool,
                    _ => {
                        return Err(format!(
                            "frame {pc}: {} needs f64 operands, got {la} and {lb}",
                            f.op.name()
                        ))
                    }
                }
            }
            Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                let la = src(f.a, "src_a")?;
                let lb = src(f.b, "src_b")?;
                if la != Lane::I64 || lb != Lane::I64 {
                    return Err(format!(
                        "frame {pc}: {} needs i64 operands, got {la} and {lb}",
                        f.op.name()
                    ));
                }
                Lane::Bool
            }
            Op::Select => {
                let lm = src(f.a, "mask")?;
                let la = src(f.b, "src_b")?;
                let lb = src(f.imm, "else branch")?;
                if la != lb {
                    return Err(format!("frame {pc}: select branches differ: {la} vs {lb}"));
                }
                match (lm, la) {
                    (Lane::Bool, Lane::Args) => {
                        return Err(format!("frame {pc}: select cannot choose argument lists"))
                    }
                    (Lane::Bool, _) => la,
                    (Lane::VecBool, Lane::VecF64) => Lane::VecF64,
                    _ => {
                        return Err(format!(
                            "frame {pc}: select mask {lm} does not match value lane {la}"
                        ))
                    }
                }
            }
            Op::SelectZero => {
                let lm = src(f.a, "mask")?;
                let lv = src(f.b, "src_b")?;
                match (lm, lv) {
                    (Lane::Bool, Lane::F64) => Lane::F64,
                    (Lane::VecBool, Lane::VecF64) => Lane::VecF64,
                    _ => {
                        return Err(format!(
                            "frame {pc}: select_zero mask {lm} does not match value lane {lv}"
                        ))
                    }
                }
            }
            Op::ReduceSum => {
                expect(f.a, "src_a", Lane::VecF64)?;
                Lane::F64
            }
            Op::ReduceCount => {
                expect(f.a, "src_a", Lane::VecBool)?;
                Lane::I64
            }
            Op::AssertFinite => {
                let la = src(f.a, "src_a")?;
                if la != Lane::F64 && la != Lane::VecF64 {
                    return Err(format!("frame {pc}: assert_finite needs f64, got {la}"));
                }
                la
            }
            Op::PrintF => {
                expect(f.a, "src_a", Lane::F64)?;
                Lane::F64
            }
            Op::PrintI => {
                expect(f.a, "src_a", Lane::I64)?;
                Lane::I64
            }
            Op::PrintStr => {
                expect(f.a, "src_a", Lane::Str)?;
                Lane::Str
            }
            Op::PrintBool => {
                expect(f.a, "src_a", Lane::Bool)?;
                Lane::Bool
            }
            Op::JumpIfFalse => {
                expect(f.a, "condition", Lane::Bool)?;
                if f.imm <= pc as i32 || f.imm as usize > seg_end {
                    return Err(format!(
                        "frame {pc}: jump target {} must be a later frame in the same segment (forward jumps only)",
                        f.imm
                    ));
                }
                for (s, e) in inside_loop(f.imm as usize, &loop_ranges) {
                    if !(pc > s && pc < e) {
                        return Err(format!("frame {pc}: jump lands inside loop body {s}..{e}"));
                    }
                }
                Lane::Bool
            }
            Op::LoopStart => {
                expect(f.a, "loop count", Lane::I64)?;
                Lane::I64
            }
            Op::LoopEnd => Lane::I64,
            Op::LoopIndex => {
                if inside_loop(pc, &loop_ranges).is_empty() {
                    return Err(format!("frame {pc}: loop_index outside a loop"));
                }
                Lane::I64
            }
            // Strings / bytes
            Op::StrLen => {
                expect(f.a, "src_a", Lane::Str)?;
                Lane::I64
            }
            Op::BytesLen => {
                expect(f.a, "src_a", Lane::Bytes)?;
                Lane::I64
            }
            Op::StrConcat => {
                expect(f.a, "src_a", Lane::Str)?;
                expect(f.b, "src_b", Lane::Str)?;
                Lane::Str
            }
            Op::BytesConcat => {
                expect(f.a, "src_a", Lane::Bytes)?;
                expect(f.b, "src_b", Lane::Bytes)?;
                Lane::Bytes
            }
            Op::StrEq | Op::StrContains => {
                expect(f.a, "src_a", Lane::Str)?;
                expect(f.b, "src_b", Lane::Str)?;
                Lane::Bool
            }
            Op::StrCmp => {
                expect(f.a, "src_a", Lane::Str)?;
                expect(f.b, "src_b", Lane::Str)?;
                Lane::I64
            }
            Op::BytesEq => {
                expect(f.a, "src_a", Lane::Bytes)?;
                expect(f.b, "src_b", Lane::Bytes)?;
                Lane::Bool
            }
            Op::StrToBytes => {
                expect(f.a, "src_a", Lane::Str)?;
                Lane::Bytes
            }
            Op::BytesToStr => {
                expect(f.a, "src_a", Lane::Bytes)?;
                Lane::Str
            }
            Op::I64ToStr => {
                expect(f.a, "src_a", Lane::I64)?;
                Lane::Str
            }
            Op::F64ToStr => {
                expect(f.a, "src_a", Lane::F64)?;
                Lane::Str
            }
            Op::StrToI64 => {
                expect(f.a, "src_a", Lane::Str)?;
                Lane::I64
            }
            Op::StrToF64 => {
                expect(f.a, "src_a", Lane::Str)?;
                Lane::F64
            }
            Op::StrSlice => {
                expect(f.a, "src_a", Lane::Str)?;
                expect(f.b, "start", Lane::I64)?;
                expect(f.imm, "end", Lane::I64)?;
                Lane::Str
            }
            Op::BytesSlice => {
                expect(f.a, "src_a", Lane::Bytes)?;
                expect(f.b, "start", Lane::I64)?;
                expect(f.imm, "end", Lane::I64)?;
                Lane::Bytes
            }
            Op::BytesGet => {
                expect(f.a, "src_a", Lane::Bytes)?;
                expect(f.b, "index", Lane::I64)?;
                Lane::I64
            }
            // Arrays
            Op::ArrayI64New => {
                expect(f.a, "length", Lane::I64)?;
                expect(f.b, "fill", Lane::I64)?;
                Lane::ArrI64
            }
            Op::ArrayF64New => {
                expect(f.a, "length", Lane::I64)?;
                expect(f.b, "fill", Lane::F64)?;
                Lane::ArrF64
            }
            Op::ArrayLen => {
                let la = src(f.a, "src_a")?;
                if la != Lane::ArrI64 && la != Lane::ArrF64 {
                    return Err(format!("frame {pc}: array_len needs an array, got {la}"));
                }
                Lane::I64
            }
            Op::ArrayI64Get => {
                expect(f.a, "array", Lane::ArrI64)?;
                expect(f.b, "index", Lane::I64)?;
                Lane::I64
            }
            Op::ArrayI64Set => {
                expect(f.a, "array", Lane::ArrI64)?;
                expect(f.b, "index", Lane::I64)?;
                expect(f.imm, "value", Lane::I64)?;
                Lane::ArrI64
            }
            Op::ArrayF64Get => {
                expect(f.a, "array", Lane::ArrF64)?;
                expect(f.b, "index", Lane::I64)?;
                Lane::F64
            }
            Op::ArrayF64Set => {
                expect(f.a, "array", Lane::ArrF64)?;
                expect(f.b, "index", Lane::I64)?;
                expect(f.imm, "value", Lane::F64)?;
                Lane::ArrF64
            }
            // Conversions / logic
            Op::I64ToF64 => {
                expect(f.a, "src_a", Lane::I64)?;
                Lane::F64
            }
            Op::F64ToI64 => {
                expect(f.a, "src_a", Lane::F64)?;
                Lane::I64
            }
            Op::NotBool => {
                expect(f.a, "src_a", Lane::Bool)?;
                Lane::Bool
            }
            Op::AndBool | Op::OrBool => {
                expect(f.a, "src_a", Lane::Bool)?;
                expect(f.b, "src_b", Lane::Bool)?;
                Lane::Bool
            }
            // JSON
            Op::JsonParse => {
                expect(f.a, "src_a", Lane::Str)?;
                Lane::Json
            }
            Op::JsonStringify | Op::JsonType | Op::JsonAsStr => {
                expect(f.a, "src_a", Lane::Json)?;
                Lane::Str
            }
            Op::JsonGet => {
                expect(f.a, "object", Lane::Json)?;
                expect(f.b, "key", Lane::Str)?;
                Lane::Json
            }
            Op::JsonAt => {
                expect(f.a, "array", Lane::Json)?;
                expect(f.b, "index", Lane::I64)?;
                Lane::Json
            }
            Op::JsonLen | Op::JsonAsI64 => {
                expect(f.a, "src_a", Lane::Json)?;
                Lane::I64
            }
            Op::JsonAsF64 => {
                expect(f.a, "src_a", Lane::Json)?;
                Lane::F64
            }
            Op::JsonAsBool => {
                expect(f.a, "src_a", Lane::Json)?;
                Lane::Bool
            }
            Op::JsonNull => Lane::Json,
            Op::JsonFromI64 => {
                expect(f.a, "src_a", Lane::I64)?;
                Lane::Json
            }
            Op::JsonFromF64 => {
                expect(f.a, "src_a", Lane::F64)?;
                Lane::Json
            }
            Op::JsonFromStr => {
                expect(f.a, "src_a", Lane::Str)?;
                Lane::Json
            }
            Op::JsonFromBool => {
                expect(f.a, "src_a", Lane::Bool)?;
                Lane::Json
            }
            Op::JsonPush => {
                expect(f.a, "array", Lane::Json)?;
                expect(f.b, "value", Lane::Json)?;
                Lane::Json
            }
            Op::JsonSet => {
                expect(f.a, "object", Lane::Json)?;
                expect(f.b, "key", Lane::Str)?;
                expect(f.imm, "value", Lane::Json)?;
                Lane::Json
            }
            // Stdlib
            Op::TimeNowMs | Op::RandomNextI64 => Lane::I64,
            Op::RandomF64 => Lane::F64,
            Op::RandomSeed => {
                expect(f.a, "seed", Lane::I64)?;
                Lane::I64
            }
            Op::RandomRange => {
                expect(f.a, "bound", Lane::I64)?;
                Lane::I64
            }
            Op::FileReadStr => {
                expect(f.a, "path", Lane::Str)?;
                Lane::Str
            }
            Op::FileWriteStr | Op::FileAppendStr => {
                expect(f.a, "path", Lane::Str)?;
                expect(f.b, "content", Lane::Str)?;
                Lane::I64
            }
            Op::FileExists => {
                expect(f.a, "path", Lane::Str)?;
                Lane::Bool
            }
            // Phase 4 routing helpers
            Op::StrStartsWith | Op::StrEndsWith => {
                expect(f.a, "src_a", Lane::Str)?;
                expect(f.b, "src_b", Lane::Str)?;
                Lane::Bool
            }
            Op::StrIndexOf => {
                expect(f.a, "src_a", Lane::Str)?;
                expect(f.b, "needle", Lane::Str)?;
                Lane::I64
            }
            Op::JsonValid => {
                expect(f.a, "src_a", Lane::Str)?;
                Lane::Bool
            }
            // Phase 7
            Op::ClosureNew => {
                if f.imm < 0 || f.imm as usize >= prog.functions.len() {
                    return Err(format!(
                        "frame {pc}: function index {} out of bounds",
                        f.imm
                    ));
                }
                let callee = &prog.functions[f.imm as usize];
                if callee.params != [Lane::I64] || callee.ret != Lane::I64 {
                    return Err(format!(
                        "frame {pc}: closure target {} must have signature fn(i64) -> i64",
                        prog.function_name(callee)
                    ));
                }
                if callee.captures.is_empty() {
                    if f.a != -1 {
                        return Err(format!(
                            "frame {pc}: {} captures nothing; closure_new takes no capture values",
                            prog.function_name(callee)
                        ));
                    }
                } else {
                    let la = src(f.a, "captures")?;
                    if la != Lane::Args {
                        return Err(format!(
                            "frame {pc}: closure_new needs a capture list, got {la}"
                        ));
                    }
                    let types = arg_types[f.a as usize].clone().unwrap_or_default();
                    if types != callee.captures {
                        return Err(format!(
                            "frame {pc}: closure_new capture lanes {:?} do not match captures {:?} of {}",
                            types.iter().map(|l| l.name()).collect::<Vec<_>>(),
                            callee.captures.iter().map(|l| l.name()).collect::<Vec<_>>(),
                            prog.function_name(callee)
                        ));
                    }
                }
                Lane::Closure
            }
            Op::Capture => {
                let fi = seg_fn.ok_or_else(|| format!("frame {pc}: capture outside a function"))?;
                let captures = &prog.functions[fi].captures;
                if f.imm < 0 || f.imm as usize >= captures.len() {
                    return Err(format!(
                        "frame {pc}: capture index {} out of bounds (function captures {})",
                        f.imm,
                        captures.len()
                    ));
                }
                captures[f.imm as usize]
            }
            Op::CallClosure => {
                expect(f.a, "closure", Lane::Closure)?;
                expect(f.b, "argument", Lane::I64)?;
                Lane::I64
            }
            Op::GlobalGet => {
                if f.imm < 0 || f.imm as usize >= prog.globals.len() {
                    return Err(format!("frame {pc}: global index {} out of bounds", f.imm));
                }
                prog.globals[f.imm as usize].lane
            }
            Op::GlobalSet => {
                if f.imm < 0 || f.imm as usize >= prog.globals.len() {
                    return Err(format!("frame {pc}: global index {} out of bounds", f.imm));
                }
                let g = &prog.globals[f.imm as usize];
                if g.is_const {
                    return Err(format!(
                        "frame {pc}: {} is a const; global_set is not allowed",
                        prog.global_name(g)
                    ));
                }
                expect(f.a, "value", g.lane)?;
                g.lane
            }
            Op::ResultOk => {
                expect(f.a, "value", Lane::I64)?;
                Lane::ResultI64
            }
            Op::ResultErr => {
                expect(f.a, "error message", Lane::Str)?;
                Lane::ResultI64
            }
            Op::ResultIsOk => {
                expect(f.a, "result", Lane::ResultI64)?;
                Lane::Bool
            }
            Op::ResultUnwrap | Op::ResultTry => {
                expect(f.a, "result", Lane::ResultI64)?;
                if f.op == Op::ResultTry {
                    let fi = seg_fn
                        .ok_or_else(|| format!("frame {pc}: result_try outside a function"))?;
                    if prog.functions[fi].ret != Lane::ResultI64 {
                        return Err(format!(
                            "frame {pc}: result_try needs the enclosing function to return result_i64"
                        ));
                    }
                }
                Lane::I64
            }
            Op::ResultUnwrapOr => {
                expect(f.a, "result", Lane::ResultI64)?;
                expect(f.b, "default", Lane::I64)?;
                Lane::I64
            }
            Op::ResultErrMsg => {
                expect(f.a, "result", Lane::ResultI64)?;
                Lane::Str
            }
            Op::FfiCallI64 | Op::FfiCallStr => {
                let spec = ffi_spec(prog, f.imm).map_err(|e| format!("frame {pc}: {e}"))?;
                if f.op == Op::FfiCallStr && spec.ret != b's' {
                    return Err(format!(
                        "frame {pc}: ffi_call_str needs an s return kind in its signature"
                    ));
                }
                if f.op == Op::FfiCallI64 && spec.ret == b's' {
                    return Err(format!(
                        "frame {pc}: ffi_call_i64 cannot use an s return kind; use ffi_call_str"
                    ));
                }
                if spec.args.is_empty() {
                    if f.a != -1 {
                        return Err(format!("frame {pc}: ffi call takes no arguments"));
                    }
                } else {
                    let la = src(f.a, "arguments")?;
                    if la != Lane::Args {
                        return Err(format!(
                            "frame {pc}: ffi call needs an argument list, got {la}"
                        ));
                    }
                    let types = arg_types[f.a as usize].clone().unwrap_or_default();
                    let want: Vec<Lane> = spec
                        .args
                        .iter()
                        .map(|k| if *k == b's' { Lane::Str } else { Lane::I64 })
                        .collect();
                    if types != want {
                        return Err(format!(
                            "frame {pc}: ffi argument lanes {:?} do not match signature {:?}",
                            types.iter().map(|l| l.name()).collect::<Vec<_>>(),
                            want.iter().map(|l| l.name()).collect::<Vec<_>>()
                        ));
                    }
                }
                if f.op == Op::FfiCallStr {
                    Lane::Str
                } else {
                    Lane::I64
                }
            }
            // 1.0.7 SQLite: handle is an opaque i64.
            Op::SqliteOpen => {
                expect(f.a, "path", Lane::Str)?;
                Lane::I64
            }
            Op::SqliteExec => {
                expect(f.a, "handle", Lane::I64)?;
                expect(f.b, "sql", Lane::Str)?;
                Lane::I64
            }
            Op::SqliteQuery => {
                expect(f.a, "handle", Lane::I64)?;
                expect(f.b, "sql", Lane::Str)?;
                Lane::Str
            }
            Op::SqliteClose => {
                expect(f.a, "handle", Lane::I64)?;
                Lane::Bool
            }
        };
        // PMD-003 + 1.0.16 bounds evidence: classify every
        // bounds-checked access. An access whose index interval is
        // proven entirely out of bounds (or a slice proven invalid)
        // is rejected here; an access proven always in bounds is
        // recorded as proven_safe; anything else keeps its runtime
        // bounds check and is recorded as runtime-checked.
        {
            let idx_interval = |slot: i32| -> Option<(i64, i64)> {
                if slot >= 0 && (slot as usize) < interval_i64.len() {
                    interval_i64[slot as usize]
                } else {
                    None
                }
            };
            let len_of = |slot: i32, table: &[Option<i64>]| -> Option<i64> {
                if slot >= 0 && (slot as usize) < table.len() {
                    table[slot as usize]
                } else {
                    None
                }
            };
            let mut record_index_access = |length: Option<i64>| -> Result<(), String> {
                let interval = idx_interval(f.b);
                if let (Some((lo, hi)), Some(len)) = (interval, length) {
                    if hi < 0 || lo >= len {
                        return Err(format!(
                            "frame {pc}: {} index interval [{lo}, {hi}] is out of bounds                              (length {len}); statically proven out of bounds, so the                              verifier rejects this program instead of failing at run time",
                            f.op.name()
                        ));
                    }
                }
                if let Some((_, hi)) = interval {
                    if hi < 0 {
                        return Err(format!(
                            "frame {pc}: {} index interval [{}, {hi}] is out of bounds                              (negative index); statically proven out of bounds, so the                              verifier rejects this program instead of failing at run time",
                            f.op.name(),
                            interval.map(|(lo, _)| lo).unwrap_or(hi)
                        ));
                    }
                }
                let proven = match (interval, length) {
                    (Some((lo, hi)), Some(len)) => lo >= 0 && hi < len,
                    _ => false,
                };
                bounds_sites.push(BoundsSite {
                    frame: pc,
                    op: f.op.name(),
                    proven_safe: proven,
                    index_interval: interval,
                    length,
                });
                Ok(())
            };
            match f.op {
                Op::ArrayI64Get | Op::ArrayI64Set | Op::ArrayF64Get | Op::ArrayF64Set => {
                    record_index_access(len_of(f.a, &array_len_known))?;
                }
                Op::BytesGet => {
                    record_index_access(len_of(f.a, &bytes_len_known))?;
                }
                Op::JsonAt => {
                    record_index_access(len_of(f.a, &json_len_known))?;
                }
                Op::StrSlice | Op::BytesSlice => {
                    let length = if f.op == Op::StrSlice {
                        len_of(f.a, &str_len_known)
                    } else {
                        len_of(f.a, &bytes_len_known)
                    };
                    let start_iv = idx_interval(f.b);
                    let end_iv = idx_interval(f.imm);
                    if let (Some((slo, shi)), Some((elo, ehi))) = (start_iv, end_iv) {
                        let proven_invalid =
                            shi < 0 || ehi < slo || length.is_some_and(|len| elo > len);
                        if proven_invalid {
                            return Err(format!(
                                "frame {pc}: {} slice [{slo}, {shi}]..[{elo}, {ehi}] is                                  out of bounds{}; statically proven out of bounds, so                                  the verifier rejects this program instead of failing                                  at run time",
                                f.op.name(),
                                length
                                    .map(|len| format!(" (length {len})"))
                                    .unwrap_or_default()
                            ));
                        }
                    }
                    let proven = match (start_iv, end_iv, length) {
                        (Some((slo, shi)), Some((elo, ehi)), Some(len)) => {
                            slo >= 0 && shi <= elo && ehi <= len
                        }
                        _ => false,
                    };
                    bounds_sites.push(BoundsSite {
                        frame: pc,
                        op: f.op.name(),
                        proven_safe: proven,
                        index_interval: start_iv,
                        length,
                    });
                }
                _ => {}
            }
        }
        let known_const: Option<i64> = match f.op {
            Op::ConstI64 => prog.consts.get(f.imm as usize).map(|bits| *bits as i64),
            Op::AddI => match (const_i64[f.a as usize], const_i64[f.b as usize]) {
                (Some(x), Some(y)) => x.checked_add(y),
                _ => None,
            },
            Op::SubI => match (const_i64[f.a as usize], const_i64[f.b as usize]) {
                (Some(x), Some(y)) => x.checked_sub(y),
                _ => None,
            },
            Op::MulI => match (const_i64[f.a as usize], const_i64[f.b as usize]) {
                (Some(x), Some(y)) => x.checked_mul(y),
                _ => None,
            },
            Op::DivI => match (const_i64[f.a as usize], const_i64[f.b as usize]) {
                (Some(x), Some(y)) if y != 0 => x.checked_div(y),
                _ => None,
            },
            Op::ArrayLen => array_len_known[f.a as usize],
            Op::StrLen => str_len_known[f.a as usize],
            Op::BytesLen => bytes_len_known[f.a as usize],
            Op::JsonLen => json_len_known[f.a as usize],
            Op::Select => match (const_i64[f.b as usize], const_i64[f.imm as usize]) {
                (Some(x), Some(y)) if x == y => Some(x),
                _ => None,
            },
            _ => None,
        };
        let known_len: Option<i64> = match f.op {
            Op::ArrayI64New | Op::ArrayF64New => const_i64[f.a as usize].filter(|len| *len >= 0),
            Op::ArrayI64Set | Op::ArrayF64Set => array_len_known[f.a as usize],
            Op::Select => match (
                array_len_known[f.b as usize],
                array_len_known[f.imm as usize],
            ) {
                (Some(x), Some(y)) if x == y => Some(x),
                _ => None,
            },
            _ => None,
        };
        let known_str_len: Option<i64> = match f.op {
            Op::ConstStr => prog
                .strings
                .get(f.imm as usize)
                .map(|bytes| bytes.len() as i64),
            Op::StrConcat => match (str_len_known[f.a as usize], str_len_known[f.b as usize]) {
                (Some(x), Some(y)) => x.checked_add(y),
                _ => None,
            },
            Op::BytesToStr => bytes_len_known[f.a as usize],
            Op::Select => match (str_len_known[f.b as usize], str_len_known[f.imm as usize]) {
                (Some(x), Some(y)) if x == y => Some(x),
                _ => None,
            },
            _ => None,
        };
        let known_bytes_len: Option<i64> = match f.op {
            Op::ConstBytes => prog
                .strings
                .get(f.imm as usize)
                .map(|bytes| bytes.len() as i64),
            Op::BytesConcat => {
                match (bytes_len_known[f.a as usize], bytes_len_known[f.b as usize]) {
                    (Some(x), Some(y)) => x.checked_add(y),
                    _ => None,
                }
            }
            Op::StrToBytes => str_len_known[f.a as usize],
            Op::Select => match (
                bytes_len_known[f.b as usize],
                bytes_len_known[f.imm as usize],
            ) {
                (Some(x), Some(y)) if x == y => Some(x),
                _ => None,
            },
            _ => None,
        };
        let known_json_len: Option<i64> = match f.op {
            Op::JsonNull => Some(0),
            Op::JsonParse => {
                // Only when the parsed text is a known constant
                // string: parse it here and record the array length.
                let text_frame = if f.a >= 0 && (f.a as usize) < pc {
                    Some(prog.frames[f.a as usize])
                } else {
                    None
                };
                match text_frame {
                    Some(tf) if tf.op == Op::ConstStr => prog
                        .strings
                        .get(tf.imm as usize)
                        .and_then(|bytes| std::str::from_utf8(bytes).ok())
                        .and_then(|text| parse_json(text).ok())
                        .and_then(|value| match value {
                            JsonValue::Arr(items) => Some(items.len() as i64),
                            JsonValue::Obj(pairs) => Some(pairs.len() as i64),
                            _ => None,
                        }),
                    _ => None,
                }
            }
            Op::Select => match (json_len_known[f.b as usize], json_len_known[f.imm as usize]) {
                (Some(x), Some(y)) if x == y => Some(x),
                _ => None,
            },
            _ => None,
        };
        let known_interval: Option<(i64, i64)> = match f.op {
            _ if known_const.is_some() => known_const.map(|v| (v, v)),
            Op::AddI => match (interval_i64[f.a as usize], interval_i64[f.b as usize]) {
                (Some((alo, ahi)), Some((blo, bhi))) => {
                    match (alo.checked_add(blo), ahi.checked_add(bhi)) {
                        (Some(lo), Some(hi)) => Some((lo, hi)),
                        _ => None,
                    }
                }
                _ => None,
            },
            Op::SubI => match (interval_i64[f.a as usize], interval_i64[f.b as usize]) {
                (Some((alo, ahi)), Some((blo, bhi))) => {
                    match (alo.checked_sub(bhi), ahi.checked_sub(blo)) {
                        (Some(lo), Some(hi)) => Some((lo, hi)),
                        _ => None,
                    }
                }
                _ => None,
            },
            Op::MulI => match (interval_i64[f.a as usize], interval_i64[f.b as usize]) {
                (Some((alo, ahi)), Some((blo, bhi))) => {
                    let corners = [
                        alo.checked_mul(blo),
                        alo.checked_mul(bhi),
                        ahi.checked_mul(blo),
                        ahi.checked_mul(bhi),
                    ];
                    if corners.iter().all(|c| c.is_some()) {
                        let values: Vec<i64> = corners.iter().map(|c| c.unwrap()).collect();
                        Some((*values.iter().min().unwrap(), *values.iter().max().unwrap()))
                    } else {
                        None
                    }
                }
                _ => None,
            },
            Op::LoopIndex => {
                // Innermost enclosing loop with a constant count:
                // the index ranges over [0, count-1] each iteration.
                let mut result = None;
                let mut best_span = usize::MAX;
                for &(ls, le) in &loop_ranges {
                    if pc > ls && pc < le && le - ls < best_span {
                        best_span = le - ls;
                        let count_slot = prog.frames[ls].a;
                        result = if count_slot >= 0 && (count_slot as usize) < const_i64.len() {
                            match const_i64[count_slot as usize] {
                                Some(count) if count > 0 => Some((0, count - 1)),
                                _ => None,
                            }
                        } else {
                            None
                        };
                    }
                }
                result
            }
            Op::ArrayLen => array_len_known[f.a as usize].map(|len| (len, len)),
            Op::StrLen => str_len_known[f.a as usize].map(|len| (len, len)),
            Op::BytesLen => bytes_len_known[f.a as usize].map(|len| (len, len)),
            Op::JsonLen => json_len_known[f.a as usize].map(|len| (len, len)),
            Op::BytesGet => Some((0, 255)),
            Op::Select => match (interval_i64[f.b as usize], interval_i64[f.imm as usize]) {
                (Some((alo, ahi)), Some((blo, bhi))) => Some((alo.min(blo), ahi.max(bhi))),
                _ => None,
            },
            _ => None,
        };
        const_i64.push(known_const);
        array_len_known.push(known_len);
        interval_i64.push(known_interval);
        str_len_known.push(known_str_len);
        bytes_len_known.push(known_bytes_len);
        json_len_known.push(known_json_len);
        lanes.push(lane);
        arg_types.push(this_arg_types);
    }
    ownership::analyze(prog, &lanes)?;
    Ok((
        lanes,
        BoundsEvidence {
            sites: bounds_sites,
        },
    ))
}

/// Verify and stamp the inferred lanes into the frames.
pub fn verify_and_stamp(prog: &mut Program) -> Result<Vec<Lane>, String> {
    let lanes = verify(prog)?;
    for (f, lane) in prog.frames.iter_mut().zip(lanes.iter()) {
        f.lane = *lane;
    }
    Ok(lanes)
}

/// JSON value. Objects preserve insertion order; duplicate keys keep the
/// first position with the last value. Numbers are f64 (integers above
/// 2^53 lose precision, as in many JSON implementations).
#[derive(Clone, PartialEq, Debug)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonValue>),
    Obj(Vec<(String, JsonValue)>),
}

impl JsonValue {
    /// Object field lookup (`None` for non-objects and missing keys).
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn type_name(&self) -> &'static str {
        match self {
            JsonValue::Null => "null",
            JsonValue::Bool(_) => "bool",
            JsonValue::Num(_) => "number",
            JsonValue::Str(_) => "string",
            JsonValue::Arr(_) => "array",
            JsonValue::Obj(_) => "object",
        }
    }
}

/// Nesting depth, computed iteratively so deeply built values are safe.
fn json_depth(v: &JsonValue) -> usize {
    let mut max = 0usize;
    let mut stack: Vec<(&JsonValue, usize)> = vec![(v, 1)];
    while let Some((cur, d)) = stack.pop() {
        max = max.max(d);
        match cur {
            JsonValue::Arr(items) => {
                for it in items {
                    stack.push((it, d + 1));
                }
            }
            JsonValue::Obj(pairs) => {
                for (_, it) in pairs {
                    stack.push((it, d + 1));
                }
            }
            _ => {}
        }
    }
    max
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn err(&self, msg: &str) -> String {
        format!("json parse error at byte {}: {msg}", self.pos)
    }
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).cloned()
    }
    fn skip_ws(&mut self) {
        while matches!(
            self.peek(),
            Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r')
        ) {
            self.pos += 1;
        }
    }
    fn expect(&mut self, b: u8) -> Result<(), String> {
        self.skip_ws();
        if self.peek() == Some(b) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(&format!("expected '{}'", b as char)))
        }
    }
    fn literal(&mut self, lit: &str) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(self.err(&format!("expected {lit}")))
        }
    }
    fn value(&mut self, depth: usize) -> Result<JsonValue, String> {
        if depth > MAX_JSON_DEPTH {
            return Err(self.err("nesting too deep"));
        }
        self.skip_ws();
        match self.peek() {
            Some(b'n') => {
                self.literal("null")?;
                Ok(JsonValue::Null)
            }
            Some(b't') => {
                self.literal("true")?;
                Ok(JsonValue::Bool(true))
            }
            Some(b'f') => {
                self.literal("false")?;
                Ok(JsonValue::Bool(false))
            }
            Some(b'"') => Ok(JsonValue::Str(self.string()?)),
            Some(b'[') => {
                self.pos += 1;
                let mut items = Vec::new();
                self.skip_ws();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(JsonValue::Arr(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            return Ok(JsonValue::Arr(items));
                        }
                        _ => return Err(self.err("expected ',' or ']' in array")),
                    }
                }
            }
            Some(b'{') => {
                self.pos += 1;
                let mut pairs: Vec<(String, JsonValue)> = Vec::new();
                self.skip_ws();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(JsonValue::Obj(pairs));
                }
                loop {
                    self.skip_ws();
                    if self.peek() != Some(b'"') {
                        return Err(self.err("expected string key in object"));
                    }
                    let key = self.string()?;
                    self.expect(b':')?;
                    let val = self.value(depth + 1)?;
                    if let Some(slot) = pairs.iter_mut().find(|(k, _)| *k == key) {
                        slot.1 = val;
                    } else {
                        pairs.push((key, val));
                    }
                    self.skip_ws();
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            return Ok(JsonValue::Obj(pairs));
                        }
                        _ => return Err(self.err("expected ',' or '}' in object")),
                    }
                }
            }
            Some(b'-') | Some(b'0'..=b'9') => self.number(),
            _ => Err(self.err("unexpected character")),
        }
    }
    fn hex4(&mut self) -> Result<u32, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err(self.err("truncated \\u escape"));
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| self.err("bad \\u escape"))?;
        let v = u32::from_str_radix(s, 16).map_err(|_| self.err("bad \\u escape"))?;
        self.pos += 4;
        Ok(v)
    }
    fn string(&mut self) -> Result<String, String> {
        // Caller checked the opening quote.
        self.pos += 1;
        // Fast path (1.0.6): no escapes/control chars -> copy the
        // whole chunk at once. Input is a &str, so UTF-8 is valid;
        // chunk boundaries are at ASCII quote/backslash/control
        // bytes, which never split a multi-byte scalar.
        let chunk_start = self.pos;
        let mut i = self.pos;
        while i < self.bytes.len() {
            match self.bytes[i] {
                b'"' => {
                    let out = std::str::from_utf8(&self.bytes[chunk_start..i])
                        .map_err(|_| self.err("invalid UTF-8"))?
                        .to_string();
                    self.pos = i + 1;
                    return Ok(out);
                }
                b'\\' | 0x00..=0x1f => break,
                _ => i += 1,
            }
        }
        // Escape path: copy plain chunks, decode escapes.
        let mut out = String::new();
        loop {
            let cs = self.pos;
            while self.pos < self.bytes.len()
                && !matches!(self.bytes[self.pos], b'"' | b'\\' | 0x00..=0x1f)
            {
                self.pos += 1;
            }
            if self.pos > cs {
                out.push_str(
                    std::str::from_utf8(&self.bytes[cs..self.pos])
                        .map_err(|_| self.err("invalid UTF-8"))?,
                );
            }
            let b = self.peek().ok_or_else(|| self.err("unterminated string"))?;
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let e = self.peek().ok_or_else(|| self.err("unterminated escape"))?;
                    self.pos += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let hi = self.hex4()?;
                            if (0xd800..0xdc00).contains(&hi) {
                                if self.bytes[self.pos..].starts_with(b"\\u") {
                                    self.pos += 2;
                                    let lo = self.hex4()?;
                                    if !(0xdc00..0xe000).contains(&lo) {
                                        return Err(self.err("invalid low surrogate"));
                                    }
                                    let cp = 0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00);
                                    out.push(
                                        char::from_u32(cp)
                                            .ok_or_else(|| self.err("invalid code point"))?,
                                    );
                                } else {
                                    return Err(self.err("unpaired high surrogate"));
                                }
                            } else if (0xdc00..0xe000).contains(&hi) {
                                return Err(self.err("unpaired low surrogate"));
                            } else {
                                out.push(
                                    char::from_u32(hi)
                                        .ok_or_else(|| self.err("invalid code point"))?,
                                );
                            }
                        }
                        _ => return Err(self.err("invalid escape")),
                    }
                }
                _ => return Err(self.err("control character in string")),
            }
        }
    }
    fn number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err(self.err("invalid number")),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("invalid number fraction"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e') | Some(b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+') | Some(b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(self.err("invalid number exponent"));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap();
        // Integer fast path (1.0.6): short integers accumulate
        // directly instead of going through f64 parsing.
        let digits = text.strip_prefix('-').unwrap_or(text);
        if digits.len() <= 15 && digits.bytes().all(|b| b.is_ascii_digit()) {
            let mut v: i64 = 0;
            for b in digits.bytes() {
                v = v * 10 + (b - b'0') as i64;
            }
            if text.starts_with('-') {
                // Preserve the IEEE sign of zero (1.0.26): `-0`
                // is a valid JSON number distinct from `0` as an
                // f64, and the fast path must not erase it.
                if v == 0 {
                    return Ok(JsonValue::Num(-0.0));
                }
                v = -v;
            }
            return Ok(JsonValue::Num(v as f64));
        }
        let v: f64 = text.parse().map_err(|_| self.err("invalid number"))?;
        if !v.is_finite() {
            return Err(self.err("number out of range"));
        }
        Ok(JsonValue::Num(v))
    }
}

/// Parse JSON text. Deterministic errors carry the byte position.
/// Nesting deeper than MAX_JSON_DEPTH is rejected.
pub fn parse_json(text: &str) -> Result<JsonValue, String> {
    if text.len() > MAX_STRING_BYTES {
        return Err("json parse error: input exceeds size limit".into());
    }
    let mut p = JsonParser {
        bytes: text.as_bytes(),
        pos: 0,
    };
    let v = p.value(1)?;
    p.skip_ws();
    if p.pos != text.len() {
        return Err(p.err("trailing data after JSON value"));
    }
    Ok(v)
}

fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    // Copy plain chunks; only quote/backslash/control escape.
    // Escape bytes are ASCII, so chunk boundaries are always char
    // boundaries in the (valid UTF-8) input.
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let cs = i;
        while i < bytes.len() && !matches!(bytes[i], b'"' | b'\\' | 0x00..=0x1f) {
            i += 1;
        }
        if i > cs {
            out.push_str(&s[cs..i]);
        }
        if i >= bytes.len() {
            break;
        }
        match bytes[i] {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x08 => out.push_str("\\b"),
            0x0c => out.push_str("\\f"),
            c => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c);
            }
        }
        i += 1;
    }
    out.push('"');
}

fn write_json(v: &JsonValue, out: &mut String) -> Result<(), String> {
    match v {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Num(x) => {
            if !x.is_finite() {
                return Err("json stringify error: non-finite number".into());
            }
            use std::fmt::Write as _;
            if *x == x.trunc() && x.abs() < 1e15 {
                if *x == 0.0 && x.is_sign_negative() {
                    // `-0.0 as i64` is 0; keep the sign (1.0.26).
                    out.push_str("-0");
                } else {
                    let _ = write!(out, "{}", *x as i64);
                }
            } else {
                let _ = write!(out, "{x}");
            }
        }
        JsonValue::Str(s) => write_json_string(s, out),
        JsonValue::Arr(items) => {
            out.push('[');
            for (i, it) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(it, out)?;
            }
            out.push(']');
        }
        JsonValue::Obj(pairs) => {
            out.push('{');
            for (i, (k, val)) in pairs.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_string(k, out);
                out.push(':');
                write_json(val, out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

/// Serialize a JSON value. Depth is bounded by construction (parse and
/// the push/set ops enforce MAX_JSON_DEPTH), so recursion here is safe.
pub fn stringify_json(v: &JsonValue) -> Result<String, String> {
    if json_depth(v) > MAX_JSON_DEPTH {
        return Err("json stringify error: nesting too deep".into());
    }
    let mut out = String::with_capacity(64);
    write_json(v, &mut out)?;
    if out.len() > MAX_STRING_BYTES {
        return Err("json stringify error: output exceeds size limit".into());
    }
    Ok(out)
}

#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    F64(f64),
    I64(i64),
    Bool(bool),
    VecF64(Vec<f64>),
    VecBool(Vec<bool>),
    Str(String),
    Bytes(Vec<u8>),
    // Arc-wrapped (1.0.6): cloning a slot value is O(1); array set
    // and json push/set copy-on-write via Arc::make_mut / try_unwrap
    // when the source is provably dead (see exec_segment_inner).
    ArrI64(Arc<Vec<i64>>),
    ArrF64(Arc<Vec<f64>>),
    Json(Arc<JsonValue>),
    Args(Vec<Value>),
    /// Closure value (Phase 7): target function index + captured
    /// values, copied at `closure_new` time.
    Closure {
        func: usize,
        captures: Vec<Value>,
    },
    /// `Ok(i64)` / `Err(message)` (Phase 7).
    ResultI64(Result<i64, String>),
}

impl Value {
    /// Short human-readable form for the debugger (truncated).
    pub fn describe(&self) -> String {
        fn trunc(mut s: String, max: usize) -> String {
            if s.chars().count() > max {
                s = s.chars().take(max).collect();
                s.push_str("...");
            }
            s
        }
        match self {
            Value::F64(x) => format!("{x} (f64)"),
            Value::I64(x) => format!("{x} (i64)"),
            Value::Bool(x) => format!("{x} (bool)"),
            Value::Str(x) => trunc(format!("{x:?} (str)"), 120),
            Value::Bytes(b) => format!("<{} bytes> (bytes)", b.len()),
            Value::VecF64(v) => trunc(format!("{v:?} (vec_f64, len {})", v.len()), 120),
            Value::VecBool(v) => trunc(format!("{v:?} (vec_bool, len {})", v.len()), 120),
            Value::ArrI64(v) => trunc(format!("{v:?} (arr_i64, len {})", v.len()), 120),
            Value::ArrF64(v) => trunc(format!("{v:?} (arr_f64, len {})", v.len()), 120),
            Value::Json(j) => trunc(
                format!(
                    "{} (json)",
                    stringify_json(j).unwrap_or_else(|_| "<unprintable>".to_string())
                ),
                120,
            ),
            Value::Args(list) => format!("<{} argument(s)> (args)", list.len()),
            Value::Closure { func, captures } => {
                format!("<closure fn#{func}, {} capture(s)>", captures.len())
            }
            Value::ResultI64(Ok(x)) => format!("Ok({x}) (result_i64)"),
            Value::ResultI64(Err(m)) => trunc(format!("Err({m:?}) (result_i64)"), 120),
        }
    }

    pub fn lane(&self) -> Lane {
        match self {
            Value::F64(_) => Lane::F64,
            Value::I64(_) => Lane::I64,
            Value::Bool(_) => Lane::Bool,
            Value::VecF64(_) => Lane::VecF64,
            Value::VecBool(_) => Lane::VecBool,
            Value::Str(_) => Lane::Str,
            Value::Bytes(_) => Lane::Bytes,
            Value::ArrI64(_) => Lane::ArrI64,
            Value::ArrF64(_) => Lane::ArrF64,
            Value::Json(_) => Lane::Json,
            Value::Args(_) => Lane::Args,
            Value::Closure { .. } => Lane::Closure,
            Value::ResultI64(_) => Lane::ResultI64,
        }
    }
}

/// Strip a `#` comment, respecting double-quoted string literals.
fn strip_comment(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            } else if c == '"' {
                in_str = false;
            }
        } else if c == '"' {
            in_str = true;
            out.push(c);
        } else if c == '#' {
            break;
        } else {
            out.push(c);
        }
    }
    out
}

/// Tokenize one assembler line. Quoted strings stay one token (quotes
/// included); `{ } ( ) , =` are separate tokens; `->` is one token.
fn tokenize(text: &str) -> Result<Vec<String>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '"' {
            let mut tok = String::new();
            tok.push(c);
            i += 1;
            loop {
                if i >= chars.len() {
                    return Err("unterminated string literal".into());
                }
                let ch = chars[i];
                tok.push(ch);
                i += 1;
                if ch == '\\' {
                    if i < chars.len() {
                        tok.push(chars[i]);
                        i += 1;
                    }
                } else if ch == '"' {
                    break;
                }
            }
            tokens.push(tok);
        } else if matches!(c, '{' | '}' | '(' | ')' | ',' | '=') {
            tokens.push(c.to_string());
            i += 1;
        } else if c == '-' && chars.get(i + 1) == Some(&'>') {
            tokens.push("->".to_string());
            i += 2;
        } else {
            let mut tok = String::new();
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_whitespace() || matches!(ch, '{' | '}' | '(' | ')' | ',' | '=' | '"') {
                    break;
                }
                if ch == '-' && chars.get(i + 1) == Some(&'>') && !tok.is_empty() {
                    break;
                }
                tok.push(ch);
                i += 1;
            }
            tokens.push(tok);
        }
    }
    Ok(tokens)
}

/// Parse a quoted assembler string literal into raw bytes.
/// Escapes: \n \r \t \\ \" \0 \xNN \u{HEX}. Other characters are UTF-8.
fn parse_string_literal(tok: &str, line: usize) -> Result<Vec<u8>, String> {
    let inner = tok
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .ok_or_else(|| format!("line {line}: expected a quoted string literal, got {tok}"))?;
    let chars: Vec<char> = inner.chars().collect();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c != '\\' {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            i += 1;
            continue;
        }
        i += 1;
        let e = *chars
            .get(i)
            .ok_or_else(|| format!("line {line}: trailing backslash in string literal"))?;
        i += 1;
        match e {
            'n' => out.push(b'\n'),
            'r' => out.push(b'\r'),
            't' => out.push(b'\t'),
            '0' => out.push(0),
            '\\' => out.push(b'\\'),
            '"' => out.push(b'"'),
            'x' => {
                let hex: String = chars.iter().skip(i).take(2).collect();
                if hex.len() != 2 {
                    return Err(format!("line {line}: \\x needs two hex digits"));
                }
                let v = u8::from_str_radix(&hex, 16)
                    .map_err(|_| format!("line {line}: bad \\x escape"))?;
                out.push(v);
                i += 2;
            }
            'u' => {
                if chars.get(i) != Some(&'{') {
                    return Err(format!("line {line}: expected \\u{{...}} escape"));
                }
                let mut hex = String::new();
                i += 1;
                while let Some(&ch) = chars.get(i) {
                    if ch == '}' {
                        break;
                    }
                    hex.push(ch);
                    i += 1;
                }
                if chars.get(i) != Some(&'}') || hex.is_empty() || hex.len() > 6 {
                    return Err(format!("line {line}: bad \\u escape"));
                }
                i += 1;
                let cp = u32::from_str_radix(&hex, 16)
                    .map_err(|_| format!("line {line}: bad \\u escape"))?;
                let ch = char::from_u32(cp)
                    .ok_or_else(|| format!("line {line}: invalid unicode code point"))?;
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
            other => return Err(format!("line {line}: unknown escape \\{other}")),
        }
    }
    if out.len() > MAX_STRING_BYTES {
        return Err(format!("line {line}: string literal exceeds size limit"));
    }
    Ok(out)
}

/// Symbolic assembler for `.pds` text. Syntax (original to this design):
///
/// ```text
/// # comment
/// cap stdio, random
/// limit call_depth 64
/// limit call_budget 10000
/// arena a0 f64 4096 gen seq_mod 200
/// fn fact(i64) -> i64 {
///   %n = param 0
///   %one = const_i64 1
///   %two = const_i64 2
///   %is_base = cmp_lt_i %n %two
///   %j = jump_if_false %is_base recurse
///   %r = return %one
///   label recurse:
///   %n1 = sub_i %n %one
///   %rec = call fact %n1
///   %res = mul_i %n %rec
///   %out = return %res
/// }
/// global counter i64 0
/// const greeting str "hello"
/// fn add_cap(i64) -> i64 captures(i64) {
///   %x = param 0
///   %base = capture 0
///   %r = add_i %x %base
///   %out = return %r
/// }
/// %five = const_i64 5
/// %f = call fact %five
/// %cl = closure_new add_cap %five
/// %g = call_closure %cl %five
/// %p = print_i %f
/// %s = const_str "hello\n"
/// ```
///
/// Function definitions come before main code; calls may reference
/// functions defined later (mutual recursion). Names and labels are
/// scoped per function / main. Loops use braces; labels use
/// `label name:` and jumps are forward only.
pub fn assemble(source: &str) -> Result<Program, String> {
    assemble_inner(source).map_err(|e| enrich_error(&e, None))
}

fn assemble_inner(source: &str) -> Result<Program, String> {
    let mut prog = Program::default();
    let mut names: HashMap<String, i32> = HashMap::new();
    let mut arenas: HashMap<String, i32> = HashMap::new();
    let mut labels: HashMap<String, i32> = HashMap::new();
    let mut pending_jumps: Vec<(usize, String)> = Vec::new();
    let mut pending_calls: Vec<(usize, String)> = Vec::new();
    let mut pending_globals: Vec<(usize, String)> = Vec::new();
    let mut global_names: HashMap<String, i32> = HashMap::new();
    let mut loop_stack: Vec<usize> = Vec::new();
    let mut fn_names: HashMap<String, i32> = HashMap::new();
    let mut cur_fn: Option<usize> = None;
    let mut main_started = false;

    fn intern(prog: &mut Program, bytes: Vec<u8>) -> i32 {
        if let Some(i) = prog.strings.iter().position(|s| *s == bytes) {
            i as i32
        } else {
            prog.strings.push(bytes);
            (prog.strings.len() - 1) as i32
        }
    }
    fn const_idx(prog: &mut Program, bits: u64) -> i32 {
        if let Some(i) = prog.consts.iter().position(|&c| c == bits) {
            i as i32
        } else {
            prog.consts.push(bits);
            (prog.consts.len() - 1) as i32
        }
    }
    fn resolve(names: &HashMap<String, i32>, tok: &str, line: usize) -> Result<i32, String> {
        let t = tok.strip_prefix('%').unwrap_or(tok);
        if let Ok(n) = t.parse::<i32>() {
            return Ok(n);
        }
        names
            .get(t)
            .cloned()
            .ok_or_else(|| format!("line {line}: unknown value %{t}"))
    }

    for (ln, raw) in source.lines().enumerate() {
        let line = ln + 1;
        let text = strip_comment(raw);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let tokens = tokenize(text).map_err(|e| format!("line {line}: {e}"))?;
        if tokens.is_empty() {
            continue;
        }
        let head = tokens[0].as_str();

        if tokens.len() == 1 && head == "}" {
            if let Some(start) = loop_stack.pop() {
                let end = prog.frames.len();
                prog.frames[start].imm = end as i32;
                prog.frames
                    .push(Frame::new(Op::LoopEnd, -1, -1, start as i32));
                prog.frame_lines.push(line as u32);
            } else if let Some(fi) = cur_fn.take() {
                for (idx, label) in pending_jumps.drain(..) {
                    let target = labels
                        .get(&label)
                        .cloned()
                        .ok_or_else(|| format!("line {line}: unknown label {label}"))?;
                    prog.frames[idx].imm = target;
                }
                let entry = prog.functions[fi].entry as usize;
                prog.functions[fi].len = (prog.frames.len() - entry) as u32;
                names.clear();
                labels.clear();
            } else {
                return Err(format!(
                    "line {line}: closing brace without loop or function"
                ));
            }
            continue;
        }
        if head == "cap" {
            if cur_fn.is_some() {
                return Err(format!("line {line}: cap directive inside a function"));
            }
            for name in tokens[1..].iter().filter(|t| t.as_str() != ",") {
                let bit = cap::parse(name)
                    .ok_or_else(|| format!("line {line}: unknown capability {name}"))?;
                prog.caps |= bit;
            }
            continue;
        }
        if head == "limit" {
            if cur_fn.is_some() {
                return Err(format!("line {line}: limit directive inside a function"));
            }
            if tokens.len() != 3 {
                return Err(format!(
                    "line {line}: expected: limit call_depth|call_budget N"
                ));
            }
            let v: u32 = tokens[2]
                .parse()
                .map_err(|_| format!("line {line}: bad limit value"))?;
            match tokens[1].as_str() {
                "call_depth" => prog.max_call_depth = v,
                "call_budget" => prog.call_budget = v,
                other => return Err(format!("line {line}: unknown limit {other}")),
            }
            continue;
        }
        if head == "schedule" {
            if cur_fn.is_some() {
                return Err(format!("line {line}: schedule directive inside a function"));
            }
            // schedule width 4 chunk 8192 workers 2 align 32
            //          locality stream|temporal|auto fusion on|off|auto
            // Advice only: never changes semantics or capabilities.
            let spec = tokens[1..].join(" ");
            let hint = ScheduleHint::parse(&spec).map_err(|e| format!("line {line}: {e}"))?;
            prog.schedule = prog.schedule.overlay(&hint);
            continue;
        }
        if head == "arena" || head == "own" {
            if cur_fn.is_some() {
                return Err(format!("line {line}: arena directive inside a function"));
            }
            // arena NAME f64 COUNT gen KIND [PARAM]
            // own   NAME vec_f64 COUNT gen KIND [PARAM]  (1.0.18
            // owned buffer: same generator, kind = OWNED_ARENA_KIND)
            let parts = &tokens[1..];
            let lane_ok = if head == "own" {
                parts.get(1).map(|t| t.as_str()) == Some("vec_f64")
            } else {
                parts.get(1).map(|t| t.as_str()) == Some("f64")
            };
            if parts.len() < 5 || !lane_ok || parts[3] != "gen" {
                return Err(format!(
                    "line {line}: expected: arena NAME f64 COUNT gen KIND [PARAM] | own NAME vec_f64 COUNT gen KIND [PARAM]"
                ));
            }
            let count: u64 = parts[2]
                .parse()
                .map_err(|_| format!("line {line}: bad arena count"))?;
            let (gen, param) = match parts[4].as_str() {
                "zeros" => (0u8, 0i32),
                "seq" => (1u8, 0i32),
                "seq_mod" | "const" => {
                    // The generator parameter is stored as an i32
                    // in the binary format; say so instead of
                    // claiming the parameter is missing when it is
                    // present but out of range (1.0.26).
                    let kind = parts[4].as_str();
                    let raw = parts.get(5).ok_or_else(|| {
                        format!("line {line}: arena gen {kind} needs an i32 parameter")
                    })?;
                    let param: i32 = raw.parse().map_err(|_| {
                        format!(
                            "line {line}: arena gen {kind} parameter {raw:?} is not an \
                             i32 ({}..={}); the generator parameter is stored as i32",
                            i32::MIN,
                            i32::MAX
                        )
                    })?;
                    if kind == "seq_mod" && param <= 0 {
                        return Err(format!(
                            "line {line}: arena gen seq_mod parameter must be positive \
                             (value = index mod p), got {param}"
                        ));
                    }
                    (if kind == "seq_mod" { 2u8 } else { 3u8 }, param)
                }
                other => return Err(format!("line {line}: unknown arena generator {other}")),
            };
            arenas.insert(parts[0].clone(), prog.arenas.len() as i32);
            prog.arenas.push(ArenaDesc {
                count,
                kind: if head == "own" {
                    ownership::OWNED_ARENA_KIND
                } else {
                    0
                },
                gen,
                gen_param: param,
            });
            continue;
        }
        if head == "global" || head == "const" {
            if cur_fn.is_some() || main_started {
                return Err(format!(
                    "line {line}: global/const declarations must come before functions and main code"
                ));
            }
            // global NAME lane literal | const NAME lane literal
            if tokens.len() != 4 {
                return Err(format!(
                    "line {line}: expected: global|const NAME i64|f64|bool|str literal"
                ));
            }
            let name = tokens[1].clone();
            if global_names.contains_key(&name) {
                return Err(format!("line {line}: duplicate global {name}"));
            }
            let lane = Lane::from_name(&tokens[2])
                .ok_or_else(|| format!("line {line}: unknown lane {}", tokens[2]))?;
            let (init_bits, init_str_idx) = match lane {
                Lane::I64 => (
                    tokens[3]
                        .parse::<i64>()
                        .map_err(|_| format!("line {line}: bad i64 initializer"))?
                        as u64,
                    0,
                ),
                Lane::F64 => (
                    tokens[3]
                        .parse::<f64>()
                        .map_err(|_| format!("line {line}: bad f64 initializer"))?
                        .to_bits(),
                    0,
                ),
                Lane::Bool => (
                    match tokens[3].as_str() {
                        "true" | "1" => 1,
                        "false" | "0" => 0,
                        _ => return Err(format!("line {line}: bool initializer takes true/false")),
                    },
                    0,
                ),
                Lane::Str => {
                    let bytes = parse_string_literal(&tokens[3], line)?;
                    String::from_utf8(bytes.clone())
                        .map_err(|_| format!("line {line}: str initializer is not valid UTF-8"))?;
                    (0, intern(&mut prog, bytes) as u32)
                }
                _ => {
                    return Err(format!(
                        "line {line}: global/const lane must be i64, f64, bool, or str"
                    ))
                }
            };
            let name_idx = intern(&mut prog, name.clone().into_bytes()) as u32;
            global_names.insert(name, prog.globals.len() as i32);
            prog.globals.push(GlobalDesc {
                name_idx,
                lane,
                is_const: head == "const",
                init_bits,
                init_str_idx,
            });
            continue;
        }
        if head == "fn" {
            if cur_fn.is_some() {
                return Err(format!("line {line}: nested function definition"));
            }
            if main_started {
                return Err(format!(
                    "line {line}: function definitions must come before main code"
                ));
            }
            // fn NAME ( lane, lane ) -> lane {
            let name = tokens
                .get(1)
                .ok_or_else(|| format!("line {line}: fn needs a name"))?
                .clone();
            if fn_names.contains_key(&name) {
                return Err(format!("line {line}: duplicate function {name}"));
            }
            let open = tokens.iter().position(|t| t == "(");
            let close = tokens.iter().position(|t| t == ")");
            let (open, close) = match (open, close) {
                (Some(o), Some(c)) if o == 2 && c > o => (o, c),
                _ => return Err(format!("line {line}: expected: fn NAME(lanes) -> lane {{")),
            };
            let mut params = Vec::new();
            for t in tokens[open + 1..close].iter().filter(|t| t.as_str() != ",") {
                params.push(
                    Lane::from_name(t).ok_or_else(|| format!("line {line}: unknown lane {t}"))?,
                );
            }
            if params.len() > MAX_PARAMS {
                return Err(format!(
                    "line {line}: too many parameters (max {MAX_PARAMS})"
                ));
            }
            if tokens.get(close + 1).map(|t| t.as_str()) != Some("->") {
                return Err(format!(
                    "line {line}: expected: fn NAME(lanes) -> lane [captures(lanes)] {{"
                ));
            }
            let ret = Lane::from_name(
                tokens
                    .get(close + 2)
                    .ok_or_else(|| format!("line {line}: fn needs a return lane"))?,
            )
            .ok_or_else(|| format!("line {line}: unknown lane {}", tokens[close + 2]))?;
            // Optional captures(lanes) between the return lane and `{`.
            let mut captures: Vec<Lane> = Vec::new();
            let rest = &tokens[close + 3..];
            if rest.len() == 1 && rest[0] == "{" {
                // plain function
            } else if rest.len() >= 4
                && rest[0] == "captures"
                && rest[1] == "("
                && rest[rest.len() - 2] == ")"
                && rest[rest.len() - 1] == "{"
            {
                for t in rest[2..rest.len() - 2].iter().filter(|t| t.as_str() != ",") {
                    captures.push(
                        Lane::from_name(t)
                            .ok_or_else(|| format!("line {line}: unknown lane {t}"))?,
                    );
                }
                if captures.len() > MAX_CAPTURES {
                    return Err(format!(
                        "line {line}: too many captures (max {MAX_CAPTURES})"
                    ));
                }
            } else {
                return Err(format!(
                    "line {line}: expected: fn NAME(lanes) -> lane [captures(lanes)] {{"
                ));
            }
            let name_idx = intern(&mut prog, name.clone().into_bytes()) as u32;
            fn_names.insert(name, prog.functions.len() as i32);
            prog.functions.push(FunctionDesc {
                name_idx,
                entry: prog.frames.len() as u32,
                len: 0,
                params,
                ret,
                captures,
            });
            cur_fn = Some(prog.functions.len() - 1);
            names.clear();
            labels.clear();
            continue;
        }
        if head == "label" {
            let name = tokens
                .get(1)
                .ok_or_else(|| format!("line {line}: label needs a name"))?
                .trim_end_matches(':')
                .to_string();
            if cur_fn.is_none() {
                main_started = true;
            }
            labels.insert(name, prog.frames.len() as i32);
            continue;
        }
        if head == "loop" {
            // loop %count {
            if tokens.len() != 3 || tokens[2] != "{" {
                return Err(format!("line {line}: expected: loop %count {{"));
            }
            let count = resolve(&names, &tokens[1], line)?;
            if cur_fn.is_none() {
                main_started = true;
            }
            loop_stack.push(prog.frames.len());
            prog.frames.push(Frame::new(Op::LoopStart, count, -1, -1));
            prog.frame_lines.push(line as u32);
            continue;
        }
        // %name = op args...
        if tokens.len() < 3 || tokens[1] != "=" {
            return Err(format!(
                "line {line}: expected `%name = op args`, got: {text}"
            ));
        }
        let name = tokens[0]
            .strip_prefix('%')
            .unwrap_or(&tokens[0])
            .to_string();
        // Ownership pseudo-ops (1.0.18) lower to load_arena frames
        // with a flags byte; they are not new opcodes.
        if tokens[2] == "own_snapshot" || tokens[2] == "own_mutate" {
            let args: Vec<&str> = tokens[3..]
                .iter()
                .map(|t| t.as_str())
                .filter(|t| *t != ",")
                .collect();
            if cur_fn.is_none() {
                main_started = true;
            }
            let frame = if tokens[2] == "own_snapshot" {
                if args.len() != 1 {
                    return Err(format!(
                        "line {line}: own_snapshot takes 1 argument (buffer name)"
                    ));
                }
                let idx = *arenas
                    .get(args[0])
                    .ok_or_else(|| format!("line {line}: unknown owned buffer {}", args[0]))?;
                if prog.arenas[idx as usize].kind != ownership::OWNED_ARENA_KIND {
                    return Err(format!(
                        "line {line}: {} is a plain arena, not an owned buffer (declare it with `own`)",
                        args[0]
                    ));
                }
                let mut f = Frame::new(Op::LoadArena, -1, -1, idx);
                f.flags = ownership::OWN_SNAPSHOT;
                f
            } else {
                if args.len() != 2 {
                    return Err(format!(
                        "line {line}: own_mutate takes 2 arguments (%token %vec)"
                    ));
                }
                let token = resolve(&names, args[0], line)?;
                let value = resolve(&names, args[1], line)?;
                let token_frame = prog.frames.get(token as usize).copied().ok_or_else(|| {
                    format!("line {line}: own_mutate token %{} is not a frame", args[0])
                })?;
                if token_frame.op != Op::LoadArena
                    || !matches!(
                        token_frame.flags,
                        ownership::OWN_SNAPSHOT | ownership::OWN_MUTATE
                    )
                {
                    return Err(format!(
                        "line {line}: own_mutate token must come from own_snapshot/own_mutate"
                    ));
                }
                let mut f = Frame::new(Op::LoadArena, token, value, token_frame.imm);
                f.flags = ownership::OWN_MUTATE;
                f
            };
            names.insert(name, prog.frames.len() as i32);
            prog.frames.push(frame);
            prog.frame_lines.push(line as u32);
            continue;
        }
        let op = Op::from_name(&tokens[2])
            .ok_or_else(|| format!("line {line}: unknown opcode {}", tokens[2]))?;
        let args: Vec<&str> = tokens[3..]
            .iter()
            .map(|t| t.as_str())
            .filter(|t| *t != ",")
            .collect();
        if cur_fn.is_none() {
            main_started = true;
        }
        let need = |k: usize| -> Result<(), String> {
            if args.len() != k {
                Err(format!(
                    "line {line}: {} takes {k} argument(s), got {}",
                    op.name(),
                    args.len()
                ))
            } else {
                Ok(())
            }
        };
        let r = |tok: &str| resolve(&names, tok, line);

        if op == Op::Call || op == Op::ClosureNew {
            if args.is_empty() {
                return Err(format!("line {line}: {} needs a function name", op.name()));
            }
            let callee = args[0].to_string();
            let operands: Vec<i32> = args[1..].iter().map(|t| r(t)).collect::<Result<_, _>>()?;
            let a = if operands.is_empty() {
                -1
            } else if operands.len() == 1
                && matches!(
                    prog.frames.get(operands[0] as usize).map(|f| f.op),
                    Some(Op::Arg) | Some(Op::ArgPush)
                )
            {
                // Prebuilt argument list (as emitted by decompile).
                operands[0]
            } else {
                // Build the argument list with arg/arg_push frames.
                let mut cur = prog.frames.len() as i32;
                prog.frames.push(Frame::new(Op::Arg, operands[0], -1, -1));
                prog.frame_lines.push(line as u32);
                for &operand in &operands[1..] {
                    let next = prog.frames.len() as i32;
                    prog.frames.push(Frame::new(Op::ArgPush, cur, operand, -1));
                    prog.frame_lines.push(line as u32);
                    cur = next;
                }
                cur
            };
            pending_calls.push((prog.frames.len(), callee));
            names.insert(name, prog.frames.len() as i32);
            prog.frames.push(Frame::new(op, a, -1, -1));
            prog.frame_lines.push(line as u32);
            continue;
        }

        if op == Op::GlobalGet || op == Op::GlobalSet {
            let want = if op == Op::GlobalGet { 1 } else { 2 };
            need(want)?;
            let value = if op == Op::GlobalSet { r(args[1])? } else { -1 };
            pending_globals.push((prog.frames.len(), args[0].to_string()));
            names.insert(name, prog.frames.len() as i32);
            prog.frames.push(Frame::new(op, value, -1, -1));
            prog.frame_lines.push(line as u32);
            continue;
        }

        if op == Op::FfiCallI64 || op == Op::FfiCallStr {
            // %r = ffi_call_i64 "libc.so.6" "abs" "w:i" %x
            if args.len() < 3 {
                return Err(format!(
                    "line {line}: expected: {} \"library\" \"symbol\" \"ret:args\" [operands]",
                    op.name()
                ));
            }
            let library = parse_string_literal(args[0], line)?;
            let symbol = parse_string_literal(args[1], line)?;
            let sig = parse_string_literal(args[2], line)?;
            let mut spec = library;
            spec.push(0);
            spec.extend_from_slice(&symbol);
            spec.push(0);
            spec.extend_from_slice(&sig);
            parse_ffi_spec(&spec).map_err(|e| format!("line {line}: {e}"))?;
            let operands: Vec<i32> = args[3..].iter().map(|t| r(t)).collect::<Result<_, _>>()?;
            let a = if operands.is_empty() {
                -1
            } else if operands.len() == 1
                && matches!(
                    prog.frames.get(operands[0] as usize).map(|f| f.op),
                    Some(Op::Arg) | Some(Op::ArgPush)
                )
            {
                operands[0]
            } else {
                let mut cur = prog.frames.len() as i32;
                prog.frames.push(Frame::new(Op::Arg, operands[0], -1, -1));
                prog.frame_lines.push(line as u32);
                for &operand in &operands[1..] {
                    let next = prog.frames.len() as i32;
                    prog.frames.push(Frame::new(Op::ArgPush, cur, operand, -1));
                    prog.frame_lines.push(line as u32);
                    cur = next;
                }
                cur
            };
            let idx = intern(&mut prog, spec);
            names.insert(name, prog.frames.len() as i32);
            prog.frames.push(Frame::new(op, a, -1, idx));
            prog.frame_lines.push(line as u32);
            continue;
        }

        let frame = match op {
            Op::ConstF64 => {
                need(1)?;
                let v: f64 = args[0]
                    .parse()
                    .map_err(|_| format!("line {line}: bad f64 constant"))?;
                let idx = const_idx(&mut prog, v.to_bits());
                Frame::new(op, -1, -1, idx)
            }
            Op::ConstI64 => {
                need(1)?;
                let v: i64 = args[0]
                    .parse()
                    .map_err(|_| format!("line {line}: bad i64 constant"))?;
                let idx = const_idx(&mut prog, v as u64);
                Frame::new(op, -1, -1, idx)
            }
            Op::ConstBool => {
                need(1)?;
                let v = match args[0] {
                    "true" | "1" => 1,
                    "false" | "0" => 0,
                    _ => return Err(format!("line {line}: const_bool takes true/false")),
                };
                Frame::new(op, -1, -1, v)
            }
            Op::ConstStr => {
                need(1)?;
                let bytes = parse_string_literal(args[0], line)?;
                String::from_utf8(bytes.clone())
                    .map_err(|_| format!("line {line}: const_str is not valid UTF-8"))?;
                let idx = intern(&mut prog, bytes);
                Frame::new(op, -1, -1, idx)
            }
            Op::ConstBytes => {
                need(1)?;
                let bytes = parse_string_literal(args[0], line)?;
                let idx = intern(&mut prog, bytes);
                Frame::new(op, -1, -1, idx)
            }
            Op::Param | Op::Capture => {
                need(1)?;
                let idx: i32 = args[0]
                    .parse()
                    .map_err(|_| format!("line {line}: {} needs an index", op.name()))?;
                Frame::new(op, -1, -1, idx)
            }
            Op::LoadArena => {
                need(1)?;
                let idx = *arenas
                    .get(args[0])
                    .ok_or_else(|| format!("line {line}: unknown arena {}", args[0]))?;
                Frame::new(op, -1, -1, idx)
            }
            Op::JumpIfFalse => {
                need(2)?;
                let cond = r(args[0])?;
                pending_jumps.push((prog.frames.len(), args[1].to_string()));
                Frame::new(op, cond, -1, -1)
            }
            Op::LoopIndex | Op::JsonNull | Op::TimeNowMs | Op::RandomNextI64 | Op::RandomF64 => {
                need(0)?;
                Frame::new(op, -1, -1, -1)
            }
            // Three-operand ops: imm holds the third operand frame.
            Op::Select
            | Op::StrSlice
            | Op::BytesSlice
            | Op::ArrayI64Set
            | Op::ArrayF64Set
            | Op::JsonSet => {
                need(3)?;
                Frame::new(op, r(args[0])?, r(args[1])?, r(args[2])?)
            }
            // Unary ops.
            Op::NegF
            | Op::ReduceSum
            | Op::ReduceCount
            | Op::AssertFinite
            | Op::PrintF
            | Op::PrintI
            | Op::PrintStr
            | Op::PrintBool
            | Op::Return
            | Op::Arg
            | Op::StrLen
            | Op::BytesLen
            | Op::StrToBytes
            | Op::BytesToStr
            | Op::I64ToStr
            | Op::F64ToStr
            | Op::StrToI64
            | Op::StrToF64
            | Op::ArrayLen
            | Op::I64ToF64
            | Op::F64ToI64
            | Op::NotBool
            | Op::JsonParse
            | Op::JsonStringify
            | Op::JsonType
            | Op::JsonLen
            | Op::JsonAsI64
            | Op::JsonAsF64
            | Op::JsonAsStr
            | Op::JsonAsBool
            | Op::JsonFromI64
            | Op::JsonFromF64
            | Op::JsonFromStr
            | Op::JsonFromBool
            | Op::RandomSeed
            | Op::RandomRange
            | Op::FileReadStr
            | Op::FileExists
            | Op::JsonValid
            | Op::ResultOk
            | Op::ResultErr
            | Op::ResultIsOk
            | Op::ResultUnwrap
            | Op::ResultErrMsg
            | Op::ResultTry
            | Op::SqliteOpen
            | Op::SqliteClose => {
                need(1)?;
                Frame::new(op, r(args[0])?, -1, -1)
            }
            // Binary ops (the rest).
            _ => {
                need(2)?;
                Frame::new(op, r(args[0])?, r(args[1])?, -1)
            }
        };
        names.insert(name, prog.frames.len() as i32);
        prog.frames.push(frame);
        prog.frame_lines.push(line as u32);
    }
    if !loop_stack.is_empty() {
        return Err("unclosed loop: missing }".into());
    }
    if cur_fn.is_some() {
        return Err("unclosed function: missing }".into());
    }
    for (idx, label) in pending_jumps {
        let target = labels
            .get(&label)
            .cloned()
            .ok_or_else(|| format!("unknown label {label}"))?;
        prog.frames[idx].imm = target;
    }
    for (idx, gname) in pending_globals {
        let target = global_names
            .get(&gname)
            .cloned()
            .ok_or_else(|| format!("unknown global {gname}"))?;
        prog.frames[idx].imm = target;
    }
    for (idx, callee) in pending_calls {
        let target = fn_names
            .get(&callee)
            .cloned()
            .ok_or_else(|| format!("unknown function {callee}"))?;
        prog.frames[idx].imm = target;
    }
    prog.main_entry = prog.functions.iter().map(|f| f.len as usize).sum();
    verify_and_stamp(&mut prog)?;
    Ok(prog)
}

fn escape_str_literal(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn escape_bytes_literal(bytes: &[u8]) -> String {
    let mut out = String::from("\"");
    for &b in bytes {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0 => out.push_str("\\0"),
            0x20..=0x7e => out.push(b as char),
            _ => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    out.push('"');
    out
}

/// Human-readable, re-assemblable listing of a program
/// (used by `pmd decompile`).
pub fn decompile(prog: &Program) -> String {
    let mut out = String::new();
    let caps = cap::names(prog.caps);
    if !caps.is_empty() {
        out.push_str(&format!("cap {}\n", caps.join(", ")));
    }
    out.push_str(&format!("limit call_depth {}\n", prog.max_call_depth));
    out.push_str(&format!("limit call_budget {}\n", prog.call_budget));
    let directive = prog.schedule.to_directive();
    if !directive.is_empty() {
        out.push_str(&directive);
        out.push('\n');
    }
    for (i, a) in prog.arenas.iter().enumerate() {
        let gen = match a.gen {
            1 => "seq".to_string(),
            2 => format!("seq_mod {}", a.gen_param),
            3 => format!("const {}", a.gen_param),
            _ => "zeros".to_string(),
        };
        if a.kind == ownership::OWNED_ARENA_KIND {
            out.push_str(&format!("own a{i} vec_f64 {} gen {gen}\n", a.count));
        } else {
            out.push_str(&format!("arena a{i} f64 {} gen {gen}\n", a.count));
        }
    }
    for g in &prog.globals {
        let kw = if g.is_const { "const" } else { "global" };
        let init = match g.lane {
            Lane::F64 => format!("{}", f64::from_bits(g.init_bits)),
            Lane::Bool => {
                if g.init_bits != 0 {
                    "true".to_string()
                } else {
                    "false".to_string()
                }
            }
            Lane::Str => escape_str_literal(
                std::str::from_utf8(&prog.strings[g.init_str_idx as usize]).unwrap_or(""),
            ),
            _ => format!("{}", g.init_bits as i64),
        };
        out.push_str(&format!(
            "{kw} {} {} {init}\n",
            prog.global_name(g),
            g.lane.name()
        ));
    }
    let jump_targets: HashSet<i32> = prog
        .frames
        .iter()
        .filter(|f| f.op == Op::JumpIfFalse)
        .map(|f| f.imm)
        .collect();

    let frame_args = |f: &Frame| -> String {
        match f.op {
            Op::ConstF64 => format!("{}", f64::from_bits(prog.consts[f.imm as usize])),
            Op::ConstI64 => format!("{}", prog.consts[f.imm as usize] as i64),
            Op::ConstBool => {
                if f.imm == 1 {
                    "true".into()
                } else {
                    "false".into()
                }
            }
            Op::ConstStr => {
                let s = std::str::from_utf8(&prog.strings[f.imm as usize]).unwrap_or("");
                escape_str_literal(s)
            }
            Op::ConstBytes => escape_bytes_literal(&prog.strings[f.imm as usize]),
            Op::LoadArena => format!("a{}", f.imm),
            Op::Param | Op::Capture => format!("{}", f.imm),
            Op::ClosureNew => {
                let name = prog
                    .functions
                    .get(f.imm as usize)
                    .map(|func| prog.function_name(func).to_string())
                    .unwrap_or_else(|| format!("<fn {}>", f.imm));
                if f.a >= 0 {
                    format!("{name} %{}", f.a)
                } else {
                    name
                }
            }
            Op::GlobalGet => prog
                .globals
                .get(f.imm as usize)
                .map(|g| prog.global_name(g).to_string())
                .unwrap_or_else(|| format!("<global {}>", f.imm)),
            Op::GlobalSet => format!(
                "{} %{}",
                prog.globals
                    .get(f.imm as usize)
                    .map(|g| prog.global_name(g).to_string())
                    .unwrap_or_else(|| format!("<global {}>", f.imm)),
                f.a
            ),
            Op::FfiCallI64 | Op::FfiCallStr => match ffi_spec(prog, f.imm) {
                Ok(spec) => {
                    let sig = format!(
                        "{}:{}",
                        spec.ret as char,
                        spec.args.iter().map(|k| *k as char).collect::<String>()
                    );
                    let base = format!(
                        "{} {} {}",
                        escape_str_literal(&spec.library),
                        escape_str_literal(&spec.symbol),
                        escape_str_literal(&sig)
                    );
                    if f.a >= 0 {
                        format!("{base} %{}", f.a)
                    } else {
                        base
                    }
                }
                Err(_) => "<bad ffi spec>".to_string(),
            },
            Op::Call => {
                let name = prog
                    .functions
                    .get(f.imm as usize)
                    .map(|func| prog.function_name(func).to_string())
                    .unwrap_or_else(|| format!("<fn {}>", f.imm));
                if f.a >= 0 {
                    format!("{name} %{}", f.a)
                } else {
                    name
                }
            }
            Op::JumpIfFalse => format!("%{} l{}", f.a, f.imm),
            Op::Select
            | Op::StrSlice
            | Op::BytesSlice
            | Op::ArrayI64Set
            | Op::ArrayF64Set
            | Op::JsonSet => {
                format!("%{} %{} %{}", f.a, f.b, f.imm)
            }
            Op::LoopIndex | Op::JsonNull | Op::TimeNowMs | Op::RandomNextI64 | Op::RandomF64 => {
                String::new()
            }
            Op::NegF
            | Op::ReduceSum
            | Op::ReduceCount
            | Op::AssertFinite
            | Op::PrintF
            | Op::PrintI
            | Op::PrintStr
            | Op::PrintBool
            | Op::Return
            | Op::Arg
            | Op::StrLen
            | Op::BytesLen
            | Op::StrToBytes
            | Op::BytesToStr
            | Op::I64ToStr
            | Op::F64ToStr
            | Op::StrToI64
            | Op::StrToF64
            | Op::ArrayLen
            | Op::I64ToF64
            | Op::F64ToI64
            | Op::NotBool
            | Op::JsonParse
            | Op::JsonStringify
            | Op::JsonType
            | Op::JsonLen
            | Op::JsonAsI64
            | Op::JsonAsF64
            | Op::JsonAsStr
            | Op::JsonAsBool
            | Op::JsonFromI64
            | Op::JsonFromF64
            | Op::JsonFromStr
            | Op::JsonFromBool
            | Op::RandomSeed
            | Op::RandomRange
            | Op::FileReadStr
            | Op::FileExists
            | Op::JsonValid
            | Op::ResultOk
            | Op::ResultErr
            | Op::ResultIsOk
            | Op::ResultUnwrap
            | Op::ResultErrMsg
            | Op::ResultTry
            | Op::SqliteOpen
            | Op::SqliteClose => {
                format!("%{}", f.a)
            }
            _ => format!("%{} %{}", f.a, f.b),
        }
    };

    // Emit one segment (function body or main) with structured loops.
    let emit_segment = |out: &mut String, start: usize, end: usize, base: usize| {
        let mut level = base;
        for (i, f) in prog.frames.iter().enumerate().take(end).skip(start) {
            if jump_targets.contains(&(i as i32)) {
                out.push_str(&format!("{}label l{i}:\n", "  ".repeat(base)));
            }
            let indent = "  ".repeat(level);
            match f.op {
                Op::LoopStart => {
                    out.push_str(&format!("{indent}loop %{} {{\n", f.a));
                    level += 1;
                }
                Op::LoopEnd => {
                    level = level.saturating_sub(1);
                    out.push_str(&format!("{}}}\n", "  ".repeat(level)));
                }
                _ => {
                    // Ownership pseudo-ops (1.0.18) ride load_arena
                    // frames with a flags byte.
                    let (op_name, args) =
                        if f.op == Op::LoadArena && f.flags == ownership::OWN_SNAPSHOT {
                            ("own_snapshot", format!("a{}", f.imm))
                        } else if f.op == Op::LoadArena && f.flags == ownership::OWN_MUTATE {
                            ("own_mutate", format!("%{} %{}", f.a, f.b))
                        } else {
                            (f.op.name(), frame_args(f))
                        };
                    if args.is_empty() {
                        out.push_str(&format!("{indent}%{i} = {op_name}  # {}\n", f.lane));
                    } else {
                        out.push_str(&format!("{indent}%{i} = {op_name} {args}  # {}\n", f.lane));
                    }
                }
            }
        }
        if jump_targets.contains(&(end as i32)) {
            out.push_str(&format!("{}label l{end}:\n", "  ".repeat(base)));
        }
    };

    for func in &prog.functions {
        let params: Vec<&str> = func.params.iter().map(|l| l.name()).collect();
        // Lane::name uses vec<f64> spelling; assembler accepts it, but the
        // tokenizer splits on nothing there, so it stays one token.
        let captures = if func.captures.is_empty() {
            String::new()
        } else {
            format!(
                " captures({})",
                func.captures
                    .iter()
                    .map(|l| l.name())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        out.push_str(&format!(
            "fn {}({}) -> {}{captures} {{\n",
            prog.function_name(func),
            params.join(", "),
            func.ret.name()
        ));
        emit_segment(
            &mut out,
            func.entry as usize,
            func.entry as usize + func.len as usize,
            1,
        );
        out.push_str("}\n");
    }
    emit_segment(&mut out, prog.main_entry, prog.frames.len(), 0);
    out
}

pub fn inspect(prog: &Program) -> String {
    let mut out = format!(
        "Pmd clean-room .pd v{VERSION_MAJOR}.{VERSION_MINOR}\nframes: {}\nconstants: {}\nstrings: {}\narenas: {}\nfunctions: {}\nglobals: {}\nmain_entry: {}\nmax_call_depth: {}\ncall_budget: {}\ncapabilities: {}\n",
        prog.frames.len(),
        prog.consts.len(),
        prog.strings.len(),
        prog.arenas.len(),
        prog.functions.len(),
        prog.globals.len(),
        prog.main_entry,
        prog.max_call_depth,
        prog.call_budget,
        if prog.caps == 0 { "(none)".to_string() } else { cap::names(prog.caps).join(",") }
    );
    if !prog.schedule.is_empty() {
        out.push_str(&format!("{}\n", prog.schedule.to_directive()));
    }
    for g in &prog.globals {
        out.push_str(&format!(
            "{} {} {}\n",
            if g.is_const { "const" } else { "global" },
            prog.global_name(g),
            g.lane.name()
        ));
    }
    for func in &prog.functions {
        let params: Vec<&str> = func.params.iter().map(|l| l.name()).collect();
        out.push_str(&format!(
            "fn {}({}) -> {}  # frames {}..{}\n",
            prog.function_name(func),
            params.join(", "),
            func.ret.name(),
            func.entry,
            func.entry + func.len
        ));
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct RunOutput {
    pub lines: Vec<String>,
    pub last: Option<Value>,
}

/// One recorded capability effect (1.0.4 deterministic replay, see
/// `proof`). `input` is the canonical JSON of what the program asked
/// the outside world (file path/content, FFI library:symbol + args,
/// random bound/seed, printed line; `null` for clock/unbounded
/// random). `output` is `{"value": <encoded>}` or `{"error": "..."}`.
/// Integers are encoded as strings and f64 as hex bits so values
/// above 2^53 and NaN payloads survive JSON exactly.
#[derive(Clone, Debug, PartialEq)]
pub struct EffectEvent {
    pub seq: u64,
    pub frame: usize,
    pub op: String,
    pub input: JsonValue,
    pub output: JsonValue,
}

/// Result of a recorded or replayed run: every effect event in
/// order, the printed lines, the last computed value (the return
/// value for `call_function_*`), and the program error if it failed.
/// A replay divergence is reported as an error starting with
/// `replay divergence:`.
#[derive(Clone, Debug)]
pub struct RecordedRun {
    pub events: Vec<EffectEvent>,
    pub lines: Vec<String>,
    pub last: Option<Value>,
    pub error: Option<String>,
}

enum EffectMode {
    Live,
    Record(Vec<EffectEvent>),
    Replay {
        events: Vec<EffectEvent>,
        next: usize,
    },
}

/// Canonical JSON encoding of a scalar effect input/output value.
pub fn encode_effect_value(v: &Value) -> JsonValue {
    let (lane, value) = match v {
        Value::I64(x) => ("i64", JsonValue::Str(x.to_string())),
        Value::F64(x) => ("f64", JsonValue::Str(format!("{:016x}", x.to_bits()))),
        Value::Bool(b) => ("bool", JsonValue::Bool(*b)),
        Value::Str(s) => ("str", JsonValue::Str(s.clone())),
        other => ("other", JsonValue::Str(other.describe())),
    };
    JsonValue::Obj(vec![
        ("lane".to_string(), JsonValue::Str(lane.to_string())),
        ("value".to_string(), value),
    ])
}

/// Inverse of [`encode_effect_value`] for the scalar lanes effects
/// return (i64 / f64 / bool / str).
pub fn decode_effect_value(j: &JsonValue) -> Result<Value, String> {
    let lane = j.get("lane").and_then(|v| v.as_str()).unwrap_or("");
    let value = j.get("value").cloned().unwrap_or(JsonValue::Null);
    match (lane, value) {
        ("i64", JsonValue::Str(s)) => s
            .parse::<i64>()
            .map(Value::I64)
            .map_err(|_| format!("bad recorded i64 {s:?}")),
        ("f64", JsonValue::Str(s)) => u64::from_str_radix(&s, 16)
            .map(|bits| Value::F64(f64::from_bits(bits)))
            .map_err(|_| format!("bad recorded f64 bits {s:?}")),
        ("bool", JsonValue::Bool(b)) => Ok(Value::Bool(b)),
        ("str", JsonValue::Str(s)) => Ok(Value::Str(s)),
        _ => Err(format!("cannot decode recorded value lane {lane:?}")),
    }
}

struct LoopState {
    start: usize,
    remaining: i64,
    index: i64,
}

const MAX_STEPS: u64 = 100_000_000;
const MAX_LOOP_ITERATIONS: i64 = 10_000_000;

/// Upper bound on frames executed by one activation of the segment
/// `[start, end)`, capped at `MAX_STEPS + 1`. Straight-line frames
/// count once (forward jumps only skip, so counting every frame is
/// a sound overestimate); a counted loop multiplies its body (plus
/// the loop_end frame) by its iteration bound — the constant count
/// when the count operand is a `const_i64` in range, 0 when that
/// constant is out of range (loop_start errors before the body),
/// and `MAX_LOOP_ITERATIONS` otherwise (loop_start enforces it).
/// Callee frames are not counted here; they belong to the callee's
/// activation. Returns `MAX_STEPS + 1` on any malformed shape.
fn segment_frame_bound(prog: &Program, start: usize, end: usize, depth: usize) -> u128 {
    const CAP: u128 = MAX_STEPS as u128 + 1;
    if depth > 512 || start > end || end > prog.frames.len() {
        return CAP;
    }
    let mut total: u128 = 0;
    let mut pc = start;
    while pc < end {
        let f = prog.frames[pc];
        if f.op == Op::LoopStart {
            let loop_end = f.imm as usize;
            if f.imm < 0 || loop_end <= pc || loop_end >= end {
                return CAP;
            }
            let count: u128 = if f.a >= start as i32 && (f.a as usize) < pc {
                let def = prog.frames[f.a as usize];
                if def.op == Op::ConstI64 && def.imm >= 0 && (def.imm as usize) < prog.consts.len()
                {
                    let v = prog.consts[def.imm as usize] as i64;
                    if (0..=MAX_LOOP_ITERATIONS).contains(&v) {
                        v as u128
                    } else {
                        0
                    }
                } else {
                    MAX_LOOP_ITERATIONS as u128
                }
            } else {
                MAX_LOOP_ITERATIONS as u128
            };
            let body = segment_frame_bound(prog, pc + 1, loop_end, depth + 1);
            // loop_start once, then body + loop_end per iteration.
            total = total
                .saturating_add(1)
                .saturating_add(count.saturating_mul(body.saturating_add(1)));
            if total > CAP {
                return CAP;
            }
            pc = loop_end + 1;
        } else {
            total += 1;
            if total > CAP {
                return CAP;
            }
            pc += 1;
        }
    }
    total
}

/// Whether the 100M step limit provably cannot trigger for this
/// program, so per-frame step counting can be elided (interpreter
/// and x86_64 AOT). Total executed frames are at most the entry
/// segment's bound (main, or a host-called function) plus
/// `call_budget` callee activations (the call/closure budget check
/// errors before entering a callee past the budget), each bounded
/// by the largest function segment bound. Conservative: any doubt
/// (malformed ranges, unknown loop counts, large budgets) keeps
/// the checks.
pub(crate) fn step_limit_unreachable(prog: &Program) -> bool {
    let main_bound = segment_frame_bound(prog, prog.main_entry, prog.frames.len(), 0);
    let mut func_bound: u128 = 0;
    for f in &prog.functions {
        let entry = f.entry as usize;
        let bound = segment_frame_bound(prog, entry, entry + f.len as usize, 0);
        func_bound = func_bound.max(bound);
    }
    let entry_bound = main_bound.max(func_bound);
    let total = entry_bound.saturating_add((prog.call_budget as u128).saturating_mul(func_bound));
    total <= MAX_STEPS as u128
}

#[inline]
fn get(slots: &[Option<Value>], seg_start: usize, idx: i32, pc: usize) -> Result<Value, String> {
    if idx < seg_start as i32 {
        return Err(format!("frame {pc}: value %{idx} is outside this segment"));
    }
    slots
        .get(idx as usize - seg_start)
        .cloned()
        .flatten()
        .ok_or_else(|| format!("frame {pc}: value %{idx} has not been computed"))
}

/// Borrow a slot without cloning it. `get` clones the value, which
/// for a large array/string/vector operand is O(n) per read — the
/// array-scan benchmark paid a 100k-element copy per `array_i64_get`.
/// Read-only ops (array_len/get) peek instead (1.0.5).
#[inline]
fn peek_slot(
    slots: &[Option<Value>],
    seg_start: usize,
    idx: i32,
    pc: usize,
) -> Result<&Value, String> {
    if idx < seg_start as i32 {
        return Err(format!("frame {pc}: value %{idx} is outside this segment"));
    }
    slots
        .get(idx as usize - seg_start)
        .and_then(|slot| slot.as_ref())
        .ok_or_else(|| format!("frame {pc}: value %{idx} has not been computed"))
}

/// Borrowed operand accessors (1.0.14): read-only string/bytes/
/// JSON/scalar ops peek the slot instead of cloning the value out
/// of it first (`get` clones a String/Vec per read).
#[inline]
fn peek_str(
    slots: &[Option<Value>],
    seg_start: usize,
    idx: i32,
    pc: usize,
) -> Result<&str, String> {
    match peek_slot(slots, seg_start, idx, pc)? {
        Value::Str(s) => Ok(s),
        other => Err(format!("frame {pc}: expected str, got {}", other.lane())),
    }
}
#[inline]
fn peek_bytes(
    slots: &[Option<Value>],
    seg_start: usize,
    idx: i32,
    pc: usize,
) -> Result<&[u8], String> {
    match peek_slot(slots, seg_start, idx, pc)? {
        Value::Bytes(b) => Ok(b),
        other => Err(format!("frame {pc}: expected bytes, got {}", other.lane())),
    }
}
#[inline]
fn peek_json(
    slots: &[Option<Value>],
    seg_start: usize,
    idx: i32,
    pc: usize,
) -> Result<&JsonValue, String> {
    match peek_slot(slots, seg_start, idx, pc)? {
        Value::Json(j) => Ok(j),
        other => Err(format!("frame {pc}: expected json, got {}", other.lane())),
    }
}
#[inline]
fn peek_i64(slots: &[Option<Value>], seg_start: usize, idx: i32, pc: usize) -> Result<i64, String> {
    match peek_slot(slots, seg_start, idx, pc)? {
        Value::I64(x) => Ok(*x),
        other => Err(format!("frame {pc}: expected i64, got {}", other.lane())),
    }
}
#[inline]
fn peek_bool(
    slots: &[Option<Value>],
    seg_start: usize,
    idx: i32,
    pc: usize,
) -> Result<bool, String> {
    match peek_slot(slots, seg_start, idx, pc)? {
        Value::Bool(b) => Ok(*b),
        other => Err(format!("frame {pc}: expected bool, got {}", other.lane())),
    }
}

fn as_i64(v: Value, pc: usize) -> Result<i64, String> {
    match v {
        Value::I64(x) => Ok(x),
        other => Err(format!("frame {pc}: expected i64, got {}", other.lane())),
    }
}
fn as_f64(v: Value, pc: usize) -> Result<f64, String> {
    match v {
        Value::F64(x) => Ok(x),
        other => Err(format!("frame {pc}: expected f64, got {}", other.lane())),
    }
}
fn as_bool(v: Value, pc: usize) -> Result<bool, String> {
    match v {
        Value::Bool(x) => Ok(x),
        other => Err(format!("frame {pc}: expected bool, got {}", other.lane())),
    }
}
fn as_str(v: Value, pc: usize) -> Result<String, String> {
    match v {
        Value::Str(s) => Ok(s),
        other => Err(format!("frame {pc}: expected str, got {}", other.lane())),
    }
}
fn as_json(v: Value, pc: usize) -> Result<Arc<JsonValue>, String> {
    match v {
        Value::Json(j) => Ok(j),
        other => Err(format!("frame {pc}: expected json, got {}", other.lane())),
    }
}

/// Move a slot value out, leaving the slot empty. Only used where
/// dead-source analysis proved the slot is never read again on any
/// path that does not first redefine it (1.0.6).
#[inline]
fn take_slot(
    slots: &mut [Option<Value>],
    seg_start: usize,
    idx: i32,
    pc: usize,
) -> Result<Value, String> {
    if idx < seg_start as i32 {
        return Err(format!("frame {pc}: value %{idx} is outside this segment"));
    }
    slots
        .get_mut(idx as usize - seg_start)
        .and_then(|slot| slot.take())
        .ok_or_else(|| format!("frame {pc}: value %{idx} has not been computed"))
}

/// Whether `last` (the previously computed value) shares the same
/// Arc allocation as `v`, so it must be dropped before a dead-source
/// take can mutate in place (1.0.6).
fn last_shares(last: &Option<Value>, v: &Value) -> bool {
    match (last, v) {
        (Some(Value::ArrI64(a)), Value::ArrI64(b)) => Arc::ptr_eq(a, b),
        (Some(Value::ArrF64(a)), Value::ArrF64(b)) => Arc::ptr_eq(a, b),
        (Some(Value::Json(a)), Value::Json(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}

/// Which frame fields hold slot operands (a, b, imm).
pub(crate) fn operand_fields(op: Op) -> (bool, bool, bool) {
    match op {
        Op::ConstF64
        | Op::ConstI64
        | Op::ConstBool
        | Op::ConstStr
        | Op::ConstBytes
        | Op::LoadArena
        | Op::Param
        | Op::Capture
        | Op::LoopIndex
        | Op::LoopEnd
        | Op::GlobalGet
        | Op::JsonNull
        | Op::TimeNowMs
        | Op::RandomNextI64
        | Op::RandomF64 => (false, false, false),
        Op::Select
        | Op::StrSlice
        | Op::BytesSlice
        | Op::JsonSet
        | Op::ArrayI64Set
        | Op::ArrayF64Set => (true, true, true),
        Op::Arg
        | Op::Call
        | Op::Return
        | Op::JumpIfFalse
        | Op::LoopStart
        | Op::GlobalSet
        | Op::ClosureNew
        | Op::FfiCallI64
        | Op::FfiCallStr => (true, false, false),
        _ => (true, true, false),
    }
}

/// Bounds-checked index conversion with a deterministic error.
fn checked_index(idx: i64, len: usize, pc: usize, what: &str) -> Result<usize, String> {
    if idx < 0 || idx as usize >= len {
        return Err(format!(
            "frame {pc}: {what} index {idx} out of bounds (length {len})"
        ));
    }
    Ok(idx as usize)
}

fn checked_slice(
    start: i64,
    end: i64,
    len: usize,
    pc: usize,
    what: &str,
) -> Result<(usize, usize), String> {
    if start < 0 || end < start || end as usize > len {
        return Err(format!(
            "frame {pc}: {what} slice {start}..{end} out of bounds (length {len})"
        ));
    }
    Ok((start as usize, end as usize))
}

fn check_size(len: usize, pc: usize, what: &str) -> Result<(), String> {
    if len > MAX_STRING_BYTES {
        Err(format!(
            "frame {pc}: {what} exceeds size limit ({MAX_STRING_BYTES} bytes)"
        ))
    } else {
        Ok(())
    }
}

/// What a debug hook asks the interpreter to do after a frame event.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DebugAction {
    Continue,
    /// Abort execution (the debugger's `quit`); `run_with_debug_hook`
    /// then returns `Err(DEBUG_QUIT)`.
    Quit,
}

/// Error string returned when a debug hook quits.
pub const DEBUG_QUIT: &str = "debugger quit";

/// A per-frame debug hook (see `run_with_debug_hook`).
pub type DebugHook = Box<dyn FnMut(&DebugEvent) -> DebugAction + Send>;

/// A streaming sink for printed lines (see `run_streaming`):
/// called with each line as the print opcode executes, before
/// execution continues. Returning `Err` fails the print frame.
pub type OutputSink = Box<dyn FnMut(&str) -> Result<(), String> + Send>;

/// One frame about to execute, handed to a debug hook (Phase 8).
/// Slots are the current segment's SSA values (`slots[i]` is frame
/// `segment_start + i`, `None` until computed).
pub struct DebugEvent<'a> {
    pub prog: &'a Program,
    /// Frame index about to execute.
    pub pc: usize,
    pub frame: Frame,
    /// Enclosing function name, or `"main"`.
    pub function: &'a str,
    pub depth: u32,
    pub segment_start: usize,
    pub segment_end: usize,
    pub slots: &'a [Option<Value>],
    pub args: &'a [Value],
    pub captures: &'a [Value],
    pub globals: &'a [Value],
    /// Lines printed so far (print ops append here).
    pub output_lines: &'a [String],
    /// Segment names from main down to the current segment.
    pub call_stack: &'a [String],
}

/// Per-segment dead-source cache, indexed by segment start:
/// `(segment end, candidate frames)`; `None` candidates means the
/// segment has none (see `Executor::take_cache`).
type TakeCache = Vec<Option<(usize, Option<Arc<Vec<bool>>>)>>;

struct Executor<'a, const TELEMETRY: bool> {
    prog: &'a Program,
    out: RunOutput,
    steps: u64,
    calls: u64,
    /// SplitMix64 state. Default seed is 0, so an unseeded program is
    /// still deterministic; `random_seed` reseeds from the program.
    rng_state: u64,
    /// Module globals, initialized fresh per run / host call.
    globals: Vec<Value>,
    /// Optional per-frame debug hook (Phase 8); `None` in normal runs.
    debug_hook: Option<DebugHook>,
    /// Segment names for the debugger's `where`.
    call_stack: Vec<String>,
    /// Effect recording / replay state (1.0.4, see `proof`).
    effects: EffectMode,
    /// Cached dead-source analysis per segment (1.0.6), so recursive
    /// calls do not re-analyze the segment on every entry. Indexed
    /// by segment start (1.0.14; was a HashMap hashed per call),
    /// storing the segment end it was computed for; `None` inside
    /// means the segment has no dead-source candidates, so the
    /// common recursive call clones no Arc at all.
    take_cache: TakeCache,
    /// Recycled SSA slot buffers (1.0.14): a segment returns its
    /// cleared buffer here and the next call reuses it instead of
    /// allocating `vec![None; len]` on every (recursive) entry.
    slots_pool: Vec<Vec<Option<Value>>>,
    /// Deferred `out.last` (1.0.14): `(segment invocation, pc)` of
    /// the last completed frame. Cloning its value into `out.last`
    /// on every frame cost a full copy per vector/string/args
    /// operation; instead the value is cloned once when its
    /// segment exits (return, fall-off, or error), which is the
    /// first point any caller can observe `out.last`.
    last_deferred: Option<(u64, usize)>,
    next_segment_id: u64,
    /// Opt-in per-frame execution counts (1.0.16 telemetry);
    /// `None` in normal runs, so the hot loop pays one
    /// predictable branch per frame.
    telemetry: Option<Vec<u64>>,
    /// Effective hardware schedule for vector kernels (1.0.17):
    /// the program's hint, possibly overlaid by the host
    /// (`PMD_SCHEDULE` / `run_with_schedule`). Advice only.
    schedule: EffectiveSchedule,
    /// Owned-buffer store (1.0.18): arena index -> (generation,
    /// current data). Lazily initialized from the arena generator;
    /// fresh per run, like globals.
    owned_store: HashMap<usize, (u64, Vec<f64>)>,
    /// Token generation issued by each ownership frame executed
    /// in this run: frame index -> (arena index, generation).
    owned_tokens: HashMap<usize, (usize, u64)>,
    /// ZoneMap metadata cache (1.0.21): arena index -> metadata for
    /// the buffer generation it was built from. A mutation installs
    /// a new generation, so stale metadata is never reused (the
    /// generation is checked before every use).
    zonemaps: HashMap<usize, zonemap::ZoneMap>,
    /// ZoneMap block skipping enabled (`PMD_ZONEMAP=off` disables;
    /// results are identical either way).
    zonemap_enabled: bool,
    /// Cumulative zone-map scan statistics for this run.
    zonemap_stats: zonemap::ScanStats,
    /// Cache of prunable pattern sites by frame (pattern shape is
    /// static; only the threshold/data vary per execution).
    zonemap_sites: HashMap<usize, Option<zonemap::SiteEvidence>>,
    /// Optional streaming sink for printed lines (1.0.25): when
    /// set, each line is handed to the sink as it is printed, so
    /// output already emitted survives a later runtime error or
    /// an FFI call that ends the process, and stays ordered
    /// against direct FFI writes — matching native stdout. Kept
    /// last so the hot fields above keep their layout.
    out_sink: Option<OutputSink>,
}

impl<'a, const TELEMETRY: bool> Executor<'a, TELEMETRY> {
    fn new(
        prog: &'a Program,
        effects: EffectMode,
        debug_hook: Option<DebugHook>,
    ) -> Executor<'a, TELEMETRY> {
        Executor {
            prog,
            out: RunOutput::default(),
            // Step countdown: starts at MAX_STEPS and underflows
            // on the frame past the limit, or at a huge value
            // when the limit provably cannot trigger
            // (`step_limit_unreachable`), so the per-frame check
            // is one decrement and one compare either way.
            steps: if step_limit_unreachable(prog) {
                1 << 62
            } else {
                MAX_STEPS
            },
            calls: 0,
            rng_state: 0,
            globals: prog.global_inits(),
            debug_hook,
            call_stack: Vec::new(),
            effects,
            take_cache: Vec::new(),
            slots_pool: Vec::new(),
            last_deferred: None,
            next_segment_id: 0,
            telemetry: None,
            schedule: host_schedule(&prog.schedule),
            owned_store: HashMap::new(),
            owned_tokens: HashMap::new(),
            zonemaps: HashMap::new(),
            zonemap_enabled: std::env::var("PMD_ZONEMAP")
                .map(|v| v != "off")
                .unwrap_or(true),
            zonemap_stats: zonemap::ScanStats::default(),
            zonemap_sites: HashMap::new(),
            out_sink: None,
        }
    }
}

/// Resolve the schedule a run actually uses: the program hint,
/// overlaid by the `PMD_SCHEDULE` environment variable when set
/// (`off` disables hints entirely; otherwise a `key=value` spec).
/// An unparsable value is ignored — a hint must never break a run.
fn host_schedule(prog_hint: &ScheduleHint) -> EffectiveSchedule {
    match std::env::var("PMD_SCHEDULE") {
        Ok(v) if v == "off" => ScheduleHint::default().effective(),
        Ok(v) => match ScheduleHint::parse(&v) {
            Ok(over) => prog_hint.overlay(&over).effective(),
            Err(_) => prog_hint.effective(),
        },
        Err(_) => prog_hint.effective(),
    }
}

impl<'a, const TELEMETRY: bool> Executor<'a, TELEMETRY> {
    /// Record a printed line and stream it to the sink (if any)
    /// immediately, before the next frame executes.
    fn emit_line(&mut self, line: String) -> Result<(), String> {
        if let Some(sink) = &mut self.out_sink {
            sink(&line)?;
        }
        self.out.lines.push(line);
        Ok(())
    }

    fn next_u64(&mut self) -> u64 {
        // SplitMix64: a small, well-known deterministic PRNG.
        // Not cryptographic.
        self.rng_state = self.rng_state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Run one capability effect. In record mode the input and the
    /// live result (value or error) are appended to the event log.
    /// In replay mode the live closure is NOT called — no file is
    /// touched, no FFI symbol is invoked, the clock/random source is
    /// never read — the recorded output is returned instead, after
    /// checking that frame, opcode, and input match the recording
    /// exactly. Any mismatch is a `replay divergence:` error.
    fn effect(
        &mut self,
        pc: usize,
        op: &str,
        input: JsonValue,
        live: impl FnOnce(&mut Self) -> Result<Value, String>,
    ) -> Result<Value, String> {
        if let EffectMode::Replay { events, next } = &mut self.effects {
            let Some(event) = events.get(*next).cloned() else {
                return Err(format!(
                    "replay divergence: program reached effect #{next} (frame {pc}: {op}) but the recording has only {} event(s)",
                    events.len()
                ));
            };
            if event.frame != pc || event.op != op || event.input != input {
                return Err(format!(
                    "replay divergence at effect #{}: recording has frame {} {} input {}, program reached frame {pc} {op} input {}",
                    event.seq,
                    event.frame,
                    event.op,
                    stringify_json(&event.input).unwrap_or_default(),
                    stringify_json(&input).unwrap_or_default()
                ));
            }
            *next += 1;
            if let Some(err) = event.output.get("error").and_then(|v| v.as_str()) {
                return Err(err.to_string());
            }
            return match event.output.get("value") {
                Some(v) => decode_effect_value(v)
                    .map_err(|e| format!("replay divergence at effect #{}: {e}", event.seq)),
                None => Err(format!(
                    "replay divergence at effect #{}: recorded output has neither value nor error",
                    event.seq
                )),
            };
        }
        let result = live(self);
        if let EffectMode::Record(events) = &mut self.effects {
            let output = match &result {
                Ok(v) => JsonValue::Obj(vec![("value".to_string(), encode_effect_value(v))]),
                Err(e) => JsonValue::Obj(vec![("error".to_string(), JsonValue::Str(e.clone()))]),
            };
            events.push(EffectEvent {
                seq: events.len() as u64,
                frame: pc,
                op: op.to_string(),
                input,
                output,
            });
        }
        result
    }

    /// After a replayed execution: every recorded event must have
    /// been consumed, otherwise the program took a different path.
    fn finish_replay(&self) -> Result<(), String> {
        if let EffectMode::Replay { events, next } = &self.effects {
            if *next < events.len() {
                let event = &events[*next];
                return Err(format!(
                    "replay divergence: program finished after {next} effect(s) but the recording has {} (next unconsumed: #{} frame {} {})",
                    events.len(),
                    event.seq,
                    event.frame,
                    event.op
                ));
            }
        }
        Ok(())
    }

    fn segment_name(&self, start: usize) -> &'a str {
        if start >= self.prog.main_entry {
            return "main";
        }
        self.prog
            .functions
            .iter()
            .find(|f| f.entry as usize == start)
            .map(|f| self.prog.function_name(f))
            .unwrap_or("<fn>")
    }

    fn exec_segment(
        &mut self,
        start: usize,
        end: usize,
        args: &[Value],
        captures: &[Value],
        depth: u32,
    ) -> Result<Option<Value>, String> {
        // The call stack / segment name exist only for the debug
        // hook (1.0.14): normal runs neither search the function
        // table nor allocate a name String per call.
        let debug = self.debug_hook.is_some();
        if debug {
            let name = self.segment_name(start).to_string();
            self.call_stack.push(name);
        }
        let mut slots = self.slots_pool.pop().unwrap_or_default();
        let segment_id = self.next_segment_id;
        self.next_segment_id += 1;
        let result =
            self.exec_segment_inner(start, end, args, captures, depth, &mut slots, segment_id);
        // Resolve a deferred `out.last` belonging to this segment
        // invocation before its slots are cleared (see
        // `last_deferred`). A marker from an outer segment (this
        // segment executed no frames) is left for that segment.
        if let Some((id, pc)) = self.last_deferred {
            if id == segment_id {
                if let Some(Some(value)) = slots.get(pc - start) {
                    self.out.last = Some(value.clone());
                }
                self.last_deferred = None;
            }
        }
        // Clear before pooling so pooled buffers never keep values
        // (or Arc references) alive into the caller.
        slots.clear();
        if self.slots_pool.len() < 64 && slots.capacity() <= 8192 {
            self.slots_pool.push(slots);
        }
        if debug {
            self.call_stack.pop();
        }
        result
    }

    /// Execute one segment (main or a function body). Returns the
    /// function's return value, or None if execution fell off the end
    /// (only valid for main; a call turns that into an error).
    #[allow(clippy::too_many_arguments)]
    fn exec_segment_inner(
        &mut self,
        start: usize,
        end: usize,
        args: &[Value],
        captures: &[Value],
        depth: u32,
        slots: &mut Vec<Option<Value>>,
        segment_id: u64,
    ) -> Result<Option<Value>, String> {
        let prog = self.prog;
        let segment_name = if self.debug_hook.is_some() {
            self.segment_name(start)
        } else {
            ""
        };
        slots.clear();
        slots.resize_with(end - start, || None);
        let mut loops: Vec<LoopState> = Vec::new();
        let mut pc = start;
        // Dead-source analysis (1.0.6): for array set / json push /
        // json set whose source slot is provably never read again
        // (last use, no jump target between definition and this
        // frame, definition not inside a loop this frame sits
        // after), move the value out of its slot instead of cloning
        // it, so Arc::make_mut / Arc::try_unwrap can mutate in place
        // with no copy. Conservative: any doubt keeps the clone.
        let take_source: Option<Arc<Vec<bool>>> = if let Some(cached) = self
            .take_cache
            .get(start)
            .and_then(|entry| entry.as_ref())
            .filter(|(cached_end, _)| *cached_end == end)
            .map(|(_, set)| set.clone())
        {
            cached
        } else {
            let set = {
                let mut targets: Vec<usize> = Vec::new();
                let mut loop_ranges: Vec<(usize, usize)> = Vec::new();
                for (q, fq) in prog.frames.iter().enumerate().take(end).skip(start) {
                    let fq = *fq;
                    match fq.op {
                        Op::JumpIfFalse => targets.push(fq.imm as usize),
                        Op::LoopStart => {
                            targets.push(q + 1);
                            targets.push(fq.imm as usize + 1);
                            loop_ranges.push((q, fq.imm as usize));
                        }
                        _ => {}
                    }
                }
                let mut set = HashSet::new();
                for (q, fq) in prog.frames.iter().enumerate().take(end).skip(start) {
                    let fq = *fq;
                    if !matches!(
                        fq.op,
                        Op::ArrayI64Set | Op::ArrayF64Set | Op::JsonPush | Op::JsonSet
                    ) {
                        continue;
                    }
                    let src = fq.a;
                    if src < start as i32 || src as usize >= q {
                        continue;
                    }
                    if fq.b == src || fq.imm == src {
                        continue;
                    }
                    let def = src as usize;
                    if targets.iter().any(|&t| def < t && t <= q) {
                        continue;
                    }
                    if loop_ranges
                        .iter()
                        .any(|&(ls, le)| ls < def && def <= le && q > le)
                    {
                        continue;
                    }
                    let mut last = true;
                    for (r, fr) in prog.frames.iter().enumerate().take(end).skip(start) {
                        if r == q {
                            continue;
                        }
                        let (ua, ub, ui) = operand_fields(fr.op);
                        if r > q
                            && ((ua && fr.a == src) || (ub && fr.b == src) || (ui && fr.imm == src))
                        {
                            last = false;
                            break;
                        }
                    }
                    if last {
                        set.insert(q);
                    }
                }
                set
            };
            // Bitmap indexed by pc - start: the per-frame check in
            // the array-set / json arms is an array read, not a
            // hash lookup (1.0.25).
            let arc = if set.is_empty() {
                None
            } else {
                let mut bitmap = vec![false; end - start];
                for q in set {
                    bitmap[q - start] = true;
                }
                Some(Arc::new(bitmap))
            };
            if self.take_cache.len() <= start {
                self.take_cache.resize_with(start + 1, || None);
            }
            self.take_cache[start] = Some((end, arc.clone()));
            arc
        };

        while pc < end {
            self.steps = self.steps.wrapping_sub(1);
            if self.steps == u64::MAX {
                return Err("step limit exceeded".into());
            }
            let f = prog.frames[pc];
            // Const-generic: the normal (non-telemetry)
            // monomorphization contains no counting branch at all.
            if TELEMETRY {
                if let Some(counts) = &mut self.telemetry {
                    counts[pc] += 1;
                }
            }
            if self.debug_hook.is_some() {
                let mut hook = self.debug_hook.take().unwrap();
                let event = DebugEvent {
                    prog,
                    pc,
                    frame: f,
                    function: segment_name,
                    depth,
                    segment_start: start,
                    segment_end: end,
                    slots: slots.as_slice(),
                    args,
                    captures,
                    globals: &self.globals,
                    output_lines: &self.out.lines,
                    call_stack: &self.call_stack,
                };
                let action = hook(&event);
                self.debug_hook = Some(hook);
                if action == DebugAction::Quit {
                    return Err(DEBUG_QUIT.to_string());
                }
            }

            // ZoneMap block skipping (1.0.21): a consecutive
            // cmp + select_zero + reduce_sum (or cmp +
            // reduce_count) over an arena/owned buffer may skip
            // blocks whose min/max prove the predicate cannot
            // match. Results are bit-identical to the unfused
            // frames; anything outside the pattern shape, and
            // telemetry/debug runs, execute frame by frame.
            if self.zonemap_enabled
                && !TELEMETRY
                && self.debug_hook.is_none()
                && matches!(f.op, Op::CmpGtF | Op::CmpLtF | Op::CmpEqF)
            {
                let site = *self
                    .zonemap_sites
                    .entry(pc)
                    .or_insert_with(|| zonemap::pattern_at(prog, pc));
                if let Some(site) = site {
                    let vec_frame = if prog.frames[f.a as usize].op == Op::LoadArena {
                        f.a
                    } else {
                        f.b
                    };
                    let thr_frame = if vec_frame == f.a { f.b } else { f.a };
                    let def = prog.frames[vec_frame as usize];
                    let generation = if def.flags == ownership::OWN_SNAPSHOT
                        || def.flags == ownership::OWN_MUTATE
                    {
                        self.owned_tokens
                            .get(&(vec_frame as usize))
                            .map(|&(_, g)| g)
                    } else {
                        Some(0)
                    };
                    let operands = match (
                        generation,
                        peek_slot(slots, start, vec_frame, pc),
                        peek_slot(slots, start, thr_frame, pc),
                    ) {
                        (Some(g), Ok(Value::VecF64(xs)), Ok(Value::F64(t))) => Some((g, xs, *t)),
                        _ => None,
                    };
                    if let Some((generation, xs, threshold)) = operands {
                        let current = self
                            .zonemaps
                            .get(&site.arena)
                            .is_some_and(|m| m.is_current(generation, xs.len()));
                        if !current {
                            // First use, mutation (new generation),
                            // or a stale snapshot: metadata never
                            // crosses generations; rebuild from
                            // this data.
                            let built = zonemap::ZoneMap::build(
                                xs,
                                zonemap::DEFAULT_BLOCK_SIZE,
                                generation,
                            );
                            self.zonemaps.insert(site.arena, built);
                        }
                        let map = &self.zonemaps[&site.arena];
                        let (value, stats, last) = if site.kind == "filter_count" {
                            let (n, st) = map.filter_count(xs, site.predicate, threshold);
                            (Value::I64(n), st, pc + 1)
                        } else {
                            let (sum, st) = map.filter_reduce_sum(xs, site.predicate, threshold);
                            (Value::F64(sum), st, pc + 2)
                        };
                        self.zonemap_stats.blocks_total += stats.blocks_total;
                        self.zonemap_stats.blocks_skipped += stats.blocks_skipped;
                        self.zonemap_stats.elements_scanned += stats.elements_scanned;
                        self.zonemap_stats.elements_matched += stats.elements_matched;
                        for _ in pc..last {
                            self.steps = self.steps.wrapping_sub(1);
                            if self.steps == u64::MAX {
                                return Err("step limit exceeded".into());
                            }
                        }
                        self.last_deferred = Some((segment_id, last));
                        slots[last - start] = Some(value);
                        pc = last + 1;
                        continue;
                    }
                }
            }
            let mut next = pc + 1;
            let value: Value = match f.op {
                Op::ConstF64 => Value::F64(f64::from_bits(prog.consts[f.imm as usize])),
                Op::ConstI64 => Value::I64(prog.consts[f.imm as usize] as i64),
                Op::ConstBool => Value::Bool(f.imm == 1),
                Op::ConstStr => {
                    let bytes = &prog.strings[f.imm as usize];
                    Value::Str(
                        std::str::from_utf8(bytes)
                            .map_err(|_| format!("frame {pc}: const_str is not valid UTF-8"))?
                            .to_owned(),
                    )
                }
                Op::ConstBytes => Value::Bytes(prog.strings[f.imm as usize].clone()),
                Op::LoadArena => {
                    let arena = f.imm as usize;
                    match f.flags {
                        ownership::OWN_SNAPSHOT => {
                            let (generation, data) = self
                                .owned_store
                                .entry(arena)
                                .or_insert_with(|| (0, prog.arenas[arena].generate()));
                            if *generation > 0 && data.is_empty() && prog.arenas[arena].count > 0 {
                                // Unreachable in verified programs
                                // (snapshot after mutation is a
                                // verifier error); fail closed.
                                return Err(format!(
                                    "frame {pc}: own_snapshot of buffer a{arena} after mutation; use the own_mutate result as the new snapshot"
                                ));
                            }
                            let snapshot = data.clone();
                            let generation = *generation;
                            self.owned_tokens.insert(pc, (arena, generation));
                            Value::VecF64(snapshot)
                        }
                        ownership::OWN_MUTATE => {
                            // Runtime generation check: never elided,
                            // even though the verifier already rejects
                            // statically provable stale tokens.
                            let (token_arena, token_generation) = self
                                .owned_tokens
                                .get(&(f.a as usize))
                                .copied()
                                .ok_or_else(|| {
                                    format!(
                                        "frame {pc}: own_mutate token %{} was never issued by own_snapshot/own_mutate",
                                        f.a
                                    )
                                })?;
                            if token_arena != arena {
                                return Err(format!(
                                    "frame {pc}: ownership alias conflict: token belongs to buffer a{token_arena}, not a{arena}"
                                ));
                            }
                            let new_data = match peek_slot(slots, start, f.b, pc)? {
                                Value::VecF64(xs) => xs.clone(),
                                other => {
                                    return Err(format!(
                                        "frame {pc}: own_mutate needs a vec<f64> value, got {}",
                                        other.lane()
                                    ))
                                }
                            };
                            let entry = self
                                .owned_store
                                .entry(arena)
                                .or_insert_with(|| (0, prog.arenas[arena].generate()));
                            if token_generation != entry.0 {
                                return Err(format!(
                                    "frame {pc}: stale ownership token for buffer a{arena}: token generation {token_generation} but current generation is {}",
                                    entry.0
                                ));
                            }
                            entry.0 += 1;
                            // The verifier rejects own_snapshot
                            // after the first mutation, so the
                            // store only needs the generation from
                            // here on; keeping the data would cost
                            // a full clone per mutation. The
                            // generation check above stays.
                            entry.1 = Vec::new();
                            self.owned_tokens.insert(pc, (arena, entry.0));
                            Value::VecF64(new_data)
                        }
                        _ => Value::VecF64(prog.arenas[arena].generate()),
                    }
                }
                Op::Param => args
                    .get(f.imm as usize)
                    .cloned()
                    .ok_or_else(|| format!("frame {pc}: param {} not supplied", f.imm))?,
                Op::Arg => Value::Args(vec![get(slots, start, f.a, pc)?]),
                Op::ArgPush => {
                    let mut list = match get(slots, start, f.a, pc)? {
                        Value::Args(list) => list,
                        other => {
                            return Err(format!(
                                "frame {pc}: arg_push needs args, got {}",
                                other.lane()
                            ))
                        }
                    };
                    list.push(get(slots, start, f.b, pc)?);
                    Value::Args(list)
                }
                Op::Call => {
                    let callee = &prog.functions[f.imm as usize];
                    if depth + 1 > prog.max_call_depth {
                        return Err(format!(
                            "frame {pc}: call depth limit exceeded (max_call_depth={}) calling {}",
                            prog.max_call_depth,
                            prog.function_name(callee)
                        ));
                    }
                    self.calls += 1;
                    if self.calls > prog.call_budget as u64 {
                        return Err(format!(
                            "frame {pc}: call budget exceeded (call_budget={}) calling {}",
                            prog.call_budget,
                            prog.function_name(callee)
                        ));
                    }
                    // Borrow the argument list from its slot
                    // (1.0.14) instead of cloning the Vec per call.
                    let call_args: &[Value] = if f.a < 0 {
                        &[]
                    } else {
                        match peek_slot(slots, start, f.a, pc)? {
                            Value::Args(list) => list,
                            other => {
                                return Err(format!(
                                    "frame {pc}: call needs args, got {}",
                                    other.lane()
                                ))
                            }
                        }
                    };
                    let (entry, len) = (callee.entry as usize, callee.len as usize);
                    let name = prog.function_name(callee);
                    match self.exec_segment(entry, entry + len, call_args, &[], depth + 1)? {
                        Some(v) => v,
                        None => {
                            return Err(format!(
                                "frame {pc}: function {name} ended without a return"
                            ))
                        }
                    }
                }
                Op::Return => {
                    let v = get(slots, start, f.a, pc)?;
                    self.out.last = Some(v.clone());
                    self.last_deferred = None;
                    return Ok(Some(v));
                }
                Op::AddF | Op::SubF | Op::MulF | Op::DivF => {
                    let a = peek_slot(slots, start, f.a, pc)?;
                    let b = peek_slot(slots, start, f.b, pc)?;
                    let apply = |x: f64, y: f64| match f.op {
                        Op::AddF => x + y,
                        Op::SubF => x - y,
                        Op::MulF => x * y,
                        _ => x / y,
                    };
                    // Match the operator once, outside the element
                    // loop, so each vector kernel is a plain
                    // arithmetic map the compiler can vectorize
                    // (1.0.16; semantics unchanged).
                    match (a, b) {
                        (Value::F64(x), Value::F64(y)) => Value::F64(apply(*x, *y)),
                        (Value::VecF64(xs), Value::F64(y)) => {
                            let y = *y;
                            // Scheduled kernel (1.0.17): chunk /
                            // workers / width from the hint;
                            // results are bit-identical either way.
                            Value::VecF64(match f.op {
                                Op::AddF => self.schedule.map_f64(xs, |x| x + y),
                                Op::SubF => self.schedule.map_f64(xs, |x| x - y),
                                Op::MulF => self.schedule.map_f64(xs, |x| x * y),
                                _ => self.schedule.map_f64(xs, |x| x / y),
                            })
                        }
                        (Value::F64(x), Value::VecF64(ys)) => {
                            let x = *x;
                            Value::VecF64(match f.op {
                                Op::AddF => self.schedule.map_f64(ys, |y| x + y),
                                Op::SubF => self.schedule.map_f64(ys, |y| x - y),
                                Op::MulF => self.schedule.map_f64(ys, |y| x * y),
                                _ => self.schedule.map_f64(ys, |y| x / y),
                            })
                        }
                        (Value::VecF64(xs), Value::VecF64(ys)) => {
                            if xs.len() != ys.len() {
                                return Err(format!("frame {pc}: vector length mismatch"));
                            }
                            Value::VecF64(match f.op {
                                Op::AddF => self.schedule.map2_f64(xs, ys, |x, y| x + y),
                                Op::SubF => self.schedule.map2_f64(xs, ys, |x, y| x - y),
                                Op::MulF => self.schedule.map2_f64(xs, ys, |x, y| x * y),
                                _ => self.schedule.map2_f64(xs, ys, |x, y| x / y),
                            })
                        }
                        _ => return Err(format!("frame {pc}: bad operands")),
                    }
                }
                Op::NegF => match peek_slot(slots, start, f.a, pc)? {
                    Value::F64(x) => Value::F64(-*x),
                    Value::VecF64(xs) => Value::VecF64(self.schedule.map_f64(xs, |x| -x)),
                    _ => return Err(format!("frame {pc}: bad operand")),
                },
                Op::AddI | Op::SubI | Op::MulI | Op::DivI => {
                    let x = peek_i64(slots, start, f.a, pc)?;
                    let y = peek_i64(slots, start, f.b, pc)?;
                    let r = match f.op {
                        Op::AddI => x.checked_add(y),
                        Op::SubI => x.checked_sub(y),
                        Op::MulI => x.checked_mul(y),
                        _ => {
                            if y == 0 {
                                return Err(format!("frame {pc}: integer division by zero"));
                            }
                            x.checked_div(y)
                        }
                    };
                    Value::I64(r.ok_or_else(|| format!("frame {pc}: integer overflow"))?)
                }
                Op::CmpGtF | Op::CmpLtF | Op::CmpEqF => {
                    let a = peek_slot(slots, start, f.a, pc)?;
                    let b = peek_slot(slots, start, f.b, pc)?;
                    let apply = |x: f64, y: f64| match f.op {
                        Op::CmpGtF => x > y,
                        Op::CmpLtF => x < y,
                        _ => x == y,
                    };
                    match (a, b) {
                        (Value::F64(x), Value::F64(y)) => Value::Bool(apply(*x, *y)),
                        (Value::VecF64(xs), Value::F64(y)) => {
                            let y = *y;
                            Value::VecBool(match f.op {
                                Op::CmpGtF => self.schedule.map_bool(xs, |x| x > y),
                                Op::CmpLtF => self.schedule.map_bool(xs, |x| x < y),
                                _ => self.schedule.map_bool(xs, |x| x == y),
                            })
                        }
                        (Value::F64(x), Value::VecF64(ys)) => {
                            let x = *x;
                            Value::VecBool(match f.op {
                                Op::CmpGtF => self.schedule.map_bool(ys, |y| x > y),
                                Op::CmpLtF => self.schedule.map_bool(ys, |y| x < y),
                                _ => self.schedule.map_bool(ys, |y| x == y),
                            })
                        }
                        (Value::VecF64(xs), Value::VecF64(ys)) => {
                            if xs.len() != ys.len() {
                                return Err(format!("frame {pc}: vector length mismatch"));
                            }
                            Value::VecBool(match f.op {
                                Op::CmpGtF => self.schedule.map2_bool(xs, ys, |x, y| x > y),
                                Op::CmpLtF => self.schedule.map2_bool(xs, ys, |x, y| x < y),
                                _ => self.schedule.map2_bool(xs, ys, |x, y| x == y),
                            })
                        }
                        _ => return Err(format!("frame {pc}: bad operands")),
                    }
                }
                Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                    let x = peek_i64(slots, start, f.a, pc)?;
                    let y = peek_i64(slots, start, f.b, pc)?;
                    Value::Bool(match f.op {
                        Op::CmpGtI => x > y,
                        Op::CmpLtI => x < y,
                        _ => x == y,
                    })
                }
                Op::Select => {
                    let mask = peek_slot(slots, start, f.a, pc)?;
                    let a = peek_slot(slots, start, f.b, pc)?;
                    let b = peek_slot(slots, start, f.imm, pc)?;
                    match (mask, a, b) {
                        (Value::Bool(m), x, y) => {
                            if *m {
                                x.clone()
                            } else {
                                y.clone()
                            }
                        }
                        (Value::VecBool(ms), Value::VecF64(xs), Value::VecF64(ys)) => {
                            if ms.len() != xs.len() || xs.len() != ys.len() {
                                return Err(format!("frame {pc}: vector length mismatch"));
                            }
                            Value::VecF64(self.schedule.select_f64(ms, xs, ys))
                        }
                        _ => return Err(format!("frame {pc}: bad operands")),
                    }
                }
                Op::SelectZero => {
                    let mask = peek_slot(slots, start, f.a, pc)?;
                    let v = peek_slot(slots, start, f.b, pc)?;
                    match (mask, v) {
                        (Value::Bool(m), Value::F64(x)) => Value::F64(if *m { *x } else { 0.0 }),
                        (Value::VecBool(ms), Value::VecF64(xs)) => {
                            if ms.len() != xs.len() {
                                return Err(format!("frame {pc}: vector length mismatch"));
                            }
                            Value::VecF64(self.schedule.select_zero_f64(ms, xs))
                        }
                        _ => return Err(format!("frame {pc}: bad operands")),
                    }
                }
                Op::ReduceSum => match peek_slot(slots, start, f.a, pc)? {
                    Value::VecF64(xs) => Value::F64(xs.iter().sum()),
                    _ => return Err(format!("frame {pc}: bad operand")),
                },
                Op::ReduceCount => match peek_slot(slots, start, f.a, pc)? {
                    Value::VecBool(ms) => Value::I64(ms.iter().filter(|&&m| m).count() as i64),
                    _ => return Err(format!("frame {pc}: bad operand")),
                },
                Op::AssertFinite => {
                    let v = get(slots, start, f.a, pc)?;
                    let ok = match &v {
                        Value::F64(x) => x.is_finite(),
                        Value::VecF64(xs) => xs.iter().all(|x| x.is_finite()),
                        _ => false,
                    };
                    if !ok {
                        return Err(format!("frame {pc}: assert_finite contract violated"));
                    }
                    v
                }
                Op::PrintF => {
                    let x = as_f64(get(slots, start, f.a, pc)?, pc)?;
                    let line = format!("{x}");
                    let v = self.effect(pc, "print_f", JsonValue::Str(line.clone()), |_| {
                        Ok(Value::F64(x))
                    })?;
                    self.emit_line(line)?;
                    v
                }
                Op::PrintI => {
                    let x = as_i64(get(slots, start, f.a, pc)?, pc)?;
                    let line = format!("{x}");
                    let v = self.effect(pc, "print_i", JsonValue::Str(line.clone()), |_| {
                        Ok(Value::I64(x))
                    })?;
                    self.emit_line(line)?;
                    v
                }
                Op::PrintStr => {
                    let s = as_str(get(slots, start, f.a, pc)?, pc)?;
                    let v = self.effect(pc, "print_str", JsonValue::Str(s.clone()), |_| {
                        Ok(Value::Str(s.clone()))
                    })?;
                    self.emit_line(s)?;
                    v
                }
                Op::PrintBool => {
                    let b = as_bool(get(slots, start, f.a, pc)?, pc)?;
                    let line = format!("{b}");
                    let v = self.effect(pc, "print_bool", JsonValue::Str(line.clone()), |_| {
                        Ok(Value::Bool(b))
                    })?;
                    self.emit_line(line)?;
                    v
                }
                Op::JumpIfFalse => {
                    let cond = peek_bool(slots, start, f.a, pc)?;
                    if !cond {
                        next = f.imm as usize;
                    }
                    Value::Bool(cond)
                }
                Op::LoopStart => {
                    let count = peek_i64(slots, start, f.a, pc)?;
                    if !(0..=MAX_LOOP_ITERATIONS).contains(&count) {
                        return Err(format!(
                            "frame {pc}: loop count {count} out of allowed range"
                        ));
                    }
                    if count == 0 {
                        next = f.imm as usize + 1;
                    } else {
                        loops.push(LoopState {
                            start: pc,
                            remaining: count,
                            index: 0,
                        });
                    }
                    Value::I64(count)
                }
                Op::LoopEnd => {
                    let state = loops
                        .last_mut()
                        .ok_or_else(|| format!("frame {pc}: loop_end without active loop"))?;
                    state.remaining -= 1;
                    if state.remaining > 0 {
                        state.index += 1;
                        next = state.start + 1;
                        Value::I64(state.index)
                    } else {
                        let done = loops.pop().unwrap();
                        Value::I64(done.index + 1)
                    }
                }
                Op::LoopIndex => {
                    let state = loops
                        .last()
                        .ok_or_else(|| format!("frame {pc}: loop_index without active loop"))?;
                    Value::I64(state.index)
                }
                // Strings / bytes. str_len is the UTF-8 byte length;
                // slices use byte indices and must land on char boundaries.
                Op::StrLen => Value::I64(peek_str(slots, start, f.a, pc)?.len() as i64),
                Op::BytesLen => Value::I64(peek_bytes(slots, start, f.a, pc)?.len() as i64),
                Op::StrConcat => {
                    let a = peek_str(slots, start, f.a, pc)?;
                    let b = peek_str(slots, start, f.b, pc)?;
                    check_size(a.len() + b.len(), pc, "str_concat result")?;
                    let mut out = String::with_capacity(a.len() + b.len());
                    out.push_str(a);
                    out.push_str(b);
                    Value::Str(out)
                }
                Op::BytesConcat => {
                    let a = peek_bytes(slots, start, f.a, pc)?;
                    let b = peek_bytes(slots, start, f.b, pc)?;
                    check_size(a.len() + b.len(), pc, "bytes_concat result")?;
                    let mut out = Vec::with_capacity(a.len() + b.len());
                    out.extend_from_slice(a);
                    out.extend_from_slice(b);
                    Value::Bytes(out)
                }
                Op::StrEq => {
                    let a = peek_str(slots, start, f.a, pc)?;
                    let b = peek_str(slots, start, f.b, pc)?;
                    Value::Bool(a == b)
                }
                Op::StrCmp => {
                    let a = peek_str(slots, start, f.a, pc)?;
                    let b = peek_str(slots, start, f.b, pc)?;
                    Value::I64(match a.cmp(b) {
                        std::cmp::Ordering::Less => -1,
                        std::cmp::Ordering::Equal => 0,
                        std::cmp::Ordering::Greater => 1,
                    })
                }
                Op::BytesEq => {
                    let a = peek_bytes(slots, start, f.a, pc)?;
                    let b = peek_bytes(slots, start, f.b, pc)?;
                    Value::Bool(a == b)
                }
                Op::StrContains => {
                    let a = peek_str(slots, start, f.a, pc)?;
                    let b = peek_str(slots, start, f.b, pc)?;
                    Value::Bool(a.contains(b))
                }
                Op::StrToBytes => {
                    Value::Bytes(peek_str(slots, start, f.a, pc)?.as_bytes().to_vec())
                }
                Op::BytesToStr => {
                    let b = peek_bytes(slots, start, f.a, pc)?;
                    Value::Str(
                        std::str::from_utf8(b)
                            .map_err(|_| {
                                format!("frame {pc}: bytes_to_str: bytes are not valid UTF-8")
                            })?
                            .to_owned(),
                    )
                }
                Op::I64ToStr => Value::Str(format!("{}", as_i64(get(slots, start, f.a, pc)?, pc)?)),
                Op::F64ToStr => Value::Str(format!("{}", as_f64(get(slots, start, f.a, pc)?, pc)?)),
                Op::StrToI64 => {
                    let s = peek_str(slots, start, f.a, pc)?;
                    Value::I64(s.trim().parse::<i64>().map_err(|_| {
                        format!("frame {pc}: str_to_i64: cannot parse {s:?} as i64")
                    })?)
                }
                Op::StrToF64 => {
                    let s = peek_str(slots, start, f.a, pc)?;
                    Value::F64(s.trim().parse::<f64>().map_err(|_| {
                        format!("frame {pc}: str_to_f64: cannot parse {s:?} as f64")
                    })?)
                }
                Op::StrSlice => {
                    let s = peek_str(slots, start, f.a, pc)?;
                    let lo = peek_i64(slots, start, f.b, pc)?;
                    let hi = peek_i64(slots, start, f.imm, pc)?;
                    let (lo, hi) = checked_slice(lo, hi, s.len(), pc, "str")?;
                    if !s.is_char_boundary(lo) || !s.is_char_boundary(hi) {
                        return Err(format!(
                            "frame {pc}: str slice {lo}..{hi} is not on a char boundary"
                        ));
                    }
                    Value::Str(s[lo..hi].to_string())
                }
                Op::BytesSlice => {
                    let b = peek_bytes(slots, start, f.a, pc)?;
                    let lo = peek_i64(slots, start, f.b, pc)?;
                    let hi = peek_i64(slots, start, f.imm, pc)?;
                    let (lo, hi) = checked_slice(lo, hi, b.len(), pc, "bytes")?;
                    Value::Bytes(b[lo..hi].to_vec())
                }
                Op::BytesGet => {
                    let b = peek_bytes(slots, start, f.a, pc)?;
                    let idx = peek_i64(slots, start, f.b, pc)?;
                    let idx = checked_index(idx, b.len(), pc, "bytes")?;
                    Value::I64(b[idx] as i64)
                }
                // Arrays: bounded regions with copy-on-write set semantics
                // (the input array value is unchanged; a new one is returned).
                Op::ArrayI64New => {
                    let len = as_i64(get(slots, start, f.a, pc)?, pc)?;
                    let fill = as_i64(get(slots, start, f.b, pc)?, pc)?;
                    if len < 0 || len as usize > MAX_ARRAY_ELEMENTS {
                        return Err(format!(
                            "frame {pc}: array length {len} out of allowed range 0..={MAX_ARRAY_ELEMENTS}"
                        ));
                    }
                    Value::ArrI64(Arc::new(vec![fill; len as usize]))
                }
                Op::ArrayF64New => {
                    let len = as_i64(get(slots, start, f.a, pc)?, pc)?;
                    let fill = as_f64(get(slots, start, f.b, pc)?, pc)?;
                    if len < 0 || len as usize > MAX_ARRAY_ELEMENTS {
                        return Err(format!(
                            "frame {pc}: array length {len} out of allowed range 0..={MAX_ARRAY_ELEMENTS}"
                        ));
                    }
                    Value::ArrF64(Arc::new(vec![fill; len as usize]))
                }
                Op::ArrayLen => match peek_slot(slots, start, f.a, pc)? {
                    Value::ArrI64(xs) => Value::I64(xs.len() as i64),
                    Value::ArrF64(xs) => Value::I64(xs.len() as i64),
                    other => {
                        return Err(format!(
                            "frame {pc}: array_len needs an array, got {}",
                            other.lane()
                        ))
                    }
                },
                Op::ArrayI64Get => {
                    let idx = peek_i64(slots, start, f.b, pc)?;
                    let xs = match peek_slot(slots, start, f.a, pc)? {
                        Value::ArrI64(xs) => xs,
                        other => {
                            return Err(format!(
                                "frame {pc}: expected arr_i64, got {}",
                                other.lane()
                            ))
                        }
                    };
                    let idx = checked_index(idx, xs.len(), pc, "array")?;
                    Value::I64(xs[idx])
                }
                Op::ArrayI64Set => {
                    let mut xs = match if take_source.as_ref().is_some_and(|set| set[pc - start]) {
                        {
                            if let Ok(v) = peek_slot(slots, start, f.a, pc) {
                                if last_shares(&self.out.last, v) {
                                    self.out.last = None;
                                }
                            }
                            take_slot(slots, start, f.a, pc)?
                        }
                    } else {
                        get(slots, start, f.a, pc)?
                    } {
                        Value::ArrI64(xs) => xs,
                        other => {
                            return Err(format!(
                                "frame {pc}: expected arr_i64, got {}",
                                other.lane()
                            ))
                        }
                    };
                    let idx = peek_i64(slots, start, f.b, pc)?;
                    let idx = checked_index(idx, xs.len(), pc, "array")?;
                    let val = peek_i64(slots, start, f.imm, pc)?;
                    Arc::make_mut(&mut xs)[idx] = val;
                    Value::ArrI64(xs)
                }
                Op::ArrayF64Get => {
                    let idx = peek_i64(slots, start, f.b, pc)?;
                    let xs = match peek_slot(slots, start, f.a, pc)? {
                        Value::ArrF64(xs) => xs,
                        other => {
                            return Err(format!(
                                "frame {pc}: expected arr_f64, got {}",
                                other.lane()
                            ))
                        }
                    };
                    let idx = checked_index(idx, xs.len(), pc, "array")?;
                    Value::F64(xs[idx])
                }
                Op::ArrayF64Set => {
                    let mut xs = match if take_source.as_ref().is_some_and(|set| set[pc - start]) {
                        {
                            if let Ok(v) = peek_slot(slots, start, f.a, pc) {
                                if last_shares(&self.out.last, v) {
                                    self.out.last = None;
                                }
                            }
                            take_slot(slots, start, f.a, pc)?
                        }
                    } else {
                        get(slots, start, f.a, pc)?
                    } {
                        Value::ArrF64(xs) => xs,
                        other => {
                            return Err(format!(
                                "frame {pc}: expected arr_f64, got {}",
                                other.lane()
                            ))
                        }
                    };
                    let idx = peek_i64(slots, start, f.b, pc)?;
                    let idx = checked_index(idx, xs.len(), pc, "array")?;
                    let val = as_f64(get(slots, start, f.imm, pc)?, pc)?;
                    Arc::make_mut(&mut xs)[idx] = val;
                    Value::ArrF64(xs)
                }
                Op::I64ToF64 => Value::F64(as_i64(get(slots, start, f.a, pc)?, pc)? as f64),
                Op::F64ToI64 => {
                    let x = as_f64(get(slots, start, f.a, pc)?, pc)?;
                    if !x.is_finite() || x < i64::MIN as f64 || x >= 9_223_372_036_854_775_808.0 {
                        return Err(format!("frame {pc}: f64_to_i64: {x} is out of i64 range"));
                    }
                    Value::I64(x as i64)
                }
                Op::NotBool => Value::Bool(!as_bool(get(slots, start, f.a, pc)?, pc)?),
                Op::AndBool => {
                    let a = as_bool(get(slots, start, f.a, pc)?, pc)?;
                    let b = as_bool(get(slots, start, f.b, pc)?, pc)?;
                    Value::Bool(a && b)
                }
                Op::OrBool => {
                    let a = as_bool(get(slots, start, f.a, pc)?, pc)?;
                    let b = as_bool(get(slots, start, f.b, pc)?, pc)?;
                    Value::Bool(a || b)
                }
                // JSON
                Op::JsonParse => {
                    let s = peek_str(slots, start, f.a, pc)?;
                    Value::Json(Arc::new(
                        parse_json(s).map_err(|e| format!("frame {pc}: {e}"))?,
                    ))
                }
                Op::JsonStringify => {
                    let j = peek_json(slots, start, f.a, pc)?;
                    Value::Str(stringify_json(j).map_err(|e| format!("frame {pc}: {e}"))?)
                }
                Op::JsonType => {
                    let j = peek_json(slots, start, f.a, pc)?;
                    Value::Str(j.type_name().to_string())
                }
                Op::JsonGet => {
                    let j = peek_json(slots, start, f.a, pc)?;
                    let key = peek_str(slots, start, f.b, pc)?;
                    match j {
                        JsonValue::Obj(pairs) => Value::Json(Arc::new(
                            pairs
                                .iter()
                                .find(|(k, _)| *k == key)
                                .map(|(_, v)| v.clone())
                                .unwrap_or(JsonValue::Null),
                        )),
                        other => {
                            return Err(format!(
                                "frame {pc}: json_get needs an object, got {}",
                                other.type_name()
                            ))
                        }
                    }
                }
                Op::JsonAt => {
                    let j = peek_json(slots, start, f.a, pc)?;
                    let idx = peek_i64(slots, start, f.b, pc)?;
                    match j {
                        JsonValue::Arr(items) => {
                            let idx = checked_index(idx, items.len(), pc, "json array")?;
                            Value::Json(Arc::new(items[idx].clone()))
                        }
                        other => {
                            return Err(format!(
                                "frame {pc}: json_at needs an array, got {}",
                                other.type_name()
                            ))
                        }
                    }
                }
                Op::JsonLen => {
                    let j = peek_json(slots, start, f.a, pc)?;
                    match j {
                        JsonValue::Arr(items) => Value::I64(items.len() as i64),
                        JsonValue::Obj(pairs) => Value::I64(pairs.len() as i64),
                        JsonValue::Str(s) => Value::I64(s.len() as i64),
                        other => {
                            return Err(format!(
                                "frame {pc}: json_len needs array/object/string, got {}",
                                other.type_name()
                            ))
                        }
                    }
                }
                Op::JsonAsI64 => {
                    let j = peek_json(slots, start, f.a, pc)?;
                    match j {
                        JsonValue::Num(x)
                            if *x == x.trunc()
                                && *x >= i64::MIN as f64
                                && *x < 9_223_372_036_854_775_808.0 =>
                        {
                            Value::I64(*x as i64)
                        }
                        other => {
                            return Err(format!(
                                "frame {pc}: json_as_i64: value is not an i64 (type {})",
                                other.type_name()
                            ))
                        }
                    }
                }
                Op::JsonAsF64 => {
                    let j = peek_json(slots, start, f.a, pc)?;
                    match j {
                        JsonValue::Num(x) => Value::F64(*x),
                        other => {
                            return Err(format!(
                                "frame {pc}: json_as_f64 needs a number, got {}",
                                other.type_name()
                            ))
                        }
                    }
                }
                Op::JsonAsStr => {
                    let j = peek_json(slots, start, f.a, pc)?;
                    match j {
                        JsonValue::Str(s) => Value::Str(s.clone()),
                        other => {
                            return Err(format!(
                                "frame {pc}: json_as_str needs a string, got {}",
                                other.type_name()
                            ))
                        }
                    }
                }
                Op::JsonAsBool => {
                    let j = peek_json(slots, start, f.a, pc)?;
                    match j {
                        JsonValue::Bool(b) => Value::Bool(*b),
                        other => {
                            return Err(format!(
                                "frame {pc}: json_as_bool needs a bool, got {}",
                                other.type_name()
                            ))
                        }
                    }
                }
                Op::JsonNull => Value::Json(Arc::new(JsonValue::Null)),
                Op::JsonFromI64 => Value::Json(Arc::new(JsonValue::Num(as_i64(
                    get(slots, start, f.a, pc)?,
                    pc,
                )? as f64))),
                Op::JsonFromF64 => {
                    let x = as_f64(get(slots, start, f.a, pc)?, pc)?;
                    if !x.is_finite() {
                        return Err(format!(
                            "frame {pc}: json_from_f64: non-finite numbers are not JSON"
                        ));
                    }
                    Value::Json(Arc::new(JsonValue::Num(x)))
                }
                Op::JsonFromStr => Value::Json(Arc::new(JsonValue::Str(
                    peek_str(slots, start, f.a, pc)?.to_owned(),
                ))),
                Op::JsonFromBool => Value::Json(Arc::new(JsonValue::Bool(as_bool(
                    get(slots, start, f.a, pc)?,
                    pc,
                )?))),
                Op::JsonPush => {
                    let j = as_json(
                        if take_source.as_ref().is_some_and(|set| set[pc - start]) {
                            {
                                if let Ok(v) = peek_slot(slots, start, f.a, pc) {
                                    if last_shares(&self.out.last, v) {
                                        self.out.last = None;
                                    }
                                }
                                take_slot(slots, start, f.a, pc)?
                            }
                        } else {
                            get(slots, start, f.a, pc)?
                        },
                        pc,
                    )?;
                    let v = peek_json(slots, start, f.b, pc)?;
                    let j = Arc::try_unwrap(j).unwrap_or_else(|rc| (*rc).clone());
                    let mut items = match j {
                        JsonValue::Null => Vec::new(),
                        JsonValue::Arr(items) => items,
                        other => {
                            return Err(format!(
                                "frame {pc}: json_push needs an array or null, got {}",
                                other.type_name()
                            ))
                        }
                    };
                    items.push(v.clone());
                    let out = JsonValue::Arr(items);
                    if json_depth(&out) > MAX_JSON_DEPTH {
                        return Err(format!("frame {pc}: json nesting too deep"));
                    }
                    Value::Json(Arc::new(out))
                }
                Op::JsonSet => {
                    let j = as_json(
                        if take_source.as_ref().is_some_and(|set| set[pc - start]) {
                            {
                                if let Ok(v) = peek_slot(slots, start, f.a, pc) {
                                    if last_shares(&self.out.last, v) {
                                        self.out.last = None;
                                    }
                                }
                                take_slot(slots, start, f.a, pc)?
                            }
                        } else {
                            get(slots, start, f.a, pc)?
                        },
                        pc,
                    )?;
                    let key = peek_str(slots, start, f.b, pc)?;
                    let v = peek_json(slots, start, f.imm, pc)?;
                    let j = Arc::try_unwrap(j).unwrap_or_else(|rc| (*rc).clone());
                    let mut pairs = match j {
                        JsonValue::Null => Vec::new(),
                        JsonValue::Obj(pairs) => pairs,
                        other => {
                            return Err(format!(
                                "frame {pc}: json_set needs an object or null, got {}",
                                other.type_name()
                            ))
                        }
                    };
                    if let Some(slot) = pairs.iter_mut().find(|(k, _)| k == key) {
                        slot.1 = v.clone();
                    } else {
                        pairs.push((key.to_owned(), v.clone()));
                    }
                    let out = JsonValue::Obj(pairs);
                    if json_depth(&out) > MAX_JSON_DEPTH {
                        return Err(format!("frame {pc}: json nesting too deep"));
                    }
                    Value::Json(Arc::new(out))
                }
                // Stdlib: time / random / file (capability-gated by verifier;
                // run() verifies before executing, so a missing capability
                // is rejected before any of these can execute).
                Op::TimeNowMs => self.effect(pc, "time_now_ms", JsonValue::Null, |_| {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_err(|_| {
                            format!("frame {pc}: system clock is before the Unix epoch")
                        })?;
                    Ok(Value::I64(now.as_millis() as i64))
                })?,
                Op::RandomSeed => {
                    let seed = as_i64(get(slots, start, f.a, pc)?, pc)?;
                    let v = self.effect(
                        pc,
                        "random_seed",
                        encode_effect_value(&Value::I64(seed)),
                        |exec| {
                            exec.rng_state = seed as u64;
                            Ok(Value::I64(seed))
                        },
                    )?;
                    // Keep the generator state in sync in replay too.
                    self.rng_state = seed as u64;
                    v
                }
                Op::RandomNextI64 => {
                    self.effect(pc, "random_next_i64", JsonValue::Null, |exec| {
                        Ok(Value::I64(exec.next_u64() as i64))
                    })?
                }
                Op::RandomRange => {
                    let bound = as_i64(get(slots, start, f.a, pc)?, pc)?;
                    self.effect(
                        pc,
                        "random_range",
                        encode_effect_value(&Value::I64(bound)),
                        |exec| {
                            if bound <= 0 {
                                return Err(format!(
                                    "frame {pc}: random_range bound must be positive, got {bound}"
                                ));
                            }
                            let x = exec.next_u64();
                            // Multiply-shift reduction into [0, bound).
                            Ok(Value::I64(((x as u128 * bound as u128) >> 64) as i64))
                        },
                    )?
                }
                Op::RandomF64 => self.effect(pc, "random_f64", JsonValue::Null, |exec| {
                    let x = exec.next_u64() >> 11;
                    Ok(Value::F64(x as f64 / (1u64 << 53) as f64))
                })?,
                Op::FileReadStr => {
                    let path = as_str(get(slots, start, f.a, pc)?, pc)?;
                    self.effect(pc, "file_read_str", JsonValue::Str(path.clone()), |_| {
                        let meta = std::fs::metadata(&path)
                            .map_err(|e| format!("frame {pc}: file_read_str {path:?}: {e}"))?;
                        if meta.len() > MAX_STRING_BYTES as u64 {
                            return Err(format!(
                                "frame {pc}: file_read_str {path:?}: file exceeds size limit"
                            ));
                        }
                        let text = std::fs::read_to_string(&path)
                            .map_err(|e| format!("frame {pc}: file_read_str {path:?}: {e}"))?;
                        Ok(Value::Str(text))
                    })?
                }
                Op::FileWriteStr | Op::FileAppendStr => {
                    let path = as_str(get(slots, start, f.a, pc)?, pc)?;
                    let content = as_str(get(slots, start, f.b, pc)?, pc)?;
                    let op_name = f.op.name();
                    let input = JsonValue::Obj(vec![
                        ("path".to_string(), JsonValue::Str(path.clone())),
                        ("content".to_string(), JsonValue::Str(content.clone())),
                    ]);
                    // Replay never touches the real file: the recorded
                    // byte count is returned after input matching.
                    self.effect(pc, op_name, input, |_| {
                        use std::io::Write;
                        let mut file = std::fs::OpenOptions::new()
                            .write(true)
                            .create(true)
                            .truncate(op_name == "file_write_str")
                            .append(op_name == "file_append_str")
                            .open(&path)
                            .map_err(|e| format!("frame {pc}: {op_name} {path:?}: {e}"))?;
                        file.write_all(content.as_bytes())
                            .map_err(|e| format!("frame {pc}: {op_name} {path:?}: {e}"))?;
                        Ok(Value::I64(content.len() as i64))
                    })?
                }
                Op::FileExists => {
                    let path = as_str(get(slots, start, f.a, pc)?, pc)?;
                    self.effect(pc, "file_exists", JsonValue::Str(path.clone()), |_| {
                        Ok(Value::Bool(std::path::Path::new(&path).exists()))
                    })?
                }
                // Phase 4 routing helpers. str_index_of returns the byte
                // index of the first occurrence, or -1 when absent.
                Op::StrStartsWith => {
                    let a = peek_str(slots, start, f.a, pc)?;
                    let b = peek_str(slots, start, f.b, pc)?;
                    Value::Bool(a.starts_with(b))
                }
                Op::StrEndsWith => {
                    let a = peek_str(slots, start, f.a, pc)?;
                    let b = peek_str(slots, start, f.b, pc)?;
                    Value::Bool(a.ends_with(b))
                }
                Op::StrIndexOf => {
                    let a = peek_str(slots, start, f.a, pc)?;
                    let b = peek_str(slots, start, f.b, pc)?;
                    Value::I64(a.find(b).map(|i| i as i64).unwrap_or(-1))
                }
                Op::JsonValid => {
                    let s = peek_str(slots, start, f.a, pc)?;
                    Value::Bool(parse_json(s).is_ok())
                }
                // Phase 7: closures / globals / result / FFI.
                Op::ClosureNew => {
                    let captures: Vec<Value> = if f.a < 0 {
                        Vec::new()
                    } else {
                        match get(slots, start, f.a, pc)? {
                            Value::Args(list) => list,
                            other => {
                                return Err(format!(
                                    "frame {pc}: closure_new needs captures, got {}",
                                    other.lane()
                                ))
                            }
                        }
                    };
                    Value::Closure {
                        func: f.imm as usize,
                        captures,
                    }
                }
                Op::Capture => captures
                    .get(f.imm as usize)
                    .cloned()
                    .ok_or_else(|| format!("frame {pc}: capture {} not supplied", f.imm))?,
                Op::CallClosure => {
                    let (func, captured) = match peek_slot(slots, start, f.a, pc)? {
                        Value::Closure { func, captures } => (*func, captures.as_slice()),
                        other => {
                            return Err(format!(
                                "frame {pc}: call_closure needs a closure, got {}",
                                other.lane()
                            ))
                        }
                    };
                    let arg = peek_i64(slots, start, f.b, pc)?;
                    let callee = prog.functions.get(func).ok_or_else(|| {
                        format!("frame {pc}: closure target {func} out of bounds")
                    })?;
                    if depth + 1 > prog.max_call_depth {
                        return Err(format!(
                            "frame {pc}: call depth limit exceeded (max_call_depth={}) calling closure {}",
                            prog.max_call_depth,
                            prog.function_name(callee)
                        ));
                    }
                    self.calls += 1;
                    if self.calls > prog.call_budget as u64 {
                        return Err(format!(
                            "frame {pc}: call budget exceeded (call_budget={}) calling closure {}",
                            prog.call_budget,
                            prog.function_name(callee)
                        ));
                    }
                    let (entry, len) = (callee.entry as usize, callee.len as usize);
                    let name = prog.function_name(callee).to_string();
                    match self.exec_segment(
                        entry,
                        entry + len,
                        &[Value::I64(arg)],
                        captured,
                        depth + 1,
                    )? {
                        Some(v) => v,
                        None => {
                            return Err(format!(
                                "frame {pc}: function {name} ended without a return"
                            ))
                        }
                    }
                }
                Op::GlobalGet => self
                    .globals
                    .get(f.imm as usize)
                    .cloned()
                    .ok_or_else(|| format!("frame {pc}: global {} out of bounds", f.imm))?,
                Op::GlobalSet => {
                    let v = get(slots, start, f.a, pc)?;
                    let slot = self
                        .globals
                        .get_mut(f.imm as usize)
                        .ok_or_else(|| format!("frame {pc}: global {} out of bounds", f.imm))?;
                    *slot = v.clone();
                    v
                }
                Op::ResultOk => Value::ResultI64(Ok(as_i64(get(slots, start, f.a, pc)?, pc)?)),
                Op::ResultErr => Value::ResultI64(Err(as_str(get(slots, start, f.a, pc)?, pc)?)),
                Op::ResultIsOk => match get(slots, start, f.a, pc)? {
                    Value::ResultI64(r) => Value::Bool(r.is_ok()),
                    other => {
                        return Err(format!(
                            "frame {pc}: result_is_ok needs result_i64, got {}",
                            other.lane()
                        ))
                    }
                },
                Op::ResultUnwrap => match get(slots, start, f.a, pc)? {
                    Value::ResultI64(Ok(v)) => Value::I64(v),
                    Value::ResultI64(Err(msg)) => {
                        return Err(format!("frame {pc}: result_unwrap on Err: {msg}"))
                    }
                    other => {
                        return Err(format!(
                            "frame {pc}: result_unwrap needs result_i64, got {}",
                            other.lane()
                        ))
                    }
                },
                Op::ResultTry => match get(slots, start, f.a, pc)? {
                    Value::ResultI64(Ok(v)) => Value::I64(v),
                    // Propagate: return the Err from the enclosing
                    // function immediately (verifier proved it returns
                    // result_i64).
                    Value::ResultI64(Err(msg)) => {
                        return Ok(Some(Value::ResultI64(Err(msg))));
                    }
                    other => {
                        return Err(format!(
                            "frame {pc}: result_try needs result_i64, got {}",
                            other.lane()
                        ))
                    }
                },
                Op::ResultUnwrapOr => {
                    let default = as_i64(get(slots, start, f.b, pc)?, pc)?;
                    match get(slots, start, f.a, pc)? {
                        Value::ResultI64(Ok(v)) => Value::I64(v),
                        Value::ResultI64(Err(_)) => Value::I64(default),
                        other => {
                            return Err(format!(
                                "frame {pc}: result_unwrap_or needs result_i64, got {}",
                                other.lane()
                            ))
                        }
                    }
                }
                Op::ResultErrMsg => match get(slots, start, f.a, pc)? {
                    Value::ResultI64(Ok(_)) => Value::Str(String::new()),
                    Value::ResultI64(Err(msg)) => Value::Str(msg),
                    other => {
                        return Err(format!(
                            "frame {pc}: result_err_msg needs result_i64, got {}",
                            other.lane()
                        ))
                    }
                },
                Op::FfiCallI64 | Op::FfiCallStr => {
                    let spec = ffi_spec(prog, f.imm).map_err(|e| format!("frame {pc}: {e}"))?;
                    let args: Vec<Value> = if f.a < 0 {
                        Vec::new()
                    } else {
                        match get(slots, start, f.a, pc)? {
                            Value::Args(list) => list,
                            other => {
                                return Err(format!(
                                    "frame {pc}: ffi call needs args, got {}",
                                    other.lane()
                                ))
                            }
                        }
                    };
                    let input = JsonValue::Obj(vec![
                        ("library".to_string(), JsonValue::Str(spec.library.clone())),
                        ("symbol".to_string(), JsonValue::Str(spec.symbol.clone())),
                        (
                            "args".to_string(),
                            JsonValue::Arr(args.iter().map(encode_effect_value).collect()),
                        ),
                    ]);
                    // Replay never dlopens or calls native code.
                    self.effect(pc, f.op.name(), input, |_| ffi_call(&spec, &args, pc))?
                }
                // 1.0.7 SQLite stdlib. Replay returns the recorded
                // result without touching any database file.
                Op::SqliteOpen => {
                    let path = as_str(get(slots, start, f.a, pc)?, pc)?;
                    self.effect(pc, "sqlite_open", JsonValue::Str(path.clone()), |_| {
                        sqlite_open(&path, pc).map(Value::I64)
                    })?
                }
                Op::SqliteExec => {
                    let handle = as_i64(get(slots, start, f.a, pc)?, pc)?;
                    let sql = as_str(get(slots, start, f.b, pc)?, pc)?;
                    let input = JsonValue::Obj(vec![
                        ("handle".to_string(), JsonValue::Num(handle as f64)),
                        ("sql".to_string(), JsonValue::Str(sql.clone())),
                    ]);
                    self.effect(pc, "sqlite_exec", input, |_| {
                        sqlite_exec(handle, &sql, pc).map(Value::I64)
                    })?
                }
                Op::SqliteQuery => {
                    let handle = as_i64(get(slots, start, f.a, pc)?, pc)?;
                    let sql = as_str(get(slots, start, f.b, pc)?, pc)?;
                    let input = JsonValue::Obj(vec![
                        ("handle".to_string(), JsonValue::Num(handle as f64)),
                        ("sql".to_string(), JsonValue::Str(sql.clone())),
                    ]);
                    self.effect(pc, "sqlite_query", input, |_| {
                        sqlite_query(handle, &sql, pc).map(Value::Str)
                    })?
                }
                Op::SqliteClose => {
                    let handle = as_i64(get(slots, start, f.a, pc)?, pc)?;
                    self.effect(pc, "sqlite_close", JsonValue::Num(handle as f64), |_| {
                        sqlite_close(handle, pc).map(Value::Bool)
                    })?
                }
            };
            self.last_deferred = Some((segment_id, pc));
            slots[pc - start] = Some(value);
            pc = next;
        }
        Ok(None)
    }
}

/// C-ABI FFI (Phase 7), gated by the `ffi` capability in the verifier.
///
/// This is a full native-code trust boundary: a program with `cap ffi`
/// can call any function in any shared library the process can load,
/// with integer/pointer-sized arguments. Only enable it for programs
/// you trust exactly as much as native code. Libraries are opened with
/// `dlopen(RTLD_NOW)` and symbols resolved with `dlsym`, directly via
/// the platform C library — no external crates. Handles are cached for
/// the life of the process and never closed.
#[cfg(any(unix, windows))]
fn ffi_call(spec: &FfiSpec, args: &[Value], pc: usize) -> Result<Value, String> {
    use std::collections::HashMap;
    #[cfg(unix)]
    use std::ffi::CStr;
    use std::ffi::{c_char, c_void, CString};
    use std::sync::{Mutex, OnceLock};

    #[cfg(unix)]
    extern "C" {
        fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlerror() -> *mut c_char;
    }
    #[cfg(windows)]
    extern "system" {
        fn LoadLibraryA(filename: *const c_char) -> *mut c_void;
        fn GetProcAddress(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn GetLastError() -> u32;
    }
    #[cfg(unix)]
    const RTLD_NOW: i32 = 2;

    type FnPtr = unsafe extern "C" fn(i64, i64, i64, i64) -> i64;

    fn resolve(spec: &FfiSpec, pc: usize) -> Result<FnPtr, String> {
        static CACHE: OnceLock<Mutex<HashMap<(String, String), usize>>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let key = (spec.library.clone(), spec.symbol.clone());
        if let Some(addr) = cache.lock().unwrap().get(&key) {
            // SAFETY: the address came from dlsym for this exact
            // library/symbol and libraries are never unloaded.
            return Ok(unsafe { std::mem::transmute::<usize, FnPtr>(*addr) });
        }
        let lib = CString::new(spec.library.as_str())
            .map_err(|_| format!("frame {pc}: ffi library name contains NUL"))?;
        let sym = CString::new(spec.symbol.as_str())
            .map_err(|_| format!("frame {pc}: ffi symbol name contains NUL"))?;
        // SAFETY: lib/sym are valid NUL-terminated strings; dlopen and
        // dlsym only read them. The returned function pointer is
        // called with the argument kinds the verifier checked.
        unsafe {
            #[cfg(unix)]
            let handle = dlopen(lib.as_ptr(), RTLD_NOW);
            #[cfg(windows)]
            let handle = LoadLibraryA(lib.as_ptr());
            if handle.is_null() {
                #[cfg(unix)]
                let msg = {
                    let err = dlerror();
                    if err.is_null() {
                        "unknown dlopen error".to_string()
                    } else {
                        CStr::from_ptr(err).to_string_lossy().into_owned()
                    }
                };
                #[cfg(windows)]
                let msg = format!("LoadLibraryA failed, Windows error {}", GetLastError());
                return Err(format!(
                    "frame {pc}: ffi load {:?} failed: {msg}",
                    spec.library
                ));
            }
            #[cfg(unix)]
            let addr = dlsym(handle, sym.as_ptr());
            #[cfg(windows)]
            let addr = GetProcAddress(handle, sym.as_ptr());
            if addr.is_null() {
                return Err(format!(
                    "frame {pc}: ffi symbol {:?} not found in {:?}",
                    spec.symbol, spec.library
                ));
            }
            cache.lock().unwrap().insert(key, addr as usize);
            Ok(std::mem::transmute::<*mut c_void, FnPtr>(addr))
        }
    }

    if args.len() != spec.args.len() {
        return Err(format!(
            "frame {pc}: ffi {} takes {} argument(s), got {}",
            spec.symbol,
            spec.args.len(),
            args.len()
        ));
    }
    // Keep CStrings alive for the duration of the call.
    let mut cstrings: Vec<CString> = Vec::new();
    let mut words = [0i64; MAX_FFI_ARGS];
    for (i, (kind, arg)) in spec.args.iter().zip(args.iter()).enumerate() {
        words[i] = match (kind, arg) {
            (b'i', Value::I64(v)) => *v,
            (b's', Value::Str(text)) => {
                let cs = CString::new(text.as_str()).map_err(|_| {
                    format!("frame {pc}: ffi string argument contains an interior NUL")
                })?;
                let ptr = cs.as_ptr() as i64;
                cstrings.push(cs);
                ptr
            }
            _ => {
                return Err(format!(
                    "frame {pc}: ffi argument {i} lane does not match its signature kind"
                ))
            }
        };
    }
    let func = resolve(spec, pc)?;
    // SAFETY: see resolve(); argument words match the declared kinds
    // (i64 by value, char* to a live CString). Extra words are ignored
    // by callees with fewer parameters under the SysV/AAPCS64 ABIs.
    let raw = unsafe { func(words[0], words[1], words[2], words[3]) };
    drop(cstrings);
    match spec.ret {
        b'i' => Ok(Value::I64(raw)),
        b'w' => Ok(Value::I64(raw as i32 as i64)),
        b'u' => Ok(Value::I64(raw as u32 as i64)),
        b's' => {
            if raw == 0 {
                return Err(format!(
                    "frame {pc}: ffi {} returned a null char*",
                    spec.symbol
                ));
            }
            // SAFETY: the signature declares a char* return; scan for
            // the NUL terminator with a hard cap, then copy as UTF-8.
            let ptr = raw as *const u8;
            let mut len = 0usize;
            unsafe {
                while len <= MAX_STRING_BYTES && *ptr.add(len) != 0 {
                    len += 1;
                }
            }
            if len > MAX_STRING_BYTES {
                return Err(format!(
                    "frame {pc}: ffi {} returned a string over the size limit",
                    spec.symbol
                ));
            }
            let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
            let text = String::from_utf8(bytes.to_vec())
                .map_err(|_| format!("frame {pc}: ffi {} returned non-UTF-8 text", spec.symbol))?;
            Ok(Value::Str(text))
        }
        _ => Err(format!("frame {pc}: unknown ffi return kind")),
    }
}

#[cfg(not(any(unix, windows)))]
fn ffi_call(_spec: &FfiSpec, _args: &[Value], pc: usize) -> Result<Value, String> {
    Err(format!(
        "frame {pc}: ffi is only supported on Unix-like platforms and Windows"
    ))
}

/// SQLite stdlib (1.0.7; Windows interpreter support 1.0.14),
/// gated by the `db` capability. Uses the system `libsqlite3`
/// through dlopen/dlsym on Unix and LoadLibraryA/GetProcAddress
/// on Windows, exactly like FFI, so there is no bundled copy and
/// no external crate. Handles are
/// opaque i64 indexes into a process-wide table (never raw
/// pointers), so a Pmd program cannot forge a database pointer.
/// `sqlite_query` returns rows as a JSON array of objects
/// (column name -> value; NULL -> null, INTEGER -> number,
/// FLOAT -> number, TEXT -> string, BLOB -> base64-free hex string
/// prefixed `blob:`). Library names tried, in order:
/// libsqlite3.so.0, libsqlite3.so, libsqlite3.dylib,
/// /usr/lib/libsqlite3.dylib, winsqlite3.dll, sqlite3.dll.
/// Setting `PMD_SQLITE_LIBRARY` to a name or path overrides the
/// search list with exactly that library (1.0.15, PMD-001/009):
/// loader failures then name the library/path tried, the operating
/// system loader error for each candidate (`dlerror` /
/// `GetLastError`), and the first missing `sqlite3_*` symbol when a
/// library loads but is not (a complete) SQLite. The same report is
/// available programmatically via [`sqlite_loader_report`].
#[cfg(any(unix, windows))]
mod sqlite {
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::sync::{Mutex, OnceLock};

    #[cfg(unix)]
    extern "C" {
        fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlerror() -> *mut c_char;
    }
    #[cfg(windows)]
    extern "system" {
        fn LoadLibraryA(filename: *const c_char) -> *mut c_void;
        fn GetProcAddress(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn GetLastError() -> u32;
    }
    #[cfg(unix)]
    const RTLD_NOW: i32 = 2;

    pub struct Api {
        pub open: unsafe extern "C" fn(*const c_char, *mut *mut c_void) -> i32,
        pub exec: unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            *mut c_void,
            *mut c_void,
            *mut *mut c_char,
        ) -> i32,
        pub prepare: unsafe extern "C" fn(
            *mut c_void,
            *const c_char,
            i32,
            *mut *mut c_void,
            *mut *const c_char,
        ) -> i32,
        pub step: unsafe extern "C" fn(*mut c_void) -> i32,
        pub column_count: unsafe extern "C" fn(*mut c_void) -> i32,
        pub column_name: unsafe extern "C" fn(*mut c_void, i32) -> *const c_char,
        pub column_type: unsafe extern "C" fn(*mut c_void, i32) -> i32,
        pub column_int64: unsafe extern "C" fn(*mut c_void, i32) -> i64,
        pub column_double: unsafe extern "C" fn(*mut c_void, i32) -> f64,
        pub column_text: unsafe extern "C" fn(*mut c_void, i32) -> *const u8,
        pub column_blob: unsafe extern "C" fn(*mut c_void, i32) -> *const c_void,
        pub column_bytes: unsafe extern "C" fn(*mut c_void, i32) -> i32,
        pub finalize: unsafe extern "C" fn(*mut c_void) -> i32,
        pub close: unsafe extern "C" fn(*mut c_void) -> i32,
        pub errmsg: unsafe extern "C" fn(*mut c_void) -> *const c_char,
        pub free: unsafe extern "C" fn(*mut c_void),
        pub changes: unsafe extern "C" fn(*mut c_void) -> i32,
        pub busy_timeout: unsafe extern "C" fn(*mut c_void, i32) -> i32,
    }

    /// Candidate library names/paths, in order. An explicit
    /// `PMD_SQLITE_LIBRARY` replaces the whole list so a deployment
    /// can pin (or a test can break) exactly one library.
    fn candidates() -> Vec<String> {
        if let Ok(explicit) = std::env::var("PMD_SQLITE_LIBRARY") {
            if !explicit.trim().is_empty() {
                return vec![explicit];
            }
        }
        #[cfg(unix)]
        let names = [
            "libsqlite3.so.0",
            "libsqlite3.so",
            "libsqlite3.dylib",
            "/usr/lib/libsqlite3.dylib",
        ];
        // winsqlite3.dll ships with Windows 10/11; a bare
        // sqlite3.dll next to the executable / on PATH is the
        // usual user-installed fallback (1.0.14).
        #[cfg(windows)]
        let names = ["winsqlite3.dll", "sqlite3.dll"];
        names.iter().map(|n| n.to_string()).collect()
    }

    /// The loader's own explanation for the last failed load.
    /// # Safety: call immediately after a failed dlopen/LoadLibraryA.
    unsafe fn loader_error() -> String {
        #[cfg(unix)]
        {
            let err = dlerror();
            if err.is_null() {
                "unknown dlopen error".to_string()
            } else {
                CStr::from_ptr(err).to_string_lossy().into_owned()
            }
        }
        #[cfg(windows)]
        {
            format!("LoadLibraryA failed, Windows error {}", GetLastError())
        }
    }

    struct Loaded {
        api: Api,
        library: String,
    }

    /// Statically linked SQLite (1.0.25, `PMD_STATIC_SQLITE=1`
    /// release builds): the vendored public-domain amalgamation
    /// is linked into the binary, so `cap db` works where dlopen
    /// cannot (musl static). An explicit `PMD_SQLITE_LIBRARY`
    /// still forces the dynamic loader path below.
    #[cfg(pmd_static_sqlite)]
    fn load_static() -> Loaded {
        extern "C" {
            fn sqlite3_open(filename: *const c_char, db: *mut *mut c_void) -> i32;
            fn sqlite3_exec(
                db: *mut c_void,
                sql: *const c_char,
                callback: *mut c_void,
                arg: *mut c_void,
                errmsg: *mut *mut c_char,
            ) -> i32;
            fn sqlite3_prepare_v2(
                db: *mut c_void,
                sql: *const c_char,
                nbyte: i32,
                stmt: *mut *mut c_void,
                tail: *mut *const c_char,
            ) -> i32;
            fn sqlite3_step(stmt: *mut c_void) -> i32;
            fn sqlite3_column_count(stmt: *mut c_void) -> i32;
            fn sqlite3_column_name(stmt: *mut c_void, i: i32) -> *const c_char;
            fn sqlite3_column_type(stmt: *mut c_void, i: i32) -> i32;
            fn sqlite3_column_int64(stmt: *mut c_void, i: i32) -> i64;
            fn sqlite3_column_double(stmt: *mut c_void, i: i32) -> f64;
            fn sqlite3_column_text(stmt: *mut c_void, i: i32) -> *const u8;
            fn sqlite3_column_blob(stmt: *mut c_void, i: i32) -> *const c_void;
            fn sqlite3_column_bytes(stmt: *mut c_void, i: i32) -> i32;
            fn sqlite3_finalize(stmt: *mut c_void) -> i32;
            fn sqlite3_close(db: *mut c_void) -> i32;
            fn sqlite3_errmsg(db: *mut c_void) -> *const c_char;
            fn sqlite3_free(p: *mut c_void);
            fn sqlite3_changes(db: *mut c_void) -> i32;
            fn sqlite3_busy_timeout(db: *mut c_void, ms: i32) -> i32;
        }
        Loaded {
            api: Api {
                open: sqlite3_open,
                exec: sqlite3_exec,
                prepare: sqlite3_prepare_v2,
                step: sqlite3_step,
                column_count: sqlite3_column_count,
                column_name: sqlite3_column_name,
                column_type: sqlite3_column_type,
                column_int64: sqlite3_column_int64,
                column_double: sqlite3_column_double,
                column_text: sqlite3_column_text,
                column_blob: sqlite3_column_blob,
                column_bytes: sqlite3_column_bytes,
                finalize: sqlite3_finalize,
                close: sqlite3_close,
                errmsg: sqlite3_errmsg,
                free: sqlite3_free,
                changes: sqlite3_changes,
                busy_timeout: sqlite3_busy_timeout,
            },
            library: "statically linked SQLite 3.55.0 (vendored amalgamation)".to_string(),
        }
    }

    #[allow(clippy::missing_transmute_annotations)]
    fn load() -> Result<Loaded, String> {
        #[cfg(pmd_static_sqlite)]
        {
            let explicit = std::env::var("PMD_SQLITE_LIBRARY")
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false);
            if !explicit {
                return Ok(load_static());
            }
        }
        let explicit = std::env::var("PMD_SQLITE_LIBRARY")
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        let mut attempts: Vec<String> = Vec::new();
        for name in candidates() {
            let cs = match CString::new(name.as_str()) {
                Ok(cs) => cs,
                Err(_) => {
                    attempts.push(format!("{name:?}: name contains an interior NUL"));
                    continue;
                }
            };
            // SAFETY: cs is a valid NUL-terminated string; the
            // loader only reads it. The handle is never closed, so
            // resolved symbols stay valid for the process lifetime.
            let handle = unsafe {
                #[cfg(unix)]
                {
                    dlopen(cs.as_ptr(), RTLD_NOW)
                }
                #[cfg(windows)]
                {
                    LoadLibraryA(cs.as_ptr())
                }
            };
            if handle.is_null() {
                attempts.push(format!("{name:?}: {}", unsafe { loader_error() }));
                continue;
            }
            macro_rules! sym {
                ($symbol:literal) => {{
                    let cs = CString::new($symbol).unwrap();
                    // SAFETY: handle came from a successful load.
                    let addr = unsafe {
                        #[cfg(unix)]
                        {
                            dlsym(handle, cs.as_ptr())
                        }
                        #[cfg(windows)]
                        {
                            GetProcAddress(handle, cs.as_ptr())
                        }
                    };
                    if addr.is_null() {
                        return Err(format!(
                            "sqlite: library {name:?} loaded but symbol \
                             {:?} is missing ({}); it is not a complete \
                             libsqlite3 for this platform/architecture",
                            $symbol,
                            unsafe { loader_error() }
                        ));
                    }
                    // SAFETY: the address came from dlsym/GetProcAddress
                    // for this exact symbol and the library is never
                    // unloaded.
                    unsafe { std::mem::transmute::<usize, _>(addr as usize) }
                }};
            }
            let api = Api {
                open: sym!("sqlite3_open"),
                exec: sym!("sqlite3_exec"),
                prepare: sym!("sqlite3_prepare_v2"),
                step: sym!("sqlite3_step"),
                column_count: sym!("sqlite3_column_count"),
                column_name: sym!("sqlite3_column_name"),
                column_type: sym!("sqlite3_column_type"),
                column_int64: sym!("sqlite3_column_int64"),
                column_double: sym!("sqlite3_column_double"),
                column_text: sym!("sqlite3_column_text"),
                column_blob: sym!("sqlite3_column_blob"),
                column_bytes: sym!("sqlite3_column_bytes"),
                finalize: sym!("sqlite3_finalize"),
                close: sym!("sqlite3_close"),
                errmsg: sym!("sqlite3_errmsg"),
                free: sym!("sqlite3_free"),
                changes: sym!("sqlite3_changes"),
                busy_timeout: sym!("sqlite3_busy_timeout"),
            };
            return Ok(Loaded { api, library: name });
        }
        Err(format!(
            "sqlite: system libsqlite3 not found; tried {}{}. Install \
             libsqlite3 for this platform/architecture, or set \
             PMD_SQLITE_LIBRARY to the library name/path to load",
            attempts.join("; "),
            if explicit {
                " (PMD_SQLITE_LIBRARY override)"
            } else {
                ""
            }
        ))
    }

    fn loaded() -> &'static Result<Loaded, String> {
        static LOADED: OnceLock<Result<Loaded, String>> = OnceLock::new();
        LOADED.get_or_init(load)
    }

    pub fn api(pc: usize) -> Result<&'static Api, String> {
        match loaded() {
            Ok(loaded) => Ok(&loaded.api),
            Err(message) => Err(format!("frame {pc}: {message}")),
        }
    }

    /// Human-readable loader report (PMD-009 dependency doctor):
    /// which library loaded, or every candidate tried with the
    /// loader error / missing symbol that rejected it.
    pub fn report() -> String {
        match loaded() {
            Ok(loaded) => format!(
                "sqlite: loaded {:?} (all required sqlite3_* symbols resolved)",
                loaded.library
            ),
            Err(message) => message.clone(),
        }
    }

    pub fn table() -> &'static Mutex<HashMap<i64, usize>> {
        static TABLE: OnceLock<Mutex<HashMap<i64, usize>>> = OnceLock::new();
        TABLE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    pub fn errmsg(api: &Api, db: *mut c_void) -> String {
        unsafe {
            let p = (api.errmsg)(db);
            if p.is_null() {
                "unknown sqlite error".to_string()
            } else {
                CStr::from_ptr(p).to_string_lossy().into_owned()
            }
        }
    }
}

/// Report how the system SQLite library loads in this process
/// (1.0.15, PMD-001/009): the library name/path that loaded with all
/// required symbols, or every candidate tried with its loader error
/// / missing symbol. Honours `PMD_SQLITE_LIBRARY`. This is the
/// dependency-doctor answer for "SQLite does not load here": it
/// distinguishes a missing library, a wrong-architecture library, a
/// missing transitive dependency (named by the loader error), and a
/// library that loads but lacks `sqlite3_*` symbols.
#[cfg(any(unix, windows))]
pub fn sqlite_loader_report() -> String {
    sqlite::report()
}

#[cfg(not(any(unix, windows)))]
pub fn sqlite_loader_report() -> String {
    "sqlite: system libsqlite3 not found (unsupported platform in this build)".to_string()
}

#[cfg(any(unix, windows))]
fn sqlite_db(handle: i64, pc: usize) -> Result<*mut std::ffi::c_void, String> {
    sqlite::table()
        .lock()
        .unwrap()
        .get(&handle)
        .map(|a| *a as *mut std::ffi::c_void)
        .ok_or_else(|| format!("frame {pc}: sqlite: handle {handle} is not open"))
}

#[cfg(any(unix, windows))]
fn sqlite_open(path: &str, pc: usize) -> Result<i64, String> {
    use std::ffi::{c_void, CString};
    let api = sqlite::api(pc)?;
    let cs = CString::new(path)
        .map_err(|_| format!("frame {pc}: sqlite_open path contains an interior NUL"))?;
    let mut db: *mut c_void = std::ptr::null_mut();
    // SAFETY: cs is NUL-terminated; db is a valid out-pointer.
    let rc = unsafe { (api.open)(cs.as_ptr(), &mut db) };
    if rc != 0 {
        let msg = if db.is_null() {
            format!("sqlite3_open returned {rc}")
        } else {
            let m = sqlite::errmsg(api, db);
            unsafe { (api.close)(db) };
            m
        };
        return Err(format!("frame {pc}: sqlite_open {path:?}: {msg}"));
    }
    // Concurrent handlers (thread-per-connection web server) open the
    // same database file; without a busy timeout SQLite returns
    // SQLITE_BUSY immediately under write contention. 10s lets short
    // transactions serialize instead of failing the request.
    unsafe { (api.busy_timeout)(db, 10_000) };
    static NEXT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1);
    let handle = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    sqlite::table().lock().unwrap().insert(handle, db as usize);
    Ok(handle)
}

#[cfg(any(unix, windows))]
fn sqlite_exec(handle: i64, sql: &str, pc: usize) -> Result<i64, String> {
    use std::ffi::{c_char, CString};
    let api = sqlite::api(pc)?;
    let db = sqlite_db(handle, pc)?;
    let cs = CString::new(sql)
        .map_err(|_| format!("frame {pc}: sqlite_exec sql contains an interior NUL"))?;
    let mut err: *mut c_char = std::ptr::null_mut();
    // SAFETY: db is an open handle from sqlite_open; cs NUL-terminated.
    let rc = unsafe {
        (api.exec)(
            db,
            cs.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut err,
        )
    };
    if rc != 0 {
        let msg = if err.is_null() {
            sqlite::errmsg(api, db)
        } else {
            let m = unsafe { std::ffi::CStr::from_ptr(err) }
                .to_string_lossy()
                .into_owned();
            unsafe { (api.free)(err as *mut std::ffi::c_void) };
            m
        };
        return Err(format!("frame {pc}: sqlite_exec: {msg}"));
    }
    Ok(unsafe { (api.changes)(db) } as i64)
}

#[cfg(any(unix, windows))]
fn sqlite_query(handle: i64, sql: &str, pc: usize) -> Result<String, String> {
    use std::ffi::{c_void, CStr, CString};
    let api = sqlite::api(pc)?;
    let db = sqlite_db(handle, pc)?;
    let cs = CString::new(sql)
        .map_err(|_| format!("frame {pc}: sqlite_query sql contains an interior NUL"))?;
    let mut stmt: *mut c_void = std::ptr::null_mut();
    // SAFETY: db open; cs NUL-terminated; stmt valid out-pointer.
    let rc = unsafe { (api.prepare)(db, cs.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) };
    if rc != 0 {
        return Err(format!(
            "frame {pc}: sqlite_query: {}",
            sqlite::errmsg(api, db)
        ));
    }
    if stmt.is_null() {
        return Ok("[]".to_string());
    }
    let mut rows: Vec<JsonValue> = Vec::new();
    loop {
        // SAFETY: stmt from prepare; finalized below on every path.
        let rc = unsafe { (api.step)(stmt) };
        if rc == 101 {
            break; // SQLITE_DONE
        }
        if rc != 100 {
            // SQLITE_ROW expected
            let msg = sqlite::errmsg(api, db);
            unsafe { (api.finalize)(stmt) };
            return Err(format!("frame {pc}: sqlite_query: {msg}"));
        }
        let ncols = unsafe { (api.column_count)(stmt) };
        let mut pairs: Vec<(String, JsonValue)> = Vec::new();
        for i in 0..ncols {
            let name = unsafe {
                let p = (api.column_name)(stmt, i);
                if p.is_null() {
                    format!("col{i}")
                } else {
                    CStr::from_ptr(p).to_string_lossy().into_owned()
                }
            };
            // SQLITE_INTEGER=1 FLOAT=2 TEXT=3 BLOB=4 NULL=5
            let value = unsafe {
                match (api.column_type)(stmt, i) {
                    1 => JsonValue::Num((api.column_int64)(stmt, i) as f64),
                    2 => JsonValue::Num((api.column_double)(stmt, i)),
                    3 => {
                        let p = (api.column_text)(stmt, i);
                        let len = (api.column_bytes)(stmt, i).max(0) as usize;
                        if p.is_null() {
                            JsonValue::Str(String::new())
                        } else {
                            JsonValue::Str(
                                String::from_utf8_lossy(std::slice::from_raw_parts(p, len))
                                    .into_owned(),
                            )
                        }
                    }
                    4 => {
                        let p = (api.column_blob)(stmt, i) as *const u8;
                        let len = (api.column_bytes)(stmt, i).max(0) as usize;
                        let mut hex = String::from("blob:");
                        if !p.is_null() {
                            for b in std::slice::from_raw_parts(p, len) {
                                hex.push_str(&format!("{b:02x}"));
                            }
                        }
                        JsonValue::Str(hex)
                    }
                    _ => JsonValue::Null,
                }
            };
            pairs.push((name, value));
        }
        rows.push(JsonValue::Obj(pairs));
        if rows.len() > 100_000 {
            unsafe { (api.finalize)(stmt) };
            return Err(format!(
                "frame {pc}: sqlite_query: more than 100000 rows; add a LIMIT"
            ));
        }
    }
    unsafe { (api.finalize)(stmt) };
    let out = stringify_json(&JsonValue::Arr(rows))?;
    check_size(out.len(), pc, "sqlite_query result")?;
    Ok(out)
}

#[cfg(any(unix, windows))]
fn sqlite_close(handle: i64, pc: usize) -> Result<bool, String> {
    let api = sqlite::api(pc)?;
    let db = sqlite::table().lock().unwrap().remove(&handle);
    match db {
        Some(addr) => {
            // SAFETY: addr came from sqlite3_open and is removed
            // from the table first, so it cannot be closed twice.
            let rc = unsafe { (api.close)(addr as *mut std::ffi::c_void) };
            if rc != 0 {
                return Err(format!(
                    "frame {pc}: sqlite_close: {}",
                    sqlite::errmsg(api, addr as *mut std::ffi::c_void)
                ));
            }
            Ok(true)
        }
        None => Err(format!("frame {pc}: sqlite: handle {handle} is not open")),
    }
}

#[cfg(not(any(unix, windows)))]
fn sqlite_open(_path: &str, pc: usize) -> Result<i64, String> {
    Err(format!(
        "frame {pc}: sqlite: system libsqlite3 not found \
         (unsupported platform in this build)"
    ))
}
#[cfg(not(any(unix, windows)))]
fn sqlite_exec(_handle: i64, _sql: &str, pc: usize) -> Result<i64, String> {
    Err(format!(
        "frame {pc}: sqlite: system libsqlite3 not found \
         (unsupported platform in this build)"
    ))
}
#[cfg(not(any(unix, windows)))]
fn sqlite_query(_handle: i64, _sql: &str, pc: usize) -> Result<String, String> {
    Err(format!(
        "frame {pc}: sqlite: system libsqlite3 not found \
         (unsupported platform in this build)"
    ))
}
#[cfg(not(any(unix, windows)))]
fn sqlite_close(_handle: i64, pc: usize) -> Result<bool, String> {
    Err(format!(
        "frame {pc}: sqlite: system libsqlite3 not found \
         (unsupported platform in this build)"
    ))
}

/// Interpreter. Verifies first; a program that fails verification never runs.
///
/// Execution runs on a dedicated thread with a large stack: call depth is
/// bounded (max 256), and this guarantees that hitting the depth limit
/// always produces a deterministic error instead of overflowing the
/// host thread's stack, even in debug builds where interpreter frames
/// are large.
pub fn run(prog: &Program) -> Result<RunOutput, String> {
    run_impl(prog, None, None)
}

/// Like `run`, but each printed line is handed to `sink` as it is
/// printed (1.0.25), before execution continues. The CLI uses this
/// to write+flush stdout per line, so output survives a later
/// runtime error or an FFI call that ends the process (`exit`)
/// and stays ordered against direct FFI `write` calls — the same
/// stdout behaviour as a native binary. Lines are still collected
/// in the returned `RunOutput`.
pub fn run_streaming(prog: &Program, sink: OutputSink) -> Result<RunOutput, String> {
    run_impl(prog, None, Some(sink))
}

/// Like `run`, with a host schedule override overlaid on the
/// program's hint (1.0.17). `None` disables hints entirely
/// (baseline scheduling). Results are identical either way.
pub fn run_with_schedule(prog: &Program, over: Option<&ScheduleHint>) -> Result<RunOutput, String> {
    run_impl(prog, Some(over), None)
}

/// `run_with_schedule` with a streaming output sink (see
/// `run_streaming`).
pub fn run_with_schedule_streaming(
    prog: &Program,
    over: Option<&ScheduleHint>,
    sink: OutputSink,
) -> Result<RunOutput, String> {
    run_impl(prog, Some(over), Some(sink))
}

/// Result of a run that keeps the lines printed before a runtime
/// error (1.0.26): the MCP `run` tool reports them exactly as the
/// CLI's streamed stdout, telemetry, and record already did,
/// instead of discarding partial output on failure.
#[derive(Clone, Debug)]
pub struct CapturedRun {
    /// Every line printed, including those before `error`.
    pub lines: Vec<String>,
    /// The run output on success, or the runtime/verify error.
    pub result: Result<RunOutput, String>,
}

/// Like [`run`], but partial output survives a runtime error.
#[cold]
pub fn run_capturing(prog: &Program) -> CapturedRun {
    let (lines, result) = run_impl_capturing(prog, None, None);
    CapturedRun { lines, result }
}

fn run_impl(
    prog: &Program,
    schedule_over: Option<Option<&ScheduleHint>>,
    sink: Option<OutputSink>,
) -> Result<RunOutput, String> {
    run_impl_capturing(prog, schedule_over, sink).1
}

fn run_impl_capturing(
    prog: &Program,
    schedule_over: Option<Option<&ScheduleHint>>,
    sink: Option<OutputSink>,
) -> (Vec<String>, Result<RunOutput, String>) {
    if let Err(e) = verify(prog) {
        return (Vec::new(), Err(e));
    }
    let schedule = schedule_over.map(|over| match over {
        Some(h) => prog.schedule.overlay(h).effective(),
        None => ScheduleHint::default().effective(),
    });
    let result = std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("pmd-interpreter".to_string())
            .stack_size(256 * 1024 * 1024)
            .spawn_scoped(scope, move || {
                let mut exec = Executor::<false>::new(prog, EffectMode::Live, None);
                if let Some(schedule) = schedule {
                    exec.schedule = schedule;
                }
                exec.out_sink = sink;
                match exec.exec_segment(prog.main_entry, prog.frames.len(), &[], &[], 0) {
                    Ok(_) => Ok(exec.out),
                    Err(e) => Err((exec.out.lines.clone(), e)),
                }
            })
            .map_err(|e| (Vec::new(), format!("cannot spawn interpreter thread: {e}")))?;
        handle
            .join()
            .map_err(|_| (Vec::new(), "interpreter thread panicked".to_string()))?
    });
    match result {
        Ok(out) => (out.lines.clone(), Ok(out)),
        Err((lines, e)) => (lines, Err(e)),
    }
}

/// Like `run`, but `hook` is called before every frame executes
/// (Phase 8 debugger/tracer). Returning `DebugAction::Quit` aborts
/// with `Err(DEBUG_QUIT)`. The hook may block (interactive input);
/// program output accumulates in the event's `output_lines`.
pub fn run_with_debug_hook(prog: &Program, hook: DebugHook) -> Result<RunOutput, String> {
    verify(prog)?;
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("pmd-debugger".to_string())
            .stack_size(256 * 1024 * 1024)
            .spawn_scoped(scope, move || {
                let mut exec = Executor::<false>::new(prog, EffectMode::Live, Some(hook));
                exec.exec_segment(prog.main_entry, prog.frames.len(), &[], &[], 0)?;
                Ok(exec.out)
            })
            .map_err(|e| format!("cannot spawn interpreter thread: {e}"))?;
        handle
            .join()
            .map_err(|_| "interpreter thread panicked".to_string())?
    })
}

/// Per-instruction execution telemetry (1.0.16): exact counts of
/// how many times each frame and each opcode executed in one
/// interpreter run. Opt-in only (`run_with_telemetry`, `pmd
/// telemetry`, MCP `telemetry`); normal runs collect nothing.
/// Counts are measured, never estimated; no operand values, file
/// paths, or other program data are recorded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Telemetry {
    /// Total frames executed (sum of `frame_counts`).
    pub total_executed: u64,
    /// Execution count per frame index (0 = never executed).
    pub frame_counts: Vec<u64>,
    /// Execution count per opcode name, sorted by count descending
    /// then name, zero counts omitted.
    pub opcode_counts: Vec<(String, u64)>,
}

impl Telemetry {
    fn from_counts(prog: &Program, frame_counts: Vec<u64>) -> Telemetry {
        let total_executed = frame_counts.iter().sum();
        let mut by_op: HashMap<&'static str, u64> = HashMap::new();
        for (frame, count) in prog.frames.iter().zip(frame_counts.iter()) {
            if *count > 0 {
                *by_op.entry(frame.op.name()).or_insert(0) += count;
            }
        }
        let mut opcode_counts: Vec<(String, u64)> =
            by_op.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        opcode_counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Telemetry {
            total_executed,
            frame_counts,
            opcode_counts,
        }
    }

    /// JSON form: totals, per-opcode counts, and per-frame counts
    /// for frames that executed at least once.
    pub fn to_json(&self, prog: &Program) -> JsonValue {
        let frames: Vec<JsonValue> = self
            .frame_counts
            .iter()
            .enumerate()
            .filter(|(_, count)| **count > 0)
            .map(|(pc, count)| {
                JsonValue::Obj(vec![
                    ("frame".to_string(), JsonValue::Num(pc as f64)),
                    (
                        "op".to_string(),
                        JsonValue::Str(prog.frames[pc].op.name().to_string()),
                    ),
                    ("count".to_string(), JsonValue::Num(*count as f64)),
                ])
            })
            .collect();
        JsonValue::Obj(vec![
            (
                "totalExecuted".to_string(),
                JsonValue::Num(self.total_executed as f64),
            ),
            (
                "opcodeCounts".to_string(),
                JsonValue::Obj(
                    self.opcode_counts
                        .iter()
                        .map(|(op, count)| (op.clone(), JsonValue::Num(*count as f64)))
                        .collect(),
                ),
            ),
            ("frameCounts".to_string(), JsonValue::Arr(frames)),
        ])
    }
}

/// Result of a telemetry run: output and error are reported even
/// when the program fails, so counts up to the failure are kept.
#[derive(Clone, Debug)]
pub struct TelemetryRun {
    pub lines: Vec<String>,
    pub last: Option<Value>,
    pub error: Option<String>,
    pub telemetry: Telemetry,
}

/// Run `main` with per-instruction telemetry enabled. Verifies
/// first, like `run`. The counts include the frame that raised a
/// runtime error (it started executing) and exclude frames never
/// reached.
pub fn run_with_telemetry(prog: &Program) -> TelemetryRun {
    if let Err(e) = verify(prog) {
        return TelemetryRun {
            lines: Vec::new(),
            last: None,
            error: Some(e),
            telemetry: Telemetry::from_counts(prog, vec![0; prog.frames.len()]),
        };
    }
    let result = std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("pmd-telemetry".to_string())
            .stack_size(256 * 1024 * 1024)
            .spawn_scoped(scope, || {
                let mut exec = Executor::<true>::new(prog, EffectMode::Live, None);
                exec.telemetry = Some(vec![0; prog.frames.len()]);
                let outcome = exec.exec_segment(prog.main_entry, prog.frames.len(), &[], &[], 0);
                let counts = exec.telemetry.take().unwrap_or_default();
                TelemetryRun {
                    lines: exec.out.lines.clone(),
                    last: exec.out.last.clone(),
                    error: outcome.err(),
                    telemetry: Telemetry::from_counts(prog, counts),
                }
            })
            .map_err(|e| format!("cannot spawn interpreter thread: {e}"));
        match handle {
            Ok(h) => h
                .join()
                .map_err(|_| "interpreter thread panicked".to_string()),
            Err(e) => Err(e),
        }
    });
    match result {
        Ok(run) => run,
        Err(e) => TelemetryRun {
            lines: Vec::new(),
            last: None,
            error: Some(e),
            telemetry: Telemetry::from_counts(prog, vec![0; prog.frames.len()]),
        },
    }
}

/// Run `main` on the current thread without re-verifying.
/// Callers must have verified the program and must only use this
/// for shallow, bounded programs (the differential tester):
/// recursion depth is still bounded by the verified call limits,
/// but a deep-recursion program belongs on `run`'s large stack.
pub(crate) fn run_verified_direct(prog: &Program) -> Result<RunOutput, String> {
    let mut exec = Executor::<false>::new(prog, EffectMode::Live, None);
    exec.exec_segment(prog.main_entry, prog.frames.len(), &[], &[], 0)?;
    Ok(exec.out)
}

/// Call a named function in a verified program with host-supplied
/// arguments. This is how the HTTP runtime (see `http`) invokes the
/// `handle` function a web program defines in Pmd: routing and handler
/// logic live in the .pds program, the host only supplies the request
/// and reads back the return value.
///
/// Verifies the program first, checks argument lanes against the
/// function signature, and runs with the program's declared call
/// depth/budget and the interpreter step limit, on a large-stack
/// thread like `run`. Returns the return value plus any lines the
/// function printed (print ops still need the `stdio` capability).
/// Each call gets a fresh executor, so the random generator restarts
/// from its default seed and module globals restart from their
/// initializers per call.
pub fn call_function(
    prog: &Program,
    name: &str,
    args: &[Value],
) -> Result<(Value, Vec<String>), String> {
    verify(prog)?;
    let func = prog
        .functions
        .iter()
        .find(|f| prog.function_name(f) == name)
        .ok_or_else(|| format!("program has no function named {name}"))?;
    if !func.captures.is_empty() {
        return Err(format!(
            "function {name} captures values and can only be called through a closure"
        ));
    }
    if args.len() != func.params.len() {
        return Err(format!(
            "function {name} takes {} argument(s), got {}",
            func.params.len(),
            args.len()
        ));
    }
    for (i, (arg, want)) in args.iter().zip(func.params.iter()).enumerate() {
        if arg.lane() != *want {
            return Err(format!(
                "function {name} argument {i} must be {want}, got {}",
                arg.lane()
            ));
        }
    }
    let (entry, len) = (func.entry as usize, func.len as usize);
    std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("pmd-call".to_string())
            .stack_size(256 * 1024 * 1024)
            .spawn_scoped(scope, || {
                let mut exec = Executor::<false>::new(prog, EffectMode::Live, None);
                let value = exec
                    .exec_segment(entry, entry + len, args, &[], 0)?
                    .ok_or_else(|| format!("function {name} ended without a return"))?;
                Ok((value, exec.out.lines))
            })
            .map_err(|e| format!("cannot spawn interpreter thread: {e}"))?;
        handle
            .join()
            .map_err(|_| "interpreter thread panicked".to_string())?
    })
}

/// Direct handler call for the HTTP runtime (1.0.5): the program was
/// verified once when the server was constructed, and the caller runs
/// on a connection thread with a large stack, so per-request thread
/// spawn + re-verification (the old `call_function` path) is skipped.
/// Call depth is still bounded by the program's verified
/// `max_call_depth` (<= 256) inside the executor. Not public: callers
/// must guarantee verification and stack headroom.
pub(crate) fn call_function_direct(
    prog: &Program,
    name: &str,
    args: &[Value],
) -> Result<(Value, Vec<String>), String> {
    let func = prog
        .functions
        .iter()
        .find(|f| prog.function_name(f) == name)
        .ok_or_else(|| format!("program has no function named {name}"))?;
    if !func.captures.is_empty() {
        return Err(format!(
            "function {name} captures values and can only be called through a closure"
        ));
    }
    if args.len() != func.params.len() {
        return Err(format!(
            "function {name} takes {} argument(s), got {}",
            func.params.len(),
            args.len()
        ));
    }
    for (i, (arg, want)) in args.iter().zip(func.params.iter()).enumerate() {
        if arg.lane() != *want {
            return Err(format!(
                "function {name} argument {i} must be {want}, got {}",
                arg.lane()
            ));
        }
    }
    let (entry, len) = (func.entry as usize, func.len as usize);
    let mut exec = Executor::<false>::new(prog, EffectMode::Live, None);
    let value = exec
        .exec_segment(entry, entry + len, args, &[], 0)?
        .ok_or_else(|| format!("function {name} ended without a return"))?;
    Ok((value, exec.out.lines))
}

/// Shared engine for recorded/replayed execution (1.0.4). `target`
/// is `(entry, len, args)`: main code or one function call. The
/// program is verified first, exactly like `run` / `call_function`.
fn execute_with_effects(
    prog: &Program,
    mode: EffectMode,
    entry: usize,
    len: usize,
    args: &[Value],
) -> RecordedRun {
    if let Err(e) = verify(prog) {
        return RecordedRun {
            events: Vec::new(),
            lines: Vec::new(),
            last: None,
            error: Some(e),
        };
    }
    let args: Vec<Value> = args.to_vec();
    let result = std::thread::scope(|scope| {
        let handle = std::thread::Builder::new()
            .name("pmd-record-replay".to_string())
            .stack_size(256 * 1024 * 1024)
            .spawn_scoped(scope, move || {
                let mut exec = Executor::<false>::new(prog, mode, None);
                let outcome = exec.exec_segment(entry, entry + len, &args, &[], 0);
                let finish = exec.finish_replay();
                let (last, mut error) = match outcome {
                    Ok(value) => (value.or(exec.out.last.clone()), None),
                    Err(e) => (exec.out.last.clone(), Some(e)),
                };
                // A divergence outranks the program's own error: the
                // recorded error only counts when replay consumed the
                // whole recording on the recorded path.
                if let Err(divergence) = finish {
                    error = Some(divergence);
                }
                let events = match exec.effects {
                    EffectMode::Record(events) => events,
                    EffectMode::Replay { events, .. } => events,
                    EffectMode::Live => Vec::new(),
                };
                RecordedRun {
                    events,
                    lines: exec.out.lines,
                    last,
                    error,
                }
            })
            .map_err(|e| format!("cannot spawn interpreter thread: {e}"));
        match handle {
            Ok(h) => h
                .join()
                .map_err(|_| "interpreter thread panicked".to_string()),
            Err(e) => Err(e),
        }
    });
    match result {
        Ok(run) => run,
        Err(e) => RecordedRun {
            events: Vec::new(),
            lines: Vec::new(),
            last: None,
            error: Some(e),
        },
    }
}

/// Run `main` recording every capability effect (clock, random,
/// file read/write/exists, FFI, print) in order. The returned
/// events plus the program fingerprint are a deterministic replay
/// recording (see `proof::make_recording`).
pub fn run_recorded(prog: &Program) -> RecordedRun {
    execute_with_effects(
        prog,
        EffectMode::Record(Vec::new()),
        prog.main_entry,
        prog.frames.len() - prog.main_entry,
        &[],
    )
}

/// Re-run `main` feeding recorded effect outputs back instead of
/// touching the outside world. Any path/input/output mismatch is a
/// `replay divergence:` error; a faithfully replayed failing run
/// returns the original program error.
pub fn run_replay(prog: &Program, events: Vec<EffectEvent>) -> RecordedRun {
    execute_with_effects(
        prog,
        EffectMode::Replay { events, next: 0 },
        prog.main_entry,
        prog.frames.len() - prog.main_entry,
        &[],
    )
}

fn call_target(prog: &Program, name: &str, args: &[Value]) -> Result<(usize, usize), String> {
    let func = prog
        .functions
        .iter()
        .find(|f| prog.function_name(f) == name)
        .ok_or_else(|| format!("program has no function named {name}"))?;
    if !func.captures.is_empty() {
        return Err(format!(
            "function {name} captures values and can only be called through a closure"
        ));
    }
    if args.len() != func.params.len() {
        return Err(format!(
            "function {name} takes {} argument(s), got {}",
            func.params.len(),
            args.len()
        ));
    }
    for (i, (arg, want)) in args.iter().zip(func.params.iter()).enumerate() {
        if arg.lane() != *want {
            return Err(format!(
                "function {name} argument {i} must be {want}, got {}",
                arg.lane()
            ));
        }
    }
    Ok((func.entry as usize, func.len as usize))
}

/// `call_function` with effect recording — this is how a web/Lambda
/// handler invocation (request args in, response value out) is
/// recorded for deterministic replay.
pub fn call_function_recorded(prog: &Program, name: &str, args: &[Value]) -> RecordedRun {
    match call_target(prog, name, args) {
        Ok((entry, len)) => {
            execute_with_effects(prog, EffectMode::Record(Vec::new()), entry, len, args)
        }
        Err(e) => RecordedRun {
            events: Vec::new(),
            lines: Vec::new(),
            last: None,
            error: Some(e),
        },
    }
}

/// `call_function` replayed from recorded effects (see `run_replay`).
pub fn call_function_replay(
    prog: &Program,
    name: &str,
    args: &[Value],
    events: Vec<EffectEvent>,
) -> RecordedRun {
    match call_target(prog, name, args) {
        Ok((entry, len)) => execute_with_effects(
            prog,
            EffectMode::Replay { events, next: 0 },
            entry,
            len,
            args,
        ),
        Err(e) => RecordedRun {
            events: Vec::new(),
            lines: Vec::new(),
            last: None,
            error: Some(e),
        },
    }
}
