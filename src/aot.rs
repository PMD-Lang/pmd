//! Phase 3: AOT native code generation for Linux x86_64 and AArch64.
//!
//! Original clean-room implementation. The compiler emits a static ELF64
//! executable directly: no dynamic linker, no libc, only Linux syscalls
//! (`write`, `mmap`, `exit`). Instruction encodings and the ELF layout
//! follow the public x86_64 / AArch64 and ELF specifications.
//!
//! Supported subset (48 of 94 opcodes): scalar f64/i64/bool constants,
//! arithmetic, comparisons, select, conversions and boolean logic,
//! arena load, vector arithmetic/comparison/select, reductions,
//! bounded copy-on-write i64/f64 arrays, functions with bounded
//! recursion, counted loops, forward jumps, `assert_finite`, and
//! `print_f` / `print_i` / `print_bool`. Any other opcode (strings,
//! bytes, JSON, file/time/random stdlib, `print_str`) is rejected at
//! compile time with a clear error; a wrong binary is never produced.
//!
//! Runtime model, identical in spirit to the interpreter:
//! - Each SSA frame has a 16-byte slot (word0 = scalar bits or heap
//!   pointer, word1 = element length for vectors/arrays/args) plus a
//!   validity byte, so reading a value skipped by a jump is a
//!   deterministic runtime error, exactly as in the interpreter.
//! - Call depth, call budget, and the 100M step limit are enforced.
//! - Checked i64 arithmetic, division by zero, bounds checks, vector
//!   length checks, loop-count range, and `assert_finite` all fail
//!   with a message on stderr and exit code 1.
//! - Heap values (vectors, arrays, argument lists) come from a bump
//!   allocator over a 1 GiB anonymous `mmap`; nothing is freed.
//! - `print_f` prints plain decimal notation (no exponent) with up to
//!   16 significant digits; integer-valued results in i64 range print
//!   exactly. The last digit can differ from the interpreter's
//!   shortest-round-trip formatting for some values.

use std::collections::HashMap;

use crate::{verify, Lane, Op, Program};

/// Native compilation target.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AotTarget {
    X86_64,
    AArch64,
}

impl AotTarget {
    pub fn parse(s: &str) -> Option<AotTarget> {
        match s {
            "x86_64" | "x86-64" | "amd64" => Some(AotTarget::X86_64),
            "aarch64" | "arm64" => Some(AotTarget::AArch64),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            AotTarget::X86_64 => "x86_64",
            AotTarget::AArch64 => "aarch64",
        }
    }
    fn elf_machine(self) -> u16 {
        match self {
            AotTarget::X86_64 => 62,   // EM_X86_64
            AotTarget::AArch64 => 183, // EM_AARCH64
        }
    }
    fn page_align(self) -> usize {
        match self {
            AotTarget::X86_64 => 0x1000,
            // Align for up to 64 KiB pages so the binary also loads on
            // AArch64 kernels configured with large pages.
            AotTarget::AArch64 => 0x1_0000,
        }
    }
}

/// Whether the AOT compiler supports this opcode (in a supported lane).
pub fn aot_supported_op(op: Op) -> bool {
    matches!(
        op,
        Op::ConstF64
            | Op::ConstI64
            | Op::ConstBool
            | Op::LoadArena
            | Op::Param
            | Op::Arg
            | Op::ArgPush
            | Op::Call
            | Op::Return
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
            | Op::PrintBool
            | Op::JumpIfFalse
            | Op::LoopStart
            | Op::LoopEnd
            | Op::LoopIndex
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
    )
}

fn aot_supported_lane(lane: Lane) -> bool {
    matches!(
        lane,
        Lane::F64
            | Lane::I64
            | Lane::Bool
            | Lane::VecF64
            | Lane::VecBool
            | Lane::ArrI64
            | Lane::ArrF64
            | Lane::Args
    )
}

const HEAP_SIZE: u64 = 1 << 30; // 1 GiB bump-allocator arena (virtual)
const MAX_STEPS: u64 = 100_000_000;
const MAX_LOOP_ITERATIONS: i64 = 10_000_000;
const BASE_VADDR: u64 = 0x40_0000;
const ELF_HEADER_LEN: usize = 64;
const PHDR_LEN: usize = 56;
const CODE_FILE_OFFSET: usize = ELF_HEADER_LEN + 2 * PHDR_LEN; // 176

/// One code segment: a function body or main.
struct Segment {
    start: usize,
    end: usize,
    /// Function index, or None for main.
    func: Option<usize>,
    /// Maximum loop nesting depth in this segment.
    max_loop_depth: usize,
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
        align_up(base + self.max_loop_depth * 16, 16) as i32
    }
}

fn align_up(v: usize, a: usize) -> usize {
    (v + a - 1) / a * a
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
}

fn build_plan(prog: &Program, target: AotTarget) -> Result<Plan, String> {
    let lanes = verify(prog)?;
    for f in prog.functions.iter() {
        for lane in f.params.iter().chain(std::iter::once(&f.ret)) {
            if !aot_supported_lane(*lane) {
                return Err(format!(
                    "AOT target {}: function {} has {} in its signature, which AOT does not support yet; run it with the interpreter (pmd run)",
                    target.name(),
                    prog.function_name(f),
                    lane.name()
                ));
            }
        }
    }
    for (pc, frame) in prog.frames.iter().enumerate() {
        if !aot_supported_op(frame.op) {
            return Err(format!(
                "AOT target {}: frame {pc}: opcode {} is not supported by AOT yet (strings/bytes/JSON/file/time/random/HTTP are interpreter-only; web serving runs on the host runtime); run it with the interpreter (pmd run)",
                target.name(),
                frame.op.name()
            ));
        }
        if !aot_supported_lane(lanes[pc]) {
            return Err(format!(
                "AOT target {}: frame {pc}: {} produces {}, which AOT does not support yet; run it with the interpreter (pmd run)",
                target.name(),
                frame.op.name(),
                lanes[pc].name()
            ));
        }
    }

    let mut segments: Vec<Segment> = Vec::new();
    for (fi, f) in prog.functions.iter().enumerate() {
        segments.push(Segment {
            start: f.entry as usize,
            end: f.entry as usize + f.len as usize,
            func: Some(fi),
            max_loop_depth: 0,
        });
    }
    segments.push(Segment {
        start: prog.main_entry,
        end: prog.frames.len(),
        func: None,
        max_loop_depth: 0,
    });

    // Loop matching / nesting (the verifier already proved nesting).
    let mut loop_start = HashMap::new();
    let mut loop_end = HashMap::new();
    let mut loop_index_depth = HashMap::new();
    for seg in segments.iter_mut() {
        let mut stack: Vec<usize> = Vec::new();
        for pc in seg.start..seg.end {
            match prog.frames[pc].op {
                Op::LoopStart => {
                    let depth = stack.len();
                    seg.max_loop_depth = seg.max_loop_depth.max(depth + 1);
                    loop_start.insert(pc, (depth, prog.frames[pc].imm as usize));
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

    Ok(Plan { lanes, segments, loop_start, loop_end, loop_index_depth })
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
            BASE_VADDR + (CODE_FILE_OFFSET + off) as u64
        }
    }
    fn resolve(&mut self) {
        let fixups = std::mem::take(&mut self.fixups);
        for fx in fixups {
            let target = self.target_vaddr(fx.label);
            let instr_vaddr = BASE_VADDR + (CODE_FILE_OFFSET + fx.pos) as u64;
            match fx.kind {
                FixKind::X86Rel32 => {
                    let disp = target as i64 - (instr_vaddr as i64 + 4);
                    let disp = i32::try_from(disp).expect("AOT rel32 out of range");
                    self.bytes[fx.pos..fx.pos + 4].copy_from_slice(&disp.to_le_bytes());
                }
                FixKind::ArmBranch26 => {
                    let off = (target as i64 - instr_vaddr as i64) / 4;
                    assert!((-1 << 25) <= off && off < (1 << 25), "AOT branch out of range");
                    let mut w = u32::from_le_bytes(
                        self.bytes[fx.pos..fx.pos + 4].try_into().unwrap(),
                    );
                    w = (w & !0x03ff_ffff) | ((off as u32) & 0x03ff_ffff);
                    self.bytes[fx.pos..fx.pos + 4].copy_from_slice(&w.to_le_bytes());
                }
                FixKind::ArmCond19 => {
                    let off = (target as i64 - instr_vaddr as i64) / 4;
                    assert!((-1 << 18) <= off && off < (1 << 18), "AOT cond branch out of range");
                    let mut w = u32::from_le_bytes(
                        self.bytes[fx.pos..fx.pos + 4].try_into().unwrap(),
                    );
                    w = (w & !(0x7_ffff << 5)) | (((off as u32) & 0x7_ffff) << 5);
                    self.bytes[fx.pos..fx.pos + 4].copy_from_slice(&w.to_le_bytes());
                }
                FixKind::ArmAdrp => {
                    let page_diff =
                        (target & !0xfff) as i64 - (instr_vaddr & !0xfff) as i64;
                    let imm21 = page_diff >> 12;
                    assert!(
                        (-1 << 20) <= imm21 && imm21 < (1 << 20),
                        "AOT adrp out of range"
                    );
                    let imm = imm21 as u32;
                    let mut w = u32::from_le_bytes(
                        self.bytes[fx.pos..fx.pos + 4].try_into().unwrap(),
                    );
                    w = (w & !((0x3 << 29) | (0x7_ffff << 5)))
                        | ((imm & 0x3) << 29)
                        | (((imm >> 2) & 0x7_ffff) << 5);
                    self.bytes[fx.pos..fx.pos + 4].copy_from_slice(&w.to_le_bytes());
                }
                FixKind::ArmAddLo12 => {
                    let mut w = u32::from_le_bytes(
                        self.bytes[fx.pos..fx.pos + 4].try_into().unwrap(),
                    );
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
            while code.bytes.len() % 8 != 0 {
                code.bytes.push(0);
            }
            code.place(id);
            code.emit(&bytes);
        }
    }
}

/// Assemble the final static ELF64 executable around the emitted code.
/// `data_label` (heap-end cell on x86_64) is bound to the writable page.
fn build_elf(target: AotTarget, code: &mut Code, data_label: u32) -> Vec<u8> {
    let align = target.page_align();
    let code_end = CODE_FILE_OFFSET + code.bytes.len();
    let data_offset = align_up(code_end, align);
    code.abs_labels.insert(data_label, BASE_VADDR + data_offset as u64);
    code.resolve();

    let entry = BASE_VADDR + CODE_FILE_OFFSET as u64; // _start is first
    let mut out = vec![0u8; CODE_FILE_OFFSET];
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
    out[56..58].copy_from_slice(&2u16.to_le_bytes()); // two PT_LOADs
    // Program headers
    let phdr = |out: &mut [u8], idx: usize, flags: u32, offset: u64, filesz: u64, memsz: u64| {
        let b = ELF_HEADER_LEN + idx * PHDR_LEN;
        out[b..b + 4].copy_from_slice(&1u32.to_le_bytes()); // PT_LOAD
        out[b + 4..b + 8].copy_from_slice(&flags.to_le_bytes());
        out[b + 8..b + 16].copy_from_slice(&offset.to_le_bytes());
        out[b + 16..b + 24].copy_from_slice(&(BASE_VADDR + offset).to_le_bytes());
        out[b + 24..b + 32].copy_from_slice(&(BASE_VADDR + offset).to_le_bytes());
        out[b + 32..b + 40].copy_from_slice(&filesz.to_le_bytes());
        out[b + 40..b + 48].copy_from_slice(&memsz.to_le_bytes());
        out[b + 48..b + 56].copy_from_slice(&(align as u64).to_le_bytes());
    };
    phdr(&mut out, 0, 5, 0, code_end as u64, code_end as u64); // R+X
    phdr(&mut out, 1, 6, data_offset as u64, 8, align as u64); // R+W
    out.extend_from_slice(&code.bytes);
    out.resize(data_offset, 0);
    out.extend_from_slice(&[0u8; 8]); // heap-end cell, set by _start
    out
}

/// Compile a verified program to a static native ELF executable.
/// Fails with a clear message for opcodes/lanes AOT does not support.
pub fn compile_aot(prog: &Program, target: AotTarget) -> Result<Vec<u8>, String> {
    let plan = build_plan(prog, target)?;
    match target {
        AotTarget::X86_64 => Ok(x86::compile(prog, &plan)),
        AotTarget::AArch64 => Ok(arm::compile(prog, &plan)),
    }
}

// ---------- x86_64 backend ----------
//
// Register conventions (all helpers preserve callee-saved registers):
//   rbx = frame base (slots / validity / loop state)
//   r12 = executed-step counter, r13 = call depth, r14 = call count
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
    const CC_A: u8 = 7;
    const CC_S: u8 = 8;
    const CC_NS: u8 = 9;
    const CC_L: u8 = 12;
    const CC_GE: u8 = 13;
    const CC_LE: u8 = 14;
    const CC_G: u8 = 15;

    pub fn compile(prog: &Program, plan: &Plan) -> Vec<u8> {
        let mut cx = Cx::new(prog, plan);
        cx.emit_start();
        cx.emit_helpers();
        for seg in 0..plan.segments.len() {
            cx.emit_segment(seg);
        }
        cx.emit_stubs();
        cx.pool.append_strings(&mut cx.code);
        build_elf(AotTarget::X86_64, &mut cx.code, cx.data_label)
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
        print_f: u32,
        data_label: u32,
    }

    impl<'a> Cx<'a> {
        fn new(prog: &'a Program, plan: &'a Plan) -> Cx<'a> {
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
            let print_f = code.label();
            let data_label = code.label();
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
                print_f,
                data_label,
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
            self.code.emit(&[0x40 | ((w as u8) << 3) | ((r as u8) << 2) | ((x as u8) << 1) | b as u8]);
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
            self.code.emit(&[(scale << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// mov [base + index*scale], reg
        fn store_indexed(&mut self, reg: u8, base: u8, index: u8, scale: u8) {
            self.rex(true, reg >= 8, index >= 8, base >= 8);
            self.code.emit(&[0x89]);
            self.modrm(0, reg, RSP);
            self.code.emit(&[(scale << 6) | ((index & 7) << 3) | (base & 7)]);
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
            self.code.emit(&[(3 << 6) | ((index & 7) << 3) | (base & 7)]);
        }
        /// movsd [base + index*8], xmm
        fn movsd_store_indexed(&mut self, xmm: u8, base: u8, index: u8) {
            self.code.emit(&[0xf2]);
            if index >= 8 || base >= 8 {
                self.rex(false, false, index >= 8, base >= 8);
            }
            self.code.emit(&[0x0f, 0x11]);
            self.modrm(0, xmm, RSP);
            self.code.emit(&[(3 << 6) | ((index & 7) << 3) | (base & 7)]);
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
    }

    impl<'a> Cx<'a> {
        fn main_label(&self) -> u32 {
            self.seg_entry_labels[self.plan.segments.len() - 1]
        }

        fn emit_start(&mut self) {
            // r12 = steps, r13 = depth, r14 = calls := 0
            self.xor_rr(12, 12);
            self.xor_rr(13, 13);
            self.xor_rr(14, 14);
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
            self.xor_rr(RDI, RDI); // no argument list for main
            let main = self.main_label();
            self.call(main);
            self.xor_rr(RDI, RDI);
            self.mov_imm64(RAX, 60); // exit(0)
            self.code.emit(&[0x0f, 0x05]);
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

            // exit_fail: exit(1)
            self.code.place(self.exit_fail);
            self.mov_imm64(RDI, 1);
            self.mov_imm64(RAX, 60);
            self.code.emit(&[0x0f, 0x05]);

            // fail_msg(rsi = ptr, rdx = len): write to stderr, exit(1)
            self.code.place(self.fail_msg);
            self.mov_imm64(RDI, 2);
            self.call(self.write_all);
            self.jmp(self.exit_fail);

            self.emit_print_i();
            self.emit_print_bool();
            self.emit_print_f();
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
        fn load_rsp(&mut self, reg: u8, disp: i32) {
            self.rex(true, reg >= 8, false, false);
            self.code.emit(&[0x8b]);
            self.modrm(2, reg, RSP);
            self.code.emit(&[0x24]);
            self.code.emit(&disp.to_le_bytes());
        }
        fn store_rsp(&mut self, reg: u8, disp: i32) {
            self.rex(true, reg >= 8, false, false);
            self.code.emit(&[0x89]);
            self.modrm(2, reg, RSP);
            self.code.emit(&[0x24]);
            self.code.emit(&disp.to_le_bytes());
        }
        fn store_imm_rsp(&mut self, disp: i32, val: i32) {
            self.rex(true, false, false, false);
            self.code.emit(&[0xc7]);
            self.modrm(2, 0, RSP);
            self.code.emit(&[0x24]);
            self.code.emit(&disp.to_le_bytes());
            self.code.emit(&val.to_le_bytes());
        }
        fn lea_rsp(&mut self, reg: u8, disp: i32) {
            self.rex(true, reg >= 8, false, false);
            self.code.emit(&[0x8d]);
            self.modrm(2, reg, RSP);
            self.code.emit(&[0x24]);
            self.code.emit(&disp.to_le_bytes());
        }
        /// mov byte [r8], imm8 ; inc r8  (output cursor in print_f)
        fn out_byte(&mut self, b: u8) {
            self.code.emit(&[0x41, 0xc6, 0x00, b]);
            self.inc_reg(8);
        }

        /// print_f(xmm0 = value). Plain decimal notation, up to 16
        /// significant digits; integer values in i64 range print exactly.
        /// Locals: [rsp]=bits [rsp+8]=sign [rsp+16]=exponent
        ///         [rsp+24]=ndigits [rsp+32..64]=digits [rsp+64..]=output
        fn emit_print_f(&mut self) {
            self.code.place(self.print_f);
            self.sub_imm(RSP, 1024);
            let write_str = self.code.label();
            let finite = self.code.label();
            // movq [rsp], xmm0
            self.code.emit(&[0x66, 0x48, 0x0f, 0x7e, 0x44, 0x24, 0x00]);
            self.load_rsp(RAX, 0);
            self.mov_rr(RCX, RAX);
            self.mov_imm64(RDX, 0x7ff0_0000_0000_0000);
            self.and_rr(RCX, RDX);
            self.cmp_rr(RCX, RDX);
            self.jcc(CC_NE, finite);
            // NaN or infinity
            self.mov_rr(RCX, RAX);
            self.mov_imm64(RDX, 0x000f_ffff_ffff_ffff);
            self.and_rr(RCX, RDX);
            self.test_rr(RCX, RCX);
            let nan = self.code.label();
            self.jcc(CC_NE, nan);
            self.test_rr(RAX, RAX);
            let neg_inf = self.code.label();
            self.jcc(CC_S, neg_inf);
            let s = self.pool.blob(&mut self.code, b"inf\n");
            self.lea_label(RSI, s);
            self.mov_imm64(RDX, 4);
            self.jmp(write_str);
            self.code.place(neg_inf);
            let s = self.pool.blob(&mut self.code, b"-inf\n");
            self.lea_label(RSI, s);
            self.mov_imm64(RDX, 5);
            self.jmp(write_str);
            self.code.place(nan);
            let s = self.pool.blob(&mut self.code, b"NaN\n");
            self.lea_label(RSI, s);
            self.mov_imm64(RDX, 4);
            self.jmp(write_str);

            self.code.place(finite);
            // sign flag
            self.xor_rr(RCX, RCX);
            self.test_rr(RAX, RAX);
            let sign_done = self.code.label();
            self.jcc(CC_NS, sign_done);
            self.mov_imm64(RCX, 1);
            self.code.place(sign_done);
            self.store_rsp(RCX, 8);
            // xmm0 = |x|
            self.mov_rr(RCX, RAX);
            self.mov_imm64(RDX, 0x7fff_ffff_ffff_ffff);
            self.and_rr(RCX, RDX);
            self.code.emit(&[0x66, 0x48, 0x0f, 0x6e, 0xc1]); // movq xmm0, rcx
            self.test_rr(RCX, RCX);
            let nonzero = self.code.label();
            self.jcc(CC_NE, nonzero);
            self.load_rsp(RCX, 8);
            self.test_rr(RCX, RCX);
            let neg_zero = self.code.label();
            self.jcc(CC_NE, neg_zero);
            let s = self.pool.blob(&mut self.code, b"0\n");
            self.lea_label(RSI, s);
            self.mov_imm64(RDX, 2);
            self.jmp(write_str);
            self.code.place(neg_zero);
            let s = self.pool.blob(&mut self.code, b"-0\n");
            self.lea_label(RSI, s);
            self.mov_imm64(RDX, 3);
            self.jmp(write_str);

            self.code.place(nonzero);
            // Integer fast path: |x| < 2^63 and trunc(|x|) == |x|
            let not_int = self.code.label();
            self.f64_const(1, 9223372036854775808.0);
            self.comisd(0, 1);
            self.jcc(CC_AE, not_int);
            self.code.emit(&[0x66, 0x0f, 0x3a, 0x0b, 0xc8, 0x03]); // roundsd xmm1,xmm0,trunc
            self.comisd(0, 1);
            self.jcc(CC_NE, not_int);
            self.code.emit(&[0xf2, 0x48, 0x0f, 0x2c, 0xc0]); // cvttsd2si rax,xmm0
            self.load_rsp(RCX, 8);
            self.test_rr(RCX, RCX);
            let pos_int = self.code.label();
            self.jcc(CC_E, pos_int);
            self.neg_reg(RAX);
            self.code.place(pos_int);
            self.add_imm(RSP, 1024);
            self.jmp(self.print_i);

            self.code.place(not_int);
            self.store_imm_rsp(16, 0); // exponent = 0
            // Normalize to 1 <= m < 10, tracking decimal exponent.
            let big16 = self.code.label();
            let big10 = self.code.label();
            let small = self.code.label();
            let digits = self.code.label();
            self.code.place(big16);
            self.f64_const(1, 1e16);
            self.comisd(0, 1);
            self.jcc(CC_B, big10);
            self.sse_op(0x5e, 0, 1); // divsd
            self.load_rsp(RAX, 16);
            self.add_imm(RAX, 16);
            self.store_rsp(RAX, 16);
            self.jmp(big16);
            self.code.place(big10);
            self.f64_const(1, 10.0);
            self.comisd(0, 1);
            self.jcc(CC_B, small);
            self.sse_op(0x5e, 0, 1);
            self.load_rsp(RAX, 16);
            self.inc_reg(RAX);
            self.store_rsp(RAX, 16);
            self.jmp(big10);
            self.code.place(small);
            self.f64_const(1, 1.0);
            self.comisd(0, 1);
            self.jcc(CC_AE, digits);
            self.f64_const(1, 1e-15);
            self.comisd(0, 1);
            let small10 = self.code.label();
            self.jcc(CC_AE, small10);
            self.f64_const(1, 1e16);
            self.sse_op(0x59, 0, 1); // mulsd
            self.load_rsp(RAX, 16);
            self.sub_imm(RAX, 16);
            self.store_rsp(RAX, 16);
            self.jmp(small);
            self.code.place(small10);
            self.f64_const(1, 10.0);
            self.sse_op(0x59, 0, 1);
            self.load_rsp(RAX, 16);
            self.dec_reg(RAX);
            self.store_rsp(RAX, 16);
            self.jmp(small);

            // Generate 18 digits (16 kept + 2 for rounding).
            self.code.place(digits);
            self.xor_rr(9, 9);
            let digit_loop = self.code.label();
            let round = self.code.label();
            self.code.place(digit_loop);
            self.cmp_imm(9, 18);
            self.jcc(CC_AE, round);
            self.code.emit(&[0xf2, 0x48, 0x0f, 0x2c, 0xc0]); // cvttsd2si rax,xmm0
            self.lea_rsp(RCX, 32);
            self.store_byte_indexed(0, RCX, 9); // digits[i] = al
            self.code.emit(&[0xf2, 0x48, 0x0f, 0x2a, 0xc8]); // cvtsi2sd xmm1,rax
            self.sse_op(0x5c, 0, 1); // subsd
            self.f64_const(1, 10.0);
            self.sse_op(0x59, 0, 1); // mulsd
            self.inc_reg(9);
            self.jmp(digit_loop);

            // Round to 16 significant digits (half-to-even on digit 17).
            self.code.place(round);
            let trim = self.code.label();
            let round_up = self.code.label();
            self.code.emit(&[0x0f, 0xb6, 0x44, 0x24, 48]); // movzx eax,byte[rsp+48]
            self.cmp_imm(RAX, 5);
            self.jcc(CC_B, trim);
            self.jcc(CC_A, round_up);
            self.code.emit(&[0x0f, 0xb6, 0x44, 0x24, 49]); // digit 18
            self.test_rr(RAX, RAX);
            self.jcc(CC_NE, round_up);
            self.code.emit(&[0x0f, 0xb6, 0x44, 0x24, 47]); // digit 16
            self.and_imm(RAX, 1);
            self.jcc(CC_E, trim);
            self.code.place(round_up);
            self.mov_imm64(9, 15);
            let ru_loop = self.code.label();
            let ru_store = self.code.label();
            self.code.place(ru_loop);
            self.lea_rsp(RCX, 32);
            self.load_byte_indexed(RAX, RCX, 9);
            self.inc_reg(RAX);
            self.cmp_imm(RAX, 10);
            self.jcc(CC_B, ru_store);
            self.code.emit(&[0x42, 0xc6, 0x04, 0x09, 0x00]); // mov byte[rcx+r9],0
            self.dec_reg(9);
            self.cmp_imm(9, 0);
            self.jcc(CC_GE, ru_loop);
            // 999... rounded up to 1000...: exponent += 1
            self.code.emit(&[0xc6, 0x44, 0x24, 32, 0x01]); // digits[0]=1
            self.load_rsp(RAX, 16);
            self.inc_reg(RAX);
            self.store_rsp(RAX, 16);
            self.jmp(trim);
            self.code.place(ru_store);
            self.store_byte_indexed(0, RCX, 9);

            // Trim trailing zeros.
            self.code.place(trim);
            self.store_imm_rsp(24, 16);
            let trim_loop = self.code.label();
            let render = self.code.label();
            self.code.place(trim_loop);
            self.load_rsp(RAX, 24);
            self.cmp_imm(RAX, 1);
            self.jcc(CC_LE, render);
            self.mov_rr(9, RAX);
            self.dec_reg(9);
            self.lea_rsp(RCX, 32);
            self.load_byte_indexed(RAX, RCX, 9);
            self.test_rr(RAX, RAX);
            self.jcc(CC_NE, render);
            self.load_rsp(RAX, 24);
            self.dec_reg(RAX);
            self.store_rsp(RAX, 24);
            self.jmp(trim_loop);

            // Render plain decimal notation into the output buffer.
            self.code.place(render);
            self.lea_rsp(8, 64); // r8 = cursor
            self.load_rsp(RAX, 8);
            self.test_rr(RAX, RAX);
            let no_sign = self.code.label();
            self.jcc(CC_E, no_sign);
            self.out_byte(b'-');
            self.code.place(no_sign);
            self.load_rsp(10, 16); // r10 = exponent
            self.load_rsp(11, 24); // r11 = ndigits
            self.cmp_imm(10, 0);
            let render_small = self.code.label();
            let finish = self.code.label();
            self.jcc(CC_L, render_small);
            // exponent >= 0: integer part has exponent+1 digits
            self.mov_rr(RCX, 10);
            self.inc_reg(RCX); // rcx = int_digits
            self.xor_rr(9, 9);
            let copy_loop = self.code.label();
            let copy_done = self.code.label();
            self.code.place(copy_loop);
            self.cmp_rr(9, 11);
            self.jcc(CC_AE, copy_done);
            self.cmp_rr(9, RCX);
            let no_dot = self.code.label();
            self.jcc(CC_NE, no_dot);
            self.out_byte(b'.');
            self.code.place(no_dot);
            self.lea_rsp(RDX, 32);
            self.load_byte_indexed(RAX, RDX, 9);
            self.code.emit(&[0x04, b'0']); // add al,'0'
            self.code.emit(&[0x41, 0x88, 0x00]); // mov [r8],al
            self.inc_reg(8);
            self.inc_reg(9);
            self.jmp(copy_loop);
            self.code.place(copy_done);
            let zero_loop = self.code.label();
            self.code.place(zero_loop);
            self.cmp_rr(11, RCX);
            self.jcc(CC_AE, finish);
            self.out_byte(b'0');
            self.inc_reg(11);
            self.jmp(zero_loop);
            // exponent < 0: 0.000ddd
            self.code.place(render_small);
            self.out_byte(b'0');
            self.out_byte(b'.');
            self.mov_imm64(RCX, u64::MAX); // -1
            self.sub_rr(RCX, 10); // zeros = -1 - exponent
            let sz_loop = self.code.label();
            let sz_done = self.code.label();
            self.code.place(sz_loop);
            self.test_rr(RCX, RCX);
            self.jcc(CC_LE, sz_done);
            self.out_byte(b'0');
            self.dec_reg(RCX);
            self.jmp(sz_loop);
            self.code.place(sz_done);
            self.xor_rr(9, 9);
            let sd_loop = self.code.label();
            self.code.place(sd_loop);
            self.cmp_rr(9, 11);
            self.jcc(CC_AE, finish);
            self.lea_rsp(RDX, 32);
            self.load_byte_indexed(RAX, RDX, 9);
            self.code.emit(&[0x04, b'0']);
            self.code.emit(&[0x41, 0x88, 0x00]);
            self.inc_reg(8);
            self.inc_reg(9);
            self.jmp(sd_loop);

            self.code.place(finish);
            self.out_byte(b'\n');
            self.mov_rr(RDX, 8);
            self.lea_rsp(RSI, 64);
            self.sub_rr(RDX, RSI);
            self.mov_imm64(RDI, 1);
            self.call(self.write_all);
            self.add_imm(RSP, 1024);
            self.ret();

            // Tail for fixed strings (inf/NaN/zero): rsi/rdx already set.
            self.code.place(write_str);
            self.add_imm(RSP, 1024);
            self.mov_imm64(RDI, 1);
            self.jmp(self.write_all);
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
            let off = self.seg(seg).valid_off(operand as usize);
            self.code.emit(&[0x80, 0xbb]); // cmp byte [rbx+disp32], 0
            self.code.emit(&off.to_le_bytes());
            self.code.emit(&[0x00]);
            let stub = self.frame_fail(
                cur,
                &format!("value %{operand} has not been computed"),
            );
            self.jcc(CC_E, stub);
        }
        fn set_valid(&mut self, seg: usize, pc: usize) {
            let off = self.seg(seg).valid_off(pc);
            self.code.emit(&[0xc6, 0x83]); // mov byte [rbx+disp32], 1
            self.code.emit(&off.to_le_bytes());
            self.code.emit(&[0x01]);
        }
        fn load_operand(&mut self, reg: u8, seg: usize, cur: usize, operand: i32) {
            self.check_valid(seg, cur, operand);
            let off = self.seg(seg).slot_off(operand as usize);
            self.load_off(reg, off);
        }
        fn load_operand_len(&mut self, reg: u8, seg: usize, operand: i32) {
            // Validity already checked by load_operand / check_valid.
            let off = self.seg(seg).slot_off(operand as usize) + 8;
            self.load_off(reg, off);
        }
        fn store_result(&mut self, seg: usize, pc: usize, reg: u8) {
            let off = self.seg(seg).slot_off(pc);
            self.store_off(reg, off);
            self.store_imm_off(off + 8, 0);
            self.set_valid(seg, pc);
        }
        fn store_result2(&mut self, seg: usize, pc: usize, reg0: u8, reg1: u8) {
            let off = self.seg(seg).slot_off(pc);
            self.store_off(reg0, off);
            self.store_off(reg1, off + 8);
            self.set_valid(seg, pc);
        }
        fn store_f_result(&mut self, seg: usize, pc: usize, xmm: u8) {
            let off = self.seg(seg).slot_off(pc);
            self.movsd_store_off(xmm, off);
            self.store_imm_off(off + 8, 0);
            self.set_valid(seg, pc);
        }
        fn copy_operand(&mut self, seg: usize, cur: usize, operand: i32) {
            self.load_operand(RAX, seg, cur, operand);
            self.load_operand_len(RDX, seg, operand);
            self.store_result2(seg, cur, RAX, RDX);
        }
        /// mov reg, [base + disp32]
        fn load_base_disp(&mut self, reg: u8, base: u8, disp: i32) {
            self.rex(true, reg >= 8, false, base >= 8);
            self.code.emit(&[0x8b]);
            self.modrm(2, reg, base);
            self.code.emit(&disp.to_le_bytes());
        }
        /// mov [base + disp32], reg
        fn store_base_disp(&mut self, reg: u8, base: u8, disp: i32) {
            self.rex(true, reg >= 8, false, base >= 8);
            self.code.emit(&[0x89]);
            self.modrm(2, reg, base);
            self.code.emit(&disp.to_le_bytes());
        }
        /// mov reg, [base + index*scale + disp8]
        fn load_indexed_disp(&mut self, reg: u8, base: u8, index: u8, scale: u8, disp: i8) {
            self.rex(true, reg >= 8, index >= 8, base >= 8);
            self.code.emit(&[0x8b]);
            self.modrm(1, reg, RSP);
            self.code.emit(&[(scale << 6) | ((index & 7) << 3) | (base & 7), disp as u8]);
        }
        fn store_indexed_disp(&mut self, reg: u8, base: u8, index: u8, scale: u8, disp: i8) {
            self.rex(true, reg >= 8, index >= 8, base >= 8);
            self.code.emit(&[0x89]);
            self.modrm(1, reg, RSP);
            self.code.emit(&[(scale << 6) | ((index & 7) << 3) | (base & 7), disp as u8]);
        }
        fn cmov(&mut self, cc: u8, dst: u8, src: u8) {
            self.rex(true, dst >= 8, false, src >= 8);
            self.code.emit(&[0x0f, 0x40 + cc]);
            self.modrm(3, dst, src);
        }

        fn emit_segment(&mut self, seg: usize) {
            self.code.place(self.seg_entry_labels[seg]);
            let epilogue = self.code.label();
            // Prologue: push rbp; push rbx; mov rbp,rsp; sub rsp,frame;
            // mov rbx,rsp; mov [rbx],rdi (argument list pointer)
            self.push_reg(RBP);
            self.push_reg(RBX);
            self.mov_rr(RBP, RSP);
            let frame_size = self.seg(seg).frame_size();
            self.sub_imm(RSP, frame_size);
            self.mov_rr(RBX, RSP);
            self.store_off(RDI, 0);
            // Zero the validity bytes: rep stosb
            let valid_base = 16 + (self.seg(seg).len() * 16) as i32;
            self.rex(true, false, false, false);
            self.code.emit(&[0x8d]);
            self.modrm(2, RDI, RBX);
            self.code.emit(&valid_base.to_le_bytes()); // lea rdi,[rbx+valid]
            self.mov_imm64(RCX, self.seg(seg).len() as u64);
            self.xor_rr(RAX, RAX);
            self.code.emit(&[0xf3, 0xaa]); // rep stosb
            for pc in self.seg(seg).start..self.seg(seg).end {
                self.emit_frame(seg, pc, epilogue);
            }
            self.code.place(self.seg_end_labels[seg]);
            if let Some(fi) = self.seg(seg).func {
                let name = self.prog.function_name(&self.prog.functions[fi]).to_string();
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
            self.code.place(self.frame_labels[pc]);
            // Step limit, matching the interpreter.
            self.inc_reg(12);
            self.cmp_imm(12, MAX_STEPS as i32);
            let stub = self.fail("pmd runtime error: step limit exceeded\n".into());
            self.jcc(CC_A, stub);

            let f = self.prog.frames[pc];
            let lane = self.plan.lanes[pc];
            match f.op {
                Op::ConstF64 | Op::ConstI64 => {
                    let bits = self.prog.consts[f.imm as usize];
                    self.mov_imm64(RAX, bits);
                    self.store_result(seg, pc, RAX);
                }
                Op::ConstBool => {
                    self.mov_imm64(RAX, f.imm as u64);
                    self.store_result(seg, pc, RAX);
                }
                Op::Param => {
                    self.load_off(RAX, 0); // argument list pointer
                    self.load_base_disp(RCX, RAX, f.imm * 16);
                    self.load_base_disp(RDX, RAX, f.imm * 16 + 8);
                    self.store_result2(seg, pc, RCX, RDX);
                }
                Op::Arg => {
                    self.check_valid(seg, pc, f.a);
                    self.mov_imm64(RDI, 128);
                    self.call(self.alloc);
                    let off = self.seg(seg).slot_off(pc);
                    self.store_off(RAX, off);
                    self.store_imm_off(off + 8, 1);
                    self.set_valid(seg, pc);
                    let aoff = self.seg(seg).slot_off(f.a as usize);
                    self.load_off(RCX, aoff);
                    self.load_off(RDX, aoff + 8);
                    self.store_base_disp(RCX, RAX, 0);
                    self.store_base_disp(RDX, RAX, 8);
                }
                Op::ArgPush => {
                    self.check_valid(seg, pc, f.a);
                    self.check_valid(seg, pc, f.b);
                    self.mov_imm64(RDI, 128);
                    self.call(self.alloc);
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
                    self.inc_reg(14);
                    self.cmp_imm(14, self.prog.call_budget as i32);
                    let stub = self.frame_fail(
                        pc,
                        &format!(
                            "call budget exceeded (call_budget={}) calling {name}",
                            self.prog.call_budget
                        ),
                    );
                    self.jcc(CC_A, stub);
                    if nparams == 0 {
                        self.xor_rr(RDI, RDI);
                    } else {
                        self.load_operand(RDI, seg, pc, f.a);
                    }
                    self.inc_reg(13);
                    let _ = entry;
                    let target = self.seg_entry_labels[f.imm as usize];
                    self.call(target);
                    self.dec_reg(13);
                    self.store_result2(seg, pc, RAX, RDX);
                }
                Op::Return => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_operand_len(RDX, seg, f.a);
                    self.jmp(epilogue);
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
                        self.movsd_load_off(0, self.seg(seg).slot_off(f.a as usize));
                        self.movsd_load_off(1, self.seg(seg).slot_off(f.b as usize));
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
                    self.load_operand(RCX, seg, pc, f.b);
                    match f.op {
                        Op::AddI => self.add_rr(RAX, RCX),
                        Op::SubI => self.sub_rr(RAX, RCX),
                        _ => self.imul_rr(RAX, RCX),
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
                        self.movsd_load_off(0, self.seg(seg).slot_off(f.a as usize));
                        self.movsd_load_off(1, self.seg(seg).slot_off(f.b as usize));
                        self.emit_cmp_f(f.op);
                        self.store_result(seg, pc, RAX);
                    } else {
                        self.vec_cmp_f(seg, pc, f.op);
                    }
                }
                Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                    self.load_operand(RAX, seg, pc, f.a);
                    self.load_operand(RCX, seg, pc, f.b);
                    self.cmp_rr(RAX, RCX);
                    let cc = match f.op {
                        Op::CmpGtI => CC_G,
                        Op::CmpLtI => CC_L,
                        _ => CC_E,
                    };
                    self.setcc(0, cc);
                    self.movzx_rax_al();
                    self.store_result(seg, pc, RAX);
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
                        self.movsd_load_off(0, self.seg(seg).slot_off(f.b as usize));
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
                Op::PrintF => {
                    self.check_valid(seg, pc, f.a);
                    self.movsd_load_off(0, self.seg(seg).slot_off(f.a as usize));
                    self.call(self.print_f);
                    self.copy_operand(seg, pc, f.a);
                }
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
                    self.store_result(seg, pc, RAX);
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
                    self.store_result(seg, pc, RAX);
                    let loff = self.seg(seg).loop_off(depth);
                    self.store_off(RAX, loff);
                    self.store_imm_off(loff + 8, 0);
                    self.test_rr(RAX, RAX);
                    let target = self.target_label(seg, end_pc + 1);
                    self.jcc(CC_E, target);
                }
                Op::LoopEnd => {
                    let (depth, start_pc) = self.plan.loop_end[&pc];
                    let loff = self.seg(seg).loop_off(depth);
                    self.load_off(RAX, loff);
                    self.dec_reg(RAX);
                    self.store_off(RAX, loff);
                    self.test_rr(RAX, RAX);
                    let done = self.code.label();
                    self.jcc(CC_LE, done);
                    self.load_off(RCX, loff + 8);
                    self.inc_reg(RCX);
                    self.store_off(RCX, loff + 8);
                    self.store_result(seg, pc, RCX);
                    let target = self.frame_labels[start_pc + 1];
                    self.jmp(target);
                    self.code.place(done);
                    self.load_off(RCX, loff + 8);
                    self.inc_reg(RCX);
                    self.store_result(seg, pc, RCX);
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
                _ => unreachable!("build_plan rejected unsupported opcodes"),
            }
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
                    self.setcc(1, 10); // setnp cl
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
            // rax = result; move to r10 because emit_cmp_f returns in rax
            self.mov_rr(10, RAX);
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
            self.xor_rr(8, 8);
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
            self.xor_rr(8, 8);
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
            self.xorps(0, 0);
            self.xor_rr(8, 8);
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
            self.xor_rr(RAX, RAX);
            self.xor_rr(8, 8);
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

        fn load_arena(&mut self, seg: usize, pc: usize) {
            let f = self.prog.frames[pc];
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
            self.mov_rr(RDI, RAX);
            self.shl_imm(RDI, 3);
            self.call(self.alloc);
            let off = self.seg(seg).slot_off(pc);
            self.store_off(RAX, off);
            self.load_operand(RCX, seg, pc, f.a);
            self.store_off(RCX, off + 8);
            self.set_valid(seg, pc);
            // Fill loop: rax = ptr, r9 = len, rcx = fill bits
            self.mov_rr(9, RCX);
            let boff = self.seg(seg).slot_off(f.b as usize);
            self.load_off(RCX, boff);
            self.xor_rr(8, 8);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            self.store_indexed(RCX, RAX, 8, 3);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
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
            self.load_operand_len(RDI, seg, f.a);
            self.shl_imm(RDI, 3);
            self.call(self.alloc);
            let off = self.seg(seg).slot_off(pc);
            self.store_off(RAX, off);
            self.load_operand_len(RCX, seg, f.a);
            self.store_off(RCX, off + 8);
            self.set_valid(seg, pc);
            // Copy old elements (copy-on-write), then store the new value.
            self.mov_rr(9, RCX);
            let aoff = self.seg(seg).slot_off(f.a as usize);
            self.load_off(RSI, aoff);
            self.xor_rr(8, 8);
            let loop_l = self.code.label();
            let done_l = self.code.label();
            self.code.place(loop_l);
            self.cmp_rr(8, 9);
            self.jcc(CC_AE, done_l);
            self.load_indexed(RCX, RSI, 8, 3);
            self.store_indexed(RCX, RAX, 8, 3);
            self.inc_reg(8);
            self.jmp(loop_l);
            self.code.place(done_l);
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
    const PL: u32 = 5;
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
        for seg in 0..plan.segments.len() {
            cx.emit_segment(seg);
        }
        cx.emit_stubs();
        cx.pool.append_strings(&mut cx.code);
        build_elf(AotTarget::AArch64, &mut cx.code, cx.data_label)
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
        print_f: u32,
        data_label: u32,
    }

    impl<'a> Cx<'a> {
        fn new(prog: &'a Program, plan: &'a Plan) -> Cx<'a> {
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
            let print_f = code.label();
            let data_label = code.label();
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
                print_f,
                data_label,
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
        fn tst_reg(&mut self, a: u32, b: u32) {
            self.insn(0xea00_001f | (b << 16) | (a << 5));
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
            self.insn(0x1e62_2800 | (b << 16) | (a << 5) | dst);
        }
        fn fsub(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x1e62_3800 | (b << 16) | (a << 5) | dst);
        }
        fn fmul(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x1e62_0800 | (b << 16) | (a << 5) | dst);
        }
        fn fdiv(&mut self, dst: u32, a: u32, b: u32) {
            self.insn(0x1e62_1800 | (b << 16) | (a << 5) | dst);
        }
        fn fcmp(&mut self, a: u32, b: u32) {
            self.insn(0x1e61_2000 | (b << 16) | (a << 5));
        }
        fn fcsel(&mut self, dst: u32, a: u32, b: u32, cond: u32) {
            self.insn(0x1e60_0c00 | (b << 16) | (cond << 12) | (a << 5) | dst);
        }
        fn fneg(&mut self, dst: u32, src: u32) {
            self.insn(0x1e61_4000 | (src << 5) | dst);
        }
        fn frintz(&mut self, dst: u32, src: u32) {
            self.insn(0x1e65_c000 | (src << 5) | dst);
        }
        fn fmov_d_x(&mut self, dreg: u32, reg: u32) {
            self.insn(0x9e67_0000 | (reg << 5) | dreg);
        }
        fn fmov_x_d(&mut self, reg: u32, dreg: u32) {
            self.insn(0x9e66_0000 | (dreg << 5) | reg);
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
    }

    impl<'a> Cx<'a> {
        fn emit_start(&mut self) {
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
            self.mov_imm(0, 0); // no argument list for main
            let main = self.seg_entry_labels[self.plan.segments.len() - 1];
            self.bl(main);
            self.mov_imm(0, 0);
            self.mov_imm(8, 93); // exit
            self.svc();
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

            // exit_fail: exit(1)
            self.code.place(self.exit_fail);
            self.mov_imm(0, 1);
            self.mov_imm(8, 93);
            self.svc();

            // fail_msg(x1 = ptr, x2 = len): write to stderr, exit(1)
            self.code.place(self.fail_msg);
            self.mov_imm(0, 2);
            self.bl(self.write_all);
            self.b(self.exit_fail);

            self.emit_print_i();
            self.emit_print_bool();
            self.emit_print_f();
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
        fn store_imm_sp(&mut self, off: i32, val: u64) {
            self.mov_imm(4, val);
            self.str_off(4, SP, off);
        }
        /// Output cursor in x11 (print_f).
        fn out_byte(&mut self, b: u8) {
            self.mov_imm(4, b as u64);
            self.strb_off(4, 11, 0);
            self.add_imm(11, 11, 1);
        }

        /// print_f(d0 = value). Same formatting as the x86_64 backend:
        /// plain decimal, up to 16 significant digits, exact integers.
        /// Locals: [sp]=bits [sp+8]=sign [sp+16]=exponent
        ///         [sp+24]=ndigits [sp+32..64]=digits [sp+64..]=output
        fn emit_print_f(&mut self) {
            self.code.place(self.print_f);
            self.str_pre(30, SP, -16);
            self.sub_imm(SP, SP, 1024);
            let write_str = self.code.label();
            let finite = self.code.label();
            self.fmov_x_d(0, 0);
            self.str_off(0, SP, 0);
            self.mov_imm(2, 0x7ff0_0000_0000_0000);
            self.and_reg(3, 0, 2);
            self.cmp_reg(3, 2);
            self.bcond(NE, finite);
            self.mov_imm(2, 0x000f_ffff_ffff_ffff);
            self.and_reg(3, 0, 2);
            let nan = self.code.label();
            self.cbnz(3, nan);
            let neg_inf = self.code.label();
            self.tst_reg(0, 0);
            self.bcond(MI, neg_inf);
            let s = self.pool.blob(&mut self.code, b"inf\n");
            self.adrp_add(1, s);
            self.mov_imm(2, 4);
            self.b(write_str);
            self.code.place(neg_inf);
            let s = self.pool.blob(&mut self.code, b"-inf\n");
            self.adrp_add(1, s);
            self.mov_imm(2, 5);
            self.b(write_str);
            self.code.place(nan);
            let s = self.pool.blob(&mut self.code, b"NaN\n");
            self.adrp_add(1, s);
            self.mov_imm(2, 4);
            self.b(write_str);

            self.code.place(finite);
            self.mov_imm(3, 0);
            self.tst_reg(0, 0);
            let sign_done = self.code.label();
            self.bcond(PL, sign_done);
            self.mov_imm(3, 1);
            self.code.place(sign_done);
            self.str_off(3, SP, 8);
            self.mov_imm(2, 0x7fff_ffff_ffff_ffff);
            self.and_reg(3, 0, 2);
            self.fmov_d_x(0, 3); // d0 = |x|
            let nonzero = self.code.label();
            self.cbnz(3, nonzero);
            self.ldr_off(3, SP, 8);
            let neg_zero = self.code.label();
            self.cbnz(3, neg_zero);
            let s = self.pool.blob(&mut self.code, b"0\n");
            self.adrp_add(1, s);
            self.mov_imm(2, 2);
            self.b(write_str);
            self.code.place(neg_zero);
            let s = self.pool.blob(&mut self.code, b"-0\n");
            self.adrp_add(1, s);
            self.mov_imm(2, 3);
            self.b(write_str);

            self.code.place(nonzero);
            // Integer fast path: |x| < 2^63 and trunc(|x|) == |x|
            let not_int = self.code.label();
            self.f64_const(1, 9223372036854775808.0);
            self.fcmp(0, 1);
            self.bcond(HS, not_int); // |x| >= 2^63 (C=1)
            self.frintz(2, 0);
            self.fcmp(0, 2);
            self.bcond(NE, not_int);
            self.fcvtzs(0, 0);
            self.ldr_off(3, SP, 8);
            let pos_int = self.code.label();
            self.cbz(3, pos_int);
            self.neg_reg(0, 0);
            self.code.place(pos_int);
            self.add_imm(SP, SP, 1024);
            self.ldr_post(30, SP, 16);
            self.b(self.print_i);

            self.code.place(not_int);
            self.store_imm_sp(16, 0); // exponent = 0
            let big16 = self.code.label();
            let big10 = self.code.label();
            let small = self.code.label();
            let digits = self.code.label();
            self.code.place(big16);
            self.f64_const(1, 1e16);
            self.fcmp(0, 1);
            self.bcond(LO, big10); // m < 1e16 (C=0)
            self.fdiv(0, 0, 1);
            self.ldr_off(0, SP, 16);
            self.add_imm(0, 0, 16);
            self.str_off(0, SP, 16);
            self.b(big16);
            self.code.place(big10);
            self.f64_const(1, 10.0);
            self.fcmp(0, 1);
            self.bcond(LO, small);
            self.fdiv(0, 0, 1);
            self.ldr_off(0, SP, 16);
            self.add_imm(0, 0, 1);
            self.str_off(0, SP, 16);
            self.b(big10);
            self.code.place(small);
            self.f64_const(1, 1.0);
            self.fcmp(0, 1);
            self.bcond(HS, digits); // m >= 1
            self.f64_const(1, 1e-15);
            self.fcmp(0, 1);
            let small10 = self.code.label();
            self.bcond(HS, small10);
            self.f64_const(1, 1e16);
            self.fmul(0, 0, 1);
            self.ldr_off(0, SP, 16);
            self.sub_imm(0, 0, 16);
            self.str_off(0, SP, 16);
            self.b(small);
            self.code.place(small10);
            self.f64_const(1, 10.0);
            self.fmul(0, 0, 1);
            self.ldr_off(0, SP, 16);
            self.sub_imm(0, 0, 1);
            self.str_off(0, SP, 16);
            self.b(small);

            // Generate 18 digits (16 kept + 2 for rounding).
            self.code.place(digits);
            self.mov_imm(9, 0);
            let digit_loop = self.code.label();
            let round = self.code.label();
            self.code.place(digit_loop);
            self.cmp_imm(9, 18);
            self.bcond(HS, round);
            self.fcvtzs(0, 0);
            self.add_imm(16, SP, 32);
            self.add_reg(16, 16, 9);
            self.strb_off(0, 16, 0);
            self.scvtf(1, 0);
            self.fsub(0, 0, 1);
            self.f64_const(1, 10.0);
            self.fmul(0, 0, 1);
            self.add_imm(9, 9, 1);
            self.b(digit_loop);

            // Round to 16 significant digits (half-to-even on digit 17).
            self.code.place(round);
            let trim = self.code.label();
            let round_up = self.code.label();
            self.ldrb_off(0, SP, 48);
            self.cmp_imm(0, 5);
            self.bcond(LO, trim);
            self.bcond(HI, round_up);
            self.ldrb_off(0, SP, 49);
            self.cbnz(0, round_up);
            self.ldrb_off(0, SP, 47);
            self.mov_imm(2, 1);
            self.and_reg(0, 0, 2);
            self.cbz(0, trim);
            self.code.place(round_up);
            self.mov_imm(9, 15);
            let ru_loop = self.code.label();
            let ru_store = self.code.label();
            self.code.place(ru_loop);
            self.add_imm(16, SP, 32);
            self.add_reg(16, 16, 9);
            self.ldrb_off(0, 16, 0);
            self.add_imm(0, 0, 1);
            self.cmp_imm(0, 10);
            self.bcond(LO, ru_store);
            self.strb_off(XZR, 16, 0);
            self.sub_imm(9, 9, 1);
            self.cmp_imm(9, 0);
            self.bcond(GE, ru_loop);
            self.mov_imm(0, 1);
            self.strb_off(0, SP, 32); // digits[0] = 1
            self.ldr_off(0, SP, 16);
            self.add_imm(0, 0, 1);
            self.str_off(0, SP, 16);
            self.b(trim);
            self.code.place(ru_store);
            self.strb_off(0, 16, 0);

            // Trim trailing zeros.
            self.code.place(trim);
            self.store_imm_sp(24, 16);
            let trim_loop = self.code.label();
            let render = self.code.label();
            self.code.place(trim_loop);
            self.ldr_off(0, SP, 24);
            self.cmp_imm(0, 1);
            self.bcond(LE, render);
            self.sub_imm(9, 0, 1);
            self.add_imm(16, SP, 32);
            self.add_reg(16, 16, 9);
            self.ldrb_off(0, 16, 0);
            self.cbnz(0, render);
            self.ldr_off(0, SP, 24);
            self.sub_imm(0, 0, 1);
            self.str_off(0, SP, 24);
            self.b(trim_loop);

            // Render plain decimal notation.
            self.code.place(render);
            self.add_imm(11, SP, 64); // cursor
            self.ldr_off(0, SP, 8);
            let no_sign = self.code.label();
            self.cbz(0, no_sign);
            self.out_byte(b'-');
            self.code.place(no_sign);
            self.ldr_off(10, SP, 16); // exponent
            self.ldr_off(12, SP, 24); // ndigits (kept in x12 for big path)
            self.cmp_imm(10, 0);
            let render_small = self.code.label();
            let finish = self.code.label();
            self.bcond(LT, render_small);
            self.add_imm(13, 10, 1); // x13 = int_digits
            self.mov_imm(9, 0);
            let copy_loop = self.code.label();
            let copy_done = self.code.label();
            self.code.place(copy_loop);
            self.cmp_reg(9, 12);
            self.bcond(HS, copy_done);
            self.cmp_reg(9, 13);
            let no_dot = self.code.label();
            self.bcond(NE, no_dot);
            self.out_byte(b'.');
            self.code.place(no_dot);
            self.add_imm(16, SP, 32);
            self.add_reg(16, 16, 9);
            self.ldrb_off(0, 16, 0);
            self.add_imm(0, 0, b'0' as i64);
            self.strb_off(0, 11, 0);
            self.add_imm(11, 11, 1);
            self.add_imm(9, 9, 1);
            self.b(copy_loop);
            self.code.place(copy_done);
            let zero_loop = self.code.label();
            self.code.place(zero_loop);
            self.cmp_reg(12, 13);
            self.bcond(HS, finish);
            self.out_byte(b'0');
            self.add_imm(12, 12, 1);
            self.b(zero_loop);
            // exponent < 0: 0.000ddd
            self.code.place(render_small);
            self.out_byte(b'0');
            self.out_byte(b'.');
            self.mov_imm(13, u64::MAX); // -1
            self.sub_reg(13, 13, 10); // zeros = -1 - exponent
            let sz_loop = self.code.label();
            let sz_done = self.code.label();
            self.code.place(sz_loop);
            self.cmp_imm(13, 0);
            self.bcond(LE, sz_done);
            self.out_byte(b'0');
            self.sub_imm(13, 13, 1);
            self.b(sz_loop);
            self.code.place(sz_done);
            self.mov_imm(9, 0);
            let sd_loop = self.code.label();
            self.code.place(sd_loop);
            self.cmp_reg(9, 12);
            self.bcond(HS, finish);
            self.add_imm(16, SP, 32);
            self.add_reg(16, 16, 9);
            self.ldrb_off(0, 16, 0);
            self.add_imm(0, 0, b'0' as i64);
            self.strb_off(0, 11, 0);
            self.add_imm(11, 11, 1);
            self.add_imm(9, 9, 1);
            self.b(sd_loop);

            self.code.place(finish);
            self.out_byte(b'\n');
            self.add_imm(1, SP, 64);
            self.sub_reg(2, 11, 1); // len
            self.mov_imm(0, 1);
            self.bl(self.write_all);
            self.add_imm(SP, SP, 1024);
            self.ldr_post(30, SP, 16);
            self.ret();

            // Tail for fixed strings: x1/x2 already set.
            self.code.place(write_str);
            self.add_imm(SP, SP, 1024);
            self.ldr_post(30, SP, 16);
            self.mov_imm(0, 1);
            self.b(self.write_all);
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
            // Zero the validity bytes.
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
            for pc in self.seg(seg).start..self.seg(seg).end {
                self.emit_frame(seg, pc, epilogue);
            }
            self.code.place(self.seg_end_labels[seg]);
            if let Some(fi) = self.seg(seg).func {
                let name = self.prog.function_name(&self.prog.functions[fi]).to_string();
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
                    self.mov_imm(0, 128);
                    self.bl(self.alloc);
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
                    self.mov_imm(0, 128);
                    self.bl(self.alloc);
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
                Op::PrintF => {
                    self.check_valid(seg, pc, f.a);
                    self.load_d_off(0, self.seg(seg).slot_off(f.a as usize));
                    self.bl(self.print_f);
                    self.copy_operand(seg, pc, f.a);
                }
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
                _ => unreachable!("build_plan rejected unsupported opcodes"),
            }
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
            self.mov_imm(15, 0x7ff0_0000_0000_0000);
            self.mov_imm(9, 0);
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
            self.fmov_d_x(0, XZR);
            self.mov_imm(9, 0);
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
            self.mov_imm(0, 0);
            self.mov_imm(9, 0);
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
            self.add_reg_lsl(0, XZR, 10, 3);
            self.bl(self.alloc);
            self.mov_reg(11, 0);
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
            self.add_reg_lsl(0, XZR, 10, 3);
            self.bl(self.alloc);
            self.mov_reg(11, 0);
            let off = self.seg(seg).slot_off(pc);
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
