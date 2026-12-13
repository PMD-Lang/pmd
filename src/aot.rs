//! AOT native code generation for Linux x86_64 and AArch64
//! (Phase 3 core, Phase 6 full coverage, Phase 7 language completion).
//!
//! Original clean-room implementation. The compiler emits a static ELF64
//! executable directly: no dynamic linker, no libc, only Linux syscalls.
//! Instruction encodings and the ELF layout follow the public x86_64 /
//! AArch64 and ELF specifications.
//!
//! Coverage is all 116 opcodes on both Linux targets (Phase 7 added
//! closures, globals, `result_i64`, and FFI). The numeric core
//! (constants, arithmetic, comparisons, select, conversions, arena
//! load, vector ops, reductions, arrays, functions/recursion, loops,
//! jumps, `assert_finite`, `print_i`/`print_bool`) is emitted
//! as inline native code by the backends below. The 50 host-operation
//! opcodes (strings/bytes, JSON, file/time/random, `print_str`,
//! routing helpers) call an embedded native runtime library
//! (`runtime/pmd_rt.rs`, compiled position-independent for each target
//! and embedded from `src/rt_x86_64.bin` / `src/rt_aarch64.bin` only
//! when a program uses them; `print_f` also goes through the
//! runtime for exact f64 formatting). The runtime is ordinary native code
//! using direct syscalls; it implements primitive operations and does
//! not interpret Pmd frames. Its relocations are applied by this
//! compiler for the load address it chooses.
//!
//! Runtime model, identical in spirit to the interpreter:
//! - Each SSA frame has a 16-byte slot (word0 = scalar bits or heap
//!   pointer, word1 = byte/element length for str/bytes/vectors/
//!   arrays/args) plus a validity byte, so reading a value skipped by
//!   a jump is a deterministic runtime error, exactly as in the
//!   interpreter.
//! - Call depth, call budget, and the 100M step limit are enforced.
//! - Checked i64 arithmetic, division by zero, bounds checks, vector
//!   length checks, loop-count range, string/JSON/file errors, and
//!   `assert_finite` all fail with a message on stderr and exit code 1.
//! - Heap values (vectors, arrays, argument lists, strings, JSON
//!   nodes) come from a bump allocator over a 1 GiB anonymous `mmap`;
//!   nothing is freed.
//! - `print_f`, `f64_to_str`, and JSON number formatting use the
//!   runtime's exact shortest-round-trip f64 formatting (plain
//!   decimal, no exponent), matching the interpreter digit for digit.
//! - Closures are heap objects `[fn_index, capture_count, captures...]`
//!   dispatched by a compare chain over closure-compatible functions;
//!   captures travel in a second argument register (rsi / x1).
//!   Globals live in the writable data page after the runtime context
//!   and are initialized by `_start`. `result_i64` is a heap object
//!   `[tag, value, err_ptr, err_len]`.
//! - FFI is the one exception to static binaries: a program using
//!   `ffi_call_*` is emitted as a dynamic ELF (PT_INTERP + DT_NEEDED
//!   libc.so.6 + GLOB_DAT relocations for dlopen/dlsym/dlerror), and
//!   the embedded runtime performs the actual dlopen/dlsym/call.
//!   Programs without FFI stay fully static.

use std::collections::HashMap;

use crate::{verify, Lane, Op, Program};

/// Native compilation target.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AotTarget {
    X86_64,
    AArch64,
    /// Windows x86_64 PE32+ console executable (1.0.7, core subset).
    WindowsX86_64,
    /// macOS ARM64 Mach-O executable (1.0.7, core subset).
    MacosArm64,
}

impl AotTarget {
    pub fn parse(s: &str) -> Option<AotTarget> {
        match s {
            "x86_64" | "x86-64" | "amd64" | "linux-x86_64" => Some(AotTarget::X86_64),
            "aarch64" | "arm64" | "linux-aarch64" | "linux-arm64" => Some(AotTarget::AArch64),
            "windows-x86_64" | "windows" | "win64" => Some(AotTarget::WindowsX86_64),
            "macos-arm64" | "macos" | "darwin-arm64" => Some(AotTarget::MacosArm64),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            AotTarget::X86_64 => "x86_64",
            AotTarget::AArch64 => "aarch64",
            AotTarget::WindowsX86_64 => "windows-x86_64",
            AotTarget::MacosArm64 => "macos-arm64",
        }
    }
    fn elf_machine(self) -> u16 {
        match self {
            AotTarget::X86_64 | AotTarget::WindowsX86_64 => 62,
            AotTarget::AArch64 | AotTarget::MacosArm64 => 183,
        }
    }
    fn page_align(self) -> usize {
        match self {
            AotTarget::X86_64 | AotTarget::WindowsX86_64 => 0x1000,
            AotTarget::MacosArm64 => 0x4000,
            // Align for up to 64 KiB pages so the binary also loads on
            // AArch64 kernels configured with large pages.
            AotTarget::AArch64 => 0x1_0000,
        }
    }
}

/// Whether the AOT compiler supports this opcode. Phase 7 covers
/// every opcode on both targets; the exhaustive match makes adding
/// a new opcode a compile error here until AOT support is decided.
pub fn aot_supported_op(op: Op) -> bool {
    match op {
        Op::ConstF64
        | Op::ConstI64
        | Op::LoadArena
        | Op::AddF
        | Op::SubF
        | Op::MulF
        | Op::DivF
        | Op::NegF
        | Op::AddI
        | Op::SubI
        | Op::MulI
        | Op::DivI
        | Op::CmpGtF
        | Op::CmpLtF
        | Op::CmpEqF
        | Op::CmpGtI
        | Op::CmpLtI
        | Op::CmpEqI
        | Op::Select
        | Op::SelectZero
        | Op::ReduceSum
        | Op::ReduceCount
        | Op::AssertFinite
        | Op::PrintF
        | Op::PrintI
        | Op::JumpIfFalse
        | Op::LoopStart
        | Op::LoopEnd
        | Op::LoopIndex
        | Op::ConstBool
        | Op::ConstStr
        | Op::ConstBytes
        | Op::Param
        | Op::Arg
        | Op::ArgPush
        | Op::Call
        | Op::Return
        | Op::StrLen
        | Op::BytesLen
        | Op::StrConcat
        | Op::BytesConcat
        | Op::StrEq
        | Op::StrCmp
        | Op::BytesEq
        | Op::StrToBytes
        | Op::BytesToStr
        | Op::I64ToStr
        | Op::F64ToStr
        | Op::StrToI64
        | Op::StrToF64
        | Op::PrintStr
        | Op::StrSlice
        | Op::BytesSlice
        | Op::BytesGet
        | Op::StrContains
        | Op::PrintBool
        | Op::ArrayI64New
        | Op::ArrayF64New
        | Op::ArrayLen
        | Op::ArrayI64Get
        | Op::ArrayI64Set
        | Op::ArrayF64Get
        | Op::ArrayF64Set
        | Op::I64ToF64
        | Op::F64ToI64
        | Op::NotBool
        | Op::AndBool
        | Op::OrBool
        | Op::JsonParse
        | Op::JsonStringify
        | Op::JsonType
        | Op::JsonGet
        | Op::JsonAt
        | Op::JsonLen
        | Op::JsonAsI64
        | Op::JsonAsF64
        | Op::JsonAsStr
        | Op::JsonAsBool
        | Op::JsonNull
        | Op::JsonFromI64
        | Op::JsonFromF64
        | Op::JsonFromStr
        | Op::JsonFromBool
        | Op::JsonPush
        | Op::JsonSet
        | Op::TimeNowMs
        | Op::RandomSeed
        | Op::RandomNextI64
        | Op::RandomRange
        | Op::RandomF64
        | Op::FileReadStr
        | Op::FileWriteStr
        | Op::FileAppendStr
        | Op::FileExists
        | Op::StrStartsWith
        | Op::StrEndsWith
        | Op::StrIndexOf
        | Op::JsonValid
        | Op::ClosureNew
        | Op::Capture
        | Op::CallClosure
        | Op::GlobalGet
        | Op::GlobalSet
        | Op::ResultOk
        | Op::ResultErr
        | Op::ResultIsOk
        | Op::ResultUnwrap
        | Op::ResultUnwrapOr
        | Op::ResultErrMsg
        | Op::ResultTry
        | Op::FfiCallI64
        | Op::FfiCallStr
        | Op::SqliteOpen
        | Op::SqliteExec
        | Op::SqliteQuery
        | Op::SqliteClose => true,
    }
}

/// Whether this opcode is implemented by the embedded native runtime
/// (`runtime/pmd_rt.rs`) rather than inline code generation. These
/// are the 52 host-operation opcodes; the other 60 are emitted as
/// inline native instructions by both backends.
fn aot_rt_op(op: Op) -> bool {
    matches!(
        op,
        Op::ConstStr
            | Op::ConstBytes
            | Op::StrLen
            | Op::BytesLen
            | Op::StrConcat
            | Op::BytesConcat
            | Op::StrEq
            | Op::StrCmp
            | Op::BytesEq
            | Op::StrToBytes
            | Op::BytesToStr
            | Op::I64ToStr
            | Op::F64ToStr
            | Op::StrToI64
            | Op::StrToF64
            | Op::PrintStr
            | Op::StrSlice
            | Op::BytesSlice
            | Op::BytesGet
            | Op::StrContains
            | Op::JsonParse
            | Op::JsonStringify
            | Op::JsonType
            | Op::JsonGet
            | Op::JsonAt
            | Op::JsonLen
            | Op::JsonAsI64
            | Op::JsonAsF64
            | Op::JsonAsStr
            | Op::JsonAsBool
            | Op::JsonNull
            | Op::JsonFromI64
            | Op::JsonFromF64
            | Op::JsonFromStr
            | Op::JsonFromBool
            | Op::JsonPush
            | Op::JsonSet
            | Op::TimeNowMs
            | Op::RandomSeed
            | Op::RandomNextI64
            | Op::RandomRange
            | Op::RandomF64
            | Op::FileReadStr
            | Op::FileWriteStr
            | Op::FileAppendStr
            | Op::FileExists
            | Op::StrStartsWith
            | Op::StrEndsWith
            | Op::StrIndexOf
            | Op::JsonValid
            | Op::FfiCallI64
            | Op::FfiCallStr
            | Op::SqliteOpen
            | Op::SqliteExec
            | Op::SqliteQuery
            | Op::SqliteClose
    )
}

/// Which operand slots a runtime opcode reads: (src_a, src_b, imm-as
/// -operand). The backends validity-check exactly these before the
/// runtime call, matching the interpreter's "not computed" errors.
fn rt_operand_fields(op: Op) -> (bool, bool, bool) {
    match op {
        // No slot operands (constant pool or host state only).
        Op::ConstStr
        | Op::ConstBytes
        | Op::JsonNull
        | Op::TimeNowMs
        | Op::RandomNextI64
        | Op::RandomF64 => (false, false, false),
        // Two slot operands.
        Op::StrConcat
        | Op::BytesConcat
        | Op::StrEq
        | Op::StrCmp
        | Op::BytesEq
        | Op::BytesGet
        | Op::StrContains
        | Op::JsonGet
        | Op::JsonAt
        | Op::JsonPush
        | Op::FileWriteStr
        | Op::FileAppendStr
        | Op::StrStartsWith
        | Op::StrEndsWith
        | Op::StrIndexOf
        | Op::SqliteExec
        | Op::SqliteQuery => (true, true, false),
        // Three slot operands (imm holds the third frame index).
        Op::StrSlice | Op::BytesSlice | Op::JsonSet => (true, true, true),
        // Everything else the runtime handles reads src_a only.
        _ => (true, false, false),
    }
}

/// Opcode byte sent to the runtime. `print_f` is not a runtime
/// opcode in the language; it uses the internal code 0xf0 so the
/// runtime formats it with exact shortest-round-trip f64 formatting
/// (matching the interpreter) instead of the old inline printer.
fn rt_op_code(op: Op) -> u64 {
    if op == Op::PrintF {
        0xf0
    } else {
        op.code() as u64
    }
}

// Embedded native runtime images, built from runtime/pmd_rt.rs by
// runtime/build_runtime.py. Format: magic "PMDRT001", then u32
// entry offset, image length, relocation count, reserved; then
// (slot, addend) u32 pairs; then the position-independent image.
const RT_X86_64: &[u8] = include_bytes!("rt_x86_64.bin");
const RT_AARCH64: &[u8] = include_bytes!("rt_aarch64.bin");

/// Emit the embedded runtime image into the code segment, place
/// `entry_label` at its `pmd_rt` entry point, and apply its
/// RELATIVE relocations for the load address chosen here.
fn emit_rt_image(code: &mut Code, target: AotTarget, entry_label: u32) {
    let blob = match target {
        AotTarget::X86_64 | AotTarget::WindowsX86_64 => RT_X86_64,
        AotTarget::AArch64 | AotTarget::MacosArm64 => RT_AARCH64,
    };
    assert_eq!(&blob[0..8], b"PMDRT001", "corrupt embedded runtime blob");
    let u32_at = |off: usize| u32::from_le_bytes(blob[off..off + 4].try_into().unwrap()) as usize;
    let entry = u32_at(8);
    let image_len = u32_at(12);
    let n_relocs = u32_at(16);
    let image = &blob[24 + n_relocs * 8..24 + n_relocs * 8 + image_len];
    // Page-align the image: AArch64 code inside it addresses its
    // rodata with ADRP+ADD page-relative pairs, which only resolve
    // correctly if the image keeps its linked page offsets.
    while !(code.code_offset + code.bytes.len()).is_multiple_of(4096) {
        code.bytes.push(0);
    }
    let blob_start = code.bytes.len();
    let base_vaddr = code.base_vaddr + (code.code_offset + blob_start) as u64;
    code.emit(&image[..entry]);
    code.place(entry_label);
    code.emit(&image[entry..]);
    for i in 0..n_relocs {
        let slot = u32_at(24 + i * 8);
        let addend = u32_at(24 + i * 8 + 4) as u64;
        let value = base_vaddr + addend;
        code.bytes[blob_start + slot..blob_start + slot + 8].copy_from_slice(&value.to_le_bytes());
    }
}

const HEAP_SIZE: u64 = 1 << 30; // 1 GiB bump-allocator arena (virtual)
const MAX_STEPS: u64 = 100_000_000;
const MAX_LOOP_ITERATIONS: i64 = 10_000_000;
const BASE_VADDR: u64 = 0x40_0000;
const ELF_HEADER_LEN: usize = 64;
const PHDR_LEN: usize = 56;
const CODE_FILE_OFFSET: usize = ELF_HEADER_LEN + 2 * PHDR_LEN; // 176
/// Code offset for dynamic (FFI) ELFs: PT_INTERP + PT_DYNAMIC +
/// two PT_LOAD program headers.
const DYN_CODE_OFFSET: usize = ELF_HEADER_LEN + 4 * PHDR_LEN; // 288
/// Data-page layout after the runtime context (ctx is 14 u64 cells):
/// globals at +128 (128 globals x 16 bytes), then the FFI GOT slots
/// the dynamic linker fills with dlopen/dlsym/dlerror addresses.
const GLOBALS_OFF: i32 = 128;
const GOT_DLOPEN_OFF: i32 = GLOBALS_OFF + 128 * 16;
const GOT_DLSYM_OFF: i32 = GOT_DLOPEN_OFF + 8;
const GOT_DLERROR_OFF: i32 = GOT_DLSYM_OFF + 8;

/// One code segment: a function body or main.
struct Segment {
    start: usize,
    end: usize,
    /// Function index, or None for main.
    func: Option<usize>,
    /// Maximum loop nesting depth in this segment.
    max_loop_depth: usize,
    /// Bytes of stack scratch for argument lists (1.0.5): Arg /
    /// ArgPush values cannot escape the segment (verifier bans Args
    /// as params/returns/captures), so each gets a 128-byte stack
    /// area instead of a heap allocation per call.
    arg_bytes: usize,
}

impl Segment {
    fn len(&self) -> usize {
        self.end - self.start
    }
    /// Stack offset of the 16-byte slot for frame `pc`.
    fn slot_off(&self, pc: usize) -> i32 {
        (16 + (pc - self.start) * 16) as i32
    }
    /// Stack offset of the validity byte for frame `pc`.
    fn valid_off(&self, pc: usize) -> i32 {
        (16 + self.len() * 16 + (pc - self.start)) as i32
    }
    /// Stack offset of loop state (remaining, index) at nesting `depth`.
    fn loop_off(&self, depth: usize) -> i32 {
        let base = align_up(16 + self.len() * 16 + self.len(), 16);
        (base + depth * 16) as i32
    }
    fn frame_size(&self) -> i32 {
        let base = align_up(16 + self.len() * 16 + self.len(), 16);
        align_up(base + self.max_loop_depth * 16 + self.arg_bytes, 16) as i32
    }
    /// Stack offset where argument-list scratch begins.
    fn arg_base(&self) -> i32 {
        let base = align_up(16 + self.len() * 16 + self.len(), 16);
        align_up(base + self.max_loop_depth * 16, 16) as i32
    }
}

fn align_up(v: usize, a: usize) -> usize {
    v.div_ceil(a) * a
}

/// Static analysis shared by both backends.
struct Plan {
    lanes: Vec<Lane>,
    segments: Vec<Segment>,
    /// For a loop_start frame: (nesting depth, matching loop_end pc).
    loop_start: HashMap<usize, (usize, usize)>,
    /// For a loop_end frame: (nesting depth, matching loop_start pc).
    loop_end: HashMap<usize, (usize, usize)>,
    /// For a loop_index frame: nesting depth of the innermost loop.
    loop_index_depth: HashMap<usize, usize>,
    /// Whether any frame needs the embedded native runtime.
    needs_rt: bool,
    /// Whether any frame is an FFI call (dynamic ELF required).
    needs_ffi: bool,
    /// Forward jumps `(from, target)` per segment index, for
    /// validity-check elision (see `proven_computed`).
    jumps: Vec<Vec<(usize, usize)>>,
    /// Loop ranges `(loop_start, loop_end)` per segment index.
    loops: Vec<Vec<(usize, usize)>>,
    /// Per segment: some operand use is not `proven_computed`, so
    /// validity bytes must be zeroed in the prologue and set per
    /// frame. Segments without it skip both entirely (1.0.5).
    seg_needs_validity: Vec<bool>,
    /// For Arg/ArgPush frames: stack offset of the 128-byte
    /// argument-list scratch area (1.0.5).
    arg_off: HashMap<usize, i32>,
    /// Fused elementwise chains (1.0.6, expanded 1.0.19), keyed
    /// by the first frame; the remaining chain frames are skipped
    /// by the x86_64 backend (AArch64 emits them normally).
    fused: HashMap<usize, FusedChain>,
    /// Schedule hint (1.0.17): `width <= 2` disables the AVX2
    /// dispatch path in x86_64 emission (SSE2 pair loop instead),
    /// for CPUs/environments where the wider path is unwanted.
    /// The runtime CPUID dispatch still applies when allowed.
    avx2_allowed: bool,
    /// ArraySet frames whose source array is provably unique and
    /// dead after the set, so the set mutates in place (1.0.6).
    array_inplace: std::collections::HashSet<usize>,
    /// ArrayNew/ArraySet frames whose result cannot escape the
    /// segment: stack offset of a 128-byte (16-element) scratch
    /// area used instead of a heap allocation when len <= 16.
    array_off: HashMap<usize, i32>,
    /// const_i64 frames that need no materialization on x86_64
    /// (1.0.14): the value fits an imm32 and every use is the
    /// `b` operand of an add/sub/mul/cmp that folds it into an
    /// immediate (or it has no uses at all). The frame still
    /// counts against the step limit and still sets its validity
    /// byte, so a jump skipping it errors exactly as before.
    /// Empty on AArch64, which has no imm folding yet.
    dead_const_i64: std::collections::HashSet<usize>,
    /// The 100M step limit provably cannot trigger
    /// (`crate::step_limit_unreachable`), so x86_64 emission skips
    /// the per-frame step countdown. Linux x86_64 only for now;
    /// Windows/AArch64 keep the checks.
    step_elide: bool,
    /// Scalar compare frames fused with the immediately following
    /// jump_if_false on x86_64: the compare's only use is that
    /// jump, the jump result is unused, and nothing jumps onto
    /// the jump frame. Emission branches directly on the compare
    /// flags; neither result slot is stored (nothing can read
    /// them). Linux x86_64 only, like `step_elide`.
    cmp_jump: std::collections::HashSet<usize>,
    /// Arg frames whose only use is a Call whose first parameter
    /// is scalar: the argument-list length word and the slot
    /// length word are never read, so emission skips both stores
    /// (and the operand length load).
    arg_scalar: std::collections::HashSet<usize>,
    /// Frames whose result no other frame reads; scalar emission
    /// for loop/jump/compare frames skips the dead slot store
    /// (and validity byte, which only readers check).
    dead_result: std::collections::HashSet<usize>,
    /// Loop-start frames whose body contains a loop_index for
    /// that loop; other loops skip index maintenance when the
    /// loop_end result is also dead.
    loops_with_index: std::collections::HashSet<usize>,
    /// Per segment: contains a Param / Capture frame, so the
    /// prologue must store the argument/capture list pointer.
    seg_has_param: Vec<bool>,
    seg_has_capture: Vec<bool>,
    /// Per function: some ClosureNew targets it, so a scalar
    /// return must zero rdx for the closure caller's pair store.
    closure_targeted: Vec<bool>,
    /// Linear-scan register allocation (1.0.20, x86_64 only):
    /// scalar frame -> caller-saved register (r8..r11) holding its
    /// word0 from definition until `reg_until[frame]`. The frame
    /// slot remains the spill home (always stored), so any use
    /// after the interval, a call, or a control-flow merge simply
    /// reloads the slot. Empty on AArch64 / PMD_REGALLOC=off.
    reg_alloc: HashMap<usize, u8>,
    reg_until: HashMap<usize, usize>,
    /// Bytes of native stack the entry point reserves for segment
    /// frames (1.0.26): main frame + `max_call_depth` copies of
    /// the largest function frame + host-call headroom. Segment
    /// frames live on the native stack, so a function with many
    /// locals recursing to the declared depth overflowed the
    /// default 8 MiB process stack and segfaulted where the
    /// interpreter (large-stack thread) succeeded. The native
    /// entry now switches to (Linux/macOS) or reserves (Windows
    /// PE header) a stack sized from the program's own declared
    /// limits, so the depth limit — not the host stack — is what
    /// bounds recursion, with a deterministic allocation error
    /// if the reservation itself fails.
    frame_stack_size: u64,
    /// Allocated frames whose every use is inside the interval:
    /// the slot store itself is elided (validity byte still set).
    reg_no_store: std::collections::HashSet<usize>,
    reg_stats: RegAllocStats,
}

/// Outcome of the linear-scan allocator, for tests/diagnostics.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct RegAllocStats {
    pub allocated: usize,
    pub spilled: usize,
    pub loads_saved: usize,
}

/// A fused elementwise chain (1.0.6, expanded 1.0.19): up to
/// three chained f64 binops (`t = binop t _` or `t = binop _ t`),
/// optionally followed by `mask = cmp t _` (or `cmp _ t`) and
/// `kept = select_zero mask t`, ending either in
/// `sum = reduce_sum kept/t` or as a stored vector result. With
/// `n_ops == 0` the chain is a bare filter-reduce
/// (`cmp`/`select_zero`/`reduce_sum` on an external vector).
/// Every intermediate is used only inside the chain. Emitted as
/// one loop with no intermediate vector allocations.
#[derive(Clone, Copy)]
struct FusedChain {
    ops: [Op; 3],
    n_ops: u8,
    /// Per binop after the first: the external operand is on the
    /// left (`t = binop _ t`) instead of the right.
    ext_left: [bool; 3],
    /// 0 = no filter, 1 = gt, 2 = lt, 3 = eq.
    cmp: u8,
    /// The external compare operand is on the left.
    cmp_left: bool,
    /// True: chain ends in `reduce_sum`; false: stored vector.
    reduce: bool,
    /// Total frames the chain covers.
    frames: u8,
}

/// Which frame-index fields an opcode reads as operands:
/// (a, b, imm). Conservative mirror of the verifier's operand
/// rules; used for use-count / escape analysis.
fn operand_fields_flags(op: Op, flags: u8) -> (bool, bool, bool) {
    // own_mutate (1.0.18) reads token + value operands.
    if op == Op::LoadArena && flags == crate::ownership::OWN_MUTATE {
        return (true, true, false);
    }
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

/// Whether frame `operand` is guaranteed computed before `pc`
/// executes, so the runtime validity-byte check can be elided
/// (1.0.5). The verifier proves SSA order (operand earlier in the
/// same segment); the only way the slot can still be empty at `pc`
/// is a forward jump that skips the definition and lands at or
/// before `pc`, or a loop containing the definition that may run
/// zero times while `pc` sits after it. Everything else — straight
/// line, definition before the loop `pc` is in, definition earlier
/// in the same loop body — has executed the definition on every
/// path to `pc`. Conservative: any doubt keeps the check.
fn proven_computed(plan: &Plan, seg: usize, pc: usize, operand: i32) -> bool {
    let segment = &plan.segments[seg];
    if operand < segment.start as i32 {
        return false;
    }
    let d = operand as usize;
    if d >= pc {
        return false;
    }
    for &(from, target) in &plan.jumps[seg] {
        if from < d && d < target && target <= pc {
            return false;
        }
    }
    for &(start, end) in &plan.loops[seg] {
        if start < d && d <= end && pc > end {
            return false;
        }
    }
    true
}

/// Whether x86_64 emission of this frame leaves r8..r11 intact
/// (scalar ops using only rax/rcx/rdx/xmm0..2, no calls). Anything
/// else clobbers the allocator pool and ends live intervals.
fn regalloc_safe_frame(op: Op, lane: Lane) -> bool {
    match op {
        Op::ConstF64 | Op::ConstI64 | Op::ConstBool | Op::LoopIndex | Op::ArrayLen => true,
        Op::AddI
        | Op::SubI
        | Op::MulI
        | Op::DivI
        | Op::CmpGtI
        | Op::CmpLtI
        | Op::CmpEqI
        | Op::NotBool
        | Op::AndBool
        | Op::OrBool
        | Op::I64ToF64
        | Op::F64ToI64
        | Op::ArrayI64Get
        | Op::ArrayF64Get => true,
        Op::AddF | Op::SubF | Op::MulF | Op::DivF | Op::NegF | Op::AssertFinite => {
            lane == Lane::F64
        }
        Op::CmpGtF | Op::CmpLtF | Op::CmpEqF => lane == Lane::Bool,
        Op::SelectZero => lane == Lane::F64,
        _ => false,
    }
}

/// Linear-scan register allocation (1.0.20) for scalar values on
/// x86_64. Live intervals come from SSA def/use positions; an
/// interval is truncated at the first frame that may clobber
/// r8..r11 (calls, host/vector ops, jumps, loop boundaries,
/// merges, fused chains), because the frame slot is always stored
/// and remains the spill home — uses past the truncation reload
/// the slot exactly as before. Classic linear scan over the
/// truncated intervals with a 4-register pool; on pressure the
/// interval ending latest spills to its slot.
#[allow(clippy::too_many_arguments)]
fn linear_scan_regalloc(
    prog: &Program,
    lanes: &[Lane],
    segments: &[Segment],
    jumps: &[Vec<(usize, usize)>],
    loops: &[Vec<(usize, usize)>],
    fused: &HashMap<usize, FusedChain>,
    cmp_jump: &std::collections::HashSet<usize>,
    dead_const_i64: &std::collections::HashSet<usize>,
) -> (
    HashMap<usize, u8>,
    HashMap<usize, usize>,
    std::collections::HashSet<usize>,
    RegAllocStats,
) {
    let mut alloc: HashMap<usize, u8> = HashMap::new();
    let mut until: HashMap<usize, usize> = HashMap::new();
    let mut stats = RegAllocStats::default();
    if std::env::var("PMD_REGALLOC").is_ok_and(|v| v == "off") {
        return (alloc, until, std::collections::HashSet::new(), stats);
    }
    // Uses per frame (operand fields only).
    let mut uses: Vec<Vec<usize>> = vec![Vec::new(); prog.frames.len()];
    for (pc, f) in prog.frames.iter().enumerate() {
        let (ua, ub, ui) = operand_fields_flags(f.op, f.flags);
        for (used, operand) in [(ua, f.a), (ub, f.b), (ui, f.imm)] {
            if used && operand >= 0 && (operand as usize) < pc {
                uses[operand as usize].push(pc);
            }
        }
    }
    // Frames that end intervals: unsafe emission, merge targets,
    // loop boundaries, fused/cmp-jump frames.
    let mut barrier = vec![false; prog.frames.len()];
    for (pc, f) in prog.frames.iter().enumerate() {
        if !regalloc_safe_frame(f.op, lanes[pc])
            || fused.contains_key(&pc)
            || cmp_jump.contains(&pc)
        {
            barrier[pc] = true;
        }
    }
    for (seg, segment) in segments.iter().enumerate() {
        // An empty segment (e.g. a function-only program whose main
        // segment starts at frames.len()) has no frames and needs
        // no barrier; barrier is indexed by frame, so only mark
        // the first frame of a non-empty segment.
        if segment.start < segment.end {
            barrier[segment.start] = true;
        }
        for &(_, target) in &jumps[seg] {
            if target < barrier.len() {
                barrier[target] = true;
            }
        }
        for &(start, end) in &loops[seg] {
            barrier[start] = true;
            if start + 1 < barrier.len() {
                barrier[start + 1] = true;
            }
            barrier[end] = true;
        }
    }
    // Barrier prefix sums: O(1) "any barrier in (pc, u]" queries.
    let mut barrier_prefix = vec![0usize; barrier.len() + 1];
    for i in 0..barrier.len() {
        barrier_prefix[i + 1] = barrier_prefix[i] + barrier[i] as usize;
    }
    // Candidate intervals per segment, scanned in def order.
    for segment in segments {
        let mut intervals: Vec<(usize, usize, usize)> = Vec::new(); // (def, end, loads_saved)
        for pc in segment.start..segment.end {
            let f = prog.frames[pc];
            if !matches!(lanes[pc], Lane::I64 | Lane::Bool | Lane::F64)
                || !regalloc_safe_frame(f.op, lanes[pc])
                || dead_const_i64.contains(&pc)
                || uses[pc].is_empty()
            {
                continue;
            }
            // Truncate at the first barrier after the definition.
            let mut end = pc;
            let mut saved = 0usize;
            for &u in &uses[pc] {
                if u >= segment.end || barrier_prefix[u + 1] > barrier_prefix[pc + 1] {
                    break;
                }
                end = u;
                saved += 1;
            }
            // Worth a register only beyond what the rax cache
            // already covers (single immediate next use).
            if saved >= 2 || (saved == 1 && end > pc + 1) {
                intervals.push((pc, end, saved));
            }
        }
        intervals.sort_unstable();
        let pool: [u8; 4] = [8, 9, 10, 11];
        let mut active: Vec<(usize, usize, u8, usize)> = Vec::new(); // (end, def, reg, saved)
        for (def, end, saved) in intervals {
            active.retain(|&(e, _, _, _)| e >= def);
            let used_regs: Vec<u8> = active.iter().map(|&(_, _, r, _)| r).collect();
            if let Some(&reg) = pool.iter().find(|r| !used_regs.contains(r)) {
                alloc.insert(def, reg);
                until.insert(def, end);
                active.push((end, def, reg, saved));
                stats.allocated += 1;
                stats.loads_saved += saved;
            } else if let Some(&(latest_end, latest_def, reg, latest_saved)) =
                active.iter().max_by_key(|&&(e, _, _, _)| e)
            {
                if end < latest_end {
                    // Spill the latest-ending active interval.
                    alloc.remove(&latest_def);
                    until.remove(&latest_def);
                    stats.allocated -= 1;
                    stats.loads_saved -= latest_saved;
                    stats.spilled += 1;
                    active.retain(|&(_, d, _, _)| d != latest_def);
                    alloc.insert(def, reg);
                    until.insert(def, end);
                    active.push((end, def, reg, saved));
                    stats.allocated += 1;
                    stats.loads_saved += saved;
                } else {
                    stats.spilled += 1;
                }
            }
        }
    }
    // Slot-store elision: every use inside the interval.
    let no_store = alloc
        .keys()
        .filter(|&&pc| uses[pc].iter().all(|&u| u <= until[&pc]))
        .copied()
        .collect();
    (alloc, until, no_store, stats)
}

pub fn regalloc_stats(prog: &Program) -> Result<RegAllocStats, String> {
    Ok(build_plan(prog, AotTarget::X86_64)?.reg_stats)
}

fn build_plan(prog: &Program, target: AotTarget) -> Result<Plan, String> {
    // Verification (including capability checks for print/file/time/
    // random/ffi) is the only gate: Phase 7 AOT covers every opcode and
    // every lane on both targets.
    let lanes = verify(prog)?;
    let needs_rt = prog
        .frames
        .iter()
        .any(|f| aot_rt_op(f.op) || f.op == Op::PrintF);
    let needs_ffi = prog.frames.iter().any(|f| {
        matches!(
            f.op,
            Op::FfiCallI64
                | Op::FfiCallStr
                | Op::SqliteOpen
                | Op::SqliteExec
                | Op::SqliteQuery
                | Op::SqliteClose
        )
    });

    let mut segments: Vec<Segment> = Vec::new();
    for (fi, f) in prog.functions.iter().enumerate() {
        segments.push(Segment {
            start: f.entry as usize,
            end: f.entry as usize + f.len as usize,
            func: Some(fi),
            max_loop_depth: 0,
            arg_bytes: 0,
        });
    }
    segments.push(Segment {
        start: prog.main_entry,
        end: prog.frames.len(),
        func: None,
        max_loop_depth: 0,
        arg_bytes: 0,
    });

    // Loop matching / nesting (the verifier already proved nesting).
    let mut loop_start = HashMap::new();
    let mut loop_end = HashMap::new();
    let mut loop_index_depth = HashMap::new();
    for seg in segments.iter_mut() {
        let mut stack: Vec<usize> = Vec::new();
        for (pc, frame) in prog.frames.iter().enumerate().take(seg.end).skip(seg.start) {
            match frame.op {
                Op::LoopStart => {
                    let depth = stack.len();
                    seg.max_loop_depth = seg.max_loop_depth.max(depth + 1);
                    loop_start.insert(pc, (depth, frame.imm as usize));
                    stack.push(pc);
                }
                Op::LoopEnd => {
                    let start = stack.pop().expect("verifier checked loop nesting");
                    let depth = stack.len();
                    loop_end.insert(pc, (depth, start));
                }
                Op::LoopIndex => {
                    loop_index_depth.insert(pc, stack.len() - 1);
                }
                _ => {}
            }
        }
    }

    // Use lists per frame (operand references within the segment),
    // for fusion / in-place / escape analysis (1.0.6).
    let mut uses: Vec<Vec<usize>> = vec![Vec::new(); prog.frames.len()];
    for seg in &segments {
        for (pc, f) in prog.frames.iter().enumerate().take(seg.end).skip(seg.start) {
            let f = *f;
            let (ua, ub, ui) = operand_fields_flags(f.op, f.flags);
            for (used, operand) in [(ua, f.a), (ub, f.b), (ui, f.imm)] {
                if used && operand >= seg.start as i32 && (operand as usize) < pc {
                    uses[operand as usize].push(pc);
                }
            }
        }
    }
    let jump_targets: std::collections::HashSet<usize> = prog
        .frames
        .iter()
        .filter(|f| f.op == Op::JumpIfFalse)
        .map(|f| f.imm as usize)
        .collect();

    // Dead const_i64 materialization (1.0.14, x86_64 only): see
    // Plan::dead_const_i64. A use qualifies only as the folded
    // `b` operand; any other reference (including the same frame
    // also appearing as `a`) keeps the constant materialized.
    let mut dead_const_i64 = std::collections::HashSet::new();
    if matches!(target, AotTarget::X86_64 | AotTarget::WindowsX86_64) {
        for (pc, f) in prog.frames.iter().enumerate() {
            if f.op != Op::ConstI64 {
                continue;
            }
            let value = prog.consts[f.imm as usize] as i64;
            if i32::try_from(value).is_err() {
                continue;
            }
            let folded_only = uses[pc].iter().all(|&u| {
                let use_frame = prog.frames[u];
                matches!(
                    use_frame.op,
                    Op::AddI | Op::SubI | Op::MulI | Op::CmpGtI | Op::CmpLtI | Op::CmpEqI
                ) && use_frame.b == pc as i32
                    && use_frame.a != pc as i32
            });
            if folded_only {
                dead_const_i64.insert(pc);
            }
        }
    }

    // Step-limit elision + compare/jump fusion (Linux x86_64):
    // see the Plan field docs. Both are pure emission changes;
    // step counting for a fused jump frame is still emitted at
    // the point the unfused code would count it.
    let step_elide = target == AotTarget::X86_64 && crate::step_limit_unreachable(prog);
    let mut cmp_jump = std::collections::HashSet::new();
    if target == AotTarget::X86_64 {
        for seg in &segments {
            for pc in seg.start..seg.end.saturating_sub(1) {
                let f = prog.frames[pc];
                let g = prog.frames[pc + 1];
                let scalar_cmp = matches!(f.op, Op::CmpGtI | Op::CmpLtI | Op::CmpEqI)
                    || (matches!(f.op, Op::CmpGtF | Op::CmpLtF | Op::CmpEqF)
                        && lanes[pc] == Lane::Bool);
                if scalar_cmp
                    && g.op == Op::JumpIfFalse
                    && g.a == pc as i32
                    && uses[pc] == [pc + 1]
                    && uses[pc + 1].is_empty()
                    && !jump_targets.contains(&(pc + 1))
                {
                    cmp_jump.insert(pc);
                }
            }
        }
    }

    // Arg frames feeding a scalar first parameter directly, dead
    // results, loops with an observed index, and the per-segment
    // prologue/return predicates (see the Plan field docs).
    let mut arg_scalar = std::collections::HashSet::new();
    for (pc, f) in prog.frames.iter().enumerate() {
        if f.op != Op::Arg || uses[pc].len() != 1 {
            continue;
        }
        let use_frame = prog.frames[uses[pc][0]];
        if use_frame.op == Op::Call
            && use_frame.a == pc as i32
            && prog.functions[use_frame.imm as usize]
                .params
                .first()
                .is_some_and(|lane| matches!(lane, Lane::I64 | Lane::F64 | Lane::Bool))
        {
            arg_scalar.insert(pc);
        }
    }
    let dead_result: std::collections::HashSet<usize> = (0..prog.frames.len())
        .filter(|&pc| uses[pc].is_empty())
        .collect();
    let mut loops_with_index = std::collections::HashSet::new();
    for seg in &segments {
        let mut stack: Vec<usize> = Vec::new();
        for (pc, frame) in prog.frames.iter().enumerate().take(seg.end).skip(seg.start) {
            match frame.op {
                Op::LoopStart => stack.push(pc),
                Op::LoopEnd => {
                    stack.pop();
                }
                Op::LoopIndex => {
                    if let Some(&start_pc) = stack.last() {
                        loops_with_index.insert(start_pc);
                    }
                }
                _ => {}
            }
        }
    }
    let seg_has_param: Vec<bool> = segments
        .iter()
        .map(|seg| {
            prog.frames[seg.start..seg.end]
                .iter()
                .any(|f| f.op == Op::Param)
        })
        .collect();
    let seg_has_capture: Vec<bool> = segments
        .iter()
        .map(|seg| {
            prog.frames[seg.start..seg.end]
                .iter()
                .any(|f| f.op == Op::Capture)
        })
        .collect();
    let mut closure_targeted = vec![false; prog.functions.len()];
    for f in &prog.frames {
        if f.op == Op::ClosureNew {
            closure_targeted[f.imm as usize] = true;
        }
    }

    // Fused elementwise chains (1.0.6, expanded 1.0.19): up to
    // three chained binops, optional cmp/select_zero filter,
    // ending in reduce_sum or a stored vector; plus the bare
    // cmp/select_zero/reduce_sum filter-reduce. Schedule hint
    // `fusion off` (1.0.17) skips chain fusion; frames then
    // execute one by one with identical results.
    let mut fused: HashMap<usize, FusedChain> = HashMap::new();
    if prog.schedule.fusion.enabled() {
        let binop = |op: Op| matches!(op, Op::AddF | Op::SubF | Op::MulF | Op::DivF);
        let cmp_code = |op: Op| match op {
            Op::CmpGtF => 1u8,
            Op::CmpLtF => 2,
            Op::CmpEqF => 3,
            _ => 0,
        };
        for seg in &segments {
            // External operand: defined earlier in this segment,
            // vec<f64> or scalar f64 lane.
            let ext_lane = |i: i32, before: usize| -> Option<Lane> {
                if i >= seg.start as i32 && (i as usize) < before {
                    match lanes[i as usize] {
                        Lane::VecF64 => Some(Lane::VecF64),
                        Lane::F64 => Some(Lane::F64),
                        _ => None,
                    }
                } else {
                    None
                }
            };
            let mut pc = seg.start;
            while pc < seg.end {
                let mut matched: Option<FusedChain> = None;
                // Candidate binop counts, longest first; 0 is the
                // bare filter-reduce starting with a compare.
                'candidates: for n in (0..=3usize).rev() {
                    if pc + n > seg.end {
                        continue;
                    }
                    let mut ops = [Op::AddF; 3];
                    let mut ext_left = [false; 3];
                    let mut ok = true;
                    for k in 0..n {
                        let f = prog.frames[pc + k];
                        if !binop(f.op) || lanes[pc + k] != Lane::VecF64 {
                            ok = false;
                            break;
                        }
                        ops[k] = f.op;
                        if k == 0 {
                            let la = ext_lane(f.a, pc);
                            let lb = ext_lane(f.b, pc);
                            ok = la.is_some()
                                && lb.is_some()
                                && (la == Some(Lane::VecF64) || lb == Some(Lane::VecF64));
                        } else {
                            let prev = (pc + k - 1) as i32;
                            let (ext, left) = if f.a == prev {
                                (f.b, false)
                            } else if f.b == prev {
                                (f.a, true)
                            } else {
                                ok = false;
                                break;
                            };
                            ext_left[k] = left;
                            ok = ext_lane(ext, pc).is_some();
                            if uses[pc + k - 1] != [pc + k] {
                                ok = false;
                            }
                        }
                        if !ok {
                            break;
                        }
                    }
                    if !ok {
                        continue;
                    }
                    // The chain value frame: last binop, or (n == 0)
                    // the external vector the compare reads.
                    let t = pc + n.saturating_sub(1);
                    // Endings in priority order: filter-reduce,
                    // reduce, filter-vector, vector.
                    for ending in 0..4u8 {
                        let (cmp, cmp_left, reduce, frames) = match ending {
                            0 | 2 => {
                                // cmp + select_zero (+ reduce_sum)
                                let c = pc + n;
                                let s = c + 1;
                                let r = s + 1;
                                let total = if ending == 0 { n + 3 } else { n + 2 };
                                if pc + total > seg.end || (n == 0 && ending == 2) {
                                    continue;
                                }
                                let cf = prog.frames[c];
                                let sf = prog.frames[s];
                                let code = cmp_code(cf.op);
                                if code == 0
                                    || lanes[c] != Lane::VecBool
                                    || sf.op != Op::SelectZero
                                    || lanes[s] != Lane::VecF64
                                    || sf.a != c as i32
                                    || uses[c] != [s]
                                {
                                    continue;
                                }
                                let (cmp_left, value) = if n > 0 {
                                    if cf.a == t as i32 {
                                        (false, t as i32)
                                    } else if cf.b == t as i32 {
                                        (true, t as i32)
                                    } else {
                                        continue;
                                    }
                                } else if ext_lane(cf.a, pc) == Some(Lane::VecF64) {
                                    (false, cf.a)
                                } else if ext_lane(cf.b, pc) == Some(Lane::VecF64) {
                                    (true, cf.b)
                                } else {
                                    continue;
                                };
                                let ext = if cmp_left { cf.a } else { cf.b };
                                if ext_lane(ext, pc).is_none() || sf.b != value {
                                    continue;
                                }
                                if n > 0 && uses[t] != [c, s] {
                                    continue;
                                }
                                if ending == 0 {
                                    let rf = prog.frames[r];
                                    if rf.op != Op::ReduceSum || rf.a != s as i32 || uses[s] != [r]
                                    {
                                        continue;
                                    }
                                }
                                (code, cmp_left, ending == 0, total)
                            }
                            1 => {
                                if n == 0 || pc + n + 1 > seg.end {
                                    continue;
                                }
                                let rf = prog.frames[pc + n];
                                if rf.op != Op::ReduceSum || rf.a != t as i32 || uses[t] != [pc + n]
                                {
                                    continue;
                                }
                                (0, false, true, n + 1)
                            }
                            _ => {
                                if n < 2 {
                                    continue;
                                }
                                (0, false, false, n)
                            }
                        };
                        if (pc + 1..pc + frames).any(|x| jump_targets.contains(&x)) {
                            continue;
                        }
                        matched = Some(FusedChain {
                            ops,
                            n_ops: n as u8,
                            ext_left,
                            cmp,
                            cmp_left,
                            reduce,
                            frames: frames as u8,
                        });
                        break 'candidates;
                    }
                }
                match matched {
                    Some(chain) => {
                        pc += chain.frames as usize;
                        fused.insert(pc - chain.frames as usize, chain);
                    }
                    None => pc += 1,
                }
            }
        }
    } // fusion enabled

    // Array in-place set + small-array stack scratch (1.0.6). An
    // array value is non-escaping when every use is a len/get/set
    // inside the segment; it is unique for in-place set when it
    // was freshly created here, never aliased (only len/get/set
    // uses), this set is its last use, and no loop boundary sits
    // between definition and set (so a later iteration cannot
    // observe the mutation through the original value).
    let array_use = |op: Op| {
        matches!(
            op,
            Op::ArrayLen | Op::ArrayI64Get | Op::ArrayF64Get | Op::ArrayI64Set | Op::ArrayF64Set
        )
    };
    let mut array_inplace = std::collections::HashSet::new();
    let mut array_stack: std::collections::HashSet<usize> = std::collections::HashSet::new();
    for seg in &segments {
        for (pc, f) in prog.frames.iter().enumerate().take(seg.end).skip(seg.start) {
            let f = *f;
            if matches!(
                f.op,
                Op::ArrayI64New | Op::ArrayF64New | Op::ArrayI64Set | Op::ArrayF64Set
            ) && uses[pc].iter().all(|&u| array_use(prog.frames[u].op))
            {
                array_stack.insert(pc);
            }
            if matches!(f.op, Op::ArrayI64Set | Op::ArrayF64Set) && f.a >= seg.start as i32 {
                let src = f.a as usize;
                let fresh = matches!(
                    prog.frames[src].op,
                    Op::ArrayI64New | Op::ArrayF64New | Op::ArrayI64Set | Op::ArrayF64Set
                );
                let boundary = prog.frames[src + 1..pc]
                    .iter()
                    .any(|g| matches!(g.op, Op::LoopStart | Op::LoopEnd));
                if fresh
                    && !boundary
                    && uses[src].iter().all(|&u| array_use(prog.frames[u].op))
                    && uses[src].iter().max() == Some(&pc)
                {
                    array_inplace.insert(pc);
                }
            }
        }
    }

    // Argument-list + small-array stack scratch offsets. Each
    // scratch area is 128 bytes (8 argument entries / 16 array
    // elements); values that outgrow it fall back to the heap.
    let mut arg_off = HashMap::new();
    let mut array_off = HashMap::new();
    for seg in segments.iter_mut() {
        let mut next = seg.arg_base();
        for (pc, frame) in prog.frames.iter().enumerate().take(seg.end).skip(seg.start) {
            let frame = *frame;
            if matches!(frame.op, Op::Arg | Op::ArgPush) {
                arg_off.insert(pc, next);
                next += 128;
            }
            if array_stack.contains(&pc) && !array_inplace.contains(&pc) {
                array_off.insert(pc, next);
                next += 128;
            }
        }
        seg.arg_bytes = (next - seg.arg_base()) as usize;
    }

    // Jumps/loops per segment for validity-check elision.
    let mut jumps: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut loops: Vec<Vec<(usize, usize)>> = Vec::new();
    for seg in &segments {
        let mut seg_jumps = Vec::new();
        let mut seg_loops = Vec::new();
        for (pc, frame) in prog.frames.iter().enumerate().take(seg.end).skip(seg.start) {
            match frame.op {
                Op::JumpIfFalse => seg_jumps.push((pc, frame.imm as usize)),
                Op::LoopStart => seg_loops.push((pc, frame.imm as usize)),
                _ => {}
            }
        }
        jumps.push(seg_jumps);
        loops.push(seg_loops);
    }

    let (reg_alloc, reg_until, reg_no_store, reg_stats) =
        if matches!(target, AotTarget::X86_64 | AotTarget::WindowsX86_64) {
            linear_scan_regalloc(
                prog,
                &lanes,
                &segments,
                &jumps,
                &loops,
                &fused,
                &cmp_jump,
                &dead_const_i64,
            )
        } else {
            (
                HashMap::new(),
                HashMap::new(),
                std::collections::HashSet::new(),
                RegAllocStats::default(),
            )
        };
    // Native frame-stack reservation (1.0.26, see Plan field).
    let frame_stack_size = {
        let main_frame = segments.last().map(|seg| seg.frame_size()).unwrap_or(0);
        let max_fn_frame = segments[..segments.len().saturating_sub(1)]
            .iter()
            .map(|seg| seg.frame_size())
            .max()
            .unwrap_or(0);
        if main_frame < 0 || max_fn_frame < 0 {
            return Err(
                "native compilation: a segment is too large for frame-slot addressing; \
                 split the function or reduce locals"
                    .into(),
            );
        }
        // Per-call overhead: return address, saved frame/base
        // registers, alignment gap. Headroom covers the embedded
        // runtime, libc/FFI/SQLite calls, and signal delivery at
        // maximum depth.
        let per_call = max_fn_frame as u64 + 64;
        let total = main_frame as u64 + per_call * prog.max_call_depth as u64 + 16 * 1024 * 1024;
        let total = align_up(total as usize, 65536) as u64;
        if total > 64 * 1024 * 1024 * 1024 {
            return Err(format!(
                "native compilation: declared call depth {} with {}-byte function \
                 frames needs a {total}-byte native frame stack (limit 64 GiB); \
                 reduce locals or `limit call_depth`",
                prog.max_call_depth, max_fn_frame
            ));
        }
        total
    };
    let mut plan = Plan {
        lanes,
        segments,
        loop_start,
        loop_end,
        loop_index_depth,
        needs_rt,
        needs_ffi,
        jumps,
        loops,
        seg_needs_validity: Vec::new(),
        arg_off,
        fused,
        avx2_allowed: prog.schedule.width.map(|w| w > 2).unwrap_or(true),
        array_inplace,
        array_off,
        dead_const_i64,
        step_elide,
        cmp_jump,
        arg_scalar,
        dead_result,
        loops_with_index,
        seg_has_param,
        seg_has_capture,
        closure_targeted,
        reg_alloc,
        reg_until,
        reg_no_store,
        reg_stats,
        frame_stack_size,
    };
    // Conservative: any a/b/imm field that names an earlier frame of
    // the segment and is not proven computed keeps validity bytes
    // for the whole segment (imm is not always an operand, which
    // only ever keeps checks that could have been elided).
    plan.seg_needs_validity = (0..plan.segments.len())
        .map(|seg| {
            let segment = &plan.segments[seg];
            (segment.start..segment.end).any(|pc| {
                let f = prog.frames[pc];
                [f.a, f.b, f.imm].iter().any(|&operand| {
                    operand >= segment.start as i32
                        && (operand as usize) < pc
                        && !proven_computed(&plan, seg, pc, operand)
                })
            })
        })
        .collect();
    Ok(plan)
}

// ---------- code emitter core (labels + fixups) ----------

#[derive(Clone, Copy, PartialEq, Eq)]
enum FixKind {
    /// x86_64 rel32 field; value = target - (field_end).
    X86Rel32,
    /// AArch64 B/BL imm26.
    ArmBranch26,
    /// AArch64 B.cond / CBZ / CBNZ imm19 in bits 23..5.
    ArmCond19,
    /// AArch64 ADRP imm21 (page offset).
    ArmAdrp,
    /// AArch64 ADD immediate imm12 = low 12 bits of target.
    ArmAddLo12,
}

struct Fixup {
    pos: usize,
    label: u32,
    kind: FixKind,
}

struct Code {
    bytes: Vec<u8>,
    /// File offset where code starts (larger for dynamic FFI ELFs,
    /// which carry four program headers instead of two).
    code_offset: usize,
    /// Virtual address of file offset 0 (BASE_VADDR for ELF;
    /// image-base-derived for PE; 0x1_0000_0000 for Mach-O).
    base_vaddr: u64,
    labels: HashMap<u32, usize>,
    /// Labels whose virtual address is not in the code segment
    /// (the writable data page).
    abs_labels: HashMap<u32, u64>,
    fixups: Vec<Fixup>,
    next_label: u32,
}

impl Code {
    fn new() -> Code {
        Code {
            bytes: Vec::new(),
            code_offset: CODE_FILE_OFFSET,
            base_vaddr: BASE_VADDR,
            labels: HashMap::new(),
            abs_labels: HashMap::new(),
            fixups: Vec::new(),
            next_label: 0,
        }
    }
    fn label(&mut self) -> u32 {
        let id = self.next_label;
        self.next_label += 1;
        id
    }
    fn place(&mut self, label: u32) {
        let pos = self.bytes.len();
        self.labels.insert(label, pos);
    }
    fn emit(&mut self, bs: &[u8]) {
        self.bytes.extend_from_slice(bs);
    }
    fn emit_u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    fn fixup(&mut self, label: u32, kind: FixKind) {
        let pos = self.bytes.len();
        self.fixups.push(Fixup { pos, label, kind });
    }
    fn target_vaddr(&self, label: u32) -> u64 {
        if let Some(v) = self.abs_labels.get(&label) {
            *v
        } else {
            let off = *self
                .labels
                .get(&label)
                .unwrap_or_else(|| panic!("AOT internal error: unplaced label {label}"));
            self.base_vaddr + (self.code_offset + off) as u64
        }
    }
    fn resolve(&mut self) {
        let fixups = std::mem::take(&mut self.fixups);
        for fx in fixups {
            let target = self.target_vaddr(fx.label);
            let instr_vaddr = self.base_vaddr + (self.code_offset + fx.pos) as u64;
            match fx.kind {
                FixKind::X86Rel32 => {
                    let disp = target as i64 - (instr_vaddr as i64 + 4);
                    let disp = i32::try_from(disp).expect("AOT rel32 out of range");
                    self.bytes[fx.pos..fx.pos + 4].copy_from_slice(&disp.to_le_bytes());
                }
                FixKind::ArmBranch26 => {
                    let off = (target as i64 - instr_vaddr as i64) / 4;
                    assert!(
                        ((-1 << 25)..(1 << 25)).contains(&off),
                        "AOT branch out of range"
                    );
                    let mut w =
                        u32::from_le_bytes(self.bytes[fx.pos..fx.pos + 4].try_into().unwrap());
                    w = (w & !0x03ff_ffff) | ((off as u32) & 0x03ff_ffff);
                    self.bytes[fx.pos..fx.pos + 4].copy_from_slice(&w.to_le_bytes());
                }
                FixKind::ArmCond19 => {
                    let off = (target as i64 - instr_vaddr as i64) / 4;
                    assert!(
                        ((-1 << 18)..(1 << 18)).contains(&off),
                        "AOT cond branch out of range"
                    );
                    let mut w =
                        u32::from_le_bytes(self.bytes[fx.pos..fx.pos + 4].try_into().unwrap());
                    w = (w & !(0x7_ffff << 5)) | (((off as u32) & 0x7_ffff) << 5);
                    self.bytes[fx.pos..fx.pos + 4].copy_from_slice(&w.to_le_bytes());
                }
                FixKind::ArmAdrp => {
                    let page_diff = (target & !0xfff) as i64 - (instr_vaddr & !0xfff) as i64;
                    let imm21 = page_diff >> 12;
                    assert!(
                        ((-1 << 20)..(1 << 20)).contains(&imm21),
                        "AOT adrp out of range"
                    );
                    let imm = imm21 as u32;
                    let mut w =
                        u32::from_le_bytes(self.bytes[fx.pos..fx.pos + 4].try_into().unwrap());
                    w = (w & !((0x3 << 29) | (0x7_ffff << 5)))
                        | ((imm & 0x3) << 29)
                        | (((imm >> 2) & 0x7_ffff) << 5);
                    self.bytes[fx.pos..fx.pos + 4].copy_from_slice(&w.to_le_bytes());
                }
                FixKind::ArmAddLo12 => {
                    let mut w =
                        u32::from_le_bytes(self.bytes[fx.pos..fx.pos + 4].try_into().unwrap());
                    w = (w & !(0xfff << 10)) | (((target & 0xfff) as u32) << 10);
                    self.bytes[fx.pos..fx.pos + 4].copy_from_slice(&w.to_le_bytes());
                }
            }
        }
    }
}

/// Deduplicated string/blob pool appended after the code, plus deferred
/// error stubs (one per distinct message) emitted after the segments.
struct Pool {
    strings: Vec<(u32, Vec<u8>)>,
    by_bytes: HashMap<Vec<u8>, u32>,
    stubs: Vec<(u32, String)>,
    stub_by_msg: HashMap<String, u32>,
}

impl Pool {
    fn new() -> Pool {
        Pool {
            strings: Vec::new(),
            by_bytes: HashMap::new(),
            stubs: Vec::new(),
            stub_by_msg: HashMap::new(),
        }
    }
    fn blob(&mut self, code: &mut Code, bytes: &[u8]) -> u32 {
        if let Some(id) = self.by_bytes.get(bytes) {
            return *id;
        }
        let id = code.label();
        self.by_bytes.insert(bytes.to_vec(), id);
        self.strings.push((id, bytes.to_vec()));
        id
    }
    fn fail_stub(&mut self, code: &mut Code, msg: String) -> u32 {
        if let Some(id) = self.stub_by_msg.get(&msg) {
            return *id;
        }
        let id = code.label();
        self.stub_by_msg.insert(msg.clone(), id);
        self.stubs.push((id, msg));
        id
    }
    fn append_strings(&mut self, code: &mut Code) {
        for (id, bytes) in std::mem::take(&mut self.strings) {
            // Keep 8-byte alignment for f64 constant blobs.
            while !code.bytes.len().is_multiple_of(8) {
                code.bytes.push(0);
            }
            code.place(id);
            code.emit(&bytes);
        }
    }
}

/// SysV ELF hash, for the DT_HASH table of dynamic (FFI) binaries.
fn elf_hash(name: &[u8]) -> u32 {
    let mut h: u32 = 0;
    for &b in name {
        h = (h << 4).wrapping_add(b as u32);
        let g = h & 0xf000_0000;
        if g != 0 {
            h ^= g >> 24;
        }
        h &= !g;
    }
    h
}

/// Assemble the final ELF64 executable around the emitted code.
/// `data_label` (heap-end cell / runtime context) is bound to the
/// writable page. Static programs get two PT_LOADs; FFI programs
/// (`dynamic`) additionally get PT_INTERP + PT_DYNAMIC, a DT_NEEDED
/// on libc.so.6, and GLOB_DAT relocations that fill the dlopen /
/// dlsym / dlerror GOT slots in the data page at load time.
fn build_elf(target: AotTarget, code: &mut Code, data_label: u32, dynamic: bool) -> Vec<u8> {
    let align = target.page_align();
    let code_offset = code.code_offset;
    let code_end = code_offset + code.bytes.len();

    // Dynamic-linking structures appended after the code (FFI only).
    let mut dyn_area: Vec<u8> = Vec::new();
    let mut interp_off = 0usize;
    let mut dynamic_off = 0usize;
    let mut dyn_end = code_end;
    if dynamic {
        let interp: &[u8] = match target {
            AotTarget::X86_64 | AotTarget::WindowsX86_64 => b"/lib64/ld-linux-x86-64.so.2\0",
            AotTarget::AArch64 | AotTarget::MacosArm64 => b"/lib/ld-linux-aarch64.so.1\0",
        };
        // dynstr: \0 libc.so.6 \0 dlopen \0 dlsym \0 dlerror \0
        let dynstr: &[u8] = b"\0libc.so.6\0dlopen\0dlsym\0dlerror\0";
        let name_off = [0usize, 11, 18, 24]; // dlopen, dlsym, dlerror at 11/18/24
        let place = |area: &mut Vec<u8>, align_to: usize, bytes: &[u8]| -> usize {
            while !(code_end + area.len()).is_multiple_of(align_to) {
                area.push(0);
            }
            let off = code_end + area.len();
            area.extend_from_slice(bytes);
            off
        };
        interp_off = place(&mut dyn_area, 1, interp);
        let dynstr_off = place(&mut dyn_area, 1, dynstr);
        // dynsym: null + dlopen/dlsym/dlerror (GLOBAL FUNC, undefined).
        let mut dynsym = vec![0u8; 24];
        for &no in &name_off[1..] {
            dynsym.extend_from_slice(&(no as u32).to_le_bytes()); // st_name
            dynsym.push(0x12); // st_info: GLOBAL | FUNC
            dynsym.push(0); // st_other
            dynsym.extend_from_slice(&0u16.to_le_bytes()); // st_shndx = UND
            dynsym.extend_from_slice(&0u64.to_le_bytes()); // st_value
            dynsym.extend_from_slice(&0u64.to_le_bytes()); // st_size
        }
        let dynsym_off = place(&mut dyn_area, 8, &dynsym);
        // DT_HASH: nbucket=3, nchain=4, buckets, chains.
        let symbols: [&[u8]; 3] = [b"dlopen", b"dlsym", b"dlerror"];
        let mut bucket = [0u32; 3];
        let mut chain = [0u32; 4];
        for (i, name) in symbols.iter().enumerate() {
            let b = (elf_hash(name) % 3) as usize;
            chain[i + 1] = bucket[b];
            bucket[b] = (i + 1) as u32;
        }
        let mut hash = Vec::new();
        hash.extend_from_slice(&3u32.to_le_bytes());
        hash.extend_from_slice(&4u32.to_le_bytes());
        for v in bucket.iter().chain(chain.iter()) {
            hash.extend_from_slice(&v.to_le_bytes());
        }
        let hash_off = place(&mut dyn_area, 4, &hash);
        dyn_end = code_end + dyn_area.len();
        // Data page placement must be known before relocations and
        // dynamic entries can name GOT addresses; reserve the rela +
        // dynamic space (3 relas, 11 dynamic entries) first.
        let rela_off = align_up(dyn_end, 8);
        dynamic_off = rela_off + 3 * 24;
        dyn_end = dynamic_off + 11 * 16;
        let data_offset = align_up(dyn_end, align);
        let got = |off: i32| BASE_VADDR + (data_offset as i64 + off as i64) as u64;
        let glob_dat: u64 = match target {
            AotTarget::X86_64 | AotTarget::WindowsX86_64 => 6,
            AotTarget::AArch64 | AotTarget::MacosArm64 => 1025,
        };
        let mut rela = Vec::new();
        for (sym, off) in [
            (1u64, GOT_DLOPEN_OFF),
            (2, GOT_DLSYM_OFF),
            (3, GOT_DLERROR_OFF),
        ] {
            rela.extend_from_slice(&got(off).to_le_bytes());
            rela.extend_from_slice(&((sym << 32) | glob_dat).to_le_bytes());
            rela.extend_from_slice(&0i64.to_le_bytes());
        }
        place(&mut dyn_area, 8, &rela);
        let vaddr = |off: usize| BASE_VADDR + off as u64;
        let dyn_entries: [(i64, u64); 11] = [
            (1, 1),                    // DT_NEEDED "libc.so.6"
            (4, vaddr(hash_off)),      // DT_HASH
            (5, vaddr(dynstr_off)),    // DT_STRTAB
            (6, vaddr(dynsym_off)),    // DT_SYMTAB
            (10, dynstr.len() as u64), // DT_STRSZ
            (11, 24),                  // DT_SYMENT
            (7, vaddr(rela_off)),      // DT_RELA
            (8, 3 * 24),               // DT_RELASZ
            (9, 24),                   // DT_RELAENT
            (0x6fff_fffb, 1),          // DT_FLAGS_1 = DF_1_NOW
            (0, 0),                    // DT_NULL
        ];
        let mut dynamic_bytes = Vec::new();
        for (tag, val) in dyn_entries {
            dynamic_bytes.extend_from_slice(&tag.to_le_bytes());
            dynamic_bytes.extend_from_slice(&val.to_le_bytes());
        }
        place(&mut dyn_area, 8, &dynamic_bytes);
        dyn_end = code_end + dyn_area.len();
    }
    let data_offset = align_up(dyn_end, align);
    code.abs_labels
        .insert(data_label, BASE_VADDR + data_offset as u64);
    code.resolve();

    let entry = BASE_VADDR + code_offset as u64; // _start is first
    let phnum: u16 = if dynamic { 4 } else { 2 };
    let mut out = vec![0u8; code_offset];
    // ELF header
    out[0..4].copy_from_slice(b"\x7fELF");
    out[4] = 2; // ELFCLASS64
    out[5] = 1; // little-endian
    out[6] = 1; // EV_CURRENT
    out[7] = 0; // System V ABI
    out[16..18].copy_from_slice(&2u16.to_le_bytes()); // ET_EXEC
    out[18..20].copy_from_slice(&target.elf_machine().to_le_bytes());
    out[20..24].copy_from_slice(&1u32.to_le_bytes());
    out[24..32].copy_from_slice(&entry.to_le_bytes());
    out[32..40].copy_from_slice(&(ELF_HEADER_LEN as u64).to_le_bytes());
    // e_shoff = 0, e_flags = 0
    out[52..54].copy_from_slice(&(ELF_HEADER_LEN as u16).to_le_bytes());
    out[54..56].copy_from_slice(&(PHDR_LEN as u16).to_le_bytes());
    out[56..58].copy_from_slice(&phnum.to_le_bytes());
    // Program headers
    let phdr = |out: &mut [u8],
                idx: usize,
                p_type: u32,
                flags: u32,
                offset: u64,
                filesz: u64,
                memsz: u64| {
        let b = ELF_HEADER_LEN + idx * PHDR_LEN;
        out[b..b + 4].copy_from_slice(&p_type.to_le_bytes());
        out[b + 4..b + 8].copy_from_slice(&flags.to_le_bytes());
        out[b + 8..b + 16].copy_from_slice(&offset.to_le_bytes());
        out[b + 16..b + 24].copy_from_slice(&(BASE_VADDR + offset).to_le_bytes());
        out[b + 24..b + 32].copy_from_slice(&(BASE_VADDR + offset).to_le_bytes());
        out[b + 32..b + 40].copy_from_slice(&filesz.to_le_bytes());
        out[b + 40..b + 48].copy_from_slice(&memsz.to_le_bytes());
        out[b + 48..b + 56].copy_from_slice(&(align as u64).to_le_bytes());
    };
    if dynamic {
        let interp_len = match target {
            AotTarget::X86_64 | AotTarget::WindowsX86_64 => 28u64,
            AotTarget::AArch64 | AotTarget::MacosArm64 => 27u64,
        };
        phdr(&mut out, 0, 3, 4, interp_off as u64, interp_len, interp_len); // PT_INTERP
        phdr(&mut out, 1, 1, 5, 0, dyn_end as u64, dyn_end as u64); // PT_LOAD R+X
        phdr(&mut out, 2, 2, 6, dynamic_off as u64, 11 * 16, 11 * 16); // PT_DYNAMIC
        phdr(&mut out, 3, 1, 6, data_offset as u64, 8, align as u64); // PT_LOAD R+W
    } else {
        phdr(&mut out, 0, 1, 5, 0, code_end as u64, code_end as u64); // R+X
        phdr(&mut out, 1, 1, 6, data_offset as u64, 8, align as u64); // R+W
    }
    out.extend_from_slice(&code.bytes);
    out.extend_from_slice(&dyn_area);
    out.resize(data_offset, 0);
    out.extend_from_slice(&[0u8; 8]); // heap-end cell, set by _start
    out
}

/// Compile a verified program to a native ELF executable (static,
/// or dynamic when the program uses FFI). Covers all 116 opcodes on
/// both targets; fails only if the program itself does not verify.
pub fn compile_aot(prog: &Program, target: AotTarget) -> Result<Vec<u8>, String> {
    let plan = build_plan(prog, target)?;
    match target {
        AotTarget::X86_64 => Ok(x86::compile(prog, &plan)),
        AotTarget::AArch64 => Ok(arm::compile(prog, &plan)),
        AotTarget::WindowsX86_64 | AotTarget::MacosArm64 => {
            // 1.0.7 core subset: the inline-codegen opcodes only.
            // Host-operation opcodes (strings/JSON/file/time/random/
            // FFI/SQLite/print_f/print_str) need a Windows/macOS
            // port of the embedded runtime, which does not exist
            // yet; reject them by name instead of emitting a
            // binary that would fail at runtime.
            let mut unsupported: Vec<&'static str> = Vec::new();
            for f in &prog.frames {
                if (aot_rt_op(f.op) || f.op == Op::PrintF) && !unsupported.contains(&f.op.name()) {
                    unsupported.push(f.op.name());
                }
            }
            if !unsupported.is_empty() {
                return Err(format!(
                    "target {} supports the core opcode subset only in {}; unsupported host-operation opcode(s): {}",
                    target.name(),
                    crate::VERSION,
                    unsupported.join(", ")
                ));
            }
            if target == AotTarget::WindowsX86_64 {
                Ok(x86::compile_windows(prog, &plan))
            } else {
                Ok(arm::compile_macos(prog, &plan))
            }
        }
    }
}

/// Whether an opcode is in the Windows/macOS core subset (1.0.7):
/// every opcode emitted as inline native code, i.e. all except the
/// host-operation runtime opcodes and `print_f`.
pub fn aot_core_op(op: Op) -> bool {
    !aot_rt_op(op) && op != Op::PrintF
}

// ---------- Windows PE32+ builder (1.0.7) ----------
//
// Layout: headers in the first 0x400 file bytes, `.text` at RVA
// 0x1000 (file offset 0x400, code_offset), `.data` on the next
// 0x1000 RVA boundary. The data section holds the runtime context
// page (data_label), globals, and the kernel32 import structures
// (IAT/ILT/directory/names) at offset 0x900. Fixed image base
// 0x1_4000_0000 with DYNAMIC_BASE off, so no base relocations are
// needed; NX is on. Imports: VirtualAlloc, GetStdHandle,
// WriteFile, ExitProcess from kernel32.dll.
const PE_IMAGE_BASE: u64 = 0x1_4000_0000;
const PE_TEXT_RVA: usize = 0x1000;
const PE_HEADER_SIZE: usize = 0x400;
const PE_IMPORT_OFF: usize = 0x900; // in .data

fn build_pe(
    code: &mut Code,
    data_label: u32,
    import_labels: &[u32; 4],
    frame_stack_size: u64,
) -> Vec<u8> {
    let text_len = code.bytes.len();
    let data_rva = align_up(PE_TEXT_RVA + text_len, 0x1000);
    let data_file_off = align_up(PE_HEADER_SIZE + text_len, 0x200);
    let data_len = 0x1000usize;
    code.abs_labels
        .insert(data_label, PE_IMAGE_BASE + data_rva as u64);
    for (i, label) in import_labels.iter().enumerate() {
        code.abs_labels.insert(
            *label,
            PE_IMAGE_BASE + (data_rva + PE_IMPORT_OFF + i * 8) as u64,
        );
    }
    code.resolve();

    // Import structures inside .data at PE_IMPORT_OFF:
    //   IAT 5x u64, ILT 5x u64, directory 2x20, "kernel32.dll\0",
    //   hint/name entries (u16 hint + name + pad to even).
    let names: [&[u8]; 4] = [
        b"VirtualAlloc\0",
        b"GetStdHandle\0",
        b"WriteFile\0",
        b"ExitProcess\0",
    ];
    let iat_rva = data_rva + PE_IMPORT_OFF;
    let ilt_rva = iat_rva + 40;
    let dir_rva = ilt_rva + 40;
    let dll_name_rva = dir_rva + 40;
    let mut hn_rvas = [0usize; 4];
    let mut cur = dll_name_rva + 13; // "kernel32.dll\0"
    if cur % 2 == 1 {
        cur += 1;
    }
    for (i, name) in names.iter().enumerate() {
        hn_rvas[i] = cur;
        cur += 2 + name.len();
        if cur % 2 == 1 {
            cur += 1;
        }
    }
    let mut data = vec![0u8; data_len];
    let put64 = |data: &mut [u8], off: usize, v: u64| {
        data[off..off + 8].copy_from_slice(&v.to_le_bytes());
    };
    let put32 = |data: &mut [u8], off: usize, v: u32| {
        data[off..off + 4].copy_from_slice(&v.to_le_bytes());
    };
    for (i, rva) in hn_rvas.iter().enumerate() {
        put64(&mut data, PE_IMPORT_OFF + i * 8, *rva as u64);
        put64(&mut data, PE_IMPORT_OFF + 40 + i * 8, *rva as u64);
    }
    let dir_off = PE_IMPORT_OFF + 80;
    put32(&mut data, dir_off, ilt_rva as u32); // OriginalFirstThunk
    put32(&mut data, dir_off + 12, dll_name_rva as u32); // Name
    put32(&mut data, dir_off + 16, iat_rva as u32); // FirstThunk
    let dll_off = dll_name_rva - data_rva;
    data[dll_off..dll_off + 13].copy_from_slice(b"kernel32.dll\0");
    for (i, name) in names.iter().enumerate() {
        let off = hn_rvas[i] - data_rva + 2;
        data[off..off + name.len()].copy_from_slice(name);
    }

    let mut out = vec![0u8; PE_HEADER_SIZE];
    // DOS header + stub pointer.
    out[0] = b'M';
    out[1] = b'Z';
    out[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    // PE signature + COFF header.
    out[0x80..0x84].copy_from_slice(b"PE\0\0");
    let coff = 0x84;
    out[coff..coff + 2].copy_from_slice(&0x8664u16.to_le_bytes()); // AMD64
    out[coff + 2..coff + 4].copy_from_slice(&2u16.to_le_bytes()); // sections
    out[coff + 16..coff + 18].copy_from_slice(&240u16.to_le_bytes()); // opt size
    out[coff + 18..coff + 20].copy_from_slice(&0x0022u16.to_le_bytes());
    // Optional header PE32+.
    let opt = coff + 20;
    out[opt..opt + 2].copy_from_slice(&0x20bu16.to_le_bytes());
    out[opt + 4..opt + 8].copy_from_slice(&(align_up(text_len, 0x200) as u32).to_le_bytes());
    out[opt + 8..opt + 12].copy_from_slice(&(data_len as u32).to_le_bytes()); // initialized data
    out[opt + 16..opt + 20].copy_from_slice(&(PE_TEXT_RVA as u32).to_le_bytes()); // entry
    out[opt + 20..opt + 24].copy_from_slice(&(PE_TEXT_RVA as u32).to_le_bytes()); // base of code
    out[opt + 24..opt + 32].copy_from_slice(&PE_IMAGE_BASE.to_le_bytes());
    out[opt + 32..opt + 36].copy_from_slice(&0x1000u32.to_le_bytes()); // section align
    out[opt + 36..opt + 40].copy_from_slice(&0x200u32.to_le_bytes()); // file align
    out[opt + 40..opt + 42].copy_from_slice(&6u16.to_le_bytes()); // OS major
    out[opt + 48..opt + 50].copy_from_slice(&6u16.to_le_bytes()); // subsystem major
    out[opt + 56..opt + 60].copy_from_slice(&((data_rva + data_len) as u32).to_le_bytes()); // size of image
    out[opt + 60..opt + 64].copy_from_slice(&(PE_HEADER_SIZE as u32).to_le_bytes());
    out[opt + 68..opt + 70].copy_from_slice(&3u16.to_le_bytes()); // console
    out[opt + 70..opt + 72].copy_from_slice(&0x8100u16.to_le_bytes()); // NX + TS aware
                                                                       // Stack reserve covers the declared frame stack (1.0.26),
                                                                       // at least the historical 64 MiB.
    let stack_reserve = frame_stack_size.max(64u64 << 20);
    out[opt + 72..opt + 80].copy_from_slice(&stack_reserve.to_le_bytes()); // stack reserve
    out[opt + 80..opt + 88].copy_from_slice(&(1u64 << 20).to_le_bytes()); // stack commit
    out[opt + 88..opt + 96].copy_from_slice(&(1u64 << 20).to_le_bytes()); // heap reserve
    out[opt + 96..opt + 104].copy_from_slice(&(64u64 << 10).to_le_bytes()); // heap commit
    out[opt + 108..opt + 112].copy_from_slice(&16u32.to_le_bytes()); // directories
                                                                     // Data directory 1 = imports.
    let dd = opt + 112 + 8;
    out[dd..dd + 4].copy_from_slice(&(dir_rva as u32).to_le_bytes());
    out[dd + 4..dd + 8].copy_from_slice(&40u32.to_le_bytes());
    // Section headers.
    let sec = opt + 240;
    let section = |out: &mut [u8],
                   idx: usize,
                   name: &[u8; 8],
                   vsize: usize,
                   rva: usize,
                   raw_size: usize,
                   raw_off: usize,
                   chars: u32| {
        let b = sec + idx * 40;
        out[b..b + 8].copy_from_slice(name);
        out[b + 8..b + 12].copy_from_slice(&(vsize as u32).to_le_bytes());
        out[b + 12..b + 16].copy_from_slice(&(rva as u32).to_le_bytes());
        out[b + 16..b + 20].copy_from_slice(&(raw_size as u32).to_le_bytes());
        out[b + 20..b + 24].copy_from_slice(&(raw_off as u32).to_le_bytes());
        out[b + 36..b + 40].copy_from_slice(&chars.to_le_bytes());
    };
    section(
        &mut out,
        0,
        b".text\0\0\0",
        text_len,
        PE_TEXT_RVA,
        align_up(text_len, 0x200),
        PE_HEADER_SIZE,
        0x6000_0020, // CODE | EXECUTE | READ
    );
    section(
        &mut out,
        1,
        b".data\0\0\0",
        data_len,
        data_rva,
        data_len,
        data_file_off,
        0xc000_0040, // INITIALIZED_DATA | READ | WRITE
    );
    out.extend_from_slice(&code.bytes);
    out.resize(data_file_off, 0);
    out.extend_from_slice(&data);
    out
}

// ---------- macOS Mach-O builder (1.0.7) ----------
//
// Layout: __PAGEZERO, __TEXT (vmaddr 0x1_0000_0000, __text at file
// offset 0x1000 = code_offset), __DATA (one 16 KiB page: runtime
// context page + __got at +0x900), __LINKEDIT (bind opcodes,
// symtab/strtab, indirect symbols, ad-hoc code signature).
// libSystem imports _mmap/_write/_exit are bound by dyld through
// LC_DYLD_INFO_ONLY bind opcodes into the __got slots. The binary
// is PIE and ad-hoc signed (linker-signed style CodeDirectory,
// SHA-256 page hashes), as Apple Silicon requires.
const MACHO_BASE: u64 = 0x1_0000_0000;
const MACHO_CODE_OFF: usize = 0x1000;
const MACHO_GOT_OFF: usize = 0x900; // in __DATA

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn build_macho(code: &mut Code, data_label: u32, import_labels: &[u32; 3]) -> Vec<u8> {
    let text_file_size = align_up(MACHO_CODE_OFF + code.bytes.len(), 0x4000);
    let data_va = MACHO_BASE + text_file_size as u64;
    let data_file_off = text_file_size;
    let linkedit_file_off = data_file_off + 0x4000;
    code.abs_labels.insert(data_label, data_va);
    for (i, label) in import_labels.iter().enumerate() {
        code.abs_labels
            .insert(*label, data_va + (MACHO_GOT_OFF + i * 8) as u64);
    }
    code.resolve();

    // __LINKEDIT contents: bind opcodes, symtab, strtab, indirect
    // symbols, then the code signature (16-byte aligned).
    let symbols: [&[u8]; 3] = [b"_mmap\0", b"_write\0", b"_exit\0"];
    let mut bind: Vec<u8> = Vec::new();
    bind.push(0x11); // BIND_OPCODE_SET_DYLIB_ORDINAL_IMM(1)
    bind.push(0x72); // SET_SEGMENT_AND_OFFSET_ULEB, segment 2 (__DATA)
    bind.extend_from_slice(&[0x80, 0x12]); // ULEB 0x900
    bind.push(0x51); // SET_TYPE_IMM(1 = pointer)
    for sym in symbols {
        bind.push(0x40); // SET_SYMBOL_TRAILING_FLAGS_IMM(0)
        bind.extend_from_slice(sym);
        bind.push(0x90); // DO_BIND
    }
    bind.push(0x00); // DONE
    while !bind.len().is_multiple_of(8) {
        bind.push(0);
    }
    let bind_off = linkedit_file_off;
    let symtab_off = bind_off + bind.len();
    // strtab: "\0_mmap\0_write\0_exit\0"
    let mut strtab: Vec<u8> = vec![0];
    let mut str_offsets = [0u32; 3];
    for (i, sym) in symbols.iter().enumerate() {
        str_offsets[i] = strtab.len() as u32;
        strtab.extend_from_slice(sym);
    }
    let strtab_off = symtab_off + 3 * 16;
    let indirect_off = align_up(strtab_off + strtab.len(), 4);
    let sig_off = align_up(indirect_off + 3 * 4, 16);
    let code_limit = sig_off;
    let n_code_slots = code_limit.div_ceil(4096);
    // CodeDirectory (version 0x20400, 88-byte header) + ident +
    // hashes, laid out like ld64/lld's linker-signed signature:
    // superblob header + one index entry padded to 8 bytes, and
    // the hash array 8-byte aligned after the ident.
    let ident: &[u8] = b"pmd\0";
    let cd_header_len = 88usize;
    let hash_off = align_up(cd_header_len + ident.len(), 8);
    let cd_len = hash_off + n_code_slots * 32;
    let cd_super_off = align_up(12 + 8, 8); // superblob header + index
    let super_len = cd_super_off + cd_len;
    let linkedit_len = (sig_off - linkedit_file_off) + super_len;
    let linkedit_vmsize = align_up(linkedit_len, 0x4000);
    let linkedit_va = data_va + 0x4000;

    // Load commands.
    let mut cmds: Vec<u8> = Vec::new();
    let mut ncmds = 0u32;
    let push32 = |cmds: &mut Vec<u8>, v: u32| cmds.extend_from_slice(&v.to_le_bytes());
    let push64 = |cmds: &mut Vec<u8>, v: u64| cmds.extend_from_slice(&v.to_le_bytes());
    let segname = |cmds: &mut Vec<u8>, name: &[u8]| {
        let mut buf = [0u8; 16];
        buf[..name.len()].copy_from_slice(name);
        cmds.extend_from_slice(&buf);
    };
    // LC_SEGMENT_64 __PAGEZERO
    ncmds += 1;
    push32(&mut cmds, 0x19);
    push32(&mut cmds, 72);
    segname(&mut cmds, b"__PAGEZERO");
    push64(&mut cmds, 0);
    push64(&mut cmds, MACHO_BASE);
    push64(&mut cmds, 0);
    push64(&mut cmds, 0);
    push32(&mut cmds, 0);
    push32(&mut cmds, 0);
    push32(&mut cmds, 0);
    push32(&mut cmds, 0);
    // LC_SEGMENT_64 __TEXT + __text section
    ncmds += 1;
    push32(&mut cmds, 0x19);
    push32(&mut cmds, 72 + 80);
    segname(&mut cmds, b"__TEXT");
    push64(&mut cmds, MACHO_BASE);
    push64(&mut cmds, text_file_size as u64);
    push64(&mut cmds, 0);
    push64(&mut cmds, text_file_size as u64);
    push32(&mut cmds, 5);
    push32(&mut cmds, 5);
    push32(&mut cmds, 1);
    push32(&mut cmds, 0);
    segname(&mut cmds, b"__text");
    segname(&mut cmds, b"__TEXT");
    push64(&mut cmds, MACHO_BASE + MACHO_CODE_OFF as u64);
    push64(&mut cmds, code.bytes.len() as u64);
    push32(&mut cmds, MACHO_CODE_OFF as u32);
    push32(&mut cmds, 4); // align 2^4
    push32(&mut cmds, 0); // reloff
    push32(&mut cmds, 0); // nreloc
    push32(&mut cmds, 0x8000_0400); // pure + some instructions
    push32(&mut cmds, 0);
    push32(&mut cmds, 0);
    push32(&mut cmds, 0);
    // LC_SEGMENT_64 __DATA + __got section
    ncmds += 1;
    push32(&mut cmds, 0x19);
    push32(&mut cmds, 72 + 80);
    segname(&mut cmds, b"__DATA");
    push64(&mut cmds, data_va);
    push64(&mut cmds, 0x4000);
    push64(&mut cmds, data_file_off as u64);
    push64(&mut cmds, 0x4000);
    push32(&mut cmds, 3);
    push32(&mut cmds, 3);
    push32(&mut cmds, 1);
    push32(&mut cmds, 0);
    segname(&mut cmds, b"__got");
    segname(&mut cmds, b"__DATA");
    push64(&mut cmds, data_va + MACHO_GOT_OFF as u64);
    push64(&mut cmds, 24);
    push32(&mut cmds, (data_file_off + MACHO_GOT_OFF) as u32);
    push32(&mut cmds, 3);
    push32(&mut cmds, 0);
    push32(&mut cmds, 0);
    push32(&mut cmds, 0x6); // S_NON_LAZY_SYMBOL_POINTERS
    push32(&mut cmds, 0); // reserved1: indirect symbol index
    push32(&mut cmds, 0);
    push32(&mut cmds, 0);
    // LC_SEGMENT_64 __LINKEDIT
    ncmds += 1;
    push32(&mut cmds, 0x19);
    push32(&mut cmds, 72);
    segname(&mut cmds, b"__LINKEDIT");
    push64(&mut cmds, linkedit_va);
    push64(&mut cmds, linkedit_vmsize as u64);
    push64(&mut cmds, linkedit_file_off as u64);
    push64(&mut cmds, linkedit_len as u64);
    push32(&mut cmds, 1);
    push32(&mut cmds, 1);
    push32(&mut cmds, 0);
    push32(&mut cmds, 0);
    // LC_DYLD_INFO_ONLY (0x22 | LC_REQ_DYLD; plain LC_DYLD_INFO
    // 0x22 is the legacy form and may be ignored by modern dyld,
    // which would leave the __got slots unbound).
    ncmds += 1;
    push32(&mut cmds, 0x8000_0022);
    push32(&mut cmds, 48);
    for v in [
        0u32,
        0,
        bind_off as u32,
        bind.len() as u32,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        push32(&mut cmds, v);
    }
    // LC_SYMTAB
    ncmds += 1;
    push32(&mut cmds, 0x2);
    push32(&mut cmds, 24);
    push32(&mut cmds, symtab_off as u32);
    push32(&mut cmds, 3);
    push32(&mut cmds, strtab_off as u32);
    push32(&mut cmds, strtab.len() as u32);
    // LC_DYSYMTAB: the three symbols are all undefined imports
    // (iundefsym=0, nundefsym=3; no local or defined-external
    // symbols), plus the indirect symbol table for __got.
    ncmds += 1;
    push32(&mut cmds, 0xb);
    push32(&mut cmds, 80);
    for i in 0..18 {
        let v = match i {
            5 => 3, // nundefsym
            12 => indirect_off as u32,
            13 => 3, // nindirectsyms
            _ => 0,
        };
        push32(&mut cmds, v);
    }
    // LC_LOAD_DYLINKER
    ncmds += 1;
    let dyld_path: &[u8] = b"/usr/lib/dyld\0";
    let cmd_size = align_up(12 + dyld_path.len(), 8);
    push32(&mut cmds, 0xe);
    push32(&mut cmds, cmd_size as u32);
    push32(&mut cmds, 12);
    cmds.extend_from_slice(dyld_path);
    while !cmds.len().is_multiple_of(8) {
        cmds.push(0);
    }
    // LC_UUID: deterministic, derived from the code bytes (ld64
    // always emits one; dyld/crash tooling key off it).
    ncmds += 1;
    push32(&mut cmds, 0x1b);
    push32(&mut cmds, 24);
    let mut uuid = [0u8; 16];
    uuid.copy_from_slice(&sha256(&code.bytes)[..16]);
    uuid[6] = (uuid[6] & 0x0f) | 0x40; // version 4 form
    uuid[8] = (uuid[8] & 0x3f) | 0x80; // variant
    cmds.extend_from_slice(&uuid);
    // LC_LOAD_DYLIB libSystem
    ncmds += 1;
    let lib_path: &[u8] = b"/usr/lib/libSystem.B.dylib\0";
    let cmd_size = align_up(24 + lib_path.len(), 8);
    push32(&mut cmds, 0xc);
    push32(&mut cmds, cmd_size as u32);
    push32(&mut cmds, 24);
    push32(&mut cmds, 2); // timestamp
    push32(&mut cmds, 0x054c_0000); // current version
    push32(&mut cmds, 0x0001_0000); // compat version
    cmds.extend_from_slice(lib_path);
    while !cmds.len().is_multiple_of(8) {
        cmds.push(0);
    }
    // LC_BUILD_VERSION (macOS 11.0, SDK 15.0)
    ncmds += 1;
    push32(&mut cmds, 0x32);
    push32(&mut cmds, 24);
    push32(&mut cmds, 1); // platform macos
    push32(&mut cmds, 0x000b_0000);
    push32(&mut cmds, 0x000f_0000);
    push32(&mut cmds, 0);
    // LC_MAIN
    ncmds += 1;
    push32(&mut cmds, 0x8000_0028);
    push32(&mut cmds, 24);
    push64(&mut cmds, MACHO_CODE_OFF as u64);
    push64(&mut cmds, 64 << 20); // stack size
                                 // LC_CODE_SIGNATURE
    ncmds += 1;
    push32(&mut cmds, 0x1d);
    push32(&mut cmds, 16);
    push32(&mut cmds, sig_off as u32);
    push32(&mut cmds, super_len as u32);

    // Assemble the file.
    let total_len = sig_off + super_len;
    let mut out = vec![0u8; total_len];
    // mach_header_64
    let hdr: [u32; 8] = [
        0xfeed_facf,
        0x0100_000c, // CPU_TYPE_ARM64
        0,
        2, // MH_EXECUTE
        ncmds,
        cmds.len() as u32,
        0x0020_0085, // NOUNDEFS | DYLDLINK | TWOLEVEL | PIE
        0,
    ];
    for (i, v) in hdr.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    assert!(
        32 + cmds.len() <= MACHO_CODE_OFF,
        "Mach-O load commands overflow the header page"
    );
    out[32..32 + cmds.len()].copy_from_slice(&cmds);
    out[MACHO_CODE_OFF..MACHO_CODE_OFF + code.bytes.len()].copy_from_slice(&code.bytes);
    out[bind_off..bind_off + bind.len()].copy_from_slice(&bind);
    for i in 0..3 {
        let b = symtab_off + i * 16;
        out[b..b + 4].copy_from_slice(&str_offsets[i].to_le_bytes());
        out[b + 4] = 0x01; // N_UNDF | N_EXT
        out[b + 5] = 0; // n_sect
        out[b + 6..b + 8].copy_from_slice(&0x0100u16.to_le_bytes()); // N_DESC: lib ordinal 1
                                                                     // n_value = 0
        out[indirect_off + i * 4..indirect_off + i * 4 + 4]
            .copy_from_slice(&(i as u32).to_le_bytes());
    }
    out[strtab_off..strtab_off + strtab.len()].copy_from_slice(&strtab);
    // Code signature superblob (big-endian fields).
    let be32 = |out: &mut [u8], off: usize, v: u32| {
        out[off..off + 4].copy_from_slice(&v.to_be_bytes());
    };
    let be64 = |out: &mut [u8], off: usize, v: u64| {
        out[off..off + 8].copy_from_slice(&v.to_be_bytes());
    };
    be32(&mut out, sig_off, 0xfade_0cc0); // CSMAGIC_EMBEDDED_SIGNATURE
    be32(&mut out, sig_off + 4, super_len as u32);
    be32(&mut out, sig_off + 8, 1); // count
    be32(&mut out, sig_off + 12, 0); // CSSLOT_CODEDIRECTORY
    be32(&mut out, sig_off + 16, cd_super_off as u32);
    let cd = sig_off + cd_super_off;
    be32(&mut out, cd, 0xfade_0c02); // CSMAGIC_CODEDIRECTORY
    be32(&mut out, cd + 4, cd_len as u32);
    be32(&mut out, cd + 8, 0x0002_0400); // version
    be32(&mut out, cd + 12, 0x0002_0002); // CS_ADHOC | CS_LINKER_SIGNED
    be32(&mut out, cd + 16, hash_off as u32);
    be32(&mut out, cd + 20, cd_header_len as u32); // ident offset
    be32(&mut out, cd + 24, 0); // nSpecialSlots
    be32(&mut out, cd + 28, n_code_slots as u32);
    be32(&mut out, cd + 32, code_limit as u32);
    out[cd + 36] = 32; // hashSize (SHA-256)
    out[cd + 37] = 2; // hashType SHA-256
    out[cd + 38] = 0; // platform
    out[cd + 39] = 12; // pageSize log2 = 4096
                       // spare2/scatter/team/spare3/codeLimit64 = 0 (cd+40..cd+64)
    be64(&mut out, cd + 64, 0); // execSegBase
    be64(&mut out, cd + 72, text_file_size as u64); // execSegLimit
    be64(&mut out, cd + 80, 1); // execSegFlags: main binary
    out[cd + cd_header_len..cd + cd_header_len + ident.len()].copy_from_slice(ident);
    for i in 0..n_code_slots {
        let start = i * 4096;
        let end = (start + 4096).min(code_limit);
        let hash = sha256(&out[start..end]);
        let dst = cd + hash_off + i * 32;
        out[dst..dst + 32].copy_from_slice(&hash);
    }
    out
}

// ---------- x86_64 backend ----------
//
// Register conventions (all helpers preserve callee-saved registers):
//   rbx = frame base (slots / validity / loop state)
//   r12 = remaining step budget, r13 = call depth,
//   r14 = remaining call budget (Linux countdown; Windows count-up)
//   r15 = heap bump pointer; heap end lives in the data page
//   return value in rax:rdx; argument-list pointer in rdi

mod x86 {
    use super::*;

    const RAX: u8 = 0;
    const RCX: u8 = 1;
    const RDX: u8 = 2;
    const RBX: u8 = 3;
    const RSP: u8 = 4;
    const RBP: u8 = 5;
    const RSI: u8 = 6;
    const RDI: u8 = 7;
    // r8..r15 are 8..15

    // Condition codes
    const CC_O: u8 = 0;
    const CC_B: u8 = 2;
    const CC_AE: u8 = 3;
    const CC_E: u8 = 4;
    const CC_NE: u8 = 5;
    const CC_BE: u8 = 6;
    const CC_A: u8 = 7;
    const CC_S: u8 = 8;
    const CC_NS: u8 = 9;
    const CC_P: u8 = 10;
    const CC_L: u8 = 12;
    const CC_GE: u8 = 13;
    const CC_LE: u8 = 14;
    const CC_G: u8 = 15;

    pub fn compile(prog: &Program, plan: &Plan) -> Vec<u8> {
        let mut cx = Cx::new(prog, plan);
        cx.emit_start();
        cx.emit_helpers();
        if plan.needs_rt {
            emit_rt_image(&mut cx.code, AotTarget::X86_64, cx.rt);
        }
        for seg in 0..plan.segments.len() {
            cx.emit_segment(seg);
        }
        cx.emit_stubs();
        cx.pool.append_strings(&mut cx.code);
        build_elf(
            AotTarget::X86_64,
            &mut cx.code,
            cx.data_label,
            plan.needs_ffi,
        )
    }

    /// Windows x86_64 PE (1.0.7 core subset): same inline codegen,
    /// kernel32 imports for heap/write/exit instead of syscalls.
    pub fn compile_windows(prog: &Program, plan: &Plan) -> Vec<u8> {
        let mut cx = Cx::new_windows(prog, plan);
        cx.emit_start();
        cx.emit_helpers();
        for seg in 0..plan.segments.len() {
            cx.emit_segment(seg);
        }
        cx.emit_stubs();
        cx.pool.append_strings(&mut cx.code);
        build_pe(
            &mut cx.code,
            cx.data_label,
            &cx.imports,
            plan.frame_stack_size,
        )
    }

    struct Cx<'a> {
        prog: &'a Program,
        plan: &'a Plan,
        code: Code,
        pool: Pool,
        frame_labels: Vec<u32>,
        seg_entry_labels: Vec<u32>,
        seg_end_labels: Vec<u32>,
        alloc: u32,
        write_all: u32,
        exit_fail: u32,
        fail_msg: u32,
        print_i: u32,
        print_bool: u32,
        data_label: u32,
        /// Entry label of the embedded native runtime (pmd_rt).
        rt: u32,
        /// Windows PE target: kernel32 import slots
        /// [VirtualAlloc, GetStdHandle, WriteFile, ExitProcess].
        windows: bool,
        imports: [u32; 4],
        /// Frame whose word0 is in rax at the end of the previous
        /// emitted frame (1.0.12): the next frame's first operand
        /// load can skip the slot load. Cleared on any control-flow
        /// merge (jump target / loop body entry / segment entry)
        /// and after the first operand load of a frame.
        rax_cache: Option<usize>,
    }

    impl<'a> Cx<'a> {
        fn new(prog: &'a Program, plan: &'a Plan) -> Cx<'a> {
            Cx::new_os(prog, plan, false)
        }
        fn new_windows(prog: &'a Program, plan: &'a Plan) -> Cx<'a> {
            Cx::new_os(prog, plan, true)
        }
        fn new_os(prog: &'a Program, plan: &'a Plan, windows: bool) -> Cx<'a> {
            let mut code = Code::new();
            let frame_labels = (0..prog.frames.len()).map(|_| code.label()).collect();
            let seg_entry_labels = (0..plan.segments.len()).map(|_| code.label()).collect();
            let seg_end_labels = (0..plan.segments.len()).map(|_| code.label()).collect();
            let alloc = code.label();
            let write_all = code.label();
            let exit_fail = code.label();
            let fail_msg = code.label();
            let print_i = code.label();
            let print_bool = code.label();
            let data_label = code.label();
            let rt = code.label();
            let imports = [code.label(), code.label(), code.label(), code.label()];
            if windows {
                code.code_offset = PE_HEADER_SIZE;
                code.base_vaddr = PE_IMAGE_BASE + (PE_TEXT_RVA - PE_HEADER_SIZE) as u64;
            } else if plan.needs_ffi {
                code.code_offset = DYN_CODE_OFFSET;
            }
            Cx {
                prog,
                plan,
                code,
                pool: Pool::new(),
                frame_labels,
                seg_entry_labels,
                seg_end_labels,
                alloc,
                write_all,
                exit_fail,
                fail_msg,
                print_i,
                print_bool,
                data_label,
                rt,
                windows,
                imports,
                rax_cache: None,
            }
        }

        fn fail(&mut self, msg: String) -> u32 {
            self.pool.fail_stub(&mut self.code, msg)
        }
        fn frame_fail(&mut self, pc: usize, what: &str) -> u32 {
            self.fail(format!("pmd runtime error: frame {pc}: {what}\n"))
        }

        // ----- encoding primitives -----
        fn rex(&mut self, w: bool, r: bool, x: bool, b: bool) {
            self.code.emit(&[0x40
                | ((w as u8) << 3)
                | ((r as u8) << 2)
                | ((x as u8) << 1)
                | b as u8]);
        }
        fn modrm(&mut self, md: u8, reg: u8, rm: u8) {
            self.code.emit(&[(md << 6) | ((reg & 7) << 3) | (rm & 7)]);
        }
        /// 64-bit reg/reg op: `opcode /r` with reg field = `reg`, rm = `rm`.
        fn rr(&mut self, opcode: u8, reg: u8, rm: u8) {
            self.rex(true, reg >= 8, false, rm >= 8);
            self.code.emit(&[opcode]);
            self.modrm(3, reg, rm);
        }
        fn mov_rr(&mut self, dst: u8, src: u8) {
            self.rr(0x89, src, dst);
        }
        fn add_rr(&mut self, dst: u8, src: u8) {
            self.rr(0x01, src, dst);
        }
        fn sub_rr(&mut self, dst: u8, src: u8) {
            self.rr(0x29, src, dst);
        }
        fn and_rr(&mut self, dst: u8, src: u8) {
            self.rr(0x21, src, dst);
        }
        fn or_rr(&mut self, dst: u8, src: u8) {
            self.rr(0x09, src, dst);
        }
        fn xor_rr(&mut self, dst: u8, src: u8) {
            self.rr(0x31, src, dst);
        }
        /// cmp a, b
        fn cmp_rr(&mut self, a: u8, b: u8) {
            self.rr(0x39, b, a);
        }
        fn test_rr(&mut self, a: u8, b: u8) {
            self.rr(0x85, b, a);
        }
        fn imul_rr(&mut self, dst: u8, src: u8) {
            self.rex(true, dst >= 8, false, src >= 8);
            self.code.emit(&[0x0f, 0xaf]);
            self.modrm(3, dst, src);
        }
        fn inc_reg(&mut self, reg: u8) {
            self.rex(true, false, false, reg >= 8);
            self.code.emit(&[0xff]);
            self.modrm(3, 0, reg);
        }
        fn dec_reg(&mut self, reg: u8) {
            self.rex(true, false, false, reg >= 8);
            self.code.emit(&[0xff]);
            self.modrm(3, 1, reg);
        }
        fn neg_reg(&mut self, reg: u8) {
            self.rex(true, false, false, reg >= 8);
            self.code.emit(&[0xf7]);
            self.modrm(3, 3, reg);
        }
        fn push_reg(&mut self, reg: u8) {
            if reg >= 8 {
                self.code.emit(&[0x41]);
            }
            self.code.emit(&[0x50 + (reg & 7)]);
        }
        fn pop_reg(&mut self, reg: u8) {
            if reg >= 8 {
                self.code.emit(&[0x41]);
            }
            self.code.emit(&[0x58 + (reg & 7)]);
        }
        fn mov_imm64(&mut self, reg: u8, val: u64) {
            if val <= u32::MAX as u64 {
                if reg >= 8 {
                    self.code.emit(&[0x41]);
                }
                self.code.emit(&[0xb8 + (reg & 7)]);
                self.code.emit_u32(val as u32);
            } else {
                self.rex(true, false, false, reg >= 8);
                self.code.emit(&[0xb8 + (reg & 7)]);
                self.code.emit(&val.to_le_bytes());
            }
        }
        /// Group-1 imm32 op on a 64-bit register (/0 add /4 and /5 sub /7 cmp).
        fn imm32_op(&mut self, ext: u8, reg: u8, val: i32) {
            self.rex(true, false, false, reg >= 8);
            self.code.emit(&[0x81]);
            self.modrm(3, ext, reg);
            self.code.emit(&val.to_le_bytes());
        }
        fn add_imm(&mut self, reg: u8, val: i32) {
            self.imm32_op(0, reg, val);
        }
        fn sub_imm(&mut self, reg: u8, val: i32) {
            self.imm32_op(5, reg, val);
        }
        fn cmp_imm(&mut self, reg: u8, val: i32) {
            self.imm32_op(7, reg, val);
        }
        fn and_imm(&mut self, reg: u8, val: i32) {
            self.imm32_op(4, reg, val);
        }
        fn shl_imm(&mut self, reg: u8, n: u8) {
            self.rex(true, false, false, reg >= 8);
            self.code.emit(&[0xc1]);
            self.modrm(3, 4, reg);
            self.code.emit(&[n]);
        }
        /// mov reg, [rbx + disp32]
        fn load_off(&mut self, reg: u8, disp: i32) {
            self.rex(true, reg >= 8, false, false);
            self.code.emit(&[0x8b]);
            self.modrm(2, reg, RBX);
            self.code.emit(&disp.to_le_bytes());
        }
        /// mov [rbx + disp32], reg
        fn store_off(&mut self, reg: u8, disp: i32) {
            self.rex(true, reg >= 8, false, false);
            self.code.emit(&[0x89]);
            self.modrm(2, reg, RBX);
            self.code.emit(&disp.to_le_bytes());
        }
        /// mov qword [rbx + disp32], imm32 (sign-extended)
        fn store_imm_off(&mut self, disp: i32, val: i32) {
            self.rex(true, false, false, false);
            self.code.emit(&[0xc7]);
            self.modrm(2, 0, RBX);
            self.code.emit(&disp.to_le_bytes());
            self.code.emit(&val.to_le_bytes());
        }
        /// mov reg, [base + index*scale]  (scale = 0,1,2,3 as shift)
        fn load_indexed(&mut self, reg: u8, base: u8, index: u8, scale: u8) {
            self.rex(true, reg >= 8, index >= 8, base >= 8);
            self.code.emit(&[0x8b]);
            self.modrm(0, reg, RSP);
            self.code
                .emit(&[(scale << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// mov [base + index*scale], reg
        fn store_indexed(&mut self, reg: u8, base: u8, index: u8, scale: u8) {
            self.rex(true, reg >= 8, index >= 8, base >= 8);
            self.code.emit(&[0x89]);
            self.modrm(0, reg, RSP);
            self.code
                .emit(&[(scale << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// movzx reg, byte [base + index]
        fn load_byte_indexed(&mut self, reg: u8, base: u8, index: u8) {
            if reg >= 8 || index >= 8 || base >= 8 {
                self.rex(false, reg >= 8, index >= 8, base >= 8);
            }
            self.code.emit(&[0x0f, 0xb6]);
            self.modrm(0, reg, RSP);
            self.code.emit(&[((index & 7) << 3) | (base & 7)]);
        }
        /// mov byte [base + index], reg8 (al=0, cl=1, dl=2)
        fn store_byte_indexed(&mut self, reg8: u8, base: u8, index: u8) {
            if index >= 8 || base >= 8 {
                self.rex(false, false, index >= 8, base >= 8);
            }
            self.code.emit(&[0x88]);
            self.modrm(0, reg8, RSP);
            self.code.emit(&[((index & 7) << 3) | (base & 7)]);
        }
        fn jmp(&mut self, label: u32) {
            self.code.emit(&[0xe9]);
            self.code.fixup(label, FixKind::X86Rel32);
            self.code.emit_u32(0);
        }
        fn jcc(&mut self, cc: u8, label: u32) {
            self.code.emit(&[0x0f, 0x80 + cc]);
            self.code.fixup(label, FixKind::X86Rel32);
            self.code.emit_u32(0);
        }
        fn call(&mut self, label: u32) {
            self.code.emit(&[0xe8]);
            self.code.fixup(label, FixKind::X86Rel32);
            self.code.emit_u32(0);
        }
        fn ret(&mut self) {
            self.code.emit(&[0xc3]);
        }
        /// lea reg, [rip + label]
        fn lea_label(&mut self, reg: u8, label: u32) {
            self.rex(true, reg >= 8, false, false);
            self.code.emit(&[0x8d]);
            self.modrm(0, reg, RBP);
            self.code.fixup(label, FixKind::X86Rel32);
            self.code.emit_u32(0);
        }
        /// setcc into al (0) or cl (1)
        fn setcc(&mut self, reg8: u8, cc: u8) {
            self.code.emit(&[0x0f, 0x90 + cc]);
            self.modrm(3, 0, reg8);
        }
        /// movzx rax, al
        fn movzx_rax_al(&mut self) {
            self.code.emit(&[0x48, 0x0f, 0xb6, 0xc0]);
        }
        // SSE
        fn movsd_load_off(&mut self, xmm: u8, disp: i32) {
            self.code.emit(&[0xf2, 0x0f, 0x10]);
            self.modrm(2, xmm, RBX);
            self.code.emit(&disp.to_le_bytes());
        }
        fn movsd_store_off(&mut self, xmm: u8, disp: i32) {
            self.code.emit(&[0xf2, 0x0f, 0x11]);
            self.modrm(2, xmm, RBX);
            self.code.emit(&disp.to_le_bytes());
        }
        fn movsd_rr(&mut self, dst: u8, src: u8) {
            self.code.emit(&[0xf2, 0x0f, 0x10]);
            self.modrm(3, dst, src);
        }
        /// addsd/subsd/mulsd/divsd dst, src (opcode 0x58/0x5c/0x59/0x5e)
        fn sse_op(&mut self, opcode: u8, dst: u8, src: u8) {
            self.code.emit(&[0xf2, 0x0f, opcode]);
            self.modrm(3, dst, src);
        }
        fn comisd(&mut self, a: u8, b: u8) {
            self.code.emit(&[0x66, 0x0f, 0x2f]);
            self.modrm(3, a, b);
        }
        fn xorps(&mut self, dst: u8, src: u8) {
            self.code.emit(&[0x66, 0x0f, 0x57]);
            self.modrm(3, dst, src);
        }
        /// movsd xmm, [base + index*8]
        fn movsd_load_indexed(&mut self, xmm: u8, base: u8, index: u8) {
            self.code.emit(&[0xf2]);
            if index >= 8 || base >= 8 {
                self.rex(false, false, index >= 8, base >= 8);
            }
            self.code.emit(&[0x0f, 0x10]);
            self.modrm(0, xmm, RSP);
            self.code
                .emit(&[(3 << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// movsd [base + index*8], xmm
        fn movsd_store_indexed(&mut self, xmm: u8, base: u8, index: u8) {
            self.code.emit(&[0xf2]);
            if index >= 8 || base >= 8 {
                self.rex(false, false, index >= 8, base >= 8);
            }
            self.code.emit(&[0x0f, 0x11]);
            self.modrm(0, xmm, RSP);
            self.code
                .emit(&[(3 << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// movsd xmm, [rip + label] (f64 constant blob)
        fn movsd_load_label(&mut self, xmm: u8, label: u32) {
            self.code.emit(&[0xf2, 0x0f, 0x10]);
            self.modrm(0, xmm, RBP);
            self.code.fixup(label, FixKind::X86Rel32);
            self.code.emit_u32(0);
        }
        fn f64_const(&mut self, xmm: u8, val: f64) {
            let label = self.pool.blob(&mut self.code, &val.to_bits().to_le_bytes());
            self.movsd_load_label(xmm, label);
        }

        // ----- SSE2 packed (Phase 9): 2-wide f64, baseline x86_64 -----
        /// movupd xmm, [base + index*8]
        fn movupd_load_indexed(&mut self, xmm: u8, base: u8, index: u8) {
            self.code.emit(&[0x66]);
            if index >= 8 || base >= 8 {
                self.rex(false, false, index >= 8, base >= 8);
            }
            self.code.emit(&[0x0f, 0x10]);
            self.modrm(0, xmm, RSP);
            self.code
                .emit(&[(3 << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// movupd [base + index*8], xmm
        fn movupd_store_indexed(&mut self, xmm: u8, base: u8, index: u8) {
            self.code.emit(&[0x66]);
            if index >= 8 || base >= 8 {
                self.rex(false, false, index >= 8, base >= 8);
            }
            self.code.emit(&[0x0f, 0x11]);
            self.modrm(0, xmm, RSP);
            self.code
                .emit(&[(3 << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// Packed SSE2 op dst, src: addpd 0x58 subpd 0x5c mulpd 0x59
        /// divpd 0x5e andpd 0x54 andnpd 0x55 orpd 0x56 xorpd 0x57.
        fn packed_op(&mut self, opcode: u8, dst: u8, src: u8) {
            self.code.emit(&[0x66, 0x0f, opcode]);
            self.modrm(3, dst, src);
        }
        /// Broadcast scalar slot [rbx+disp] into both lanes of xmm.
        fn broadcast_off(&mut self, xmm: u8, disp: i32) {
            self.movsd_load_off(xmm, disp);
            self.code.emit(&[0x66, 0x0f, 0xc6]); // shufpd xmm,xmm,0
            self.modrm(3, xmm, xmm);
            self.code.emit(&[0]);
        }
        /// cmppd dst, src, pred (0 eq, 1 lt; NaN compares false)
        fn cmppd(&mut self, dst: u8, src: u8, pred: u8) {
            self.code.emit(&[0x66, 0x0f, 0xc2]);
            self.modrm(3, dst, src);
            self.code.emit(&[pred]);
        }
        /// movmskpd reg32, xmm
        fn movmskpd(&mut self, reg: u8, xmm: u8) {
            self.code.emit(&[0x66, 0x0f, 0x50]);
            self.modrm(3, reg, xmm);
        }
        /// movmskps reg32, xmm
        fn movmskps(&mut self, reg: u8, xmm: u8) {
            self.code.emit(&[0x0f, 0x50]);
            self.modrm(3, reg, xmm);
        }
        /// movzx reg, word [base + index]
        fn load_word_indexed(&mut self, reg: u8, base: u8, index: u8) {
            if reg >= 8 || index >= 8 || base >= 8 {
                self.rex(false, reg >= 8, index >= 8, base >= 8);
            }
            self.code.emit(&[0x0f, 0xb7]);
            self.modrm(0, reg, RSP);
            self.code.emit(&[((index & 7) << 3) | (base & 7)]);
        }
        /// mov word [base + index], ax (reg8 field = 0)
        fn store_word_indexed(&mut self, base: u8, index: u8) {
            self.code.emit(&[0x66]);
            if index >= 8 || base >= 8 {
                self.rex(false, false, index >= 8, base >= 8);
            }
            self.code.emit(&[0x89]);
            self.modrm(0, 0, RSP);
            self.code.emit(&[((index & 7) << 3) | (base & 7)]);
        }
        /// Expand two mask bytes (in low 16 bits of `reg`) into xmm:
        /// lane = all-ones where mask byte == 0, else zero. Clobbers
        /// xmm+1 as zero register. (punpcklbw/lwd + pcmpeqd + punpckldq)
        fn mask_zero_expand(&mut self, xmm: u8, reg: u8) {
            self.code.emit(&[0x66, 0x0f, 0x6e]); // movd xmm, reg32
            self.modrm(3, xmm, reg);
            self.packed_op(0xef, xmm + 1, xmm + 1); // pxor zero,zero
            self.packed_op(0x60, xmm, xmm + 1); // punpcklbw
            self.packed_op(0x61, xmm, xmm + 1); // punpcklwd
            self.packed_op(0x76, xmm, xmm + 1); // pcmpeqd vs zero
            self.packed_op(0x62, xmm, xmm); // punpckldq self
        }
        /// Pair-loop guard: jump to `tail` unless i+2 <= len.
        /// r8 = i, r9 = len, scratch = free register.
        fn pair_guard(&mut self, scratch: u8, tail: u32) {
            self.mov_rr(scratch, 8);
            self.add_imm(scratch, 2);
            self.cmp_rr(scratch, 9);
            self.jcc(CC_A, tail);
        }

        // ----- AVX2 (1.0.6): 4-wide f64, runtime-dispatched -----
        /// Data-page cell (ctx[14], past the runtime context)
        /// holding 1 when AVX2 + OS YMM state are usable.
        const AVX2_FLAG_OFF: i32 = 112;

        /// Detect AVX2 once at startup: CPUID max leaf, AVX +
        /// OSXSAVE, XCR0 XMM/YMM state, CPUID.7 EBX AVX2 bit.
        /// Clobbers rax/rbx/rcx/rdx (all free in _start).
        fn emit_avx2_detect(&mut self) {
            let no = self.code.label();
            let done = self.code.label();
            self.xor_rr(RAX, RAX);
            self.code.emit(&[0x0f, 0xa2]); // cpuid
            self.cmp_imm(RAX, 7);
            self.jcc(CC_B, no);
            self.mov_imm64(RAX, 1);
            self.code.emit(&[0x0f, 0xa2]); // cpuid
            self.and_imm(RCX, 0x1800_0000); // OSXSAVE | AVX
            self.cmp_imm(RCX, 0x1800_0000);
            self.jcc(CC_NE, no);
            self.xor_rr(RCX, RCX);
            self.code.emit(&[0x0f, 0x01, 0xd0]); // xgetbv
            self.and_imm(RAX, 6); // XMM + YMM state
            self.cmp_imm(RAX, 6);
            self.jcc(CC_NE, no);
            self.mov_imm64(RAX, 7);
            self.xor_rr(RCX, RCX);
            self.code.emit(&[0x0f, 0xa2]); // cpuid
            self.test_rr(RBX, RBX);
            self.and_imm(RBX, 0x20); // AVX2
            self.jcc(CC_E, no);
            self.lea_label(RAX, self.data_label);
            self.mov_imm64(RCX, 1);
            self.store_base_disp(RCX, RAX, Self::AVX2_FLAG_OFF);
            self.jmp(done);
            self.code.place(no);
            self.code.place(done);
        }

        /// Jump to `label` when AVX2 is unavailable. Clobbers rax.
        fn jcc_no_avx2(&mut self, label: u32) {
            if !self.plan.avx2_allowed {
                // Schedule hint width <= 2: never take AVX2.
                self.jmp(label);
                return;
            }
            self.lea_label(RAX, self.data_label);
            self.load_base_disp(RAX, RAX, Self::AVX2_FLAG_OFF);
            self.test_rr(RAX, RAX);
            self.jcc(CC_E, label);
        }

        /// 3-byte VEX prefix: pp (0 none, 1 = 66, 2 = F3, 3 = F2),
        /// map (1 = 0F, 2 = 0F38, 3 = 0F3A), L = 1 (256-bit),
        /// reg = destination register field, vvvv = first source,
        /// rm_ext = REX.B equivalent for the r/m operand.
        fn vex(&mut self, pp: u8, map: u8, reg: u8, vvvv: u8, rm_ext: bool) {
            self.vex_l(pp, map, reg, vvvv, rm_ext, true);
        }
        fn vex_l(&mut self, pp: u8, map: u8, reg: u8, vvvv: u8, rm_ext: bool, l: bool) {
            self.code.emit(&[
                0xc4,
                (((reg < 8) as u8) << 7) | 0x40 | ((!rm_ext) as u8) << 5 | map,
                ((l as u8) << 2) | (((!vvvv) & 0xf) << 3) | pp,
            ]);
        }
        /// vmovupd ymm, [base + index*8]
        fn vmovupd_load_indexed(&mut self, ymm: u8, base: u8, index: u8) {
            self.vex(1, 1, ymm, 0, base >= 8);
            // X bit (index extension) lives in byte 2 bit 6.
            if index >= 8 {
                let n = self.code.bytes.len();
                self.code.bytes[n - 2] &= !0x40;
            }
            self.code.emit(&[0x10]);
            self.modrm(0, ymm, RSP);
            self.code
                .emit(&[(3 << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// vmovupd [base + index*8], ymm
        fn vmovupd_store_indexed(&mut self, ymm: u8, base: u8, index: u8) {
            self.vex(1, 1, ymm, 0, base >= 8);
            if index >= 8 {
                let n = self.code.bytes.len();
                self.code.bytes[n - 2] &= !0x40;
            }
            self.code.emit(&[0x11]);
            self.modrm(0, ymm, RSP);
            self.code
                .emit(&[(3 << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// Packed AVX op dst = src1 OP src2 (66 0F opcode):
        /// addpd 0x58 subpd 0x5c mulpd 0x59 divpd 0x5e
        /// andpd 0x54 andnpd 0x55 orpd 0x56 xorpd 0x57.
        fn vpacked_op(&mut self, opcode: u8, dst: u8, src1: u8, src2: u8) {
            self.vex(1, 1, dst, src1, src2 >= 8);
            self.code.emit(&[opcode]);
            self.modrm(3, dst, src2);
        }
        /// vcmppd dst, src1, src2, pred (0 eq, 1 lt; NaN false)
        fn vcmppd(&mut self, dst: u8, src1: u8, src2: u8, pred: u8) {
            self.vex(1, 1, dst, src1, src2 >= 8);
            self.code.emit(&[0xc2]);
            self.modrm(3, dst, src2);
            self.code.emit(&[pred]);
        }
        /// vbroadcastsd ymm, [rbx + disp] (scalar slot to 4 lanes)
        fn vbroadcast_off(&mut self, ymm: u8, disp: i32) {
            self.vex(1, 2, ymm, 0, false);
            self.code.emit(&[0x19]);
            self.modrm(2, ymm, RBX);
            self.code.emit(&disp.to_le_bytes());
        }
        /// vxorpd ymm, ymm, ymm (zero; also clears upper state)
        fn vzeroupper(&mut self) {
            self.code.emit(&[0xc5, 0xf8, 0x77]);
        }
        /// vmovmskpd reg32, ymm (1.0.19 standalone AVX2 cmp)
        fn vmovmskpd(&mut self, reg: u8, ymm: u8) {
            self.vex(1, 1, reg, 0, ymm >= 8);
            self.code.emit(&[0x50]);
            self.modrm(3, reg, ymm);
        }
        /// mov reg32, [base + index] (mask bytes, 1.0.19)
        fn load_dword_indexed(&mut self, reg: u8, base: u8, index: u8) {
            if reg >= 8 || index >= 8 || base >= 8 {
                self.rex(false, reg >= 8, index >= 8, base >= 8);
            }
            self.code.emit(&[0x8b]);
            self.modrm(0, reg, RSP);
            self.code.emit(&[((index & 7) << 3) | (base & 7)]);
        }
        /// mov [base + index], eax (expanded mask bytes, 1.0.19)
        fn store_dword_indexed(&mut self, base: u8, index: u8) {
            if index >= 8 || base >= 8 {
                self.rex(false, false, index >= 8, base >= 8);
            }
            self.code.emit(&[0x89]);
            self.modrm(0, 0, RSP);
            self.code.emit(&[((index & 7) << 3) | (base & 7)]);
        }
        /// vmovd xmm, reg32 (1.0.19)
        fn vmovd_xmm_reg(&mut self, xmm: u8, reg: u8) {
            self.vex_l(1, 1, xmm, 0, reg >= 8, false);
            self.code.emit(&[0x6e]);
            self.modrm(3, xmm, reg);
        }
        /// Expand 4 mask bytes in the low dword of `dst` into a
        /// ymm of all-ones qwords where the byte is nonzero, zero
        /// elsewhere (1.0.19): vpmovzxbd + vpmovsxdq +
        /// vpcmpeqq against a preset zero ymm, inverted with a
        /// preset all-ones ymm. Preserves zero/ones.
        fn vmask_expand4(&mut self, dst: u8, zero: u8, ones: u8) {
            self.vex_l(1, 2, dst, 0, dst >= 8, false);
            self.code.emit(&[0x31]); // vpmovzxbd xmm,dst
            self.modrm(3, dst, dst);
            self.vex(1, 2, dst, 0, dst >= 8);
            self.code.emit(&[0x25]); // vpmovsxdq ymm,xmm
            self.modrm(3, dst, dst);
            self.vex(1, 2, dst, dst, zero >= 8);
            self.code.emit(&[0x29]); // vpcmpeqq dst,dst,zero
            self.modrm(3, dst, zero);
            self.vpacked_op(0xef, dst, dst, ones); // vpxor invert
        }
        /// Preset ymm zero + all-ones for vmask_expand4 (1.0.19).
        fn vmask_presets(&mut self, zero: u8, ones: u8) {
            self.vpacked_op(0x57, zero, zero, zero); // vxorpd zero
            self.vex(1, 2, ones, zero, zero >= 8);
            self.code.emit(&[0x29]); // vpcmpeqq ones,zero,zero
            self.modrm(3, ones, zero);
        }
    }

    impl<'a> Cx<'a> {
        fn main_label(&self) -> u32 {
            self.seg_entry_labels[self.plan.segments.len() - 1]
        }

        /// call qword [rip + import slot] (Windows only).
        fn call_import(&mut self, idx: usize) {
            self.code.emit(&[0xff, 0x15]);
            self.code.fixup(self.imports[idx], FixKind::X86Rel32);
            self.code.emit_u32(0);
        }

        /// Windows entry: align stack, VirtualAlloc the bump heap,
        /// run main, ExitProcess(0). Win32 calls get 32-byte shadow
        /// space; kernel32 preserves rbx/r12-r15 (all AOT state).
        fn emit_start_windows(&mut self) {
            self.and_imm(RSP, -16);
            self.mov_imm64(12, MAX_STEPS);
            self.xor_rr(13, 13);
            self.xor_rr(14, 14);
            self.emit_avx2_detect();
            // VirtualAlloc(NULL, HEAP_SIZE, MEM_COMMIT|MEM_RESERVE,
            //              PAGE_READWRITE)
            self.xor_rr(RCX, RCX);
            self.mov_imm64(RDX, HEAP_SIZE);
            self.mov_imm64(8, 0x3000);
            self.mov_imm64(9, 4);
            self.sub_imm(RSP, 32);
            self.call_import(0);
            self.add_imm(RSP, 32);
            let fail =
                self.fail("pmd runtime error: cannot allocate heap (VirtualAlloc failed)\n".into());
            self.test_rr(RAX, RAX);
            self.jcc(CC_E, fail);
            self.mov_rr(15, RAX);
            self.rex(true, false, false, false);
            self.code.emit(&[0x8d]);
            self.modrm(2, RCX, RAX);
            self.code.emit(&(HEAP_SIZE as i32).to_le_bytes());
            self.rex(true, false, false, false);
            self.code.emit(&[0x89]);
            self.modrm(0, RCX, RBP);
            self.code.fixup(self.data_label, FixKind::X86Rel32);
            self.code.emit_u32(0); // mov [rip+heap_end], rcx
            self.emit_globals_init();
            self.xor_rr(RDI, RDI);
            self.xor_rr(RSI, RSI);
            let main = self.main_label();
            self.call(main);
            self.xor_rr(RCX, RCX); // ExitProcess(0)
            self.sub_imm(RSP, 32);
            self.call_import(3);
            self.code.emit(&[0xcc]); // unreachable
        }

        fn emit_start(&mut self) {
            if self.windows {
                self.emit_start_windows();
                return;
            }
            // r12 = remaining step budget (countdown, 1.0.12),
            // r13 = depth, r14 = remaining call budget (countdown;
            // Windows counts up from 0 instead, see budget_count)
            self.mov_imm64(12, MAX_STEPS);
            self.xor_rr(13, 13);
            self.mov_imm64(14, self.prog.call_budget as u64);
            self.emit_avx2_detect();
            // mmap(NULL, HEAP_SIZE, PROT_READ|PROT_WRITE,
            //      MAP_PRIVATE|MAP_ANONYMOUS, -1, 0)
            self.mov_imm64(RAX, 9);
            self.xor_rr(RDI, RDI);
            self.mov_imm64(RSI, HEAP_SIZE);
            self.mov_imm64(RDX, 3);
            self.mov_imm64(10, 0x22);
            self.mov_imm64(8, u64::MAX); // -1
            self.xor_rr(9, 9);
            self.code.emit(&[0x0f, 0x05]); // syscall
            let fail = self.fail("pmd runtime error: cannot allocate heap (mmap failed)\n".into());
            self.test_rr(RAX, RAX);
            self.jcc(CC_E, fail);
            self.cmp_imm(RAX, -4096);
            self.jcc(CC_A, fail); // -4095..=-1 are errno returns
            self.mov_rr(15, RAX); // heap bump pointer
                                  // madvise(heap, HEAP_SIZE, MADV_HUGEPAGE): the bump heap
                                  // touches virgin pages on every allocation; 2 MiB pages
                                  // cut page-fault cost ~512x on vector workloads. Best
                                  // effort: result ignored (THP may be disabled).
            self.mov_rr(RDI, 15);
            self.mov_imm64(RSI, HEAP_SIZE);
            self.mov_imm64(RDX, 14);
            self.mov_imm64(RAX, 28); // madvise
            self.code.emit(&[0x0f, 0x05]); // syscall (clobbers rcx,r11)
            self.mov_rr(RAX, 15); // restore heap base
                                  // heap_end = base + HEAP_SIZE, stored in the data page
            self.rex(true, false, false, false);
            self.code.emit(&[0x8d]);
            self.modrm(2, RCX, RAX);
            self.code.emit(&(HEAP_SIZE as i32).to_le_bytes()); // lea rcx,[rax+size]
            self.rex(true, false, false, false);
            self.code.emit(&[0x89]);
            self.modrm(0, RCX, RBP);
            self.code.fixup(self.data_label, FixKind::X86Rel32);
            self.code.emit_u32(0); // mov [rip+heap_end], rcx
            self.emit_globals_init();
            // Frame stack (1.0.26): mmap a stack sized from the
            // program's declared call depth and largest segment
            // frame, and switch to it before running main, so
            // deep recursion with many locals hits the declared
            // depth limit instead of overflowing the default
            // process stack. One extra mmap at startup; per-call
            // code is unchanged.
            self.mov_imm64(RAX, 9); // mmap
            self.xor_rr(RDI, RDI);
            self.mov_imm64(RSI, self.plan.frame_stack_size);
            self.mov_imm64(RDX, 3); // PROT_READ|PROT_WRITE
            self.mov_imm64(10, 0x22); // MAP_PRIVATE|MAP_ANONYMOUS
            self.mov_imm64(8, u64::MAX); // -1
            self.xor_rr(9, 9);
            self.code.emit(&[0x0f, 0x05]); // syscall
            let stack_fail =
                self.fail("pmd runtime error: cannot allocate frame stack (mmap failed)\n".into());
            self.test_rr(RAX, RAX);
            self.jcc(CC_E, stack_fail);
            self.cmp_imm(RAX, -4096);
            self.jcc(CC_A, stack_fail);
            // rsp = stack top (16-byte aligned; the segment
            // prologue re-aligns, so parity is unchanged).
            self.mov_rr(RSP, RAX);
            self.mov_imm64(RCX, self.plan.frame_stack_size);
            self.add_rr(RSP, RCX);
            self.xor_rr(RDI, RDI); // no argument list for main
            self.xor_rr(RSI, RSI); // no captures for main
            let main = self.main_label();
            self.call(main);
            self.xor_rr(RDI, RDI);
            self.mov_imm64(RAX, 60); // exit(0)
            self.code.emit(&[0x0f, 0x05]);
        }

        /// Initialize module globals in the data page (Phase 7).
        fn emit_globals_init(&mut self) {
            if self.prog.globals.is_empty() {
                return;
            }
            self.lea_label(RAX, self.data_label);
            for (i, g) in self.prog.globals.iter().enumerate() {
                let off = GLOBALS_OFF + (i as i32) * 16;
                match g.lane {
                    crate::Lane::Str => {
                        let bytes = self.prog.strings[g.init_str_idx as usize].clone();
                        let label = self.pool.blob(&mut self.code, &bytes);
                        self.lea_label(RCX, label);
                        self.store_base_disp(RCX, RAX, off);
                        self.mov_imm64(RCX, bytes.len() as u64);
                        self.store_base_disp(RCX, RAX, off + 8);
                    }
                    _ => {
                        self.mov_imm64(RCX, g.init_bits);
                        self.store_base_disp(RCX, RAX, off);
                        self.xor_rr(RCX, RCX);
                        self.store_base_disp(RCX, RAX, off + 8);
                    }
                }
            }
        }

        /// Windows write_all(rdi = fd 1/2, rsi = ptr, rdx = len):
        /// GetStdHandle + WriteFile loop. Own stack frame with
        /// 16-byte alignment for the Win32 ABI; locals at
        /// [rsp+48]=written, [rsp+56]=handle, [rsp+64]=ptr,
        /// [rsp+72]=remaining (shadow space is [rsp..rsp+32),
        /// the 5th argument slot is [rsp+32]).
        fn emit_write_all_windows(&mut self) {
            self.push_reg(RBP);
            self.mov_rr(RBP, RSP);
            self.and_imm(RSP, -16);
            self.sub_imm(RSP, 96);
            // handle = GetStdHandle(fd == 2 ? -12 : -11)
            self.cmp_imm(RDI, 2);
            let stdout_l = self.code.label();
            let have_fd = self.code.label();
            self.jcc(CC_NE, stdout_l);
            self.mov_imm64(RCX, (-12i64) as u64);
            self.jmp(have_fd);
            self.code.place(stdout_l);
            self.mov_imm64(RCX, (-11i64) as u64);
            self.code.place(have_fd);
            self.store_base_disp(RSI, RSP, 64);
            self.store_base_disp(RDX, RSP, 72);
            self.call_import(1); // GetStdHandle
            self.store_base_disp(RAX, RSP, 56);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.load_base_disp(RDX, RSP, 72);
            self.test_rr(RDX, RDX);
            self.jcc(CC_LE, done_l);
            self.load_base_disp(RCX, RSP, 56); // handle
            self.load_base_disp(RDX, RSP, 64); // ptr
                                               // WriteFile(handle, ptr, len, &written, NULL):
                                               // rcx=handle, rdx=ptr, r8=len, r9=&written, [rsp+32]=0
            self.load_base_disp(8, RSP, 72);
            // lea r9,[rsp+48]: r9 is the ModRM reg field, so REX.R
            // must be set; without it this decodes as
            // lea rcx,[rsp+48], clobbering the handle in rcx and
            // leaving r9 unset, so WriteFile fails on an invalid
            // (stack-address) handle and the process exits 1 with
            // no output (the Windows CI pe_executes_on_windows
            // failure through 1.0.14).
            self.rex(true, true, false, false);
            self.code.emit(&[0x8d]);
            self.modrm(1, 9, RSP);
            self.code.emit(&[0x24, 48]); // lea r9,[rsp+48]
            self.xor_rr(RAX, RAX);
            self.store_base_disp(RAX, RSP, 32);
            self.call_import(2); // WriteFile
            self.test_rr(RAX, RAX);
            self.jcc(CC_E, self.exit_fail);
            // written (u32) at [rsp+48]
            self.rex(false, false, false, false);
            self.code.emit(&[0x8b]);
            self.modrm(1, RAX, RSP);
            self.code.emit(&[0x24, 48]); // mov eax,[rsp+48]
            self.test_rr(RAX, RAX);
            self.jcc(CC_E, self.exit_fail);
            self.load_base_disp(RCX, RSP, 64);
            self.add_rr(RCX, RAX);
            self.store_base_disp(RCX, RSP, 64);
            self.load_base_disp(RCX, RSP, 72);
            self.sub_rr(RCX, RAX);
            self.store_base_disp(RCX, RSP, 72);
            self.jmp(loop_l);
            self.code.place(done_l);
            self.mov_rr(RSP, RBP);
            self.pop_reg(RBP);
            self.ret();
        }

        fn emit_helpers(&mut self) {
            // alloc(rdi = size) -> rax = ptr. Clobbers rax, rdi only.
            self.code.place(self.alloc);
            self.add_imm(RDI, 15);
            self.and_imm(RDI, -16);
            self.mov_rr(RAX, 15);
            self.add_rr(15, RDI);
            let oom = self.fail("pmd runtime error: out of memory (AOT heap exhausted)\n".into());
            self.cmp_rr(15, RAX);
            self.jcc(CC_B, oom); // wrapped around
                                 // cmp r15, [rip + heap_end]
            self.rex(true, true, false, false);
            self.code.emit(&[0x3b]);
            self.modrm(0, 15, RBP);
            self.code.fixup(self.data_label, FixKind::X86Rel32);
            self.code.emit_u32(0);
            self.jcc(CC_A, oom);
            self.ret();

            // write_all(rdi = fd, rsi = ptr, rdx = len)
            // Clobbers rax, rcx, rdx, rsi, rdi, r11.
            self.code.place(self.write_all);
            if self.windows {
                self.emit_write_all_windows();
            } else {
                let loop_l = self.code.label();
                let done_l = self.code.label();
                self.code.place(loop_l);
                self.test_rr(RDX, RDX);
                self.jcc(CC_LE, done_l);
                self.mov_imm64(RAX, 1); // write
                self.code.emit(&[0x0f, 0x05]);
                self.test_rr(RAX, RAX);
                self.jcc(CC_LE, self.exit_fail);
                self.add_rr(RSI, RAX);
                self.sub_rr(RDX, RAX);
                self.jmp(loop_l);
                self.code.place(done_l);
                self.ret();
            }

            // exit_fail: exit(1)
            self.code.place(self.exit_fail);
            if self.windows {
                self.and_imm(RSP, -16);
                self.mov_imm64(RCX, 1); // ExitProcess(1)
                self.sub_imm(RSP, 32);
                self.call_import(3);
                self.code.emit(&[0xcc]);
            } else {
                self.mov_imm64(RDI, 1);
                self.mov_imm64(RAX, 60);
                self.code.emit(&[0x0f, 0x05]);
            }

            // fail_msg(rsi = ptr, rdx = len): write to stderr, exit(1)
            self.code.place(self.fail_msg);
            self.mov_imm64(RDI, 2);
            self.call(self.write_all);
            self.jmp(self.exit_fail);

            self.emit_print_i();
            self.emit_print_bool();
        }

        /// print_i(rax = value): signed decimal + newline to stdout.
        fn emit_print_i(&mut self) {
            self.code.place(self.print_i);
            self.sub_imm(RSP, 40);
            // rsi = end of buffer; store '\n' last
            self.rex(true, false, false, false);
            self.code.emit(&[0x8d]);
            self.modrm(1, RSI, RSP);
            self.code.emit(&[0x24, 40]); // lea rsi,[rsp+40]
            self.dec_reg(RSI);
            self.code.emit(&[0xc6, 0x06, b'\n']); // mov byte [rsi],'\n'
            self.xor_rr(8, 8); // sign flag
            self.test_rr(RAX, RAX);
            let digits = self.code.label();
            self.jcc(CC_NS, digits);
            self.mov_imm64(8, 1);
            self.neg_reg(RAX); // magnitude (correct even for i64::MIN)
            self.code.place(digits);
            let digit_loop = self.code.label();
            self.code.place(digit_loop);
            self.xor_rr(RDX, RDX);
            self.mov_imm64(RCX, 10);
            self.rex(true, false, false, false);
            self.code.emit(&[0xf7]);
            self.modrm(3, 6, RCX); // div rcx -> rax quot, rdx rem
            self.code.emit(&[0x80, 0xc2, b'0']); // add dl,'0'
            self.dec_reg(RSI);
            self.code.emit(&[0x88, 0x16]); // mov [rsi],dl
            self.test_rr(RAX, RAX);
            self.jcc(CC_NE, digit_loop);
            self.test_rr(8, 8);
            let write = self.code.label();
            self.jcc(CC_E, write);
            self.dec_reg(RSI);
            self.code.emit(&[0xc6, 0x06, b'-']);
            self.code.place(write);
            self.rex(true, false, false, false);
            self.code.emit(&[0x8d]);
            self.modrm(1, RDX, RSP);
            self.code.emit(&[0x24, 40]); // lea rdx,[rsp+40]
            self.sub_rr(RDX, RSI); // len
            self.mov_imm64(RDI, 1);
            self.call(self.write_all);
            self.add_imm(RSP, 40);
            self.ret();
        }

        /// print_bool(rax = 0/1)
        fn emit_print_bool(&mut self) {
            self.code.place(self.print_bool);
            let false_l = self.code.label();
            self.test_rr(RAX, RAX);
            self.jcc(CC_E, false_l);
            let t = self.pool.blob(&mut self.code, b"true\n");
            self.lea_label(RSI, t);
            self.mov_imm64(RDX, 5);
            let write = self.code.label();
            self.jmp(write);
            self.code.place(false_l);
            let f = self.pool.blob(&mut self.code, b"false\n");
            self.lea_label(RSI, f);
            self.mov_imm64(RDX, 6);
            self.code.place(write);
            self.mov_imm64(RDI, 1);
            self.jmp(self.write_all); // tail call
        }

        fn emit_stubs(&mut self) {
            for (label, msg) in std::mem::take(&mut self.pool.stubs) {
                self.code.place(label);
                let s = self.pool.blob(&mut self.code, msg.as_bytes());
                self.lea_label(RSI, s);
                self.mov_imm64(RDX, msg.len() as u64);
                self.jmp(self.fail_msg);
            }
        }
    }

    impl<'a> Cx<'a> {
        fn seg(&self, seg: usize) -> &'a Segment {
            &self.plan.segments[seg]
        }
        fn target_label(&self, seg: usize, target: usize) -> u32 {
            if target >= self.seg(seg).end {
                self.seg_end_labels[seg]
            } else {
                self.frame_labels[target]
            }
        }
        fn check_valid(&mut self, seg: usize, cur: usize, operand: i32) {
            if proven_computed(self.plan, seg, cur, operand) {
                return;
            }
            let off = self.seg(seg).valid_off(operand as usize);
            self.code.emit(&[0x80, 0xbb]); // cmp byte [rbx+disp32], 0
            self.code.emit(&off.to_le_bytes());
            self.code.emit(&[0x00]);
            let stub = self.frame_fail(cur, &format!("value %{operand} has not been computed"));
            self.jcc(CC_E, stub);
        }
        fn set_valid(&mut self, seg: usize, pc: usize) {
            if !self.plan.seg_needs_validity[seg] {
                return;
            }
            let off = self.seg(seg).valid_off(pc);
            self.code.emit(&[0xc6, 0x83]); // mov byte [rbx+disp32], 1
            self.code.emit(&off.to_le_bytes());
            self.code.emit(&[0x01]);
        }
        /// Whether rax still holds frame `operand`'s word0 at
        /// frame `cur`: it was cached by the immediately preceding
        /// emitted frame, possibly with dead const_i64 frames in
        /// between (they emit no rax-clobbering code; a merge at
        /// any of those frames cleared the cache in emit_frame).
        fn rax_cached(&self, cur: usize, operand: i32) -> bool {
            operand >= 0
                && self.rax_cache == Some(operand as usize)
                && (operand as usize + 1..cur).all(|pc| self.plan.dead_const_i64.contains(&pc))
        }
        fn load_operand(&mut self, reg: u8, seg: usize, cur: usize, operand: i32) {
            self.check_valid(seg, cur, operand);
            // Linear-scan allocation (1.0.20): word0 lives in
            // r8..r11 until reg_until; slot stays the spill home.
            if operand >= 0 {
                if let Some(&alloc) = self.plan.reg_alloc.get(&(operand as usize)) {
                    if cur <= self.plan.reg_until[&(operand as usize)] {
                        self.rax_cache = None;
                        if reg != alloc {
                            self.mov_rr(reg, alloc);
                        }
                        return;
                    }
                }
            }
            if self.rax_cached(cur, operand) {
                self.rax_cache = None;
                if reg != RAX {
                    self.mov_rr(reg, RAX);
                }
                return;
            }
            self.rax_cache = None;
            let off = self.seg(seg).slot_off(operand as usize);
            self.load_off(reg, off);
        }
        /// Constant i64 value of an operand frame, if it is a
        /// const_i64 that fits an imm32 (1.0.12 immediate folding).
        fn const_i64_imm(&self, operand: i32) -> Option<i32> {
            if operand < 0 {
                return None;
            }
            let f = self.prog.frames[operand as usize];
            if f.op != Op::ConstI64 {
                return None;
            }
            let v = self.prog.consts[f.imm as usize] as i64;
            i32::try_from(v).ok()
        }
        fn load_operand_len(&mut self, reg: u8, seg: usize, operand: i32) {
            // Validity already checked by load_operand / check_valid.
            let off = self.seg(seg).slot_off(operand as usize) + 8;
            self.load_off(reg, off);
        }
        fn store_result(&mut self, seg: usize, pc: usize, reg: u8) {
            // Scalar result: the len word is unspecified and never
            // read for scalar lanes (1.0.12); Return zeroes rdx.
            if !self.plan.reg_no_store.contains(&pc) {
                let off = self.seg(seg).slot_off(pc);
                self.store_off(reg, off);
            }
            self.set_valid(seg, pc);
            if let Some(&alloc) = self.plan.reg_alloc.get(&pc) {
                if reg != alloc {
                    self.mov_rr(alloc, reg);
                }
            }
            if reg == RAX {
                self.rax_cache = Some(pc);
            }
        }
        /// `store_result` unless the result is dead (no frame
        /// reads it): then neither the slot store nor the validity
        /// byte (only readers check it) is emitted.
        fn store_result_maybe_dead(&mut self, seg: usize, pc: usize, reg: u8) {
            if self.plan.dead_result.contains(&pc) {
                self.rax_cache = None;
            } else {
                self.store_result(seg, pc, reg);
            }
        }
        /// Count one executed frame against the step limit,
        /// unless the limit provably cannot trigger
        /// (`Plan::step_elide`).
        fn step_count(&mut self) {
            if self.plan.step_elide {
                return;
            }
            self.dec_reg(12);
            let stub = self.fail("pmd runtime error: step limit exceeded\n".into());
            self.jcc(CC_S, stub);
        }
        /// `step_count` preserving the flags of a preceding
        /// compare (fused compare+jump counts the jump frame
        /// between the compare and its branch).
        fn step_count_preserving_flags(&mut self) {
            if self.plan.step_elide {
                return;
            }
            self.code.emit(&[0x9c]); // pushfq
            self.step_count();
            self.code.emit(&[0x9d]); // popfq
        }
        /// Count one call against the call budget, jumping to
        /// `stub` when it is exceeded. Linux counts r14 down from
        /// the budget (initialized in emit_start), so going
        /// negative is the error — one dec + sign branch instead
        /// of inc + imm32 compare. Windows keeps the count-up
        /// form (its start sequence is unchanged).
        fn budget_count(&mut self, stub: u32) {
            if self.windows {
                self.inc_reg(14);
                self.cmp_imm(14, self.prog.call_budget as i32);
                self.jcc(CC_A, stub);
            } else {
                self.dec_reg(14);
                self.jcc(CC_S, stub);
            }
        }
        /// Copy rcx bytes from rsi to rdi (rep movsb semantics:
        /// both pointers advance by the length, rcx ends at 0;
        /// clobbers rdx). Lengths of 8..=256 use a qword loop
        /// with an overlapping tail qword, which beats rep
        /// movsb startup on the short strings concat usually
        /// builds; the tail load/store stay inside the source /
        /// destination ranges because the length is at least 8.
        /// Shorter and longer copies keep rep movsb.
        fn emit_copy(&mut self) {
            let rep_l = self.code.label();
            let done_l = self.code.label();
            self.cmp_imm(RCX, 8);
            self.jcc(CC_B, rep_l);
            self.cmp_imm(RCX, 256);
            self.jcc(CC_A, rep_l);
            let loop_l = self.code.label();
            self.code.place(loop_l);
            self.load_base_disp(RDX, RSI, 0);
            self.store_base_disp(RDX, RDI, 0);
            self.add_imm(RSI, 8);
            self.add_imm(RDI, 8);
            self.sub_imm(RCX, 8);
            self.cmp_imm(RCX, 8);
            self.jcc(CC_AE, loop_l);
            self.test_rr(RCX, RCX);
            self.jcc(CC_E, done_l);
            self.load_indexed_disp(RDX, RSI, RCX, 0, -8);
            self.store_indexed_disp(RDX, RDI, RCX, 0, -8);
            self.add_rr(RDI, RCX);
            self.add_rr(RSI, RCX);
            self.xor_rr(RCX, RCX);
            self.jmp(done_l);
            self.code.place(rep_l);
            self.code.emit(&[0xf3, 0xa4]); // rep movsb
            self.code.place(done_l);
        }
        fn store_result2(&mut self, seg: usize, pc: usize, reg0: u8, reg1: u8) {
            let off = self.seg(seg).slot_off(pc);
            self.store_off(reg0, off);
            self.store_off(reg1, off + 8);
            self.set_valid(seg, pc);
            if reg0 == RAX {
                self.rax_cache = Some(pc);
            }
        }
        fn store_f_result(&mut self, seg: usize, pc: usize, xmm: u8) {
            if !self.plan.reg_no_store.contains(&pc) {
                let off = self.seg(seg).slot_off(pc);
                self.movsd_store_off(xmm, off);
            }
            self.set_valid(seg, pc);
            if let Some(&alloc) = self.plan.reg_alloc.get(&pc) {
                // movq alloc, xmm (bits)
                self.code.emit(&[0x66]);
                self.rex(true, false, false, alloc >= 8);
                self.code.emit(&[0x0f, 0x7e]);
                self.modrm(3, xmm, alloc);
            }
        }
        /// Load an f64 operand into xmm, from its allocated
        /// register when the interval covers `cur` (1.0.20).
        fn load_f_operand(&mut self, xmm: u8, seg: usize, cur: usize, operand: i32) {
            if operand >= 0 {
                if let Some(&alloc) = self.plan.reg_alloc.get(&(operand as usize)) {
                    if cur <= self.plan.reg_until[&(operand as usize)] {
                        // movq xmm, alloc
                        self.code.emit(&[0x66]);
                        self.rex(true, false, false, alloc >= 8);
                        self.code.emit(&[0x0f, 0x6e]);
                        self.modrm(3, xmm, alloc);
                        return;
                    }
                }
            }
            self.movsd_load_off(xmm, self.seg(seg).slot_off(operand as usize));
        }
        fn copy_operand(&mut self, seg: usize, cur: usize, operand: i32) {
            self.load_operand(RAX, seg, cur, operand);
            self.load_operand_len(RDX, seg, operand);
            self.store_result2(seg, cur, RAX, RDX);
        }
        /// mov reg, [base + disp32]. A base whose low bits are 100
        /// (rsp / r12) needs a SIB byte: ModRM r/m=100 means "SIB
        /// follows", so emit 0x24 (scale 0, index=100 = none,
        /// base=100, extended by REX.B for r12) before the
        /// displacement (1.0.14; the Windows write_all helper's
        /// [rsp+disp] locals were mis-encoded without it).
        fn load_base_disp(&mut self, reg: u8, base: u8, disp: i32) {
            self.rex(true, reg >= 8, false, base >= 8);
            self.code.emit(&[0x8b]);
            self.modrm(2, reg, base);
            if base & 7 == 4 {
                self.code.emit(&[0x24]);
            }
            self.code.emit(&disp.to_le_bytes());
        }
        /// mov [base + disp32], reg (SIB byte for rsp/r12 bases,
        /// see `load_base_disp`).
        fn store_base_disp(&mut self, reg: u8, base: u8, disp: i32) {
            self.rex(true, reg >= 8, false, base >= 8);
            self.code.emit(&[0x89]);
            self.modrm(2, reg, base);
            if base & 7 == 4 {
                self.code.emit(&[0x24]);
            }
            self.code.emit(&disp.to_le_bytes());
        }
        /// mov reg, [base + index*scale + disp8]
        fn load_indexed_disp(&mut self, reg: u8, base: u8, index: u8, scale: u8, disp: i8) {
            self.rex(true, reg >= 8, index >= 8, base >= 8);
            self.code.emit(&[0x8b]);
            self.modrm(1, reg, RSP);
            self.code
                .emit(&[(scale << 6) | ((index & 7) << 3) | (base & 7), disp as u8]);
        }
        fn store_indexed_disp(&mut self, reg: u8, base: u8, index: u8, scale: u8, disp: i8) {
            self.rex(true, reg >= 8, index >= 8, base >= 8);
            self.code.emit(&[0x89]);
            self.modrm(1, reg, RSP);
            self.code
                .emit(&[(scale << 6) | ((index & 7) << 3) | (base & 7), disp as u8]);
        }
        fn cmov(&mut self, cc: u8, dst: u8, src: u8) {
            self.rex(true, dst >= 8, false, src >= 8);
            self.code.emit(&[0x0f, 0x40 + cc]);
            self.modrm(3, dst, src);
        }

        fn emit_segment(&mut self, seg: usize) {
            self.code.place(self.seg_entry_labels[seg]);
            let epilogue = self.code.label();
            // Prologue: push rbp; push rbx; mov rbp,rsp; and rsp,-16;
            // sub rsp,frame+8; mov rbx,rsp; mov [rbx],rdi (argument
            // list pointer). The align + 8 makes rsp == 8 (mod 16)
            // inside every segment regardless of call depth: main is
            // entered at rsp == 8 (mod 16) but a function called from
            // a segment is entered at rsp == 0, and the embedded
            // runtime (compiled SysV code, aligned SSE) faults when
            // `emit_rt_call`'s fixed 8-byte adjustment lands it on
            // the wrong parity — host-effect opcodes inside a
            // function segfaulted before 1.0.24. The epilogue
            // restores rsp from rbp, so the alignment gap is free.
            self.push_reg(RBP);
            self.push_reg(RBX);
            self.mov_rr(RBP, RSP);
            self.and_imm(RSP, -16);
            let frame_size = self.seg(seg).frame_size();
            self.sub_imm(RSP, frame_size + 8);
            // Stack probing (1.0.26): Windows grows the stack
            // through a guard page, so a segment frame larger
            // than a page must touch each page on the way down
            // or the first deep access faults instead of
            // committing. Touching descending page offsets is
            // a no-op cost on Linux (already-committed stack)
            // and keeps deep recursion with many locals inside
            // the reserved stack on Windows too.
            if frame_size > 8192 {
                let mut off = frame_size & !4095;
                while off >= 0 {
                    // or byte ptr [rsp + off], 0
                    self.code.emit(&[0x80, 0x8c, 0x24]);
                    self.code.emit(&off.to_le_bytes());
                    self.code.emit(&[0]);
                    off -= 4096;
                }
            }
            self.mov_rr(RBX, RSP);
            // Argument/capture list pointers are stored only when
            // a Param/Capture frame can read them back.
            if self.plan.seg_has_param[seg] {
                self.store_off(RDI, 0);
            }
            if self.plan.seg_has_capture[seg] {
                self.store_off(RSI, 8); // capture list pointer
            }
            // Zero the validity bytes: rep stosb (skipped when every
            // operand use in this segment is proven computed).
            if self.plan.seg_needs_validity[seg] {
                let valid_base = 16 + (self.seg(seg).len() * 16) as i32;
                self.rex(true, false, false, false);
                self.code.emit(&[0x8d]);
                self.modrm(2, RDI, RBX);
                self.code.emit(&valid_base.to_le_bytes()); // lea rdi,[rbx+valid]
                self.mov_imm64(RCX, self.seg(seg).len() as u64);
                self.xor_rr(RAX, RAX);
                self.code.emit(&[0xf3, 0xaa]); // rep stosb
            }
            let mut pc = self.seg(seg).start;
            while pc < self.seg(seg).end {
                self.emit_frame(seg, pc, epilogue);
                // Fused chains emit several frames as one loop
                // (1.0.6, expanded 1.0.19); place the skipped
                // frames' labels here so any reference resolves
                // (jumps into a chain are excluded by the analysis).
                if let Some(chain) = self.plan.fused.get(&pc) {
                    let frames = chain.frames as usize;
                    for skipped in pc + 1..pc + frames {
                        self.code.place(self.frame_labels[skipped]);
                    }
                    pc += frames;
                } else if self.plan.cmp_jump.contains(&pc) {
                    // The compare emitted the fused branch; the
                    // jump frame's label lands on the fallthrough
                    // (nothing jumps onto it, by the analysis).
                    self.code.place(self.frame_labels[pc + 1]);
                    pc += 2;
                } else {
                    pc += 1;
                }
            }
            self.code.place(self.seg_end_labels[seg]);
            if let Some(fi) = self.seg(seg).func {
                let name = self
                    .prog
                    .function_name(&self.prog.functions[fi])
                    .to_string();
                let stub = self.fail(format!(
                    "pmd runtime error: function {name} ended without a return\n"
                ));
                self.jmp(stub);
            }
            self.code.place(epilogue);
            self.mov_rr(RSP, RBP);
            self.pop_reg(RBX);
            self.pop_reg(RBP);
            self.ret();
        }

        fn emit_frame(&mut self, seg: usize, pc: usize, epilogue: u32) {
            // Control-flow merges invalidate the rax cache: a jump
            // target or loop-body entry may arrive from a path
            // where rax holds something else.
            let merge = pc == self.seg(seg).start
                || self.plan.jumps[seg].iter().any(|&(_, t)| t == pc)
                || self.plan.loops[seg].iter().any(|&(st, _)| st + 1 == pc);
            if merge {
                self.rax_cache = None;
            }
            self.code.place(self.frame_labels[pc]);
            // Step limit, matching the interpreter: r12 counts
            // down from MAX_STEPS; going negative is the error.
            // One dec + sign branch per frame, no imm32 compare;
            // skipped entirely when the limit provably cannot
            // trigger (`Plan::step_elide`).
            self.step_count();

            let f = self.prog.frames[pc];
            let lane = self.plan.lanes[pc];
            if let Some(chain) = self.plan.fused.get(&pc).copied() {
                // Count the skipped frames against the step
                // limit exactly as unfused emission would.
                if !self.plan.step_elide {
                    self.sub_imm(12, chain.frames as i32 - 1);
                    let stub = self.fail("pmd runtime error: step limit exceeded\n".into());
                    self.jcc(CC_S, stub);
                }
                self.emit_fused_chain(seg, pc, chain);
                return;
            }
            match f.op {
                Op::ConstF64 | Op::ConstI64 => {
                    if self.plan.dead_const_i64.contains(&pc) {
                        // Every use folds this constant into an
                        // immediate (1.0.14): no mov/store. The
                        // step count above and the validity byte
                        // keep jump-skipped reads erroring. rax is
                        // untouched, so a cached operand survives
                        // across this frame (`rax_cached`).
                        self.set_valid(seg, pc);
                    } else {
                        let bits = self.prog.consts[f.imm as usize];
                        self.mov_imm64(RAX, bits);
                        self.store_result(seg, pc, RAX);
                    }
                }
                Op::ConstBool => {
                    self.mov_imm64(RAX, f.imm as u64);
                    self.store_result(seg, pc, RAX);
                }
                Op::Param => {
                    self.load_off(RAX, 0); // argument list pointer
                    if matches!(lane, Lane::I64 | Lane::F64 | Lane::Bool) {
                        self.load_base_disp(RAX, RAX, f.imm * 16);
                        self.store_result(seg, pc, RAX);
                    } else {
                        self.load_base_disp(RCX, RAX, f.imm * 16);
                        self.load_base_disp(RDX, RAX, f.imm * 16 + 8);
                        self.store_result2(seg, pc, RCX, RDX);
                    }
                }
                Op::Arg => {
                    self.check_valid(seg, pc, f.a);
                    // Previous frame's word0 still in rax (1.0.14):
                    // park it in rcx instead of reloading the slot.
                    // The len word still loads from the slot, so
                    // non-scalar arguments are unaffected.
                    let cached = self.rax_cached(pc, f.a);
                    if cached {
                        self.mov_rr(RCX, RAX);
                    }
                    // lea rax,[rbx+arg_off] — stack argument list.
                    self.rex(true, false, false, false);
                    self.code.emit(&[0x8d]);
                    self.modrm(2, RAX, RBX);
                    self.code.emit(&self.plan.arg_off[&pc].to_le_bytes());
                    let off = self.seg(seg).slot_off(pc);
                    self.store_off(RAX, off);
                    // Scalar first parameter fed directly to a
                    // call: neither length word is ever read.
                    let scalar = self.plan.arg_scalar.contains(&pc);
                    if !scalar {
                        self.store_imm_off(off + 8, 1);
                    }
                    self.set_valid(seg, pc);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    if !cached {
                        self.load_off(RCX, aoff);
                    }
                    self.store_base_disp(RCX, RAX, 0);
                    if !scalar {
                        self.load_off(RDX, aoff + 8);
                        self.store_base_disp(RDX, RAX, 8);
                    }
                    self.rax_cache = Some(pc); // rax = arg list ptr
                }
                Op::ArgPush => {
                    self.check_valid(seg, pc, f.a);
                    self.check_valid(seg, pc, f.b);
                    self.rex(true, false, false, false);
                    self.code.emit(&[0x8d]);
                    self.modrm(2, RAX, RBX);
                    self.code.emit(&self.plan.arg_off[&pc].to_le_bytes());
                    self.mov_rr(RDI, RAX); // new list
                    let off = self.seg(seg).slot_off(pc);
                    self.store_off(RAX, off);
                    self.load_operand_len(RCX, seg, f.a);
                    self.inc_reg(RCX);
                    self.store_off(RCX, off + 8);
                    self.set_valid(seg, pc);
                    // Copy existing entries (copy-on-write).
                    self.load_operand_len(9, seg, f.a);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(RSI, aoff);
                    self.xor_rr(8, 8);
                    let loop_l = self.code.label();
                    let done_l = self.code.label();
                    self.code.place(loop_l);
                    self.cmp_rr(8, 9);
                    self.jcc(CC_AE, done_l);
                    self.mov_rr(10, 8);
                    self.shl_imm(10, 4); // byte offset = index * 16
                    self.load_indexed_disp(RCX, RSI, 10, 0, 0);
                    self.store_indexed_disp(RCX, RDI, 10, 0, 0);
                    self.load_indexed_disp(RDX, RSI, 10, 0, 8);
                    self.store_indexed_disp(RDX, RDI, 10, 0, 8);
                    self.inc_reg(8);
                    self.jmp(loop_l);
                    self.code.place(done_l);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(RCX, boff);
                    self.load_off(RDX, boff + 8);
                    self.mov_rr(10, 9);
                    self.shl_imm(10, 4);
                    self.store_indexed_disp(RCX, RDI, 10, 0, 0);
                    self.store_indexed_disp(RDX, RDI, 10, 0, 8);
                    // rax still holds the new list pointer (the
                    // copy loop never touches it), so the usual
                    // arg_push -> call sequence skips the slot
                    // load (1.0.14).
                    self.rax_cache = Some(pc);
                }
                Op::Call => {
                    let callee = &self.prog.functions[f.imm as usize];
                    let name = self.prog.function_name(callee).to_string();
                    let entry = callee.entry as usize;
                    let nparams = callee.params.len();
                    self.cmp_imm(13, self.prog.max_call_depth as i32);
                    let stub = self.frame_fail(
                        pc,
                        &format!(
                            "call depth limit exceeded (max_call_depth={}) calling {name}",
                            self.prog.max_call_depth
                        ),
                    );
                    self.jcc(CC_AE, stub);
                    let stub = self.frame_fail(
                        pc,
                        &format!(
                            "call budget exceeded (call_budget={}) calling {name}",
                            self.prog.call_budget
                        ),
                    );
                    self.budget_count(stub);
                    if nparams == 0 {
                        self.xor_rr(RDI, RDI);
                    } else {
                        self.load_operand(RDI, seg, pc, f.a);
                    }
                    // Plain calls have no captures; rsi is only
                    // read (and stored) when the callee captures.
                    if self.plan.seg_has_capture[f.imm as usize] {
                        self.xor_rr(RSI, RSI);
                    }
                    self.inc_reg(13);
                    let _ = entry;
                    let target = self.seg_entry_labels[f.imm as usize];
                    self.call(target);
                    self.dec_reg(13);
                    if matches!(lane, Lane::I64 | Lane::F64 | Lane::Bool) {
                        self.store_result(seg, pc, RAX);
                    } else {
                        self.store_result2(seg, pc, RAX, RDX);
                    }
                }
                Op::Return => {
                    self.load_operand(RAX, seg, pc, f.a);
                    if matches!(lane, Lane::I64 | Lane::F64 | Lane::Bool) {
                        // rdx is read after a scalar return only by
                        // a closure caller's pair store; plain
                        // callers store rax alone.
                        if self
                            .seg(seg)
                            .func
                            .is_some_and(|fi| self.plan.closure_targeted[fi])
                        {
                            self.xor_rr(RDX, RDX);
                        }
                    } else {
                        self.load_operand_len(RDX, seg, f.a);
                    }
                    self.jmp(epilogue);
                }
                // Phase 7 inline ops (x86_64).
                Op::Capture => {
                    // cmp qword [rbx+8], 0 ; je fail
                    self.rex(true, false, false, false);
                    self.code.emit(&[0x83, 0x7b, 8, 0]);
                    let stub = self.frame_fail(pc, "capture not supplied");
                    self.jcc(CC_E, stub);
                    self.load_off(RAX, 8);
                    self.load_base_disp(RCX, RAX, f.imm * 16);
                    self.load_base_disp(RDX, RAX, f.imm * 16 + 8);
                    self.store_result2(seg, pc, RCX, RDX);
                }
                Op::ClosureNew => {
                    let ncapt = self.prog.functions[f.imm as usize].captures.len();
                    if ncapt > 0 {
                        self.check_valid(seg, pc, f.a);
                    }
                    self.mov_imm64(RDI, (16 + ncapt * 16) as u64);
                    self.call(self.alloc);
                    let off = self.seg(seg).slot_off(pc);
                    self.store_off(RAX, off);
                    self.store_imm_off(off + 8, ncapt as i32);
                    self.set_valid(seg, pc);
                    self.mov_imm64(RCX, f.imm as u64);
                    self.store_base_disp(RCX, RAX, 0);
                    self.mov_imm64(RCX, ncapt as u64);
                    self.store_base_disp(RCX, RAX, 8);
                    if ncapt > 0 {
                        let aoff = self.seg(seg).slot_off(f.a as usize);
                        self.load_off(RSI, aoff); // capture list
                        for i in 0..ncapt as i32 {
                            self.load_base_disp(RCX, RSI, i * 16);
                            self.load_base_disp(RDX, RSI, i * 16 + 8);
                            self.store_base_disp(RCX, RAX, 16 + i * 16);
                            self.store_base_disp(RDX, RAX, 16 + i * 16 + 8);
                        }
                    }
                }
                Op::CallClosure => {
                    self.check_valid(seg, pc, f.a);
                    self.check_valid(seg, pc, f.b);
                    self.cmp_imm(13, self.prog.max_call_depth as i32);
                    let stub = self.frame_fail(
                        pc,
                        &format!(
                            "call depth limit exceeded (max_call_depth={}) calling closure",
                            self.prog.max_call_depth
                        ),
                    );
                    self.jcc(CC_AE, stub);
                    let stub = self.frame_fail(
                        pc,
                        &format!(
                            "call budget exceeded (call_budget={}) calling closure",
                            self.prog.call_budget
                        ),
                    );
                    self.budget_count(stub);
                    // Argument list with the single i64 argument.
                    self.mov_imm64(RDI, 128);
                    self.call(self.alloc);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(RCX, boff);
                    self.store_base_disp(RCX, RAX, 0);
                    self.xor_rr(RCX, RCX);
                    self.store_base_disp(RCX, RAX, 8);
                    // Park closure ptr / arg ptr in the result slot
                    // (rbx survives the call; registers do not).
                    let off = self.seg(seg).slot_off(pc);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(RCX, aoff);
                    self.store_off(RCX, off);
                    self.store_off(RAX, off + 8);
                    self.set_valid(seg, pc);
                    // Dispatch on the closure's function index.
                    self.load_off(RAX, off);
                    self.load_base_disp(RCX, RAX, 0);
                    let done = self.code.label();
                    for (fi, func) in self.prog.functions.iter().enumerate() {
                        if func.params != [crate::Lane::I64] || func.ret != crate::Lane::I64 {
                            continue;
                        }
                        let next = self.code.label();
                        self.cmp_imm(RCX, fi as i32);
                        self.jcc(CC_NE, next);
                        self.load_off(RDI, off + 8);
                        self.load_off(RSI, off);
                        self.add_imm(RSI, 16); // captures follow the header
                        self.inc_reg(13);
                        let target = self.seg_entry_labels[fi];
                        self.call(target);
                        self.dec_reg(13);
                        self.jmp(done);
                        self.code.place(next);
                    }
                    let stub = self.frame_fail(pc, "invalid closure value");
                    self.jmp(stub);
                    self.code.place(done);
                    self.store_result2(seg, pc, RAX, RDX);
                }
                Op::GlobalGet => {
                    self.lea_label(RAX, self.data_label);
                    let off = GLOBALS_OFF + f.imm * 16;
                    self.load_base_disp(RCX, RAX, off);
                    self.load_base_disp(RDX, RAX, off + 8);
                    self.store_result2(seg, pc, RCX, RDX);
                }
                Op::GlobalSet => {
                    self.check_valid(seg, pc, f.a);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(RCX, aoff);
                    self.load_off(RDX, aoff + 8);
                    self.lea_label(RAX, self.data_label);
                    let off = GLOBALS_OFF + f.imm * 16;
                    self.store_base_disp(RCX, RAX, off);
                    self.store_base_disp(RDX, RAX, off + 8);
                    self.store_result2(seg, pc, RCX, RDX);
                }
                Op::ResultOk | Op::ResultErr => {
                    self.check_valid(seg, pc, f.a);
                    self.mov_imm64(RDI, 32);
                    self.call(self.alloc);
                    let off = self.seg(seg).slot_off(pc);
                    self.store_off(RAX, off);
                    self.store_imm_off(off + 8, 0);
                    self.set_valid(seg, pc);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    if f.op == Op::ResultOk {
                        self.mov_imm64(RCX, 1);
                        self.store_base_disp(RCX, RAX, 0);
                        self.load_off(RCX, aoff);
                        self.store_base_disp(RCX, RAX, 8);
                        self.xor_rr(RCX, RCX);
                        self.store_base_disp(RCX, RAX, 16);
                        self.store_base_disp(RCX, RAX, 24);
                    } else {
                        self.xor_rr(RCX, RCX);
                        self.store_base_disp(RCX, RAX, 0);
                        self.store_base_disp(RCX, RAX, 8);
                        self.load_off(RCX, aoff);
                        self.load_off(RDX, aoff + 8);
                        self.store_base_disp(RCX, RAX, 16);
                        self.store_base_disp(RDX, RAX, 24);
                    }
                }
                Op::ResultIsOk => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_base_disp(RCX, RAX, 0);
                    self.store_result(seg, pc, RCX);
                }
                Op::ResultUnwrap => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_base_disp(RCX, RAX, 0);
                    self.test_rr(RCX, RCX);
                    let ok = self.code.label();
                    self.jcc(CC_NE, ok);
                    // Err: print prefix + message + newline, exit 1.
                    self.load_base_disp(8, RAX, 16);
                    self.load_base_disp(9, RAX, 24);
                    let prefix = format!("pmd runtime error: frame {pc}: result_unwrap on Err: ");
                    let label = self.pool.blob(&mut self.code, prefix.as_bytes());
                    self.lea_label(RSI, label);
                    self.mov_imm64(RDX, prefix.len() as u64);
                    self.mov_imm64(RDI, 2);
                    self.call(self.write_all);
                    self.mov_rr(RSI, 8);
                    self.mov_rr(RDX, 9);
                    self.mov_imm64(RDI, 2);
                    self.call(self.write_all);
                    let nl = self.pool.blob(&mut self.code, b"\n");
                    self.lea_label(RSI, nl);
                    self.mov_imm64(RDX, 1);
                    self.mov_imm64(RDI, 2);
                    self.call(self.write_all);
                    self.jmp(self.exit_fail);
                    self.code.place(ok);
                    self.load_base_disp(RCX, RAX, 8);
                    self.store_result(seg, pc, RCX);
                }
                Op::ResultTry => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_base_disp(RCX, RAX, 0);
                    self.test_rr(RCX, RCX);
                    let ok = self.code.label();
                    self.jcc(CC_NE, ok);
                    self.xor_rr(RDX, RDX);
                    self.jmp(epilogue); // return the Err result as-is
                    self.code.place(ok);
                    self.load_base_disp(RCX, RAX, 8);
                    self.store_result(seg, pc, RCX);
                }
                Op::ResultUnwrapOr => {
                    self.check_valid(seg, pc, f.b);
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_base_disp(RCX, RAX, 0);
                    self.test_rr(RCX, RCX);
                    let use_default = self.code.label();
                    self.jcc(CC_E, use_default);
                    self.load_base_disp(RCX, RAX, 8);
                    let done = self.code.label();
                    self.jmp(done);
                    self.code.place(use_default);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(RCX, boff);
                    self.code.place(done);
                    self.store_result(seg, pc, RCX);
                }
                Op::ResultErrMsg => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_base_disp(RCX, RAX, 0);
                    self.test_rr(RCX, RCX);
                    let empty = self.code.label();
                    self.jcc(CC_NE, empty);
                    self.load_base_disp(RCX, RAX, 16);
                    self.load_base_disp(RDX, RAX, 24);
                    let done = self.code.label();
                    self.jmp(done);
                    self.code.place(empty);
                    let label = self.pool.blob(&mut self.code, b"");
                    self.lea_label(RCX, label);
                    self.xor_rr(RDX, RDX);
                    self.code.place(done);
                    self.store_result2(seg, pc, RCX, RDX);
                }
                Op::AddF | Op::SubF | Op::MulF | Op::DivF => {
                    let opcode = match f.op {
                        Op::AddF => 0x58,
                        Op::SubF => 0x5c,
                        Op::MulF => 0x59,
                        _ => 0x5e,
                    };
                    if lane == Lane::F64 {
                        self.check_valid(seg, pc, f.a);
                        self.check_valid(seg, pc, f.b);
                        self.load_f_operand(0, seg, pc, f.a);
                        self.load_f_operand(1, seg, pc, f.b);
                        self.sse_op(opcode, 0, 1);
                        self.store_f_result(seg, pc, 0);
                    } else {
                        self.vec_binop_f(seg, pc, opcode);
                    }
                }
                Op::NegF => {
                    if lane == Lane::F64 {
                        self.load_operand(RAX, seg, pc, f.a);
                        self.mov_imm64(RCX, 0x8000_0000_0000_0000);
                        self.xor_rr(RAX, RCX);
                        self.store_result(seg, pc, RAX);
                    } else {
                        self.vec_neg(seg, pc);
                    }
                }
                Op::AddI | Op::SubI | Op::MulI => {
                    self.load_operand(RAX, seg, pc, f.a);
                    if let Some(imm) = self.const_i64_imm(f.b) {
                        // Immediate folding (1.0.12): no slot load.
                        self.check_valid(seg, pc, f.b);
                        match f.op {
                            Op::AddI => self.add_imm(RAX, imm),
                            Op::SubI => self.sub_imm(RAX, imm),
                            _ => {
                                self.rex(true, false, false, false);
                                self.code.emit(&[0x69]);
                                self.modrm(3, RAX, RAX);
                                self.code.emit(&imm.to_le_bytes());
                            }
                        }
                    } else {
                        self.load_operand(RCX, seg, pc, f.b);
                        match f.op {
                            Op::AddI => self.add_rr(RAX, RCX),
                            Op::SubI => self.sub_rr(RAX, RCX),
                            _ => self.imul_rr(RAX, RCX),
                        }
                    }
                    let stub = self.frame_fail(pc, "integer overflow");
                    self.jcc(CC_O, stub);
                    self.store_result(seg, pc, RAX);
                }
                Op::DivI => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_operand(RCX, seg, pc, f.b);
                    self.test_rr(RCX, RCX);
                    let stub = self.frame_fail(pc, "integer division by zero");
                    self.jcc(CC_E, stub);
                    self.cmp_imm(RCX, -1);
                    let ok = self.code.label();
                    self.jcc(CC_NE, ok);
                    self.mov_imm64(RDX, i64::MIN as u64);
                    self.cmp_rr(RAX, RDX);
                    let stub = self.frame_fail(pc, "integer overflow");
                    self.jcc(CC_E, stub);
                    self.code.place(ok);
                    self.code.emit(&[0x48, 0x99]); // cqo
                    self.rex(true, false, false, false);
                    self.code.emit(&[0xf7]);
                    self.modrm(3, 7, RCX); // idiv rcx
                    self.store_result(seg, pc, RAX);
                }
                Op::CmpGtF | Op::CmpLtF | Op::CmpEqF => {
                    if lane == Lane::Bool {
                        self.check_valid(seg, pc, f.a);
                        self.check_valid(seg, pc, f.b);
                        if self.plan.dead_result.contains(&pc) {
                            self.rax_cache = None;
                        } else if self.plan.cmp_jump.contains(&pc) {
                            // Fused jump_if_false: branch directly
                            // on comisd flags. NaN sets CF/ZF/PF,
                            // so gt/lt are false under JBE and eq
                            // is false under JP or JNE.
                            self.load_f_operand(0, seg, pc, f.a);
                            self.load_f_operand(1, seg, pc, f.b);
                            match f.op {
                                Op::CmpLtF => self.comisd(1, 0),
                                _ => self.comisd(0, 1),
                            }
                            self.step_count_preserving_flags();
                            let target =
                                self.target_label(seg, self.prog.frames[pc + 1].imm as usize);
                            if f.op == Op::CmpEqF {
                                self.jcc(CC_P, target);
                                self.jcc(CC_NE, target);
                            } else {
                                self.jcc(CC_BE, target);
                            }
                            self.rax_cache = None;
                        } else {
                            self.load_f_operand(0, seg, pc, f.a);
                            self.load_f_operand(1, seg, pc, f.b);
                            self.emit_cmp_f(f.op);
                            self.store_result(seg, pc, RAX);
                        }
                    } else {
                        self.vec_cmp_f(seg, pc, f.op);
                    }
                }
                Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                    if self.plan.dead_result.contains(&pc) {
                        self.check_valid(seg, pc, f.a);
                        self.check_valid(seg, pc, f.b);
                        self.rax_cache = None;
                    } else {
                        self.load_operand(RAX, seg, pc, f.a);
                        if let Some(imm) = self.const_i64_imm(f.b) {
                            self.check_valid(seg, pc, f.b);
                            self.cmp_imm(RAX, imm);
                        } else {
                            self.load_operand(RCX, seg, pc, f.b);
                            self.cmp_rr(RAX, RCX);
                        }
                        if self.plan.cmp_jump.contains(&pc) {
                            // Fused jump_if_false: branch on the
                            // inverse condition; neither result
                            // slot is stored (nothing reads them).
                            self.step_count_preserving_flags();
                            let target =
                                self.target_label(seg, self.prog.frames[pc + 1].imm as usize);
                            let cc = match f.op {
                                Op::CmpGtI => CC_LE,
                                Op::CmpLtI => CC_GE,
                                _ => CC_NE,
                            };
                            self.jcc(cc, target);
                            self.rax_cache = None;
                        } else {
                            let cc = match f.op {
                                Op::CmpGtI => CC_G,
                                Op::CmpLtI => CC_L,
                                _ => CC_E,
                            };
                            self.setcc(0, cc);
                            self.movzx_rax_al();
                            self.store_result(seg, pc, RAX);
                        }
                    }
                }
                Op::Select => {
                    if lane == Lane::VecF64 {
                        self.vec_select(seg, pc);
                    } else {
                        self.load_operand(RCX, seg, pc, f.a);
                        self.check_valid(seg, pc, f.b);
                        self.check_valid(seg, pc, f.imm);
                        let boff = self.seg(seg).slot_off(f.b as usize);
                        let eoff = self.seg(seg).slot_off(f.imm as usize);
                        self.load_off(RAX, boff);
                        self.load_off(RDX, boff + 8);
                        self.load_off(8, eoff);
                        self.load_off(9, eoff + 8);
                        self.test_rr(RCX, RCX);
                        self.cmov(CC_E, RAX, 8);
                        self.cmov(CC_E, RDX, 9);
                        self.store_result2(seg, pc, RAX, RDX);
                    }
                }
                Op::SelectZero => {
                    if lane == Lane::VecF64 {
                        self.vec_select_zero(seg, pc);
                    } else {
                        self.load_operand(RAX, seg, pc, f.a);
                        self.check_valid(seg, pc, f.b);
                        self.load_f_operand(0, seg, pc, f.b);
                        self.test_rr(RAX, RAX);
                        let keep = self.code.label();
                        self.jcc(CC_NE, keep);
                        self.xorps(0, 0);
                        self.code.place(keep);
                        self.store_f_result(seg, pc, 0);
                    }
                }
                Op::ReduceSum => self.reduce_sum(seg, pc),
                Op::ReduceCount => self.reduce_count(seg, pc),
                Op::AssertFinite => {
                    if lane == Lane::F64 {
                        self.load_operand(RAX, seg, pc, f.a);
                        self.mov_rr(RCX, RAX);
                        self.mov_imm64(RDX, 0x7ff0_0000_0000_0000);
                        self.and_rr(RCX, RDX);
                        self.cmp_rr(RCX, RDX);
                        let stub = self.frame_fail(pc, "assert_finite contract violated");
                        self.jcc(CC_E, stub);
                        self.store_result(seg, pc, RAX);
                    } else {
                        self.vec_assert_finite(seg, pc);
                    }
                }
                Op::PrintF => self.emit_rt_call(seg, pc),
                Op::PrintI => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.call(self.print_i);
                    self.copy_operand(seg, pc, f.a);
                }
                Op::PrintBool => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.call(self.print_bool);
                    self.copy_operand(seg, pc, f.a);
                }
                Op::JumpIfFalse => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.store_result_maybe_dead(seg, pc, RAX);
                    self.test_rr(RAX, RAX);
                    let target = self.target_label(seg, f.imm as usize);
                    self.jcc(CC_E, target);
                }
                Op::LoopStart => {
                    let (depth, end_pc) = self.plan.loop_start[&pc];
                    self.load_operand(RAX, seg, pc, f.a);
                    self.test_rr(RAX, RAX);
                    let stub = self.frame_fail(pc, "loop count out of allowed range");
                    self.jcc(CC_S, stub);
                    self.cmp_imm(RAX, MAX_LOOP_ITERATIONS as i32);
                    let stub = self.frame_fail(pc, "loop count out of allowed range");
                    self.jcc(CC_G, stub);
                    self.store_result_maybe_dead(seg, pc, RAX);
                    let loff = self.seg(seg).loop_off(depth);
                    self.store_off(RAX, loff);
                    // Index state is maintained only when a
                    // loop_index reads it or the loop_end result
                    // (final index + 1) is used.
                    if self.plan.loops_with_index.contains(&pc)
                        || !self.plan.dead_result.contains(&end_pc)
                    {
                        self.store_imm_off(loff + 8, 0);
                    }
                    self.test_rr(RAX, RAX);
                    let target = self.target_label(seg, end_pc + 1);
                    self.jcc(CC_E, target);
                }
                Op::LoopEnd => {
                    let (depth, start_pc) = self.plan.loop_end[&pc];
                    let loff = self.seg(seg).loop_off(depth);
                    let keep_index = self.plan.loops_with_index.contains(&start_pc)
                        || !self.plan.dead_result.contains(&pc);
                    self.load_off(RAX, loff);
                    self.dec_reg(RAX);
                    self.store_off(RAX, loff);
                    self.test_rr(RAX, RAX);
                    let done = self.code.label();
                    self.jcc(CC_LE, done);
                    if keep_index {
                        self.load_off(RCX, loff + 8);
                        self.inc_reg(RCX);
                        self.store_off(RCX, loff + 8);
                        self.store_result_maybe_dead(seg, pc, RCX);
                    } else {
                        self.rax_cache = None;
                    }
                    let target = self.frame_labels[start_pc + 1];
                    self.jmp(target);
                    self.code.place(done);
                    if keep_index {
                        self.load_off(RCX, loff + 8);
                        self.inc_reg(RCX);
                        self.store_result_maybe_dead(seg, pc, RCX);
                    } else {
                        self.rax_cache = None;
                    }
                }
                Op::LoopIndex => {
                    let depth = self.plan.loop_index_depth[&pc];
                    let loff = self.seg(seg).loop_off(depth);
                    self.load_off(RAX, loff + 8);
                    self.store_result(seg, pc, RAX);
                }
                Op::LoadArena => self.load_arena(seg, pc),
                Op::ArrayI64New | Op::ArrayF64New => self.array_new(seg, pc),
                Op::ArrayLen => {
                    self.check_valid(seg, pc, f.a);
                    self.load_operand_len(RAX, seg, f.a);
                    self.store_result(seg, pc, RAX);
                }
                Op::ArrayI64Get | Op::ArrayF64Get => {
                    self.check_valid(seg, pc, f.a);
                    self.load_operand(RAX, seg, pc, f.b);
                    self.load_operand_len(RCX, seg, f.a);
                    self.cmp_rr(RAX, RCX);
                    let stub = self.frame_fail(pc, "array index out of bounds");
                    self.jcc(CC_AE, stub);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(RDX, aoff);
                    self.load_indexed(RCX, RDX, RAX, 3);
                    self.store_result(seg, pc, RCX);
                }
                Op::ArrayI64Set | Op::ArrayF64Set => self.array_set(seg, pc),
                Op::I64ToF64 => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.code.emit(&[0xf2, 0x48, 0x0f, 0x2a, 0xc0]); // cvtsi2sd xmm0,rax
                    self.store_f_result(seg, pc, 0);
                }
                Op::F64ToI64 => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.mov_rr(RCX, RAX);
                    self.mov_imm64(RDX, 0x7ff0_0000_0000_0000);
                    self.and_rr(RCX, RDX);
                    self.cmp_rr(RCX, RDX);
                    let stub = self.frame_fail(pc, "f64_to_i64: value is out of i64 range");
                    self.jcc(CC_E, stub);
                    self.movsd_load_off(0, self.seg(seg).slot_off(f.a as usize));
                    self.f64_const(1, -9223372036854775808.0);
                    self.comisd(0, 1);
                    let stub = self.frame_fail(pc, "f64_to_i64: value is out of i64 range");
                    self.jcc(CC_B, stub);
                    self.f64_const(1, 9223372036854775808.0);
                    self.comisd(0, 1);
                    let stub = self.frame_fail(pc, "f64_to_i64: value is out of i64 range");
                    self.jcc(CC_AE, stub);
                    self.code.emit(&[0xf2, 0x48, 0x0f, 0x2c, 0xc0]); // cvttsd2si rax,xmm0
                    self.store_result(seg, pc, RAX);
                }
                Op::NotBool => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.imm32_op(6, RAX, 1); // xor rax,1
                    self.store_result(seg, pc, RAX);
                }
                Op::AndBool | Op::OrBool => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_operand(RCX, seg, pc, f.b);
                    if f.op == Op::AndBool {
                        self.and_rr(RAX, RCX);
                    } else {
                        self.or_rr(RAX, RCX);
                    }
                    self.store_result(seg, pc, RAX);
                }
                // Inline host ops (1.0.12, x86_64 Linux): the common
                // string/JSON accessors no longer pay the runtime
                // context setup + call. Error paths fall back to
                // the embedded runtime so messages stay identical.
                // Windows rejects these opcodes before codegen.
                Op::ConstStr | Op::ConstBytes if !self.windows => {
                    let bytes = self.prog.strings[f.imm as usize].clone();
                    let label = self.pool.blob(&mut self.code, &bytes);
                    self.lea_label(RAX, label);
                    self.mov_imm64(RDX, bytes.len() as u64);
                    self.store_result2(seg, pc, RAX, RDX);
                }
                Op::StrLen | Op::BytesLen if !self.windows => {
                    self.check_valid(seg, pc, f.a);
                    self.load_operand_len(RAX, seg, f.a);
                    self.store_result(seg, pc, RAX);
                }
                Op::StrSlice | Op::BytesSlice if !self.windows => {
                    self.check_valid(seg, pc, f.a);
                    self.check_valid(seg, pc, f.b);
                    self.check_valid(seg, pc, f.imm);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(RAX, aoff); // ptr
                    self.load_off(RCX, aoff + 8); // len
                    self.load_operand(RDX, seg, pc, f.b); // lo
                    self.load_operand(8, seg, pc, f.imm); // hi
                    let rt_l = self.code.label();
                    let done_l = self.code.label();
                    self.test_rr(RDX, RDX);
                    self.jcc(CC_S, rt_l);
                    self.cmp_rr(8, RDX);
                    self.jcc(CC_L, rt_l);
                    self.cmp_rr(8, RCX);
                    self.jcc(CC_G, rt_l);
                    if f.op == Op::StrSlice {
                        // Char-boundary checks (byte & 0xc0 != 0x80).
                        for idx in [RDX, 8] {
                            let ok_l = self.code.label();
                            self.cmp_rr(idx, RCX);
                            self.jcc(CC_E, ok_l);
                            // movzx r9d, byte [rax + idx]
                            self.rex(false, true, idx >= 8, false); // REX.R for r9
                            self.code.emit(&[0x0f, 0xb6]);
                            self.modrm(0, 9, RSP);
                            self.code.emit(&[((idx & 7) << 3) | RAX]);
                            self.and_imm(9, 0xc0);
                            self.cmp_imm(9, 0x80);
                            self.jcc(CC_E, rt_l);
                            self.code.place(ok_l);
                        }
                    }
                    self.add_rr(RAX, RDX);
                    self.mov_rr(RDX, 8);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(RCX, boff);
                    self.sub_rr(RDX, RCX);
                    self.store_result2(seg, pc, RAX, RDX);
                    self.jmp(done_l);
                    self.code.place(rt_l);
                    self.emit_rt_call(seg, pc);
                    self.code.place(done_l);
                    self.rax_cache = None;
                }
                Op::StrConcat | Op::BytesConcat if !self.windows => {
                    self.check_valid(seg, pc, f.a);
                    self.check_valid(seg, pc, f.b);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(8, aoff + 8);
                    self.load_off(9, boff + 8);
                    self.mov_rr(10, 8);
                    self.add_rr(10, 9); // total
                    let rt_l = self.code.label();
                    let done_l = self.code.label();
                    self.cmp_imm(10, crate::MAX_STRING_BYTES as i32);
                    self.jcc(CC_A, rt_l);
                    self.mov_rr(RDI, 10);
                    self.call(self.alloc); // rax = dst, clobbers rax/rdi
                    self.mov_rr(11, RAX);
                    self.mov_rr(RDI, RAX);
                    self.load_off(RSI, aoff);
                    self.mov_rr(RCX, 8);
                    self.emit_copy();
                    self.load_off(RSI, boff);
                    self.mov_rr(RCX, 9);
                    self.emit_copy();
                    self.mov_rr(RAX, 11);
                    self.mov_rr(RDX, 10);
                    self.store_result2(seg, pc, RAX, RDX);
                    self.jmp(done_l);
                    self.code.place(rt_l);
                    self.emit_rt_call(seg, pc);
                    self.code.place(done_l);
                    self.rax_cache = None;
                }
                Op::StrIndexOf if !self.windows => {
                    self.check_valid(seg, pc, f.a);
                    self.check_valid(seg, pc, f.b);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(RAX, aoff); // hay ptr
                    self.load_off(RCX, aoff + 8); // hay len
                    self.load_off(RDX, boff); // needle ptr
                    self.load_off(8, boff + 8); // needle len
                                                // r9 = i, result in rax at the end via r9 / -1.
                    self.xor_rr(9, 9);
                    let found_l = self.code.label();
                    let notfound_l = self.code.label();
                    let done_l = self.code.label();
                    self.test_rr(8, 8);
                    self.jcc(CC_E, found_l); // empty needle at 0
                    self.cmp_rr(8, RCX);
                    self.jcc(CC_G, notfound_l);
                    let outer_l = self.code.label();
                    self.code.place(outer_l);
                    // if i + needle_len > hay_len: not found
                    self.mov_rr(10, 9);
                    self.add_rr(10, 8);
                    self.cmp_rr(10, RCX);
                    self.jcc(CC_G, notfound_l);
                    // compare needle at hay + i (repe cmpsb)
                    self.mov_rr(RSI, RDX);
                    self.mov_rr(RDI, RAX);
                    self.add_rr(RDI, 9);
                    self.mov_rr(11, RCX);
                    self.mov_rr(RCX, 8);
                    self.code.emit(&[0xf3, 0xa6]); // repe cmpsb
                    self.mov_rr(RCX, 11);
                    self.jcc(CC_E, found_l);
                    self.inc_reg(9);
                    self.jmp(outer_l);
                    self.code.place(notfound_l);
                    self.mov_imm64(RAX, u64::MAX); // -1
                    self.jmp(done_l);
                    self.code.place(found_l);
                    self.mov_rr(RAX, 9);
                    self.code.place(done_l);
                    self.store_result(seg, pc, RAX);
                }
                Op::JsonLen if !self.windows => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_base_disp(RCX, RAX, 0); // tag
                    let rt_l = self.code.label();
                    let done_l = self.code.label();
                    self.cmp_imm(RCX, 3);
                    self.jcc(CC_B, rt_l);
                    self.cmp_imm(RCX, 5);
                    self.jcc(CC_A, rt_l);
                    self.load_base_disp(RAX, RAX, 16);
                    self.store_result(seg, pc, RAX);
                    self.jmp(done_l);
                    self.code.place(rt_l);
                    self.emit_rt_call(seg, pc);
                    self.code.place(done_l);
                    self.rax_cache = None;
                }
                Op::JsonAt if !self.windows => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_operand(RCX, seg, pc, f.b); // idx
                    let rt_l = self.code.label();
                    let done_l = self.code.label();
                    self.load_base_disp(RDX, RAX, 0);
                    self.cmp_imm(RDX, 4); // ARR
                    self.jcc(CC_NE, rt_l);
                    self.test_rr(RCX, RCX);
                    self.jcc(CC_S, rt_l);
                    self.load_base_disp(RDX, RAX, 16); // len
                    self.cmp_rr(RCX, RDX);
                    self.jcc(CC_AE, rt_l);
                    self.load_base_disp(RAX, RAX, 8); // items
                    self.load_indexed(RAX, RAX, RCX, 3);
                    self.store_result(seg, pc, RAX);
                    self.jmp(done_l);
                    self.code.place(rt_l);
                    self.emit_rt_call(seg, pc);
                    self.code.place(done_l);
                    self.rax_cache = None;
                }
                Op::JsonGet if !self.windows => {
                    self.load_operand(RAX, seg, pc, f.a); // node
                    let rt_l = self.code.label();
                    let done_l = self.code.label();
                    self.load_base_disp(RCX, RAX, 0);
                    self.cmp_imm(RCX, 5); // OBJ
                    self.jcc(CC_NE, rt_l);
                    // r8 = entries, r9 = count, r10 = i
                    self.load_base_disp(8, RAX, 8);
                    self.load_base_disp(9, RAX, 16);
                    self.xor_rr(10, 10);
                    let loop_l = self.code.label();
                    let found_l = self.code.label();
                    let missing_l = self.code.label();
                    self.code.place(loop_l);
                    self.cmp_rr(10, 9);
                    self.jcc(CC_AE, missing_l);
                    // r11 = entries + i*24
                    self.mov_rr(11, 10);
                    self.add_rr(11, 10);
                    self.add_rr(11, 10);
                    self.shl_imm(11, 3);
                    self.add_rr(11, 8);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(RCX, boff + 8); // key len
                    self.load_base_disp(RDX, 11, 8); // entry key len
                    let next_l = self.code.label();
                    self.cmp_rr(RCX, RDX);
                    self.jcc(CC_NE, next_l);
                    self.load_base_disp(RSI, 11, 0);
                    self.load_off(RDI, boff);
                    self.code.emit(&[0xf3, 0xa6]); // repe cmpsb
                    self.jcc(CC_E, found_l);
                    self.code.place(next_l);
                    self.inc_reg(10);
                    self.jmp(loop_l);
                    self.code.place(found_l);
                    self.load_base_disp(RAX, 11, 16);
                    self.store_result(seg, pc, RAX);
                    self.jmp(done_l);
                    self.code.place(missing_l);
                    // Allocate a null node (tag 0, depth 1).
                    self.mov_imm64(RDI, 32);
                    self.call(self.alloc);
                    self.xor_rr(RCX, RCX);
                    self.store_base_disp(RCX, RAX, 0);
                    self.store_base_disp(RCX, RAX, 8);
                    self.store_base_disp(RCX, RAX, 16);
                    self.mov_imm64(RCX, 1);
                    self.store_base_disp(RCX, RAX, 24);
                    self.store_result(seg, pc, RAX);
                    self.jmp(done_l);
                    self.code.place(rt_l);
                    self.emit_rt_call(seg, pc);
                    self.code.place(done_l);
                    self.rax_cache = None;
                }
                op if aot_rt_op(op) => self.emit_rt_call(seg, pc),
                _ => unreachable!("every opcode is inline or runtime"),
            }
        }

        /// Host-operation frame: fill the runtime context in the
        /// data page and call the embedded native runtime (pmd_rt).
        /// Context layout is documented in runtime/pmd_rt.rs; the
        /// heap cursor syncs through ctx[1] because the runtime
        /// allocates from the same bump heap (r15 here).
        fn emit_rt_call(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            let (use_a, use_b, use_c) = rt_operand_fields(f.op);
            let use_a = use_a && f.a >= 0;
            if use_a {
                self.check_valid(seg, pc, f.a);
            }
            if use_b {
                self.check_valid(seg, pc, f.b);
            }
            if use_c {
                self.check_valid(seg, pc, f.imm);
            }
            // rax = ctx (data page); ctx[1] = heap cursor (r15)
            self.lea_label(RAX, self.data_label);
            self.store_base_disp(15, RAX, 8);
            // ctx[3] = opcode, ctx[4] = frame index. Both fit
            // u32 and their upper halves are never written by
            // anyone (the data page starts zeroed), so dword
            // immediate stores suffice.
            if pc <= u32::MAX as usize {
                for (disp, val) in [(24u8, rt_op_code(f.op) as u32), (32, pc as u32)] {
                    self.code.emit(&[0xc7, 0x40, disp]);
                    self.code.emit(&val.to_le_bytes());
                }
            } else {
                self.mov_imm64(RCX, rt_op_code(f.op));
                self.store_base_disp(RCX, RAX, 24);
                self.mov_imm64(RCX, pc as u64);
                self.store_base_disp(RCX, RAX, 32);
            }
            // ctx[5] = destination slot address
            let dst_off = self.seg(seg).slot_off(pc);
            self.rex(true, false, false, false);
            self.code.emit(&[0x8d]);
            self.modrm(2, RCX, RBX);
            self.code.emit(&dst_off.to_le_bytes()); // lea rcx,[rbx+dst]
            self.store_base_disp(RCX, RAX, 40);
            // ctx[6..9] = operand slot addresses. ctx[6] is
            // always written (null when unused: the FFI handler
            // dereferences it before checking the argument
            // count); unused ctx[7]/ctx[8] are stale but unread,
            // like ctx[9..11] below.
            for (field, used, operand) in [(48, use_a, f.a), (56, use_b, f.b), (64, use_c, f.imm)] {
                if used {
                    let off = self.seg(seg).slot_off(operand as usize);
                    self.rex(true, false, false, false);
                    self.code.emit(&[0x8d]);
                    self.modrm(2, RCX, RBX);
                    self.code.emit(&off.to_le_bytes());
                } else if field == 48 {
                    self.xor_rr(RCX, RCX);
                } else {
                    continue;
                }
                self.store_base_disp(RCX, RAX, field);
            }
            // ctx[9..11] = constant pool pointer/length (const_str /
            // const_bytes only)
            if matches!(
                f.op,
                Op::ConstStr | Op::ConstBytes | Op::FfiCallI64 | Op::FfiCallStr
            ) {
                let bytes = self.prog.strings[f.imm as usize].clone();
                let label = self.pool.blob(&mut self.code, &bytes);
                self.lea_label(RCX, label);
                self.store_base_disp(RCX, RAX, 72);
                self.mov_imm64(RCX, bytes.len() as u64);
                self.store_base_disp(RCX, RAX, 80);
            }
            // Otherwise ctx[9..11] are stale but unread: the
            // runtime only reads them for const/FFI ops (1.0.12).
            // ctx[11..14] = dlopen/dlsym/dlerror from the GOT (FFI
            // dynamic binaries only; zero in static binaries).
            if matches!(
                f.op,
                Op::FfiCallI64
                    | Op::FfiCallStr
                    | Op::SqliteOpen
                    | Op::SqliteExec
                    | Op::SqliteQuery
                    | Op::SqliteClose
            ) {
                for (ctx_off, got_off) in [
                    (88, GOT_DLOPEN_OFF),
                    (96, GOT_DLSYM_OFF),
                    (104, GOT_DLERROR_OFF),
                ] {
                    self.load_base_disp(RCX, RAX, got_off);
                    self.store_base_disp(RCX, RAX, ctx_off);
                }
            }
            // Otherwise ctx[11..14] are stale but unread (1.0.12).
            // pmd_rt(ctx). The runtime is compiled code expecting
            // SysV stack alignment; segment frames keep rsp at
            // 8 (mod 16), so adjust around the call. It preserves
            // rbx/rbp/r12-r15 (callee-saved), which hold all AOT
            // state; the heap cursor is reloaded from ctx[1].
            self.mov_rr(RDI, RAX);
            self.sub_imm(RSP, 8);
            self.call(self.rt);
            self.add_imm(RSP, 8);
            self.lea_label(RAX, self.data_label);
            self.load_base_disp(15, RAX, 8);
            self.set_valid(seg, pc);
        }

        /// Compare xmm0 (a) with xmm1 (b); result bool in rax.
        /// NaN compares false for gt/lt/eq, matching the interpreter.
        fn emit_cmp_f(&mut self, op: Op) {
            match op {
                Op::CmpGtF => {
                    self.comisd(0, 1);
                    self.setcc(0, CC_A);
                }
                Op::CmpLtF => {
                    self.comisd(1, 0);
                    self.setcc(0, CC_A);
                }
                _ => {
                    self.comisd(0, 1);
                    self.setcc(0, CC_E);
                    self.setcc(1, 11); // setnp cl (PF=0: not NaN)
                    self.code.emit(&[0x20, 0xc8]); // and al,cl
                }
            }
            self.movzx_rax_al();
        }
    }

    impl<'a> Cx<'a> {
        /// Allocate result vector of `len_operand` length; on return rax =
        /// result pointer and the result slot is stored. `elem_bytes` is
        /// 8 for vec<f64>, 1 for vec<bool>.
        fn alloc_vec_result(&mut self, seg: usize, pc: usize, len_operand: i32, elem_bytes: u64) {
            self.load_operand_len(RDI, seg, len_operand);
            if elem_bytes == 8 {
                self.shl_imm(RDI, 3);
            }
            self.call(self.alloc);
            let off = self.seg(seg).slot_off(pc);
            self.store_off(RAX, off);
            self.load_operand_len(RCX, seg, len_operand);
            self.store_off(RCX, off + 8);
            self.set_valid(seg, pc);
        }
        fn check_vec_lens(&mut self, seg: usize, pc: usize, a: i32, b: i32) {
            self.load_operand_len(RAX, seg, a);
            self.load_operand_len(RCX, seg, b);
            self.cmp_rr(RAX, RCX);
            let stub = self.frame_fail(pc, "vector length mismatch");
            self.jcc(CC_NE, stub);
        }

        fn vec_binop_f(&mut self, seg: usize, pc: usize, opcode: u8) {
            let f = self.prog.frames[pc];
            let a_vec = self.plan.lanes[f.a as usize] == Lane::VecF64;
            let b_vec = self.plan.lanes[f.b as usize] == Lane::VecF64;
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            if a_vec && b_vec {
                self.check_vec_lens(seg, pc, f.a, f.b);
            }
            let len_op = if a_vec { f.a } else { f.b };
            self.alloc_vec_result(seg, pc, len_op, 8);
            // r8 = i, r9 = len, rax = result, rcx = a ptr, rdx = b ptr
            self.load_operand_len(9, seg, len_op);
            if a_vec {
                let off = self.seg(seg).slot_off(f.a as usize);
                self.load_off(RCX, off);
            }
            if b_vec {
                let off = self.seg(seg).slot_off(f.b as usize);
                self.load_off(RDX, off);
            }
            self.xor_rr(8, 8);
            // AVX2 path (1.0.6): 4-wide, unrolled x4, when the CPU
            // + OS support it and at least 4 elements remain; the
            // SSE2 loops below handle the rest and the fallback.
            // r10 = result ptr (the AVX2 check clobbers rax).
            self.mov_rr(10, RAX);
            let quad_l = self.code.label();
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.cmp_imm(9, 4);
            self.jcc(CC_B, quad_l);
            self.jcc_no_avx2(quad_l);
            if !a_vec {
                self.vbroadcast_off(4, self.seg(seg).slot_off(f.a as usize));
            }
            if !b_vec {
                self.vbroadcast_off(5, self.seg(seg).slot_off(f.b as usize));
            }
            let avx16_l = self.code.label();
            let avx4_l = self.code.label();
            self.code.place(avx16_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 16);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, avx4_l);
            for k in 0..4u8 {
                if k > 0 {
                    self.mov_rr(RSI, 8);
                    self.add_imm(RSI, (k * 4) as i32);
                }
                let idx = if k == 0 { 8 } else { RSI };
                let (src1, src2) = match (a_vec, b_vec) {
                    (true, true) => {
                        self.vmovupd_load_indexed(k, RCX, idx);
                        self.vmovupd_load_indexed(4 + k, RDX, idx);
                        (k, 4 + k)
                    }
                    (true, false) => {
                        self.vmovupd_load_indexed(k, RCX, idx);
                        (k, 5)
                    }
                    _ => {
                        self.vmovupd_load_indexed(k, RDX, idx);
                        (4, k)
                    }
                };
                self.vpacked_op(opcode, k, src1, src2);
                self.vmovupd_store_indexed(k, 10, idx);
            }
            self.add_imm(8, 16);
            self.jmp(avx16_l);
            self.code.place(avx4_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 4);
            self.cmp_rr(RSI, 9);
            let avx_done_l = self.code.label();
            self.jcc(CC_A, avx_done_l);
            let (src1, src2) = match (a_vec, b_vec) {
                (true, true) => {
                    self.vmovupd_load_indexed(0, RCX, 8);
                    self.vmovupd_load_indexed(1, RDX, 8);
                    (0, 1)
                }
                (true, false) => {
                    self.vmovupd_load_indexed(0, RCX, 8);
                    (0, 5)
                }
                _ => {
                    self.vmovupd_load_indexed(0, RDX, 8);
                    (4, 0)
                }
            };
            self.vpacked_op(opcode, 0, src1, src2);
            self.vmovupd_store_indexed(0, 10, 8);
            self.add_imm(8, 4);
            self.jmp(avx4_l);
            self.code.place(avx_done_l);
            self.vzeroupper();
            self.mov_rr(RAX, 10);
            self.jmp(pair_l);
            // Unrolled SSE2 loop: 4 pairs (8 f64) per iteration with
            // independent xmm accumulators for ILP (1.0.5), then the
            // pair loop and scalar tail below. Entry from the AVX2
            // path lands in pair_l with <4 elements left.
            self.code.place(quad_l);
            self.mov_rr(RAX, 10);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 8);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, pair_l);
            for k in 0..4u8 {
                if k > 0 {
                    self.mov_rr(RSI, 8);
                    self.add_imm(RSI, (k * 2) as i32);
                }
                let idx = if k == 0 { 8 } else { RSI };
                if a_vec {
                    self.movupd_load_indexed(k, RCX, idx);
                } else {
                    self.broadcast_off(k, self.seg(seg).slot_off(f.a as usize));
                }
                if b_vec {
                    self.movupd_load_indexed(4 + k, RDX, idx);
                } else {
                    self.broadcast_off(4 + k, self.seg(seg).slot_off(f.b as usize));
                }
                self.packed_op(opcode, k, 4 + k);
                self.movupd_store_indexed(k, RAX, idx);
            }
            self.add_imm(8, 8);
            self.jmp(quad_l);
            self.code.place(pair_l);
            self.pair_guard(RSI, tail_l);
            if a_vec {
                self.movupd_load_indexed(0, RCX, 8);
            } else {
                self.broadcast_off(0, self.seg(seg).slot_off(f.a as usize));
            }
            if b_vec {
                self.movupd_load_indexed(1, RDX, 8);
            } else {
                self.broadcast_off(1, self.seg(seg).slot_off(f.b as usize));
            }
            self.packed_op(opcode, 0, 1);
            self.movupd_store_indexed(0, RAX, 8);
            self.add_imm(8, 2);
            self.jmp(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            if a_vec {
                self.movsd_load_indexed(0, RCX, 8);
            } else {
                self.movsd_load_off(0, self.seg(seg).slot_off(f.a as usize));
            }
            if b_vec {
                self.movsd_load_indexed(1, RDX, 8);
            } else {
                self.movsd_load_off(1, self.seg(seg).slot_off(f.b as usize));
            }
            self.sse_op(opcode, 0, 1);
            self.movsd_store_indexed(0, RAX, 8);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
        }

        fn vec_cmp_f(&mut self, seg: usize, pc: usize, op: Op) {
            let f = self.prog.frames[pc];
            let a_vec = self.plan.lanes[f.a as usize] == Lane::VecF64;
            let b_vec = self.plan.lanes[f.b as usize] == Lane::VecF64;
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            if a_vec && b_vec {
                self.check_vec_lens(seg, pc, f.a, f.b);
            }
            let len_op = if a_vec { f.a } else { f.b };
            self.alloc_vec_result(seg, pc, len_op, 1);
            // rax = result; move to r10 because emit_cmp_f returns in
            // rax and clobbers rcx, so the a-vector pointer goes in r11
            self.mov_rr(10, RAX);
            self.load_operand_len(9, seg, len_op);
            if a_vec {
                let off = self.seg(seg).slot_off(f.a as usize);
                self.load_off(11, off);
            }
            if b_vec {
                let off = self.seg(seg).slot_off(f.b as usize);
                self.load_off(RDX, off);
            }
            self.xor_rr(8, 8);
            // AVX2 path (1.0.19): 4-wide vcmppd + vmovmskpd,
            // expand 4 mask bits to 4 bytes; SSE2 pair loop and
            // scalar tail below handle the rest / fallback.
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.cmp_imm(9, 4);
            self.jcc(CC_B, pair_l);
            self.jcc_no_avx2(pair_l);
            if !a_vec {
                self.vbroadcast_off(4, self.seg(seg).slot_off(f.a as usize));
            }
            if !b_vec {
                self.vbroadcast_off(5, self.seg(seg).slot_off(f.b as usize));
            }
            macro_rules! avx_cmp_block {
                ($idx:expr) => {{
                    let idx = $idx;
                    let src_a = if a_vec {
                        self.vmovupd_load_indexed(0, 11, idx);
                        0
                    } else {
                        4
                    };
                    let src_b = if b_vec {
                        self.vmovupd_load_indexed(1, RDX, idx);
                        1
                    } else {
                        5
                    };
                    // gt swaps operands (lt predicate); NaN false.
                    match op {
                        Op::CmpGtF => self.vcmppd(0, src_b, src_a, 1),
                        Op::CmpLtF => self.vcmppd(0, src_a, src_b, 1),
                        _ => self.vcmppd(0, src_a, src_b, 0),
                    }
                    self.vmovmskpd(RAX, 0);
                    // Expand bits 0..3 to bytes 0..3 in eax
                    // (scratch rcx/rdi; idx may be rsi).
                    self.mov_rr(RCX, RAX);
                    self.and_imm(RAX, 1);
                    self.mov_rr(RDI, RCX);
                    self.and_imm(RDI, 2);
                    self.shl_imm(RDI, 7);
                    self.or_rr(RAX, RDI);
                    self.mov_rr(RDI, RCX);
                    self.and_imm(RDI, 4);
                    self.shl_imm(RDI, 14);
                    self.or_rr(RAX, RDI);
                    self.mov_rr(RDI, RCX);
                    self.and_imm(RDI, 8);
                    self.shl_imm(RDI, 21);
                    self.or_rr(RAX, RDI);
                    self.store_dword_indexed(10, idx);
                }};
            }
            let avx16_l = self.code.label();
            let avx4_l = self.code.label();
            let avx_done_l = self.code.label();
            self.code.place(avx16_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 16);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, avx4_l);
            for k in 0..4 {
                if k > 0 {
                    self.mov_rr(RSI, 8);
                    self.add_imm(RSI, k * 4);
                }
                let idx = if k == 0 { 8 } else { RSI };
                avx_cmp_block!(idx);
            }
            self.add_imm(8, 16);
            self.jmp(avx16_l);
            self.code.place(avx4_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 4);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, avx_done_l);
            avx_cmp_block!(8);
            self.add_imm(8, 4);
            self.jmp(avx4_l);
            self.code.place(avx_done_l);
            self.vzeroupper();
            // SSE2 pair loop: cmppd + movmskpd, expand bits to bytes.
            self.code.place(pair_l);
            self.pair_guard(RSI, tail_l);
            if a_vec {
                self.movupd_load_indexed(0, 11, 8);
            } else {
                self.broadcast_off(0, self.seg(seg).slot_off(f.a as usize));
            }
            if b_vec {
                self.movupd_load_indexed(1, RDX, 8);
            } else {
                self.broadcast_off(1, self.seg(seg).slot_off(f.b as usize));
            }
            // gt swaps operands (lt predicate); NaN compares false.
            let res_xmm = match op {
                Op::CmpGtF => {
                    self.cmppd(1, 0, 1);
                    1
                }
                Op::CmpLtF => {
                    self.cmppd(0, 1, 1);
                    0
                }
                _ => {
                    self.cmppd(0, 1, 0);
                    0
                }
            };
            self.movmskpd(RAX, res_xmm);
            self.mov_rr(RSI, RAX);
            self.and_imm(RAX, 1);
            self.and_imm(RSI, 2);
            self.shl_imm(RSI, 7);
            self.or_rr(RAX, RSI);
            self.store_word_indexed(10, 8);
            self.add_imm(8, 2);
            self.jmp(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            if a_vec {
                self.movsd_load_indexed(0, 11, 8);
            } else {
                self.movsd_load_off(0, self.seg(seg).slot_off(f.a as usize));
            }
            if b_vec {
                self.movsd_load_indexed(1, RDX, 8);
            } else {
                self.movsd_load_off(1, self.seg(seg).slot_off(f.b as usize));
            }
            self.emit_cmp_f(op);
            self.store_byte_indexed(0, 10, 8);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
        }

        fn vec_select(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            self.check_valid(seg, pc, f.imm);
            self.check_vec_lens(seg, pc, f.a, f.b);
            self.check_vec_lens(seg, pc, f.a, f.imm);
            self.alloc_vec_result(seg, pc, f.a, 8);
            self.load_operand_len(9, seg, f.a);
            let moff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(RCX, moff); // mask ptr
            let boff = self.seg(seg).slot_off(f.b as usize);
            self.load_off(RDX, boff); // then ptr
            let eoff = self.seg(seg).slot_off(f.imm as usize);
            self.load_off(RSI, eoff); // else ptr
            self.xor_rr(8, 8);
            // AVX2 path (1.0.19): 4-wide mask expand + blend;
            // result ptr moves to r10 (dispatch clobbers rax).
            // Index scratch is rdi (rsi holds the else pointer).
            self.mov_rr(10, RAX);
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.cmp_imm(9, 4);
            self.jcc(CC_B, pair_l);
            self.jcc_no_avx2(pair_l);
            self.vmask_presets(3, 4);
            macro_rules! avx_select_block {
                ($idx:expr) => {{
                    let idx = $idx;
                    self.load_dword_indexed(RAX, RCX, idx);
                    self.vmovd_xmm_reg(2, RAX);
                    self.vmask_expand4(2, 3, 4);
                    self.vmovupd_load_indexed(0, RDX, idx); // then
                    self.vmovupd_load_indexed(1, RSI, idx); // else
                    self.vpacked_op(0x54, 0, 2, 0); // andpd mask,then
                    self.vpacked_op(0x55, 1, 2, 1); // andnpd ~mask,else
                    self.vpacked_op(0x56, 0, 0, 1); // orpd
                    self.vmovupd_store_indexed(0, 10, idx);
                }};
            }
            let avx16_l = self.code.label();
            let avx4_l = self.code.label();
            let avx_done_l = self.code.label();
            self.code.place(avx16_l);
            self.mov_rr(RDI, 8);
            self.add_imm(RDI, 16);
            self.cmp_rr(RDI, 9);
            self.jcc(CC_A, avx4_l);
            for k in 0..4 {
                if k > 0 {
                    self.mov_rr(RDI, 8);
                    self.add_imm(RDI, k * 4);
                }
                let idx = if k == 0 { 8 } else { RDI };
                avx_select_block!(idx);
            }
            self.add_imm(8, 16);
            self.jmp(avx16_l);
            self.code.place(avx4_l);
            self.mov_rr(RDI, 8);
            self.add_imm(RDI, 4);
            self.cmp_rr(RDI, 9);
            self.jcc(CC_A, avx_done_l);
            avx_select_block!(8);
            self.add_imm(8, 4);
            self.jmp(avx4_l);
            self.code.place(avx_done_l);
            self.vzeroupper();
            // SSE2 pair loop: expand mask bytes, blend then/else.
            self.code.place(pair_l);
            self.mov_rr(RAX, 10);
            self.pair_guard(RDI, tail_l);
            self.load_word_indexed(RDI, RCX, 8);
            self.mask_zero_expand(2, RDI); // xmm2 = all-ones where mask==0
            self.movupd_load_indexed(0, RDX, 8); // then
            self.movupd_load_indexed(1, RSI, 8); // else
            self.packed_op(0x54, 1, 2); // andpd else, zeromask
            self.packed_op(0x55, 2, 0); // andnpd zeromask, then
            self.packed_op(0x56, 2, 1); // orpd
            self.movupd_store_indexed(2, RAX, 8);
            self.add_imm(8, 2);
            self.jmp(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            self.load_byte_indexed(RDI, RCX, 8);
            self.movsd_load_indexed(0, RDX, 8);
            self.movsd_load_indexed(1, RSI, 8);
            self.test_rr(RDI, RDI);
            let keep = self.code.label();
            self.jcc(CC_NE, keep);
            self.movsd_rr(0, 1);
            self.code.place(keep);
            self.movsd_store_indexed(0, RAX, 8);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
        }

        fn vec_select_zero(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            self.check_vec_lens(seg, pc, f.a, f.b);
            self.alloc_vec_result(seg, pc, f.a, 8);
            self.load_operand_len(9, seg, f.a);
            let moff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(RCX, moff);
            let voff = self.seg(seg).slot_off(f.b as usize);
            self.load_off(RDX, voff);
            self.xor_rr(8, 8);
            // AVX2 path (1.0.19): 4-wide mask expand + andpd;
            // result ptr moves to r10 (dispatch clobbers rax).
            self.mov_rr(10, RAX);
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.cmp_imm(9, 4);
            self.jcc(CC_B, pair_l);
            self.jcc_no_avx2(pair_l);
            self.vmask_presets(3, 4);
            macro_rules! avx_sz_block {
                ($idx:expr) => {{
                    let idx = $idx;
                    self.load_dword_indexed(RAX, RCX, idx);
                    self.vmovd_xmm_reg(2, RAX);
                    self.vmask_expand4(2, 3, 4);
                    self.vmovupd_load_indexed(0, RDX, idx);
                    self.vpacked_op(0x54, 0, 2, 0); // andpd mask,values
                    self.vmovupd_store_indexed(0, 10, idx);
                }};
            }
            let avx16_l = self.code.label();
            let avx4_l = self.code.label();
            let avx_done_l = self.code.label();
            self.code.place(avx16_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 16);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, avx4_l);
            for k in 0..4 {
                if k > 0 {
                    self.mov_rr(RSI, 8);
                    self.add_imm(RSI, k * 4);
                }
                let idx = if k == 0 { 8 } else { RSI };
                avx_sz_block!(idx);
            }
            self.add_imm(8, 16);
            self.jmp(avx16_l);
            self.code.place(avx4_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 4);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, avx_done_l);
            avx_sz_block!(8);
            self.add_imm(8, 4);
            self.jmp(avx4_l);
            self.code.place(avx_done_l);
            self.vzeroupper();
            // SSE2 pair loop: andnpd zero-mask with values.
            self.code.place(pair_l);
            self.mov_rr(RAX, 10);
            self.pair_guard(RDI, tail_l);
            self.load_word_indexed(RDI, RCX, 8);
            self.mask_zero_expand(2, RDI);
            self.movupd_load_indexed(0, RDX, 8);
            self.packed_op(0x55, 2, 0); // andnpd: keep where mask!=0
            self.movupd_store_indexed(2, RAX, 8);
            self.add_imm(8, 2);
            self.jmp(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            self.load_byte_indexed(RDI, RCX, 8);
            self.movsd_load_indexed(0, RDX, 8);
            self.test_rr(RDI, RDI);
            let keep = self.code.label();
            self.jcc(CC_NE, keep);
            self.xorps(0, 0);
            self.code.place(keep);
            self.movsd_store_indexed(0, RAX, 8);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
        }

        fn vec_neg(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.alloc_vec_result(seg, pc, f.a, 8);
            self.load_operand_len(9, seg, f.a);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(RSI, aoff);
            self.mov_imm64(RDX, 0x8000_0000_0000_0000);
            // xmm1 = sign-bit mask in both lanes.
            self.code.emit(&[0x66, 0x48, 0x0f, 0x6e, 0xca]); // movq xmm1,rdx
            self.code.emit(&[0x66, 0x0f, 0xc6, 0xc9, 0x00]); // shufpd xmm1,xmm1,0
            self.xor_rr(8, 8);
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(pair_l);
            self.pair_guard(RDI, tail_l);
            self.movupd_load_indexed(0, RSI, 8);
            self.packed_op(0x57, 0, 1); // xorpd sign bits
            self.movupd_store_indexed(0, RAX, 8);
            self.add_imm(8, 2);
            self.jmp(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            self.load_indexed(RCX, RSI, 8, 3);
            self.xor_rr(RCX, RDX);
            self.store_indexed(RCX, RAX, 8, 3);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
        }

        fn vec_assert_finite(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.load_operand_len(9, seg, f.a);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(RSI, aoff);
            self.mov_imm64(RDX, 0x7ff0_0000_0000_0000);
            // xmm1 = 0x7ff in both qword lanes (exponent after shift).
            self.mov_imm64(RDI, 0x7ff);
            self.code.emit(&[0x66, 0x48, 0x0f, 0x6e, 0xcf]); // movq xmm1,rdi
            self.code.emit(&[0x66, 0x0f, 0xc6, 0xc9, 0x00]); // shufpd xmm1,xmm1,0
            self.xor_rr(8, 8);
            // SSE2 pair loop: psrlq 52, pcmpeqd vs 0x7ff, movmskps
            // bits 0/2 mark a non-finite lane.
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(pair_l);
            self.pair_guard(RDI, tail_l);
            self.movupd_load_indexed(0, RSI, 8);
            self.code.emit(&[0x66, 0x0f, 0x73, 0xd0, 52]); // psrlq xmm0,52
            self.packed_op(0x76, 0, 1); // pcmpeqd xmm0,xmm1
            self.movmskps(RDI, 0);
            self.and_imm(RDI, 5);
            self.test_rr(RDI, RDI);
            let stub = self.frame_fail(pc, "assert_finite contract violated");
            self.jcc(CC_NE, stub);
            self.add_imm(8, 2);
            self.jmp(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            self.load_indexed(RCX, RSI, 8, 3);
            self.and_rr(RCX, RDX);
            self.cmp_rr(RCX, RDX);
            let stub = self.frame_fail(pc, "assert_finite contract violated");
            self.jcc(CC_E, stub);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
            self.copy_operand(seg, pc, f.a);
        }

        fn reduce_sum(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.load_operand_len(9, seg, f.a);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(RCX, aoff);
            // Packed accumulator starts at -0.0 in both lanes,
            // matching the interpreter's f64 Sum identity (empty and
            // all-(-0.0) sums print as -0).
            self.mov_imm64(RSI, 0x8000_0000_0000_0000);
            self.code.emit(&[0x66, 0x48, 0x0f, 0x6e, 0xc6]); // movq xmm0,rsi
            self.code.emit(&[0x66, 0x0f, 0xc6, 0xc0, 0x00]); // shufpd xmm0,xmm0,0
            self.xor_rr(8, 8);
            // SSE2 pair loop. NOTE: packed accumulation reassociates
            // the sum vs the interpreter's sequential order, so the
            // last bits can differ for non-exact inputs (documented).
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            // AVX2 path (1.0.6): four ymm accumulators seeded with
            // -0.0, combined into xmm0's pair for the shared tail.
            self.cmp_imm(9, 4);
            self.jcc(CC_B, pair_l);
            self.jcc_no_avx2(pair_l);
            self.push_reg(RSI); // -0.0 bits, for vbroadcastsd
            self.vex(1, 2, 8, 0, false);
            self.code.emit(&[0x19]); // vbroadcastsd ymm8,[rsp]
            self.modrm(0, 8, RSP);
            self.code.emit(&[0x24]);
            self.pop_reg(RSI);
            for acc in 9..12u8 {
                // vmovapd ymm{acc}, ymm8
                self.vex(1, 1, acc, 0, true);
                self.code.emit(&[0x28]);
                self.modrm(3, acc, 8);
            }
            let avx16_l = self.code.label();
            let avx4_l = self.code.label();
            let avx_done_l = self.code.label();
            self.code.place(avx16_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 16);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, avx4_l);
            for k in 0..4u8 {
                if k > 0 {
                    self.mov_rr(RSI, 8);
                    self.add_imm(RSI, (k * 4) as i32);
                }
                let idx = if k == 0 { 8 } else { RSI };
                self.vmovupd_load_indexed(k, RCX, idx);
                self.vpacked_op(0x58, 8 + k, 8 + k, k);
            }
            self.add_imm(8, 16);
            self.jmp(avx16_l);
            self.code.place(avx4_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 4);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, avx_done_l);
            self.vmovupd_load_indexed(0, RCX, 8);
            self.vpacked_op(0x58, 8, 8, 0);
            self.add_imm(8, 4);
            self.jmp(avx4_l);
            self.code.place(avx_done_l);
            self.vpacked_op(0x58, 8, 8, 9);
            self.vpacked_op(0x58, 10, 10, 11);
            self.vpacked_op(0x58, 8, 8, 10);
            // vextractf128 xmm9, ymm8, 1
            self.code.emit(&[0xc4, 0x43, 0x7d, 0x19, 0xc1, 0x01]);
            // vaddpd xmm8, xmm8, xmm9 (128-bit VEX)
            self.code.emit(&[0xc4, 0x41, 0x39, 0x58, 0xc1]);
            self.vzeroupper();
            // movaps xmm0, xmm8
            self.code.emit(&[0x66, 0x41, 0x0f, 0x28, 0xc0]);
            self.jmp(tail_l);
            self.code.place(pair_l);
            self.pair_guard(RSI, tail_l);
            self.movupd_load_indexed(1, RCX, 8);
            self.packed_op(0x58, 0, 1); // addpd
            self.add_imm(8, 2);
            self.jmp(pair_l);
            self.code.place(tail_l);
            self.code.emit(&[0x66, 0x0f, 0x7c, 0xc0]); // haddpd xmm0,xmm0
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            // addsd xmm0, [rcx + r8*8]
            self.code.emit(&[0xf2]);
            self.rex(false, false, true, false);
            self.code.emit(&[0x0f, 0x58]);
            self.modrm(0, 0, RSP);
            self.code.emit(&[(3 << 6) | (RCX & 7)]);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
            self.store_f_result(seg, pc, 0);
        }

        fn reduce_count(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.load_operand_len(9, seg, f.a);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(RCX, aoff);
            self.xor_rr(RAX, RAX); // total
            self.xor_rr(8, 8);
            self.packed_op(0xef, 1, 1); // pxor xmm1,xmm1 (zero)
                                        // SSE2 8-wide loop: psadbw sums 8 mask bytes at once.
            let wide_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(wide_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 8);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, tail_l);
            self.code.emit(&[0x66, 0x4a, 0x0f, 0x6e, 0x14, 0x01]); // movq xmm2,[rcx+r8]
            self.packed_op(0xf6, 2, 1); // psadbw xmm2,xmm1
            self.code.emit(&[0x66, 0x0f, 0x7e, 0xd2]); // movd edx,xmm2
            self.add_rr(RAX, RDX);
            self.add_imm(8, 8);
            self.jmp(wide_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            self.load_byte_indexed(RDX, RCX, 8);
            self.add_rr(RAX, RDX);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
            self.store_result(seg, pc, RAX);
        }

        /// Fused elementwise chain (1.0.6, expanded 1.0.19): one
        /// loop, no intermediate vector allocations. Reduce
        /// accumulators start at -0.0 (interpreter Sum identity);
        /// packed accumulation reassociates like `reduce_sum`
        /// already does. Vector-result chains store each kept
        /// element once. NaN compares false in the filter, so
        /// NaN lanes are dropped exactly as unfused
        /// cmp/select_zero would drop them.
        fn emit_fused_chain(&mut self, seg: usize, pc: usize, chain: FusedChain) {
            let n = chain.n_ops as usize;
            let frames: Vec<crate::Frame> =
                self.prog.frames[pc..pc + chain.frames as usize].to_vec();
            let is_vec = |i: i32| self.plan.lanes[i as usize] == Lane::VecF64;
            // External operands in evaluation order: first binop
            // (a, b), each later binop's external side, then the
            // compare's external side. A bare filter-reduce reads
            // the selected vector first.
            let mut ext: Vec<i32> = Vec::new();
            if n > 0 {
                ext.push(frames[0].a);
                ext.push(frames[0].b);
                for k in 1..n {
                    let f = frames[k];
                    ext.push(if chain.ext_left[k] { f.a } else { f.b });
                }
            } else {
                ext.push(frames[1].b); // select_zero value vector
            }
            if chain.cmp != 0 {
                let cf = frames[n];
                ext.push(if chain.cmp_left { cf.a } else { cf.b });
            }
            for &operand in &ext {
                self.check_valid(seg, pc, operand);
            }
            let primary = *ext
                .iter()
                .find(|&&o| is_vec(o))
                .expect("chain has a vector");
            for &operand in &ext {
                if is_vec(operand) && operand != primary {
                    self.check_vec_lens(seg, pc, primary, operand);
                }
            }
            let result_pc = pc + chain.frames as usize - 1;
            if !chain.reduce {
                // Allocate the result vector once; rax = result
                // ptr (reloaded after the AVX2 dispatch check,
                // which clobbers rax).
                self.alloc_vec_result(seg, result_pc, primary, 8);
            }
            self.load_operand_len(9, seg, primary);
            // Vector source pointers (rsi is the index scratch,
            // r8 = i, r9 = len, rax = result ptr in vec mode);
            // scalar operands stay in their slots.
            let ptr_regs = [RCX, RDX, 10u8, 11u8, RDI];
            let mut src_ptr: Vec<Option<u8>> = Vec::new();
            let mut next_reg = 0;
            for &operand in &ext {
                if is_vec(operand) {
                    let reg = ptr_regs[next_reg];
                    next_reg += 1;
                    let off = self.seg(seg).slot_off(operand as usize);
                    self.load_off(reg, off);
                    src_ptr.push(Some(reg));
                } else {
                    src_ptr.push(None);
                }
            }
            let scalar_off = |cx: &Self, i: usize| cx.seg(seg).slot_off(ext[i] as usize);
            let opcode = |op: Op| match op {
                Op::AddF => 0x58,
                Op::SubF => 0x5c,
                Op::MulF => 0x59,
                _ => 0x5e,
            };
            let result_off = self.seg(seg).slot_off(result_pc);
            self.xor_rr(8, 8);
            let sse_l = self.code.label();
            let hadd_l = self.code.label();
            let scalar_l = self.code.label();
            self.cmp_imm(9, 4);
            self.jcc(CC_B, sse_l);
            self.jcc_no_avx2(sse_l);
            // --- AVX2: acc ymm8-11 (reduce), work ymm0-3,
            // temp/mask ymm4, scalar broadcasts ymm5-7/12.
            if !chain.reduce {
                self.load_off(RAX, result_off);
            }
            if chain.reduce {
                self.mov_imm64(RSI, 0x8000_0000_0000_0000);
                self.push_reg(RSI);
                self.vex(1, 2, 8, 0, false);
                self.code.emit(&[0x19]); // vbroadcastsd ymm8,[rsp]
                self.modrm(0, 8, RSP);
                self.code.emit(&[0x24]);
                self.pop_reg(RSI);
                for acc in 9..12u8 {
                    self.vex(1, 1, acc, 0, true);
                    self.code.emit(&[0x28]); // vmovapd ymm{acc},ymm8
                    self.modrm(3, acc, 8);
                }
            }
            let scalar_pool = [5u8, 6, 7, 12];
            let mut scalar_ymm: Vec<Option<u8>> = Vec::new();
            let mut next_scalar = 0;
            for (i, ptr) in src_ptr.iter().enumerate() {
                if ptr.is_none() {
                    let ymm = scalar_pool[next_scalar];
                    next_scalar += 1;
                    self.vbroadcast_off(ymm, scalar_off(self, i));
                    scalar_ymm.push(Some(ymm));
                } else {
                    scalar_ymm.push(None);
                }
            }
            // One AVX element block: work ymm{k} at index reg `idx`.
            macro_rules! avx_ext {
                ($i:expr, $idx:expr) => {
                    match src_ptr[$i] {
                        Some(ptr) => {
                            self.vmovupd_load_indexed(4, ptr, $idx);
                            4
                        }
                        None => scalar_ymm[$i].expect("scalar broadcast"),
                    }
                };
            }
            macro_rules! avx_block {
                ($k:expr, $idx:expr) => {{
                    let k = $k;
                    let idx = $idx;
                    if n == 0 {
                        let ptr = src_ptr[0].expect("filter value vector");
                        self.vmovupd_load_indexed(k, ptr, idx);
                    } else {
                        // t = op0(ext0, ext1)
                        let src1 = match src_ptr[0] {
                            Some(ptr) => {
                                self.vmovupd_load_indexed(k, ptr, idx);
                                k
                            }
                            None => scalar_ymm[0].expect("scalar broadcast"),
                        };
                        let src2 = avx_ext!(1, idx);
                        self.vpacked_op(opcode(chain.ops[0]), k, src1, src2);
                        for j in 1..n {
                            let src = avx_ext!(1 + j, idx);
                            if chain.ext_left[j] {
                                self.vpacked_op(opcode(chain.ops[j]), k, src, k);
                            } else {
                                self.vpacked_op(opcode(chain.ops[j]), k, k, src);
                            }
                        }
                    }
                    if chain.cmp != 0 {
                        // mask = cmp(t, ext) / cmp(ext, t) into
                        // ymm4 (NaN -> false); kept = mask & t.
                        let src = avx_ext!(ext.len() - 1, idx);
                        match (chain.cmp, chain.cmp_left) {
                            // t > ext  <=>  ext < t
                            (1, false) | (2, true) => self.vcmppd(4, src, k, 1),
                            // ext > t  <=>  t < ext;  t < ext
                            (1, true) | (2, false) => self.vcmppd(4, k, src, 1),
                            _ => self.vcmppd(4, k, src, 0),
                        }
                        self.vpacked_op(0x54, k, 4, k); // vandpd kept
                    }
                    if chain.reduce {
                        self.vpacked_op(0x58, 8 + k, 8 + k, k);
                    } else {
                        self.vmovupd_store_indexed(k, RAX, idx);
                    }
                }};
            }
            let avx16_l = self.code.label();
            let avx4_l = self.code.label();
            let avx_done_l = self.code.label();
            self.code.place(avx16_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 16);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, avx4_l);
            for k in 0..4u8 {
                if k > 0 {
                    self.mov_rr(RSI, 8);
                    self.add_imm(RSI, (k * 4) as i32);
                }
                let idx = if k == 0 { 8 } else { RSI };
                avx_block!(k, idx);
            }
            self.add_imm(8, 16);
            self.jmp(avx16_l);
            self.code.place(avx4_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 4);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, avx_done_l);
            avx_block!(0, 8);
            self.add_imm(8, 4);
            self.jmp(avx4_l);
            self.code.place(avx_done_l);
            if chain.reduce {
                self.vpacked_op(0x58, 8, 8, 9);
                self.vpacked_op(0x58, 10, 10, 11);
                self.vpacked_op(0x58, 8, 8, 10);
                self.code.emit(&[0xc4, 0x43, 0x7d, 0x19, 0xc1, 0x01]); // vextractf128 xmm9,ymm8,1
                self.code.emit(&[0xc4, 0x41, 0x39, 0x58, 0xc1]); // vaddpd xmm8,xmm8,xmm9
                self.vzeroupper();
                self.code.emit(&[0x66, 0x41, 0x0f, 0x28, 0xc0]); // movaps xmm0,xmm8
                self.jmp(hadd_l);
            } else {
                self.vzeroupper();
                self.jmp(scalar_l);
            }
            // --- SSE2: acc xmm4-7 (reduce), work xmm0, temp/mask
            // xmm1, extra xmm2.
            self.code.place(sse_l);
            if !chain.reduce {
                self.load_off(RAX, result_off);
            }
            if chain.reduce {
                self.mov_imm64(RSI, 0x8000_0000_0000_0000);
                self.code.emit(&[0x66, 0x48, 0x0f, 0x6e, 0xe6]); // movq xmm4,rsi
                self.code.emit(&[0x66, 0x0f, 0xc6, 0xe4, 0x00]); // shufpd xmm4,xmm4,0
                for acc in 5..8u8 {
                    self.code.emit(&[0x66, 0x0f, 0x28]); // movaps xmm{acc},xmm4
                    self.modrm(3, acc, 4);
                }
            }
            macro_rules! sse_ext {
                ($i:expr, $dst:expr, $idx:expr) => {
                    match src_ptr[$i] {
                        Some(ptr) => self.movupd_load_indexed($dst, ptr, $idx),
                        None => self.broadcast_off($dst, scalar_off(self, $i)),
                    }
                };
            }
            macro_rules! sse_block {
                ($acc:expr, $idx:expr) => {{
                    let idx = $idx;
                    if n == 0 {
                        sse_ext!(0, 0, idx);
                    } else {
                        sse_ext!(0, 0, idx);
                        sse_ext!(1, 1, idx);
                        self.packed_op(opcode(chain.ops[0]), 0, 1);
                        for j in 1..n {
                            sse_ext!(1 + j, 1, idx);
                            if chain.ext_left[j] {
                                self.packed_op(opcode(chain.ops[j]), 1, 0);
                                self.code.emit(&[0x66, 0x0f, 0x28, 0xc1]); // movaps xmm0,xmm1
                            } else {
                                self.packed_op(opcode(chain.ops[j]), 0, 1);
                            }
                        }
                    }
                    if chain.cmp != 0 {
                        // ext into xmm1; mask ends in xmm1 or xmm2.
                        sse_ext!(ext.len() - 1, 1, idx);
                        let mask = match (chain.cmp, chain.cmp_left) {
                            // t > ext  <=>  ext < t: cmppd xmm1,xmm0,lt
                            // ext < t: same.
                            (1, false) | (2, true) => {
                                self.cmppd(1, 0, 1);
                                1
                            }
                            // t < ext / ext > t / eq: copy t to
                            // xmm2 and compare against ext.
                            _ => {
                                self.code.emit(&[0x66, 0x0f, 0x28, 0xd0]); // movaps xmm2,xmm0
                                self.cmppd(2, 1, if chain.cmp == 3 { 0 } else { 1 });
                                2
                            }
                        };
                        self.packed_op(0x54, 0, mask); // andpd kept
                    }
                    if chain.reduce {
                        self.packed_op(0x58, $acc, 0);
                    } else {
                        self.movupd_store_indexed(0, RAX, idx);
                    }
                }};
            }
            let sse8_l = self.code.label();
            let sse2_l = self.code.label();
            let sse_done_l = self.code.label();
            self.code.place(sse8_l);
            self.mov_rr(RSI, 8);
            self.add_imm(RSI, 8);
            self.cmp_rr(RSI, 9);
            self.jcc(CC_A, sse2_l);
            for k in 0..4u8 {
                if k > 0 {
                    self.mov_rr(RSI, 8);
                    self.add_imm(RSI, (k * 2) as i32);
                }
                let idx = if k == 0 { 8 } else { RSI };
                sse_block!(4 + k, idx);
            }
            self.add_imm(8, 8);
            self.jmp(sse8_l);
            self.code.place(sse2_l);
            self.pair_guard(RSI, sse_done_l);
            sse_block!(4, 8);
            self.add_imm(8, 2);
            self.jmp(sse2_l);
            self.code.place(sse_done_l);
            if chain.reduce {
                self.packed_op(0x58, 4, 5);
                self.packed_op(0x58, 6, 7);
                self.packed_op(0x58, 4, 6);
                self.code.emit(&[0x66, 0x0f, 0x28, 0xc4]); // movaps xmm0,xmm4
            }
            // --- Shared tail: haddpd pair (reduce), then the
            // scalar remainder. Work xmm1, temp xmm2.
            self.code.place(hadd_l);
            if chain.reduce {
                self.code.emit(&[0x66, 0x0f, 0x7c, 0xc0]); // haddpd xmm0,xmm0
            }
            self.code.place(scalar_l);
            macro_rules! scalar_ext {
                ($i:expr, $dst:expr) => {
                    match src_ptr[$i] {
                        Some(ptr) => self.movsd_load_indexed($dst, ptr, 8),
                        None => self.movsd_load_off($dst, scalar_off(self, $i)),
                    }
                };
            }
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            if n == 0 {
                scalar_ext!(0, 1);
            } else {
                scalar_ext!(0, 1);
                scalar_ext!(1, 2);
                self.sse_op(opcode(chain.ops[0]), 1, 2);
                for j in 1..n {
                    scalar_ext!(1 + j, 2);
                    if chain.ext_left[j] {
                        self.sse_op(opcode(chain.ops[j]), 2, 1);
                        self.movsd_rr(1, 2);
                    } else {
                        self.sse_op(opcode(chain.ops[j]), 1, 2);
                    }
                }
            }
            if chain.cmp != 0 {
                scalar_ext!(ext.len() - 1, 2);
                // Scalar cmp xmm1 (t) vs xmm2 (ext), bool in rax;
                // NaN compares false, matching the interpreter.
                match (chain.cmp, chain.cmp_left) {
                    (1, false) | (2, true) => {
                        // t > ext / ext < t
                        self.comisd(1, 2);
                        self.setcc(0, CC_A);
                    }
                    (1, true) | (2, false) => {
                        // ext > t / t < ext
                        self.comisd(2, 1);
                        self.setcc(0, CC_A);
                    }
                    _ => {
                        self.comisd(1, 2);
                        self.setcc(0, CC_E);
                        self.setcc(1, 11); // setnp cl (not NaN)
                        self.code.emit(&[0x20, 0xc8]); // and al,cl
                    }
                }
                self.movzx_rax_al();
                self.test_rr(RAX, RAX);
                if chain.reduce {
                    // Dropped lanes add +0.0 (select_zero's lane),
                    // not nothing: -0.0 acc + +0.0 = +0.0, while
                    // skipping would keep the -0.0 identity.
                    let keep = self.code.label();
                    self.jcc(CC_NE, keep);
                    self.xorps(1, 1);
                    self.code.place(keep);
                    self.sse_op(0x58, 0, 1); // addsd acc, kept
                } else {
                    let keep = self.code.label();
                    self.jcc(CC_NE, keep);
                    self.xorps(1, 1); // dropped lane stores +0.0
                    self.code.place(keep);
                    self.load_off(RAX, result_off);
                    self.movsd_store_indexed(1, RAX, 8);
                }
            } else if chain.reduce {
                self.sse_op(0x58, 0, 1); // addsd acc, t
            } else {
                self.movsd_store_indexed(1, RAX, 8);
            }
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
            // Mark intermediates valid (never read again by the
            // analysis, but keep slots well-formed); the vector
            // result slot was stored by alloc_vec_result.
            for mid in pc..result_pc {
                let off = self.seg(seg).slot_off(mid);
                self.xor_rr(RAX, RAX);
                self.store_off(RAX, off);
                self.store_off(9, off + 8);
                self.set_valid(seg, mid);
            }
            if chain.reduce {
                self.store_f_result(seg, result_pc, 0);
            }
        }

        fn load_arena(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            if f.flags == crate::ownership::OWN_MUTATE {
                // own_mutate: the verifier proved the token live and
                // the result is the installed immutable vector, so
                // alias its slot (ptr + len). Snapshot frames fall
                // through to arena generation, which the verifier
                // only allows before the first mutation.
                self.check_valid(seg, pc, f.a);
                self.check_valid(seg, pc, f.b);
                let boff = self.seg(seg).slot_off(f.b as usize);
                let off = self.seg(seg).slot_off(pc);
                self.load_off(RAX, boff);
                self.store_off(RAX, off);
                self.load_off(RAX, boff + 8);
                self.store_off(RAX, off + 8);
                self.set_valid(seg, pc);
                return;
            }
            let desc = self.prog.arenas[f.imm as usize];
            self.mov_imm64(RDI, desc.count * 8);
            self.call(self.alloc);
            self.mov_rr(10, RAX); // r10 = result ptr
            let off = self.seg(seg).slot_off(pc);
            self.store_off(RAX, off);
            self.store_imm_off(off + 8, desc.count as i32);
            self.set_valid(seg, pc);
            self.mov_imm64(9, desc.count);
            self.xor_rr(8, 8);
            match desc.gen {
                3 => {
                    self.mov_imm64(RCX, (desc.gen_param as f64).to_bits());
                }
                0 => {
                    self.xor_rr(RCX, RCX);
                }
                _ => {}
            }
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            match desc.gen {
                1 => {
                    // cvtsi2sd xmm0, r8
                    self.code.emit(&[0xf2, 0x49, 0x0f, 0x2a, 0xc0]);
                    self.movsd_store_indexed(0, 10, 8);
                }
                2 => {
                    let p = desc.gen_param.max(1) as u64;
                    self.mov_rr(RAX, 8);
                    self.xor_rr(RDX, RDX);
                    self.mov_imm64(RSI, p);
                    self.rex(true, false, false, false);
                    self.code.emit(&[0xf7]);
                    self.modrm(3, 6, RSI); // div rsi -> rdx = i mod p
                    self.code.emit(&[0xf2, 0x48, 0x0f, 0x2a, 0xc2]); // cvtsi2sd xmm0,rdx
                    self.movsd_store_indexed(0, 10, 8);
                }
                _ => {
                    self.store_indexed(RCX, 10, 8, 3);
                }
            }
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
        }

        fn array_new(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            self.load_operand(RAX, seg, pc, f.a);
            self.test_rr(RAX, RAX);
            let stub = self.frame_fail(pc, "array length out of allowed range");
            self.jcc(CC_S, stub);
            self.cmp_imm(RAX, crate::MAX_ARRAY_ELEMENTS as i32);
            let stub = self.frame_fail(pc, "array length out of allowed range");
            self.jcc(CC_G, stub);
            // Small non-escaping arrays live in a 128-byte stack
            // scratch area (1.0.6); larger ones use the heap.
            let heap_l = self.code.label();
            let have_l = self.code.label();
            if let Some(&scratch) = self.plan.array_off.get(&pc) {
                self.cmp_imm(RAX, 16);
                self.jcc(CC_A, heap_l);
                self.rex(true, false, false, false);
                self.code.emit(&[0x8d]); // lea rax,[rbx+scratch]
                self.modrm(2, RAX, RBX);
                self.code.emit(&scratch.to_le_bytes());
                self.jmp(have_l);
                self.code.place(heap_l);
            }
            self.load_operand(RDI, seg, pc, f.a);
            self.shl_imm(RDI, 3);
            self.call(self.alloc);
            self.code.place(have_l);
            let off = self.seg(seg).slot_off(pc);
            self.store_off(RAX, off);
            self.load_operand(RCX, seg, pc, f.a);
            self.store_off(RCX, off + 8);
            self.set_valid(seg, pc);
            // Fill: rdi = ptr, rcx = len, rax = fill value.
            self.mov_rr(RDI, RAX);
            let boff = self.seg(seg).slot_off(f.b as usize);
            self.load_off(RAX, boff);
            if self.plan.array_off.contains_key(&pc) {
                // Scratch arrays (len <= 16, 128-byte area): fill
                // all 16 slots with 8 SSE stores instead of rep
                // stosq startup cost (1.0.12). Writing past len is
                // inside the scratch area and never observed
                // (bounds checks use the recorded length).
                let heap_fill = self.code.label();
                let done_fill = self.code.label();
                self.cmp_imm(RCX, 16);
                self.jcc(CC_A, heap_fill);
                self.code.emit(&[0x66, 0x48, 0x0f, 0x6e, 0xc0]); // movq xmm0, rax
                self.code.emit(&[0x66, 0x0f, 0x6c, 0xc0]); // punpcklqdq xmm0, xmm0
                for i in 0..8i8 {
                    // movdqu [rdi + i*16], xmm0
                    self.code.emit(&[0xf3, 0x0f, 0x7f, 0x47, (i * 16) as u8]);
                }
                self.jmp(done_fill);
                self.code.place(heap_fill);
                self.code.emit(&[0xf3, 0x48, 0xab]); // rep stosq
                self.code.place(done_fill);
            } else {
                self.code.emit(&[0xf3, 0x48, 0xab]); // rep stosq
            }
            self.rax_cache = None;
        }

        fn array_set(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            self.check_valid(seg, pc, f.imm);
            self.load_operand(RAX, seg, pc, f.b);
            self.load_operand_len(RCX, seg, f.a);
            self.cmp_rr(RAX, RCX);
            let stub = self.frame_fail(pc, "array index out of bounds");
            self.jcc(CC_AE, stub);
            let off = self.seg(seg).slot_off(pc);
            if self.plan.array_inplace.contains(&pc) {
                // Source is unique and dead after this set (1.0.6):
                // mutate in place, no allocation or copy. The
                // original SSA value is never observed again.
                let aoff = self.seg(seg).slot_off(f.a as usize);
                self.load_off(RDX, aoff);
                self.store_off(RDX, off);
                self.load_operand_len(RCX, seg, f.a);
                self.store_off(RCX, off + 8);
                self.set_valid(seg, pc);
                self.load_operand(8, seg, pc, f.b);
                let voff = self.seg(seg).slot_off(f.imm as usize);
                self.load_off(RCX, voff);
                self.store_indexed(RCX, RDX, 8, 3);
                return;
            }
            // Small non-escaping result: stack scratch (1.0.6).
            let heap_l = self.code.label();
            let have_l = self.code.label();
            if let Some(&scratch) = self.plan.array_off.get(&pc) {
                self.load_operand_len(RAX, seg, f.a);
                self.cmp_imm(RAX, 16);
                self.jcc(CC_A, heap_l);
                self.rex(true, false, false, false);
                self.code.emit(&[0x8d]); // lea rax,[rbx+scratch]
                self.modrm(2, RAX, RBX);
                self.code.emit(&scratch.to_le_bytes());
                self.jmp(have_l);
                self.code.place(heap_l);
            }
            self.load_operand_len(RDI, seg, f.a);
            self.shl_imm(RDI, 3);
            self.call(self.alloc);
            self.code.place(have_l);
            self.store_off(RAX, off);
            self.load_operand_len(RCX, seg, f.a);
            self.store_off(RCX, off + 8);
            self.set_valid(seg, pc);
            // Copy old elements (copy-on-write) with rep movsb
            // (1.0.5; ERMS string copy beats the scalar loop), then
            // store the new value. RCX = element count here.
            self.shl_imm(RCX, 3);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(RSI, aoff);
            self.mov_rr(RDI, RAX);
            self.code.emit(&[0xf3, 0xa4]); // rep movsb
            self.load_operand(8, seg, pc, f.b);
            let voff = self.seg(seg).slot_off(f.imm as usize);
            self.load_off(RCX, voff);
            self.load_off(RDX, off);
            self.store_indexed(RCX, RDX, 8, 3);
        }
    }
}

// ---------- AArch64 backend ----------
//
// Register conventions (all helpers preserve callee-saved registers):
//   x19 = frame base (slots / validity / loop state)
//   x20 = executed-step counter, x21 = step limit
//   x22 = call depth, x23 = call count
//   x24 = heap bump pointer, x25 = heap end
//   return value in x0:x1; argument-list pointer in x0
//   x16/x17 are transient address/value scratch inside single sequences

mod arm {
    use super::*;

    const XZR: u32 = 31;
    const SP: u32 = 31;
    // Condition codes
    const EQ: u32 = 0;
    const NE: u32 = 1;
    const HS: u32 = 2;
    const LO: u32 = 3;
    const MI: u32 = 4;
    const VS: u32 = 6;
    const HI: u32 = 8;
    const GE: u32 = 10;
    const LT: u32 = 11;
    const GT: u32 = 12;
    const LE: u32 = 13;

    pub fn compile(prog: &Program, plan: &Plan) -> Vec<u8> {
        let mut cx = Cx::new(prog, plan);
        cx.emit_start();
        cx.emit_helpers();
        if plan.needs_rt {
            emit_rt_image(&mut cx.code, AotTarget::AArch64, cx.rt);
        }
        for seg in 0..plan.segments.len() {
            cx.emit_segment(seg);
        }
        cx.emit_stubs();
        cx.pool.append_strings(&mut cx.code);
        build_elf(
            AotTarget::AArch64,
            &mut cx.code,
            cx.data_label,
            plan.needs_ffi,
        )
    }

    /// macOS ARM64 Mach-O (1.0.7 core subset): same inline
    /// codegen, libSystem _mmap/_write/_exit via __got instead of
    /// Linux syscalls.
    pub fn compile_macos(prog: &Program, plan: &Plan) -> Vec<u8> {
        let mut cx = Cx::new_macos(prog, plan);
        cx.emit_start();
        cx.emit_helpers();
        for seg in 0..plan.segments.len() {
            cx.emit_segment(seg);
        }
        cx.emit_stubs();
        cx.pool.append_strings(&mut cx.code);
        build_macho(&mut cx.code, cx.data_label, &cx.imports)
    }

    struct Cx<'a> {
        prog: &'a Program,
        plan: &'a Plan,
        code: Code,
        pool: Pool,
        frame_labels: Vec<u32>,
        seg_entry_labels: Vec<u32>,
        seg_end_labels: Vec<u32>,
        alloc: u32,
        write_all: u32,
        exit_fail: u32,
        fail_msg: u32,
        print_i: u32,
        print_bool: u32,
        data_label: u32,
        /// Entry label of the embedded native runtime (pmd_rt).
        rt: u32,
        /// macOS Mach-O target: libSystem __got slots
        /// [_mmap, _write, _exit].
        macos: bool,
        imports: [u32; 3],
    }

    impl<'a> Cx<'a> {
        fn new(prog: &'a Program, plan: &'a Plan) -> Cx<'a> {
            Cx::new_os(prog, plan, false)
        }
        fn new_macos(prog: &'a Program, plan: &'a Plan) -> Cx<'a> {
            Cx::new_os(prog, plan, true)
        }
        fn new_os(prog: &'a Program, plan: &'a Plan, macos: bool) -> Cx<'a> {
            let mut code = Code::new();
            let frame_labels = (0..prog.frames.len()).map(|_| code.label()).collect();
            let seg_entry_labels = (0..plan.segments.len()).map(|_| code.label()).collect();
            let seg_end_labels = (0..plan.segments.len()).map(|_| code.label()).collect();
            let alloc = code.label();
            let write_all = code.label();
            let exit_fail = code.label();
            let fail_msg = code.label();
            let print_i = code.label();
            let print_bool = code.label();
            let data_label = code.label();
            let rt = code.label();
            let imports = [code.label(), code.label(), code.label()];
            if macos {
                code.code_offset = MACHO_CODE_OFF;
                code.base_vaddr = MACHO_BASE;
            } else if plan.needs_ffi {
                code.code_offset = DYN_CODE_OFFSET;
            }
            Cx {
                prog,
                plan,
                code,
                pool: Pool::new(),
                frame_labels,
                seg_entry_labels,
                seg_end_labels,
                alloc,
                write_all,
                exit_fail,
                fail_msg,
                print_i,
                print_bool,
                data_label,
                rt,
                macos,
                imports,
            }
        }

        fn fail(&mut self, msg: String) -> u32 {
            self.pool.fail_stub(&mut self.code, msg)
        }
        fn frame_fail(&mut self, pc: usize, what: &str) -> u32 {
            self.fail(format!("pmd runtime error: frame {pc}: {what}\n"))
        }

        // ----- encoding primitives -----
        fn insn(&mut self, w: u32) {
            self.code.emit_u32(w);
        }
        fn mov_reg(&mut self, dst: u32, src: u32) {
            self.insn(0xaa00_03e0 | (src << 16) | dst); // orr dst,xzr,src
        }
        fn add_reg(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x8b00_0000 | (b << 16) | (a << 5) | dst);
        }
        fn add_reg_lsl(&mut self, dst: u32, a: u32, b: u32, shift: u32) {
            self.insn(0x8b00_0000 | (b << 16) | (shift << 10) | (a << 5) | dst);
        }
        fn sub_reg(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0xcb00_0000 | (b << 16) | (a << 5) | dst);
        }
        fn and_reg(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x8a00_0000 | (b << 16) | (a << 5) | dst);
        }
        fn orr_reg(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0xaa00_0000 | (b << 16) | (a << 5) | dst);
        }
        fn eor_reg(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0xca00_0000 | (b << 16) | (a << 5) | dst);
        }
        fn bic_reg(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x8a20_0000 | (b << 16) | (a << 5) | dst);
        }
        fn mul_reg(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x9b00_7c00 | (b << 16) | (a << 5) | dst);
        }
        fn smulh(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x9b40_7c00 | (b << 16) | (a << 5) | dst);
        }
        fn sdiv(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x9ac0_0c00 | (b << 16) | (a << 5) | dst);
        }
        fn udiv(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x9ac0_0800 | (b << 16) | (a << 5) | dst);
        }
        /// dst = acc - a*b
        fn msub(&mut self, dst: u32, a: u32, b: u32, acc: u32) {
            self.insn(0x9b00_8000 | (b << 16) | (acc << 10) | (a << 5) | dst);
        }
        fn adds_reg(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0xab00_0000 | (b << 16) | (a << 5) | dst);
        }
        fn subs_reg(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0xeb00_0000 | (b << 16) | (a << 5) | dst);
        }
        fn cmp_reg(&mut self, a: u32, b: u32) {
            self.insn(0xeb00_001f | (b << 16) | (a << 5));
        }
        fn neg_reg(&mut self, dst: u32, src: u32) {
            self.insn(0xcb00_03e0 | (src << 16) | dst);
        }
        fn asr_imm(&mut self, dst: u32, src: u32, shift: u32) {
            // sbfm dst,src,#shift,#63
            self.insn(0x9340_0000 | (shift << 16) | (63 << 10) | (src << 5) | dst);
        }
        fn mov_imm(&mut self, reg: u32, val: u64) {
            if (val as i64) < 0 && (val as i64) >= -65536 {
                self.insn(0x9280_0000 | (((!val) & 0xffff) as u32) << 5 | reg); // movn
                return;
            }
            let mut first = true;
            for hw in 0..4 {
                let chunk = ((val >> (hw * 16)) & 0xffff) as u32;
                if chunk == 0 && !first {
                    continue;
                }
                if first && chunk == 0 && val != 0 {
                    continue;
                }
                if first {
                    self.insn(0xd280_0000 | (hw << 21) | (chunk << 5) | reg); // movz
                    first = false;
                } else {
                    self.insn(0xf280_0000 | (hw << 21) | (chunk << 5) | reg); // movk
                }
            }
            if first {
                self.insn(0xd280_0000 | reg); // movz reg,#0
            }
        }
        fn add_imm(&mut self, dst: u32, src: u32, val: i64) {
            if (0..4096).contains(&val) {
                self.insn(0x9100_0000 | ((val as u32) << 10) | (src << 5) | dst);
            } else if val >= 0 && val % 4096 == 0 && val / 4096 < 4096 {
                self.insn(0x9140_0000 | (((val / 4096) as u32) << 10) | (src << 5) | dst);
            } else if dst == SP || src == SP {
                // Shifted-register ADD encodes Rd/Rn=31 as XZR,
                // not SP, so a large frame adjustment on SP must
                // go through a scratch register (1.0.26: segment
                // frames over ~4 KiB took this path).
                assert!(dst != 16 && src != 16, "add_imm scratch conflict");
                if src == SP {
                    self.add_imm(17, SP, 0);
                } else {
                    self.mov_reg(17, src);
                }
                self.mov_imm(16, val as u64);
                self.add_reg(17, 17, 16);
                if dst == SP {
                    self.add_imm(SP, 17, 0);
                } else {
                    self.mov_reg(dst, 17);
                }
            } else {
                assert!(dst != 16 && src != 16, "add_imm scratch conflict");
                self.mov_imm(16, val as u64);
                self.add_reg(dst, src, 16);
            }
        }
        fn sub_imm(&mut self, dst: u32, src: u32, val: i64) {
            if (0..4096).contains(&val) {
                self.insn(0xd100_0000 | ((val as u32) << 10) | (src << 5) | dst);
            } else if val >= 0 && val % 4096 == 0 && val / 4096 < 4096 {
                self.insn(0xd140_0000 | (((val / 4096) as u32) << 10) | (src << 5) | dst);
            } else if dst == SP || src == SP {
                // See add_imm: shifted-register SUB Rd/Rn=31 is
                // XZR, not SP (1.0.26).
                assert!(dst != 16 && src != 16, "sub_imm scratch conflict");
                if src == SP {
                    self.add_imm(17, SP, 0);
                } else {
                    self.mov_reg(17, src);
                }
                self.mov_imm(16, val as u64);
                self.sub_reg(17, 17, 16);
                if dst == SP {
                    self.add_imm(SP, 17, 0);
                } else {
                    self.mov_reg(dst, 17);
                }
            } else {
                assert!(dst != 16 && src != 16, "sub_imm scratch conflict");
                self.mov_imm(16, val as u64);
                self.sub_reg(dst, src, 16);
            }
        }
        fn cmp_imm(&mut self, reg: u32, val: i64) {
            if (0..4096).contains(&val) {
                self.insn(0xf100_001f | ((val as u32) << 10) | (reg << 5));
            } else if val >= 0 && val % 4096 == 0 && val / 4096 < 4096 {
                self.insn(0xf140_001f | (((val / 4096) as u32) << 10) | (reg << 5));
            } else {
                assert!(reg != 16, "cmp_imm scratch conflict");
                self.mov_imm(16, val as u64);
                self.cmp_reg(reg, 16);
            }
        }
        fn ldr_off(&mut self, reg: u32, base: u32, off: i32) {
            assert!(off >= 0 && off % 8 == 0 && off / 8 < 4096);
            self.insn(0xf940_0000 | (((off / 8) as u32) << 10) | (base << 5) | reg);
        }
        fn str_off(&mut self, reg: u32, base: u32, off: i32) {
            assert!(off >= 0 && off % 8 == 0 && off / 8 < 4096);
            self.insn(0xf900_0000 | (((off / 8) as u32) << 10) | (base << 5) | reg);
        }
        fn ldrb_off(&mut self, reg: u32, base: u32, off: i32) {
            assert!((0..4096).contains(&off));
            self.insn(0x3940_0000 | ((off as u32) << 10) | (base << 5) | reg);
        }
        fn strb_off(&mut self, reg: u32, base: u32, off: i32) {
            assert!((0..4096).contains(&off));
            self.insn(0x3900_0000 | ((off as u32) << 10) | (base << 5) | reg);
        }
        fn ldr_d_off(&mut self, dreg: u32, base: u32, off: i32) {
            assert!(off >= 0 && off % 8 == 0 && off / 8 < 4096);
            self.insn(0xfd40_0000 | (((off / 8) as u32) << 10) | (base << 5) | dreg);
        }
        fn str_d_off(&mut self, dreg: u32, base: u32, off: i32) {
            assert!(off >= 0 && off % 8 == 0 && off / 8 < 4096);
            self.insn(0xfd00_0000 | (((off / 8) as u32) << 10) | (base << 5) | dreg);
        }
        fn str_pre(&mut self, reg: u32, base: u32, imm9: i32) {
            self.insn(
                0xf800_0000 | (((imm9 as u32) & 0x1ff) << 12) | (3 << 10) | (base << 5) | reg,
            );
        }
        fn ldr_post(&mut self, reg: u32, base: u32, imm9: i32) {
            self.insn(
                0xf840_0000 | (((imm9 as u32) & 0x1ff) << 12) | (1 << 10) | (base << 5) | reg,
            );
        }
        fn b(&mut self, label: u32) {
            self.code.fixup(label, FixKind::ArmBranch26);
            self.insn(0x1400_0000);
        }
        fn bl(&mut self, label: u32) {
            self.code.fixup(label, FixKind::ArmBranch26);
            self.insn(0x9400_0000);
        }
        fn bcond(&mut self, cond: u32, label: u32) {
            self.code.fixup(label, FixKind::ArmCond19);
            self.insn(0x5400_0000 | cond);
        }
        fn cbz(&mut self, reg: u32, label: u32) {
            self.code.fixup(label, FixKind::ArmCond19);
            self.insn(0xb400_0000 | reg);
        }
        fn cbnz(&mut self, reg: u32, label: u32) {
            self.code.fixup(label, FixKind::ArmCond19);
            self.insn(0xb500_0000 | reg);
        }
        fn ret(&mut self) {
            self.insn(0xd65f_03c0);
        }
        fn svc(&mut self) {
            self.insn(0xd400_0001);
        }
        /// adrp reg,label; add reg,reg,#lo12(label)
        fn adrp_add(&mut self, reg: u32, label: u32) {
            self.code.fixup(label, FixKind::ArmAdrp);
            self.insn(0x9000_0000 | reg);
            self.code.fixup(label, FixKind::ArmAddLo12);
            self.insn(0x9100_0000 | (reg << 5) | reg);
        }
        fn cset(&mut self, reg: u32, cond: u32) {
            self.insn(0x9a9f_07e0 | ((cond ^ 1) << 12) | reg);
        }
        fn csel(&mut self, dst: u32, a: u32, b: u32, cond: u32) {
            self.insn(0x9a80_0000 | (b << 16) | (cond << 12) | (a << 5) | dst);
        }
        // FP
        fn fadd(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x1e60_2800 | (b << 16) | (a << 5) | dst);
        }
        fn fsub(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x1e60_3800 | (b << 16) | (a << 5) | dst);
        }
        fn fmul(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x1e60_0800 | (b << 16) | (a << 5) | dst);
        }
        fn fdiv(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x1e60_1800 | (b << 16) | (a << 5) | dst);
        }
        fn fcmp(&mut self, a: u32, b: u32) {
            self.insn(0x1e60_2000 | (b << 16) | (a << 5));
        }
        fn fcsel(&mut self, dst: u32, a: u32, b: u32, cond: u32) {
            self.insn(0x1e60_0c00 | (b << 16) | (cond << 12) | (a << 5) | dst);
        }
        fn fneg(&mut self, dst: u32, src: u32) {
            self.insn(0x1e61_4000 | (src << 5) | dst);
        }
        fn fmov_d_x(&mut self, dreg: u32, reg: u32) {
            self.insn(0x9e67_0000 | (reg << 5) | dreg);
        }
        fn scvtf(&mut self, dreg: u32, reg: u32) {
            self.insn(0x9e62_0000 | (reg << 5) | dreg);
        }
        fn fcvtzs(&mut self, reg: u32, dreg: u32) {
            self.insn(0x9e78_0000 | (dreg << 5) | reg);
        }
        fn f64_const(&mut self, dreg: u32, val: f64) {
            let label = self.pool.blob(&mut self.code, &val.to_bits().to_le_bytes());
            self.adrp_add(16, label);
            self.ldr_d_off(dreg, 16, 0);
        }
        // ----- NEON packed (Phase 9): 2-wide f64. Encodings verified
        // against clang --target=aarch64-linux-gnu output. -----
        fn ldr_q(&mut self, v: u32, base: u32) {
            self.insn(0x3dc0_0000 | (base << 5) | v); // ldr q{v},[x{base}]
        }
        fn str_q(&mut self, v: u32, base: u32) {
            self.insn(0x3d80_0000 | (base << 5) | v); // str q{v},[x{base}]
        }
        /// Packed f64 binop v{dst}.2d = v{a} OP v{b}.
        fn neon_binop(&mut self, op: Op, dst: u32, a: u32, b: u32) {
            let base = match op {
                Op::AddF => 0x4e60_d400, // fadd.2d
                Op::SubF => 0x4ee0_d400, // fsub.2d
                Op::MulF => 0x6e60_dc00, // fmul.2d
                _ => 0x6e60_fc00,        // fdiv.2d
            };
            self.insn(base | (b << 16) | (a << 5) | dst);
        }
        fn neon_dup_d0(&mut self, v: u32) {
            self.insn(0x4e08_0400 | (v << 5) | v); // dup v{v}.2d,v{v}.d[0]
        }
        fn neon_dup_x(&mut self, v: u32, reg: u32) {
            self.insn(0x4e08_0c00 | (reg << 5) | v); // dup v{v}.2d,x{reg}
        }
        /// Expand two mask bytes at [x12 + x9] into v2: lane all-ones
        /// where mask byte == 0, else zero. Clobbers x2, x16.
        fn neon_mask_zero_expand(&mut self) {
            self.add_reg(16, 12, 9);
            self.insn(0x7940_0000 | (16 << 5) | 2); // ldrh w2,[x16]
            self.insn(0x6f00_e402); // movi v2.2d,#0
            self.insn(0x4e01_1c42); // ins v2.b[0],w2 (mask byte 0)
            self.insn(0x5308_7c42); // lsr w2,w2,#8
            self.insn(0x4e03_1c42); // ins v2.b[1],w2 (mask byte 1)
            self.insn(0x2f08_a442); // ushll v2.8h,v2.8b,#0
            self.insn(0x2f10_a442); // ushll v2.4s,v2.4h,#0
            self.insn(0x2f20_a442); // ushll v2.2d,v2.2s,#0
            self.insn(0x4ee0_9842); // cmeq v2.2d,v2.2d,#0
        }
        /// Pair-loop guard: branch to tail unless x9+2 <= x10.
        fn pair_guard(&mut self, tail: u32) {
            self.add_imm(2, 9, 2);
            self.cmp_reg(2, 10);
            self.bcond(HI, tail);
        }
        /// v{v} = pair at element x9 of vector x{ptr} (clobbers x16).
        fn load_pair_q(&mut self, v: u32, ptr: u32) {
            self.add_reg_lsl(16, ptr, 9, 3);
            self.ldr_q(v, 16);
        }
        /// Pair at element x9 of result x11 = v{v} (clobbers x16).
        fn store_pair_q(&mut self, v: u32) {
            self.add_reg_lsl(16, 11, 9, 3);
            self.str_q(v, 16);
        }
    }

    impl<'a> Cx<'a> {
        /// blr through a libSystem __got slot (macOS only).
        fn call_import(&mut self, idx: usize) {
            self.adrp_add(16, self.imports[idx]);
            self.ldr_off(16, 16, 0);
            self.insn(0xd63f_0200); // blr x16
        }

        /// macOS entry (LC_MAIN): dyld calls us like main(), so the
        /// AAPCS64 callee-saved registers belong to dyld and must be
        /// restored before returning (dyld then calls exit()).
        /// Pmd keeps its runtime state in x20-x25, so save the full
        /// x19-x28 + x29/x30 set; d8-d15 are never used by the
        /// codegen. Then _mmap the bump heap, run main, return 0.
        fn emit_start_macos(&mut self) {
            // stp x29,x30,[sp,#-16]!; mov x29,sp
            self.insn(0xa9bf_7bfd);
            self.insn(0x9100_03fd);
            for (a, b) in [(19, 20), (21, 22), (23, 24), (25, 26), (27, 28)] {
                // stp x{a},x{b},[sp,#-16]!
                self.insn(0xa9bf_0000 | (b << 10) | (SP << 5) | a);
            }
            self.mov_imm(20, 0);
            self.mov_imm(21, MAX_STEPS);
            self.mov_imm(22, 0);
            self.mov_imm(23, 0);
            // _mmap(NULL, HEAP_SIZE, PROT_READ|PROT_WRITE,
            //       MAP_PRIVATE|MAP_ANON (0x1002), -1, 0)
            self.mov_imm(0, 0);
            self.mov_imm(1, HEAP_SIZE);
            self.mov_imm(2, 3);
            self.mov_imm(3, 0x1002);
            self.mov_imm(4, u64::MAX);
            self.mov_imm(5, 0);
            self.call_import(0);
            let fail = self.fail("pmd runtime error: cannot allocate heap (mmap failed)\n".into());
            self.cbz(0, fail);
            self.mov_imm(16, u64::MAX); // MAP_FAILED
            self.cmp_reg(0, 16);
            self.bcond(EQ, fail);
            self.mov_reg(24, 0);
            self.mov_imm(25, HEAP_SIZE);
            self.add_reg(25, 25, 0);
            self.emit_globals_init();
            // Frame stack (1.0.26): _mmap a stack sized from the
            // declared call depth and largest segment frame,
            // switch SP to it for main, and restore dyld's stack
            // (saved in x28, itself saved above) before returning.
            self.add_imm(28, SP, 0);
            self.mov_imm(0, 0);
            self.mov_imm(1, self.plan.frame_stack_size);
            self.mov_imm(2, 3);
            self.mov_imm(3, 0x1002);
            self.mov_imm(4, u64::MAX);
            self.mov_imm(5, 0);
            self.call_import(0); // _mmap
            let stack_fail =
                self.fail("pmd runtime error: cannot allocate frame stack (mmap failed)\n".into());
            self.cbz(0, stack_fail);
            self.mov_imm(16, u64::MAX); // MAP_FAILED
            self.cmp_reg(0, 16);
            self.bcond(EQ, stack_fail);
            self.add_imm(SP, 0, self.plan.frame_stack_size as i64);
            self.mov_imm(0, 0);
            self.mov_imm(1, 0);
            let main = self.seg_entry_labels[self.plan.segments.len() - 1];
            self.bl(main);
            self.add_imm(SP, 28, 0); // back to dyld's stack
            self.mov_imm(0, 0);
            for (a, b) in [(27, 28), (25, 26), (23, 24), (21, 22), (19, 20)] {
                // ldp x{a},x{b},[sp],#16
                self.insn(0xa8c1_0000 | (b << 10) | (SP << 5) | a);
            }
            self.insn(0xa8c1_7bfd); // ldp x29,x30,[sp],#16
            self.ret();
        }

        fn emit_start(&mut self) {
            if self.macos {
                self.emit_start_macos();
                return;
            }
            self.mov_imm(20, 0); // steps
            self.mov_imm(21, MAX_STEPS); // step limit
            self.mov_imm(22, 0); // call depth
            self.mov_imm(23, 0); // call count
                                 // mmap(NULL, HEAP_SIZE, PROT_READ|PROT_WRITE,
                                 //      MAP_PRIVATE|MAP_ANONYMOUS, -1, 0)
            self.mov_imm(0, 0);
            self.mov_imm(1, HEAP_SIZE);
            self.mov_imm(2, 3);
            self.mov_imm(3, 0x22);
            self.mov_imm(4, u64::MAX); // -1
            self.mov_imm(5, 0);
            self.mov_imm(8, 222); // mmap
            self.svc();
            let fail = self.fail("pmd runtime error: cannot allocate heap (mmap failed)\n".into());
            self.cbz(0, fail);
            self.mov_imm(16, (-4096i64) as u64);
            self.cmp_reg(0, 16);
            self.bcond(HI, fail); // -4095..=-1 are errno returns
            self.mov_reg(24, 0); // heap bump pointer
            self.mov_imm(25, HEAP_SIZE);
            self.add_reg(25, 25, 0); // heap end
                                     // madvise(heap, HEAP_SIZE, MADV_HUGEPAGE), best effort.
            self.mov_reg(0, 24);
            self.mov_imm(1, HEAP_SIZE);
            self.mov_imm(2, 14);
            self.mov_imm(8, 233); // madvise
            self.svc();
            self.emit_globals_init();
            // Frame stack (1.0.26): mmap a stack sized from the
            // declared call depth and largest segment frame and
            // switch SP to it, as on x86_64.
            self.mov_imm(0, 0);
            self.mov_imm(1, self.plan.frame_stack_size);
            self.mov_imm(2, 3);
            self.mov_imm(3, 0x22);
            self.mov_imm(4, u64::MAX);
            self.mov_imm(5, 0);
            self.mov_imm(8, 222); // mmap
            self.svc();
            let stack_fail =
                self.fail("pmd runtime error: cannot allocate frame stack (mmap failed)\n".into());
            self.cbz(0, stack_fail);
            self.mov_imm(16, (-4096i64) as u64);
            self.cmp_reg(0, 16);
            self.bcond(HI, stack_fail);
            self.add_imm(SP, 0, self.plan.frame_stack_size as i64);
            self.mov_imm(0, 0); // no argument list for main
            self.mov_imm(1, 0); // no captures for main
            let main = self.seg_entry_labels[self.plan.segments.len() - 1];
            self.bl(main);
            self.mov_imm(0, 0);
            self.mov_imm(8, 93); // exit
            self.svc();
        }

        /// Initialize module globals in the data page (Phase 7).
        fn emit_globals_init(&mut self) {
            if self.prog.globals.is_empty() {
                return;
            }
            self.adrp_add(9, self.data_label);
            for (i, g) in self.prog.globals.iter().enumerate() {
                let off = GLOBALS_OFF + (i as i32) * 16;
                match g.lane {
                    crate::Lane::Str => {
                        let bytes = self.prog.strings[g.init_str_idx as usize].clone();
                        let label = self.pool.blob(&mut self.code, &bytes);
                        self.adrp_add(10, label);
                        self.str_off(10, 9, off);
                        self.mov_imm(10, bytes.len() as u64);
                        self.str_off(10, 9, off + 8);
                    }
                    _ => {
                        self.mov_imm(10, g.init_bits);
                        self.str_off(10, 9, off);
                        self.str_off(XZR, 9, off + 8);
                    }
                }
            }
        }

        fn emit_helpers(&mut self) {
            // alloc(x0 = size) -> x0 = ptr. Clobbers x16 only.
            self.code.place(self.alloc);
            self.add_imm(0, 0, 15);
            self.mov_imm(16, 15);
            self.bic_reg(0, 0, 16);
            self.mov_reg(16, 24);
            self.add_reg(24, 24, 0);
            let oom = self.fail("pmd runtime error: out of memory (AOT heap exhausted)\n".into());
            self.cmp_reg(24, 25);
            self.bcond(HI, oom);
            self.cmp_reg(24, 16);
            self.bcond(LO, oom); // wrapped around
            self.mov_reg(0, 16);
            self.ret();

            // write_all(x0 = fd, x1 = ptr, x2 = len). Clobbers x0,x8,x9.
            self.code.place(self.write_all);
            if self.macos {
                // _write loop; save x30 (blr clobbers it).
                self.str_pre(30, SP, -16);
                self.mov_reg(9, 0);
                let loop_l = self.code.label();
                let done_l = self.code.label();
                self.code.place(loop_l);
                self.cbz(2, done_l);
                self.mov_reg(0, 9);
                self.call_import(1); // _write
                self.cmp_imm(0, 0);
                self.bcond(LE, self.exit_fail);
                self.add_reg(1, 1, 0);
                self.sub_reg(2, 2, 0);
                self.b(loop_l);
                self.code.place(done_l);
                self.ldr_post(30, SP, 16);
                self.ret();
            } else {
                self.mov_reg(9, 0);
                let loop_l = self.code.label();
                let done_l = self.code.label();
                self.code.place(loop_l);
                self.cbz(2, done_l);
                self.mov_reg(0, 9);
                self.mov_imm(8, 64); // write
                self.svc();
                self.cmp_imm(0, 0);
                self.bcond(LE, self.exit_fail);
                self.add_reg(1, 1, 0);
                self.sub_reg(2, 2, 0);
                self.b(loop_l);
                self.code.place(done_l);
                self.ret();
            }

            // exit_fail: exit(1)
            self.code.place(self.exit_fail);
            self.mov_imm(0, 1);
            if self.macos {
                self.call_import(2); // _exit
            } else {
                self.mov_imm(8, 93);
                self.svc();
            }

            // fail_msg(x1 = ptr, x2 = len): write to stderr, exit(1)
            self.code.place(self.fail_msg);
            self.mov_imm(0, 2);
            self.bl(self.write_all);
            self.b(self.exit_fail);

            self.emit_print_i();
            self.emit_print_bool();
        }

        /// print_i(x0 = value): signed decimal + newline to stdout.
        fn emit_print_i(&mut self) {
            self.code.place(self.print_i);
            self.str_pre(30, SP, -16);
            self.sub_imm(SP, SP, 32);
            self.add_imm(1, SP, 32); // cursor = end of buffer
            self.sub_imm(1, 1, 1);
            self.mov_imm(2, b'\n' as u64);
            self.strb_off(2, 1, 0);
            self.mov_imm(9, 0); // sign flag
            self.cmp_imm(0, 0);
            let digits = self.code.label();
            self.bcond(GE, digits);
            self.mov_imm(9, 1);
            self.neg_reg(0, 0); // magnitude (correct even for i64::MIN)
            self.code.place(digits);
            self.mov_imm(10, 10);
            let digit_loop = self.code.label();
            self.code.place(digit_loop);
            self.udiv(3, 0, 10);
            self.msub(4, 3, 10, 0); // remainder
            self.add_imm(4, 4, b'0' as i64);
            self.sub_imm(1, 1, 1);
            self.strb_off(4, 1, 0);
            self.mov_reg(0, 3);
            self.cbnz(0, digit_loop);
            let write = self.code.label();
            self.cbz(9, write);
            self.sub_imm(1, 1, 1);
            self.mov_imm(2, b'-' as u64);
            self.strb_off(2, 1, 0);
            self.code.place(write);
            self.add_imm(2, SP, 32);
            self.sub_reg(2, 2, 1); // len
            self.mov_imm(0, 1);
            self.bl(self.write_all);
            self.add_imm(SP, SP, 32);
            self.ldr_post(30, SP, 16);
            self.ret();
        }

        /// print_bool(x0 = 0/1)
        fn emit_print_bool(&mut self) {
            self.code.place(self.print_bool);
            let false_l = self.code.label();
            let write = self.code.label();
            self.cbz(0, false_l);
            let t = self.pool.blob(&mut self.code, b"true\n");
            self.adrp_add(1, t);
            self.mov_imm(2, 5);
            self.b(write);
            self.code.place(false_l);
            let f = self.pool.blob(&mut self.code, b"false\n");
            self.adrp_add(1, f);
            self.mov_imm(2, 6);
            self.code.place(write);
            self.mov_imm(0, 1);
            self.b(self.write_all); // tail call
        }

        fn emit_stubs(&mut self) {
            for (label, msg) in std::mem::take(&mut self.pool.stubs) {
                self.code.place(label);
                let s = self.pool.blob(&mut self.code, msg.as_bytes());
                self.adrp_add(1, s);
                self.mov_imm(2, msg.len() as u64);
                self.b(self.fail_msg);
            }
        }
    }

    impl<'a> Cx<'a> {
        fn seg(&self, seg: usize) -> &'a Segment {
            &self.plan.segments[seg]
        }
        fn target_label(&self, seg: usize, target: usize) -> u32 {
            if target >= self.seg(seg).end {
                self.seg_end_labels[seg]
            } else {
                self.frame_labels[target]
            }
        }
        /// x16 = x19 + off (address scratch)
        fn slot_addr(&mut self, off: i32) {
            if (0..4096).contains(&off) {
                self.insn(0x9100_0000 | ((off as u32) << 10) | (19 << 5) | 16);
            } else {
                self.mov_imm(16, off as u64);
                self.add_reg(16, 19, 16);
            }
        }
        fn load_off(&mut self, reg: u32, off: i32) {
            if off % 8 == 0 && off / 8 < 4096 {
                self.ldr_off(reg, 19, off);
            } else {
                self.slot_addr(off);
                self.ldr_off(reg, 16, 0);
            }
        }
        fn store_off(&mut self, reg: u32, off: i32) {
            if off % 8 == 0 && off / 8 < 4096 {
                self.str_off(reg, 19, off);
            } else {
                self.slot_addr(off);
                self.str_off(reg, 16, 0);
            }
        }
        fn load_d_off(&mut self, dreg: u32, off: i32) {
            if off % 8 == 0 && off / 8 < 4096 {
                self.ldr_d_off(dreg, 19, off);
            } else {
                self.slot_addr(off);
                self.ldr_d_off(dreg, 16, 0);
            }
        }
        fn store_d_off(&mut self, dreg: u32, off: i32) {
            if off % 8 == 0 && off / 8 < 4096 {
                self.str_d_off(dreg, 19, off);
            } else {
                self.slot_addr(off);
                self.str_d_off(dreg, 16, 0);
            }
        }
        fn check_valid(&mut self, seg: usize, cur: usize, operand: i32) {
            if proven_computed(self.plan, seg, cur, operand) {
                return;
            }
            let off = self.seg(seg).valid_off(operand as usize);
            if off < 4096 {
                self.ldrb_off(16, 19, off);
            } else {
                self.slot_addr(off);
                self.ldrb_off(16, 16, 0);
            }
            let stub = self.frame_fail(cur, &format!("value %{operand} has not been computed"));
            self.cbz(16, stub);
        }
        fn set_valid(&mut self, seg: usize, pc: usize) {
            if !self.plan.seg_needs_validity[seg] {
                return;
            }
            let off = self.seg(seg).valid_off(pc);
            self.mov_imm(17, 1);
            if off < 4096 {
                self.strb_off(17, 19, off);
            } else {
                self.slot_addr(off);
                self.strb_off(17, 16, 0);
            }
        }
        fn load_operand(&mut self, reg: u32, seg: usize, cur: usize, operand: i32) {
            self.check_valid(seg, cur, operand);
            let off = self.seg(seg).slot_off(operand as usize);
            self.load_off(reg, off);
        }
        fn load_operand_len(&mut self, reg: u32, seg: usize, operand: i32) {
            let off = self.seg(seg).slot_off(operand as usize) + 8;
            self.load_off(reg, off);
        }
        fn store_result(&mut self, seg: usize, pc: usize, reg: u32) {
            let off = self.seg(seg).slot_off(pc);
            self.store_off(reg, off);
            self.store_off(XZR, off + 8);
            self.set_valid(seg, pc);
        }
        fn store_result2(&mut self, seg: usize, pc: usize, reg0: u32, reg1: u32) {
            let off = self.seg(seg).slot_off(pc);
            self.store_off(reg0, off);
            self.store_off(reg1, off + 8);
            self.set_valid(seg, pc);
        }
        fn store_f_result(&mut self, seg: usize, pc: usize, dreg: u32) {
            let off = self.seg(seg).slot_off(pc);
            self.store_d_off(dreg, off);
            self.store_off(XZR, off + 8);
            self.set_valid(seg, pc);
        }
        fn copy_operand(&mut self, seg: usize, cur: usize, operand: i32) {
            self.load_operand(0, seg, cur, operand);
            self.load_operand_len(1, seg, operand);
            self.store_result2(seg, cur, 0, 1);
        }

        fn emit_segment(&mut self, seg: usize) {
            self.code.place(self.seg_entry_labels[seg]);
            let epilogue = self.code.label();
            self.insn(0xa9bf_7bfd); // stp x29,x30,[sp,#-16]!
            self.insn(0x9100_03fd); // mov x29,sp
            self.str_pre(19, SP, -16);
            let frame_size = self.seg(seg).frame_size() as i64;
            self.sub_imm(SP, SP, frame_size);
            self.add_imm(19, SP, 0); // mov x19,sp
            self.str_off(0, 19, 0); // argument list pointer
            self.str_off(1, 19, 8); // capture list pointer
                                    // Zero the validity bytes (skipped when proven).
            if self.plan.seg_needs_validity[seg] {
                let valid_base = 16 + (self.seg(seg).len() * 16) as i64;
                self.add_imm(0, 19, valid_base);
                self.mov_imm(1, self.seg(seg).len() as u64);
                let zero_loop = self.code.label();
                let zero_done = self.code.label();
                self.code.place(zero_loop);
                self.cbz(1, zero_done);
                self.strb_off(XZR, 0, 0);
                self.add_imm(0, 0, 1);
                self.sub_imm(1, 1, 1);
                self.b(zero_loop);
                self.code.place(zero_done);
            }
            for pc in self.seg(seg).start..self.seg(seg).end {
                self.emit_frame(seg, pc, epilogue);
            }
            self.code.place(self.seg_end_labels[seg]);
            if let Some(fi) = self.seg(seg).func {
                let name = self
                    .prog
                    .function_name(&self.prog.functions[fi])
                    .to_string();
                let stub = self.fail(format!(
                    "pmd runtime error: function {name} ended without a return\n"
                ));
                self.b(stub);
            }
            self.code.place(epilogue);
            self.add_imm(SP, SP, frame_size);
            self.ldr_post(19, SP, 16);
            self.insn(0xa8c1_7bfd); // ldp x29,x30,[sp],#16
            self.ret();
        }

        fn emit_frame(&mut self, seg: usize, pc: usize, epilogue: u32) {
            self.code.place(self.frame_labels[pc]);
            self.add_imm(20, 20, 1);
            self.cmp_reg(20, 21);
            let stub = self.fail("pmd runtime error: step limit exceeded\n".into());
            self.bcond(HI, stub);

            let f = self.prog.frames[pc];
            let lane = self.plan.lanes[pc];
            match f.op {
                Op::ConstF64 | Op::ConstI64 => {
                    let bits = self.prog.consts[f.imm as usize];
                    self.mov_imm(0, bits);
                    self.store_result(seg, pc, 0);
                }
                Op::ConstBool => {
                    self.mov_imm(0, f.imm as u64);
                    self.store_result(seg, pc, 0);
                }
                Op::Param => {
                    self.load_off(2, 0); // argument list pointer
                    self.ldr_off(0, 2, f.imm * 16);
                    self.ldr_off(1, 2, f.imm * 16 + 8);
                    self.store_result2(seg, pc, 0, 1);
                }
                Op::Arg => {
                    self.check_valid(seg, pc, f.a);
                    self.add_imm(0, 19, self.plan.arg_off[&pc] as i64);
                    let off = self.seg(seg).slot_off(pc);
                    self.store_off(0, off);
                    self.mov_imm(2, 1);
                    self.store_off(2, off + 8);
                    self.set_valid(seg, pc);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(2, aoff);
                    self.load_off(3, aoff + 8);
                    self.str_off(2, 0, 0);
                    self.str_off(3, 0, 8);
                }
                Op::ArgPush => {
                    self.check_valid(seg, pc, f.a);
                    self.check_valid(seg, pc, f.b);
                    self.add_imm(0, 19, self.plan.arg_off[&pc] as i64);
                    self.mov_reg(11, 0); // new list
                    let off = self.seg(seg).slot_off(pc);
                    self.store_off(11, off);
                    self.load_operand_len(2, seg, f.a);
                    self.add_imm(2, 2, 1);
                    self.store_off(2, off + 8);
                    self.set_valid(seg, pc);
                    self.load_operand_len(10, seg, f.a);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(12, aoff); // old list
                    self.mov_imm(9, 0);
                    let loop_l = self.code.label();
                    let done_l = self.code.label();
                    self.code.place(loop_l);
                    self.cmp_reg(9, 10);
                    self.bcond(HS, done_l);
                    self.add_reg_lsl(16, 12, 9, 4);
                    self.ldr_off(2, 16, 0);
                    self.ldr_off(3, 16, 8);
                    self.add_reg_lsl(16, 11, 9, 4);
                    self.str_off(2, 16, 0);
                    self.str_off(3, 16, 8);
                    self.add_imm(9, 9, 1);
                    self.b(loop_l);
                    self.code.place(done_l);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(2, boff);
                    self.load_off(3, boff + 8);
                    self.add_reg_lsl(16, 11, 10, 4);
                    self.str_off(2, 16, 0);
                    self.str_off(3, 16, 8);
                }
                Op::Call => {
                    let callee = &self.prog.functions[f.imm as usize];
                    let name = self.prog.function_name(callee).to_string();
                    let nparams = callee.params.len();
                    self.cmp_imm(22, self.prog.max_call_depth as i64);
                    let stub = self.frame_fail(
                        pc,
                        &format!(
                            "call depth limit exceeded (max_call_depth={}) calling {name}",
                            self.prog.max_call_depth
                        ),
                    );
                    self.bcond(HS, stub);
                    self.add_imm(23, 23, 1);
                    self.cmp_imm(23, self.prog.call_budget as i64);
                    let stub = self.frame_fail(
                        pc,
                        &format!(
                            "call budget exceeded (call_budget={}) calling {name}",
                            self.prog.call_budget
                        ),
                    );
                    self.bcond(HI, stub);
                    if nparams == 0 {
                        self.mov_imm(0, 0);
                    } else {
                        self.load_operand(0, seg, pc, f.a);
                    }
                    self.mov_imm(1, 0); // plain calls have no captures
                    self.add_imm(22, 22, 1);
                    let target = self.seg_entry_labels[f.imm as usize];
                    self.bl(target);
                    self.sub_imm(22, 22, 1);
                    self.store_result2(seg, pc, 0, 1);
                }
                Op::Return => {
                    self.load_operand(0, seg, pc, f.a);
                    self.load_operand_len(1, seg, f.a);
                    self.b(epilogue);
                }
                // Phase 7 inline ops (AArch64).
                Op::Capture => {
                    self.load_off(0, 8);
                    let stub = self.frame_fail(pc, "capture not supplied");
                    self.cbz(0, stub);
                    self.ldr_off(2, 0, f.imm * 16);
                    self.ldr_off(3, 0, f.imm * 16 + 8);
                    self.store_result2(seg, pc, 2, 3);
                }
                Op::ClosureNew => {
                    let ncapt = self.prog.functions[f.imm as usize].captures.len();
                    if ncapt > 0 {
                        self.check_valid(seg, pc, f.a);
                    }
                    self.mov_imm(0, (16 + ncapt * 16) as u64);
                    self.bl(self.alloc);
                    self.mov_reg(11, 0);
                    let off = self.seg(seg).slot_off(pc);
                    self.store_off(11, off);
                    self.mov_imm(2, ncapt as u64);
                    self.store_off(2, off + 8);
                    self.set_valid(seg, pc);
                    self.mov_imm(2, f.imm as u64);
                    self.str_off(2, 11, 0);
                    self.mov_imm(2, ncapt as u64);
                    self.str_off(2, 11, 8);
                    if ncapt > 0 {
                        let aoff = self.seg(seg).slot_off(f.a as usize);
                        self.load_off(12, aoff);
                        for i in 0..ncapt as i32 {
                            self.ldr_off(2, 12, i * 16);
                            self.ldr_off(3, 12, i * 16 + 8);
                            self.str_off(2, 11, 16 + i * 16);
                            self.str_off(3, 11, 16 + i * 16 + 8);
                        }
                    }
                }
                Op::CallClosure => {
                    self.check_valid(seg, pc, f.a);
                    self.check_valid(seg, pc, f.b);
                    self.cmp_imm(22, self.prog.max_call_depth as i64);
                    let stub = self.frame_fail(
                        pc,
                        &format!(
                            "call depth limit exceeded (max_call_depth={}) calling closure",
                            self.prog.max_call_depth
                        ),
                    );
                    self.bcond(HS, stub);
                    self.add_imm(23, 23, 1);
                    self.cmp_imm(23, self.prog.call_budget as i64);
                    let stub = self.frame_fail(
                        pc,
                        &format!(
                            "call budget exceeded (call_budget={}) calling closure",
                            self.prog.call_budget
                        ),
                    );
                    self.bcond(HI, stub);
                    self.mov_imm(0, 128);
                    self.bl(self.alloc);
                    self.mov_reg(11, 0);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(2, boff);
                    self.str_off(2, 11, 0);
                    self.str_off(XZR, 11, 8);
                    let off = self.seg(seg).slot_off(pc);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(2, aoff);
                    self.store_off(2, off);
                    self.store_off(11, off + 8);
                    self.set_valid(seg, pc);
                    self.load_off(0, off);
                    self.ldr_off(2, 0, 0);
                    let done = self.code.label();
                    for (fi, func) in self.prog.functions.iter().enumerate() {
                        if func.params != [crate::Lane::I64] || func.ret != crate::Lane::I64 {
                            continue;
                        }
                        let next = self.code.label();
                        self.cmp_imm(2, fi as i64);
                        self.bcond(NE, next);
                        self.load_off(0, off + 8);
                        self.load_off(1, off);
                        self.add_imm(1, 1, 16);
                        self.add_imm(22, 22, 1);
                        let target = self.seg_entry_labels[fi];
                        self.bl(target);
                        self.sub_imm(22, 22, 1);
                        self.b(done);
                        self.code.place(next);
                    }
                    let stub = self.frame_fail(pc, "invalid closure value");
                    self.b(stub);
                    self.code.place(done);
                    self.store_result2(seg, pc, 0, 1);
                }
                Op::GlobalGet => {
                    self.adrp_add(9, self.data_label);
                    let off = GLOBALS_OFF + f.imm * 16;
                    self.ldr_off(2, 9, off);
                    self.ldr_off(3, 9, off + 8);
                    self.store_result2(seg, pc, 2, 3);
                }
                Op::GlobalSet => {
                    self.check_valid(seg, pc, f.a);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(2, aoff);
                    self.load_off(3, aoff + 8);
                    self.adrp_add(9, self.data_label);
                    let off = GLOBALS_OFF + f.imm * 16;
                    self.str_off(2, 9, off);
                    self.str_off(3, 9, off + 8);
                    self.store_result2(seg, pc, 2, 3);
                }
                Op::ResultOk | Op::ResultErr => {
                    self.check_valid(seg, pc, f.a);
                    self.mov_imm(0, 32);
                    self.bl(self.alloc);
                    self.mov_reg(11, 0);
                    let off = self.seg(seg).slot_off(pc);
                    self.store_off(11, off);
                    self.store_off(XZR, off + 8);
                    self.set_valid(seg, pc);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    if f.op == Op::ResultOk {
                        self.mov_imm(2, 1);
                        self.str_off(2, 11, 0);
                        self.load_off(2, aoff);
                        self.str_off(2, 11, 8);
                        self.str_off(XZR, 11, 16);
                        self.str_off(XZR, 11, 24);
                    } else {
                        self.str_off(XZR, 11, 0);
                        self.str_off(XZR, 11, 8);
                        self.load_off(2, aoff);
                        self.load_off(3, aoff + 8);
                        self.str_off(2, 11, 16);
                        self.str_off(3, 11, 24);
                    }
                }
                Op::ResultIsOk => {
                    self.load_operand(0, seg, pc, f.a);
                    self.ldr_off(2, 0, 0);
                    self.store_result(seg, pc, 2);
                }
                Op::ResultUnwrap => {
                    self.load_operand(0, seg, pc, f.a);
                    self.ldr_off(2, 0, 0);
                    let ok = self.code.label();
                    self.cbnz(2, ok);
                    self.ldr_off(11, 0, 16);
                    self.ldr_off(12, 0, 24);
                    let prefix = format!("pmd runtime error: frame {pc}: result_unwrap on Err: ");
                    let label = self.pool.blob(&mut self.code, prefix.as_bytes());
                    self.adrp_add(1, label);
                    self.mov_imm(2, prefix.len() as u64);
                    self.mov_imm(0, 2);
                    self.bl(self.write_all);
                    self.mov_reg(1, 11);
                    self.mov_reg(2, 12);
                    self.mov_imm(0, 2);
                    self.bl(self.write_all);
                    let nl = self.pool.blob(&mut self.code, b"\n");
                    self.adrp_add(1, nl);
                    self.mov_imm(2, 1);
                    self.mov_imm(0, 2);
                    self.bl(self.write_all);
                    self.b(self.exit_fail);
                    self.code.place(ok);
                    self.ldr_off(2, 0, 8);
                    self.store_result(seg, pc, 2);
                }
                Op::ResultTry => {
                    self.load_operand(0, seg, pc, f.a);
                    self.ldr_off(2, 0, 0);
                    let ok = self.code.label();
                    self.cbnz(2, ok);
                    self.mov_imm(1, 0);
                    self.b(epilogue);
                    self.code.place(ok);
                    self.ldr_off(2, 0, 8);
                    self.store_result(seg, pc, 2);
                }
                Op::ResultUnwrapOr => {
                    self.check_valid(seg, pc, f.b);
                    self.load_operand(0, seg, pc, f.a);
                    self.ldr_off(2, 0, 0);
                    let use_default = self.code.label();
                    self.cbz(2, use_default);
                    self.ldr_off(2, 0, 8);
                    let done = self.code.label();
                    self.b(done);
                    self.code.place(use_default);
                    let boff = self.seg(seg).slot_off(f.b as usize);
                    self.load_off(2, boff);
                    self.code.place(done);
                    self.store_result(seg, pc, 2);
                }
                Op::ResultErrMsg => {
                    self.load_operand(0, seg, pc, f.a);
                    self.ldr_off(2, 0, 0);
                    let empty = self.code.label();
                    self.cbnz(2, empty);
                    self.ldr_off(2, 0, 16);
                    self.ldr_off(3, 0, 24);
                    let done = self.code.label();
                    self.b(done);
                    self.code.place(empty);
                    let label = self.pool.blob(&mut self.code, b"");
                    self.adrp_add(2, label);
                    self.mov_imm(3, 0);
                    self.code.place(done);
                    self.store_result2(seg, pc, 2, 3);
                }
                Op::AddF | Op::SubF | Op::MulF | Op::DivF => {
                    if lane == Lane::F64 {
                        self.check_valid(seg, pc, f.a);
                        self.check_valid(seg, pc, f.b);
                        self.load_d_off(0, self.seg(seg).slot_off(f.a as usize));
                        self.load_d_off(1, self.seg(seg).slot_off(f.b as usize));
                        match f.op {
                            Op::AddF => self.fadd(0, 0, 1),
                            Op::SubF => self.fsub(0, 0, 1),
                            Op::MulF => self.fmul(0, 0, 1),
                            _ => self.fdiv(0, 0, 1),
                        }
                        self.store_f_result(seg, pc, 0);
                    } else {
                        self.vec_binop_f(seg, pc, f.op);
                    }
                }
                Op::NegF => {
                    if lane == Lane::F64 {
                        self.check_valid(seg, pc, f.a);
                        self.load_d_off(0, self.seg(seg).slot_off(f.a as usize));
                        self.fneg(0, 0);
                        self.store_f_result(seg, pc, 0);
                    } else {
                        self.vec_neg(seg, pc);
                    }
                }
                Op::AddI | Op::SubI => {
                    self.load_operand(0, seg, pc, f.a);
                    self.load_operand(1, seg, pc, f.b);
                    if f.op == Op::AddI {
                        self.adds_reg(0, 0, 1);
                    } else {
                        self.subs_reg(0, 0, 1);
                    }
                    let stub = self.frame_fail(pc, "integer overflow");
                    self.bcond(VS, stub);
                    self.store_result(seg, pc, 0);
                }
                Op::MulI => {
                    self.load_operand(0, seg, pc, f.a);
                    self.load_operand(1, seg, pc, f.b);
                    self.mul_reg(2, 0, 1);
                    self.smulh(3, 0, 1);
                    self.asr_imm(4, 2, 63);
                    self.cmp_reg(3, 4);
                    let stub = self.frame_fail(pc, "integer overflow");
                    self.bcond(NE, stub);
                    self.store_result(seg, pc, 2);
                }
                Op::DivI => {
                    self.load_operand(0, seg, pc, f.a);
                    self.load_operand(1, seg, pc, f.b);
                    let stub = self.frame_fail(pc, "integer division by zero");
                    self.cbz(1, stub);
                    self.mov_imm(2, u64::MAX); // -1
                    self.cmp_reg(1, 2);
                    let ok = self.code.label();
                    self.bcond(NE, ok);
                    self.mov_imm(2, i64::MIN as u64);
                    self.cmp_reg(0, 2);
                    let stub = self.frame_fail(pc, "integer overflow");
                    self.bcond(EQ, stub);
                    self.code.place(ok);
                    self.sdiv(0, 0, 1);
                    self.store_result(seg, pc, 0);
                }
                Op::CmpGtF | Op::CmpLtF | Op::CmpEqF => {
                    if lane == Lane::Bool {
                        self.check_valid(seg, pc, f.a);
                        self.check_valid(seg, pc, f.b);
                        self.load_d_off(0, self.seg(seg).slot_off(f.a as usize));
                        self.load_d_off(1, self.seg(seg).slot_off(f.b as usize));
                        self.fcmp(0, 1);
                        // NaN (unordered) must compare false for all three:
                        // gt via GT, lt via MI (N=1 only when a<b ordered).
                        let cond = match f.op {
                            Op::CmpGtF => GT,
                            Op::CmpLtF => MI,
                            _ => EQ,
                        };
                        self.cset(0, cond);
                        self.store_result(seg, pc, 0);
                    } else {
                        self.vec_cmp_f(seg, pc, f.op);
                    }
                }
                Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                    self.load_operand(0, seg, pc, f.a);
                    self.load_operand(1, seg, pc, f.b);
                    self.cmp_reg(0, 1);
                    let cond = match f.op {
                        Op::CmpGtI => GT,
                        Op::CmpLtI => LT,
                        _ => EQ,
                    };
                    self.cset(0, cond);
                    self.store_result(seg, pc, 0);
                }
                Op::Select => {
                    if lane == Lane::VecF64 {
                        self.vec_select(seg, pc);
                    } else {
                        self.load_operand(2, seg, pc, f.a);
                        self.check_valid(seg, pc, f.b);
                        self.check_valid(seg, pc, f.imm);
                        let boff = self.seg(seg).slot_off(f.b as usize);
                        let eoff = self.seg(seg).slot_off(f.imm as usize);
                        self.load_off(0, boff);
                        self.load_off(1, boff + 8);
                        self.load_off(3, eoff);
                        self.load_off(4, eoff + 8);
                        self.cmp_imm(2, 0);
                        self.csel(0, 0, 3, NE);
                        self.csel(1, 1, 4, NE);
                        self.store_result2(seg, pc, 0, 1);
                    }
                }
                Op::SelectZero => {
                    if lane == Lane::VecF64 {
                        self.vec_select_zero(seg, pc);
                    } else {
                        self.load_operand(2, seg, pc, f.a);
                        self.check_valid(seg, pc, f.b);
                        self.load_d_off(0, self.seg(seg).slot_off(f.b as usize));
                        self.fmov_d_x(1, XZR);
                        self.cmp_imm(2, 0);
                        self.fcsel(0, 0, 1, NE);
                        self.store_f_result(seg, pc, 0);
                    }
                }
                Op::ReduceSum => self.reduce_sum(seg, pc),
                Op::ReduceCount => self.reduce_count(seg, pc),
                Op::AssertFinite => {
                    if lane == Lane::F64 {
                        self.load_operand(0, seg, pc, f.a);
                        self.mov_imm(2, 0x7ff0_0000_0000_0000);
                        self.and_reg(3, 0, 2);
                        self.cmp_reg(3, 2);
                        let stub = self.frame_fail(pc, "assert_finite contract violated");
                        self.bcond(EQ, stub);
                        self.store_result(seg, pc, 0);
                    } else {
                        self.vec_assert_finite(seg, pc);
                    }
                }
                Op::PrintF => self.emit_rt_call(seg, pc),
                Op::PrintI => {
                    self.load_operand(0, seg, pc, f.a);
                    self.bl(self.print_i);
                    self.copy_operand(seg, pc, f.a);
                }
                Op::PrintBool => {
                    self.load_operand(0, seg, pc, f.a);
                    self.bl(self.print_bool);
                    self.copy_operand(seg, pc, f.a);
                }
                Op::JumpIfFalse => {
                    self.load_operand(0, seg, pc, f.a);
                    self.store_result(seg, pc, 0);
                    let target = self.target_label(seg, f.imm as usize);
                    self.cbz(0, target);
                }
                Op::LoopStart => {
                    let (depth, end_pc) = self.plan.loop_start[&pc];
                    self.load_operand(0, seg, pc, f.a);
                    self.cmp_imm(0, 0);
                    let stub = self.frame_fail(pc, "loop count out of allowed range");
                    self.bcond(LT, stub);
                    self.cmp_imm(0, MAX_LOOP_ITERATIONS);
                    let stub = self.frame_fail(pc, "loop count out of allowed range");
                    self.bcond(GT, stub);
                    self.store_result(seg, pc, 0);
                    let loff = self.seg(seg).loop_off(depth);
                    self.store_off(0, loff);
                    self.store_off(XZR, loff + 8);
                    let target = self.target_label(seg, end_pc + 1);
                    self.cbz(0, target);
                }
                Op::LoopEnd => {
                    let (depth, start_pc) = self.plan.loop_end[&pc];
                    let loff = self.seg(seg).loop_off(depth);
                    self.load_off(0, loff);
                    self.sub_imm(0, 0, 1);
                    self.store_off(0, loff);
                    self.cmp_imm(0, 0);
                    let done = self.code.label();
                    self.bcond(LE, done);
                    self.load_off(1, loff + 8);
                    self.add_imm(1, 1, 1);
                    self.store_off(1, loff + 8);
                    self.store_result(seg, pc, 1);
                    let target = self.frame_labels[start_pc + 1];
                    self.b(target);
                    self.code.place(done);
                    self.load_off(1, loff + 8);
                    self.add_imm(1, 1, 1);
                    self.store_result(seg, pc, 1);
                }
                Op::LoopIndex => {
                    let depth = self.plan.loop_index_depth[&pc];
                    let loff = self.seg(seg).loop_off(depth);
                    self.load_off(0, loff + 8);
                    self.store_result(seg, pc, 0);
                }
                Op::LoadArena => self.load_arena(seg, pc),
                Op::ArrayI64New | Op::ArrayF64New => self.array_new(seg, pc),
                Op::ArrayLen => {
                    self.check_valid(seg, pc, f.a);
                    self.load_operand_len(0, seg, f.a);
                    self.store_result(seg, pc, 0);
                }
                Op::ArrayI64Get | Op::ArrayF64Get => {
                    self.check_valid(seg, pc, f.a);
                    self.load_operand(0, seg, pc, f.b);
                    self.load_operand_len(1, seg, f.a);
                    self.cmp_reg(0, 1);
                    let stub = self.frame_fail(pc, "array index out of bounds");
                    self.bcond(HS, stub);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(12, aoff);
                    self.add_reg_lsl(16, 12, 0, 3);
                    self.ldr_off(2, 16, 0);
                    self.store_result(seg, pc, 2);
                }
                Op::ArrayI64Set | Op::ArrayF64Set => self.array_set(seg, pc),
                Op::I64ToF64 => {
                    self.load_operand(0, seg, pc, f.a);
                    self.scvtf(0, 0);
                    self.store_f_result(seg, pc, 0);
                }
                Op::F64ToI64 => {
                    self.load_operand(0, seg, pc, f.a);
                    self.mov_imm(2, 0x7ff0_0000_0000_0000);
                    self.and_reg(3, 0, 2);
                    self.cmp_reg(3, 2);
                    let stub = self.frame_fail(pc, "f64_to_i64: value is out of i64 range");
                    self.bcond(EQ, stub);
                    self.load_d_off(0, self.seg(seg).slot_off(f.a as usize));
                    self.f64_const(1, -9223372036854775808.0);
                    self.fcmp(0, 1);
                    let stub = self.frame_fail(pc, "f64_to_i64: value is out of i64 range");
                    self.bcond(MI, stub); // x < i64::MIN
                    self.f64_const(1, 9223372036854775808.0);
                    self.fcmp(0, 1);
                    let stub = self.frame_fail(pc, "f64_to_i64: value is out of i64 range");
                    self.bcond(GE, stub); // x >= 2^63
                    self.fcvtzs(0, 0);
                    self.store_result(seg, pc, 0);
                }
                Op::NotBool => {
                    self.load_operand(0, seg, pc, f.a);
                    self.mov_imm(2, 1);
                    self.eor_reg(0, 0, 2);
                    self.store_result(seg, pc, 0);
                }
                Op::AndBool | Op::OrBool => {
                    self.load_operand(0, seg, pc, f.a);
                    self.load_operand(1, seg, pc, f.b);
                    if f.op == Op::AndBool {
                        self.and_reg(0, 0, 1);
                    } else {
                        self.orr_reg(0, 0, 1);
                    }
                    self.store_result(seg, pc, 0);
                }
                op if aot_rt_op(op) => self.emit_rt_call(seg, pc),
                _ => unreachable!("every opcode is inline or runtime"),
            }
        }

        /// Host-operation frame: fill the runtime context in the
        /// data page and call the embedded native runtime (pmd_rt).
        /// Context layout is documented in runtime/pmd_rt.rs; the
        /// heap cursor/end sync through ctx[1]/ctx[0] because the
        /// runtime allocates from the same bump heap (x24/x25 here).
        /// The runtime is AAPCS64 compiled code: it preserves
        /// x19-x28, which hold all AOT state, and segment frames
        /// keep sp 16-byte aligned as it expects.
        fn emit_rt_call(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            let (use_a, use_b, use_c) = rt_operand_fields(f.op);
            let use_a = use_a && f.a >= 0;
            if use_a {
                self.check_valid(seg, pc, f.a);
            }
            if use_b {
                self.check_valid(seg, pc, f.b);
            }
            if use_c {
                self.check_valid(seg, pc, f.imm);
            }
            // x9 = ctx (data page); ctx[0] = heap end, ctx[1] = cursor
            self.adrp_add(9, self.data_label);
            self.str_off(25, 9, 0);
            self.str_off(24, 9, 8);
            // ctx[3] = opcode byte, ctx[4] = frame index
            self.mov_imm(10, rt_op_code(f.op));
            self.str_off(10, 9, 24);
            self.mov_imm(10, pc as u64);
            self.str_off(10, 9, 32);
            // ctx[5] = destination slot address
            self.add_imm(10, 19, self.seg(seg).slot_off(pc) as i64);
            self.str_off(10, 9, 40);
            // ctx[6..9] = operand slot addresses (or null)
            for (field, used, operand) in [(48, use_a, f.a), (56, use_b, f.b), (64, use_c, f.imm)] {
                if used {
                    self.add_imm(10, 19, self.seg(seg).slot_off(operand as usize) as i64);
                } else {
                    self.mov_imm(10, 0);
                }
                self.str_off(10, 9, field);
            }
            // ctx[9..11] = constant pool pointer/length (const_str /
            // const_bytes only)
            if matches!(
                f.op,
                Op::ConstStr | Op::ConstBytes | Op::FfiCallI64 | Op::FfiCallStr
            ) {
                let bytes = self.prog.strings[f.imm as usize].clone();
                let label = self.pool.blob(&mut self.code, &bytes);
                self.adrp_add(10, label);
                self.str_off(10, 9, 72);
                self.mov_imm(10, bytes.len() as u64);
                self.str_off(10, 9, 80);
            } else {
                self.mov_imm(10, 0);
                self.str_off(10, 9, 72);
                self.str_off(10, 9, 80);
            }
            if matches!(
                f.op,
                Op::FfiCallI64
                    | Op::FfiCallStr
                    | Op::SqliteOpen
                    | Op::SqliteExec
                    | Op::SqliteQuery
                    | Op::SqliteClose
            ) {
                for (ctx_off, got_off) in [
                    (88, GOT_DLOPEN_OFF),
                    (96, GOT_DLSYM_OFF),
                    (104, GOT_DLERROR_OFF),
                ] {
                    self.ldr_off(10, 9, got_off);
                    self.str_off(10, 9, ctx_off);
                }
            } else {
                self.str_off(XZR, 9, 88);
                self.str_off(XZR, 9, 96);
                self.str_off(XZR, 9, 104);
            }
            // pmd_rt(ctx); reload the heap cursor afterwards.
            self.mov_reg(0, 9);
            self.bl(self.rt);
            self.adrp_add(9, self.data_label);
            self.ldr_off(24, 9, 8);
            self.set_valid(seg, pc);
        }
    }

    impl<'a> Cx<'a> {
        /// Allocate result vector; result pointer ends in x11 and the
        /// result slot is stored.
        fn alloc_vec_result(&mut self, seg: usize, pc: usize, len_operand: i32, elem_bytes: u64) {
            self.load_operand_len(0, seg, len_operand);
            if elem_bytes == 8 {
                self.add_reg_lsl(0, XZR, 0, 3);
            }
            self.bl(self.alloc);
            self.mov_reg(11, 0);
            let off = self.seg(seg).slot_off(pc);
            self.store_off(11, off);
            self.load_operand_len(2, seg, len_operand);
            self.store_off(2, off + 8);
            self.set_valid(seg, pc);
        }
        fn check_vec_lens(&mut self, seg: usize, pc: usize, a: i32, b: i32) {
            self.load_operand_len(0, seg, a);
            self.load_operand_len(1, seg, b);
            self.cmp_reg(0, 1);
            let stub = self.frame_fail(pc, "vector length mismatch");
            self.bcond(NE, stub);
        }
        /// d{dreg} = element x9 of vector at x{ptr}
        fn load_elem_d(&mut self, dreg: u32, ptr: u32) {
            self.add_reg_lsl(16, ptr, 9, 3);
            self.ldr_d_off(dreg, 16, 0);
        }
        /// element x9 of vector at x11 = d{dreg}
        fn store_elem_d(&mut self, dreg: u32) {
            self.add_reg_lsl(16, 11, 9, 3);
            self.str_d_off(dreg, 16, 0);
        }

        fn vec_binop_f(&mut self, seg: usize, pc: usize, op: Op) {
            let f = self.prog.frames[pc];
            let a_vec = self.plan.lanes[f.a as usize] == Lane::VecF64;
            let b_vec = self.plan.lanes[f.b as usize] == Lane::VecF64;
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            if a_vec && b_vec {
                self.check_vec_lens(seg, pc, f.a, f.b);
            }
            let len_op = if a_vec { f.a } else { f.b };
            self.alloc_vec_result(seg, pc, len_op, 8);
            self.load_operand_len(10, seg, len_op);
            if a_vec {
                let off = self.seg(seg).slot_off(f.a as usize);
                self.load_off(12, off);
            }
            if b_vec {
                let off = self.seg(seg).slot_off(f.b as usize);
                self.load_off(13, off);
            }
            self.mov_imm(9, 0);
            // NEON pair loop (2 f64/iter), scalar tail below.
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(pair_l);
            self.pair_guard(tail_l);
            if a_vec {
                self.load_pair_q(0, 12);
            } else {
                self.load_d_off(0, self.seg(seg).slot_off(f.a as usize));
                self.neon_dup_d0(0);
            }
            if b_vec {
                self.load_pair_q(1, 13);
            } else {
                self.load_d_off(1, self.seg(seg).slot_off(f.b as usize));
                self.neon_dup_d0(1);
            }
            self.neon_binop(op, 0, 0, 1);
            self.store_pair_q(0);
            self.add_imm(9, 9, 2);
            self.b(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            if a_vec {
                self.load_elem_d(0, 12);
            } else {
                self.load_d_off(0, self.seg(seg).slot_off(f.a as usize));
            }
            if b_vec {
                self.load_elem_d(1, 13);
            } else {
                self.load_d_off(1, self.seg(seg).slot_off(f.b as usize));
            }
            match op {
                Op::AddF => self.fadd(0, 0, 1),
                Op::SubF => self.fsub(0, 0, 1),
                Op::MulF => self.fmul(0, 0, 1),
                _ => self.fdiv(0, 0, 1),
            }
            self.store_elem_d(0);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
        }

        fn vec_cmp_f(&mut self, seg: usize, pc: usize, op: Op) {
            let f = self.prog.frames[pc];
            let a_vec = self.plan.lanes[f.a as usize] == Lane::VecF64;
            let b_vec = self.plan.lanes[f.b as usize] == Lane::VecF64;
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            if a_vec && b_vec {
                self.check_vec_lens(seg, pc, f.a, f.b);
            }
            let len_op = if a_vec { f.a } else { f.b };
            self.alloc_vec_result(seg, pc, len_op, 1);
            self.load_operand_len(10, seg, len_op);
            if a_vec {
                let off = self.seg(seg).slot_off(f.a as usize);
                self.load_off(12, off);
            }
            if b_vec {
                let off = self.seg(seg).slot_off(f.b as usize);
                self.load_off(13, off);
            }
            self.mov_imm(9, 0);
            // NEON pair loop: fcmgt/fcmeq.2d, extract lane bytes.
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(pair_l);
            self.pair_guard(tail_l);
            if a_vec {
                self.load_pair_q(0, 12);
            } else {
                self.load_d_off(0, self.seg(seg).slot_off(f.a as usize));
                self.neon_dup_d0(0);
            }
            if b_vec {
                self.load_pair_q(1, 13);
            } else {
                self.load_d_off(1, self.seg(seg).slot_off(f.b as usize));
                self.neon_dup_d0(1);
            }
            match op {
                Op::CmpGtF => self.insn(0x6ee0_e402 | (1 << 16)), // fcmgt v2,v0,v1
                Op::CmpLtF => self.insn(0x6ee0_e402 | (1 << 5)),  // fcmgt v2,v1,v0 (rm=0)
                _ => self.insn(0x4e60_e402 | (1 << 16)),          // fcmeq v2,v0,v1
            }
            self.insn(0x0e01_3c42); // umov w2,v2.b[0]
            self.insn(0x0e11_3c43); // umov w3,v2.b[8]
            self.mov_imm(15, 1);
            self.and_reg(2, 2, 15);
            self.and_reg(3, 3, 15);
            self.add_reg_lsl(2, 2, 3, 8);
            self.add_reg(16, 11, 9);
            self.insn(0x7900_0000 | (16 << 5) | 2); // strh w2,[x16]
            self.add_imm(9, 9, 2);
            self.b(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            if a_vec {
                self.load_elem_d(0, 12);
            } else {
                self.load_d_off(0, self.seg(seg).slot_off(f.a as usize));
            }
            if b_vec {
                self.load_elem_d(1, 13);
            } else {
                self.load_d_off(1, self.seg(seg).slot_off(f.b as usize));
            }
            self.fcmp(0, 1);
            let cond = match op {
                Op::CmpGtF => GT,
                Op::CmpLtF => MI,
                _ => EQ,
            };
            self.cset(2, cond);
            self.add_reg(16, 11, 9);
            self.strb_off(2, 16, 0);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
        }

        fn vec_select(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            self.check_valid(seg, pc, f.imm);
            self.check_vec_lens(seg, pc, f.a, f.b);
            self.check_vec_lens(seg, pc, f.a, f.imm);
            self.alloc_vec_result(seg, pc, f.a, 8);
            self.load_operand_len(10, seg, f.a);
            let moff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(12, moff);
            let boff = self.seg(seg).slot_off(f.b as usize);
            self.load_off(13, boff);
            let eoff = self.seg(seg).slot_off(f.imm as usize);
            self.load_off(14, eoff);
            self.mov_imm(9, 0);
            // NEON pair loop: expand mask, blend then/else.
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(pair_l);
            self.pair_guard(tail_l);
            self.neon_mask_zero_expand(); // v2 = all-ones where mask==0
            self.load_pair_q(0, 13); // then
            self.load_pair_q(1, 14); // else
            self.insn(0x4e20_1c21 | (2 << 16)); // and v1.16b,v1,v2
            self.insn(0x4e60_1c02 | (2 << 16)); // bic v2.16b,v0,v2
            self.insn(0x4ea0_1c42 | (1 << 16)); // orr v2.16b,v2,v1
            self.store_pair_q(2);
            self.add_imm(9, 9, 2);
            self.b(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            self.add_reg(16, 12, 9);
            self.ldrb_off(2, 16, 0);
            self.load_elem_d(0, 13);
            self.load_elem_d(1, 14);
            self.cmp_imm(2, 0);
            self.fcsel(0, 0, 1, NE);
            self.store_elem_d(0);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
        }

        fn vec_select_zero(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            self.check_vec_lens(seg, pc, f.a, f.b);
            self.alloc_vec_result(seg, pc, f.a, 8);
            self.load_operand_len(10, seg, f.a);
            let moff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(12, moff);
            let voff = self.seg(seg).slot_off(f.b as usize);
            self.load_off(13, voff);
            self.fmov_d_x(1, XZR);
            self.mov_imm(9, 0);
            // NEON pair loop: bic values with zero-mask.
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(pair_l);
            self.pair_guard(tail_l);
            self.neon_mask_zero_expand();
            self.load_pair_q(0, 13);
            self.insn(0x4e60_1c02 | (2 << 16)); // bic v2.16b,v0,v2
            self.store_pair_q(2);
            self.add_imm(9, 9, 2);
            self.b(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            self.add_reg(16, 12, 9);
            self.ldrb_off(2, 16, 0);
            self.load_elem_d(0, 13);
            self.cmp_imm(2, 0);
            self.fcsel(0, 0, 1, NE);
            self.store_elem_d(0);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
        }

        fn vec_neg(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.alloc_vec_result(seg, pc, f.a, 8);
            self.load_operand_len(10, seg, f.a);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(12, aoff);
            self.mov_imm(9, 0);
            // NEON pair loop: fneg.2d.
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(pair_l);
            self.pair_guard(tail_l);
            self.load_pair_q(0, 12);
            self.insn(0x6ee0_f800); // fneg v0.2d,v0.2d
            self.store_pair_q(0);
            self.add_imm(9, 9, 2);
            self.b(pair_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            self.load_elem_d(0, 12);
            self.fneg(0, 0);
            self.store_elem_d(0);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
        }

        fn vec_assert_finite(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.load_operand_len(10, seg, f.a);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(12, aoff);
            self.mov_imm(15, 0x7ff);
            self.neon_dup_x(1, 15); // v1 = 0x7ff lanes
            self.mov_imm(9, 0);
            // NEON pair loop: ushr 52, cmeq vs 0x7ff.
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(pair_l);
            self.pair_guard(tail_l);
            self.load_pair_q(0, 12);
            self.insn(0x6f4c_0400); // ushr v0.2d,v0.2d,#52
            self.insn(0x6ee0_8c00 | (1 << 16)); // cmeq v0.2d,v0,v1
            self.insn(0x4e08_3c02); // mov x2,v0.d[0]
            self.insn(0x4e18_3c03); // mov x3,v0.d[1]
            self.orr_reg(2, 2, 3);
            let stub = self.frame_fail(pc, "assert_finite contract violated");
            self.cbnz(2, stub);
            self.add_imm(9, 9, 2);
            self.b(pair_l);
            self.code.place(tail_l);
            self.mov_imm(15, 0x7ff0_0000_0000_0000);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            self.add_reg_lsl(16, 12, 9, 3);
            self.ldr_off(2, 16, 0);
            self.and_reg(2, 2, 15);
            self.cmp_reg(2, 15);
            let stub = self.frame_fail(pc, "assert_finite contract violated");
            self.bcond(EQ, stub);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
            self.copy_operand(seg, pc, f.a);
        }

        fn reduce_sum(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.load_operand_len(10, seg, f.a);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(12, aoff);
            // Packed accumulator = -0.0 lanes (f64 Sum identity).
            self.mov_imm(15, 0x8000_0000_0000_0000);
            self.neon_dup_x(0, 15);
            self.mov_imm(9, 0);
            // NEON pair loop; reassociates vs sequential interpreter
            // order (documented, last bits may differ).
            let pair_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(pair_l);
            self.pair_guard(tail_l);
            self.load_pair_q(1, 12);
            self.neon_binop(Op::AddF, 0, 0, 1);
            self.add_imm(9, 9, 2);
            self.b(pair_l);
            self.code.place(tail_l);
            self.insn(0x7e70_d800); // faddp d0,v0.2d
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            self.load_elem_d(1, 12);
            self.fadd(0, 0, 1);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
            self.store_f_result(seg, pc, 0);
        }

        fn reduce_count(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.load_operand_len(10, seg, f.a);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(12, aoff);
            self.mov_imm(0, 0); // total
            self.mov_imm(9, 0);
            // NEON 16-wide loop: uaddlp chain sums 16 mask bytes.
            let wide_l = self.code.label();
            let tail_l = self.code.label();
            self.code.place(wide_l);
            self.add_imm(2, 9, 16);
            self.cmp_reg(2, 10);
            self.bcond(HI, tail_l);
            self.add_reg(16, 12, 9);
            self.ldr_q(2, 16);
            self.insn(0x6e20_2842); // uaddlp v2.8h,v2.16b
            self.insn(0x6e60_2842); // uaddlp v2.4s,v2.8h
            self.insn(0x6ea0_2842); // uaddlp v2.2d,v2.4s
            self.insn(0x4e08_3c43); // mov x3,v2.d[0]
            self.insn(0x4e18_3c44); // mov x4,v2.d[1]
            self.add_reg(0, 0, 3);
            self.add_reg(0, 0, 4);
            self.add_imm(9, 9, 16);
            self.b(wide_l);
            self.code.place(tail_l);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            self.add_reg(16, 12, 9);
            self.ldrb_off(2, 16, 0);
            self.add_reg(0, 0, 2);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
            self.store_result(seg, pc, 0);
        }

        fn load_arena(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            if f.flags == crate::ownership::OWN_MUTATE {
                // own_mutate: alias the installed immutable vector
                // slot (see the x86 backend note).
                self.check_valid(seg, pc, f.a);
                self.check_valid(seg, pc, f.b);
                let boff = self.seg(seg).slot_off(f.b as usize);
                let off = self.seg(seg).slot_off(pc);
                self.load_off(0, boff);
                self.store_off(0, off);
                self.load_off(0, boff + 8);
                self.store_off(0, off + 8);
                self.set_valid(seg, pc);
                return;
            }
            let desc = self.prog.arenas[f.imm as usize];
            self.mov_imm(0, desc.count * 8);
            self.bl(self.alloc);
            self.mov_reg(11, 0);
            let off = self.seg(seg).slot_off(pc);
            self.store_off(11, off);
            self.mov_imm(2, desc.count);
            self.store_off(2, off + 8);
            self.set_valid(seg, pc);
            self.mov_imm(10, desc.count);
            match desc.gen {
                3 => self.mov_imm(15, (desc.gen_param as f64).to_bits()),
                0 => self.mov_imm(15, 0),
                _ => {}
            }
            self.mov_imm(9, 0);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            match desc.gen {
                1 => {
                    self.scvtf(0, 9);
                    self.store_elem_d(0);
                }
                2 => {
                    let p = desc.gen_param.max(1) as u64;
                    self.mov_imm(2, p);
                    self.udiv(3, 9, 2);
                    self.msub(3, 3, 2, 9); // i mod p
                    self.scvtf(0, 3);
                    self.store_elem_d(0);
                }
                _ => {
                    self.add_reg_lsl(16, 11, 9, 3);
                    self.str_off(15, 16, 0);
                }
            }
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
        }

        fn array_new(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            self.load_operand(10, seg, pc, f.a);
            self.cmp_imm(10, 0);
            let stub = self.frame_fail(pc, "array length out of allowed range");
            self.bcond(LT, stub);
            self.cmp_imm(10, crate::MAX_ARRAY_ELEMENTS as i64);
            let stub = self.frame_fail(pc, "array length out of allowed range");
            self.bcond(GT, stub);
            // Small non-escaping arrays: stack scratch (1.0.6).
            let heap_l = self.code.label();
            let have_l = self.code.label();
            if let Some(&scratch) = self.plan.array_off.get(&pc) {
                self.cmp_imm(10, 16);
                self.bcond(HI, heap_l);
                self.add_imm(11, 19, scratch as i64);
                self.b(have_l);
                self.code.place(heap_l);
            }
            self.add_reg_lsl(0, XZR, 10, 3);
            self.bl(self.alloc);
            self.mov_reg(11, 0);
            self.code.place(have_l);
            let off = self.seg(seg).slot_off(pc);
            self.store_off(11, off);
            self.store_off(10, off + 8);
            self.set_valid(seg, pc);
            let boff = self.seg(seg).slot_off(f.b as usize);
            self.load_off(15, boff);
            self.mov_imm(9, 0);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            self.add_reg_lsl(16, 11, 9, 3);
            self.str_off(15, 16, 0);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
        }

        fn array_set(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
            self.check_valid(seg, pc, f.a);
            self.check_valid(seg, pc, f.b);
            self.check_valid(seg, pc, f.imm);
            self.load_operand(0, seg, pc, f.b);
            self.load_operand_len(1, seg, f.a);
            self.cmp_reg(0, 1);
            let stub = self.frame_fail(pc, "array index out of bounds");
            self.bcond(HS, stub);
            self.load_operand_len(10, seg, f.a);
            let off = self.seg(seg).slot_off(pc);
            if self.plan.array_inplace.contains(&pc) {
                // Unique, dead source: mutate in place (1.0.6).
                let aoff = self.seg(seg).slot_off(f.a as usize);
                self.load_off(11, aoff);
                self.store_off(11, off);
                self.store_off(10, off + 8);
                self.set_valid(seg, pc);
                self.load_operand(9, seg, pc, f.b);
                let voff = self.seg(seg).slot_off(f.imm as usize);
                self.load_off(2, voff);
                self.add_reg_lsl(16, 11, 9, 3);
                self.str_off(2, 16, 0);
                return;
            }
            let heap_l = self.code.label();
            let have_l = self.code.label();
            if let Some(&scratch) = self.plan.array_off.get(&pc) {
                self.cmp_imm(10, 16);
                self.bcond(HI, heap_l);
                self.add_imm(11, 19, scratch as i64);
                self.b(have_l);
                self.code.place(heap_l);
            }
            self.add_reg_lsl(0, XZR, 10, 3);
            self.bl(self.alloc);
            self.mov_reg(11, 0);
            self.code.place(have_l);
            self.store_off(11, off);
            self.store_off(10, off + 8);
            self.set_valid(seg, pc);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(12, aoff);
            self.mov_imm(9, 0);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_reg(9, 10);
            self.bcond(HS, done_l);
            self.add_reg_lsl(16, 12, 9, 3);
            self.ldr_off(2, 16, 0);
            self.add_reg_lsl(16, 11, 9, 3);
            self.str_off(2, 16, 0);
            self.add_imm(9, 9, 1);
            self.b(loop_l);
            self.code.place(done_l);
            self.load_operand(9, seg, pc, f.b);
            let voff = self.seg(seg).slot_off(f.imm as usize);
            self.load_off(2, voff);
            self.add_reg_lsl(16, 11, 9, 3);
            self.str_off(2, 16, 0);
        }
    }
}
