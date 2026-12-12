//! Pmd clean-room core (Phase 1).
//!
//! An original, from-scratch design by Pham Van Thuong: fixed 16-byte
//! instruction frames forming an SSA graph, a static verifier, a symbolic
//! assembler, and an interpreter. The binary layout, opcode numbering,
//! assembler syntax, and implementation in this crate were designed for
//! this project; only general computer-science concepts are used
//! (SSA form, static verification, capability masks, linear dataflow).

use std::collections::HashMap;
use std::fmt;

pub const MAGIC: &[u8; 4] = b"PMDC";
pub const VERSION_MAJOR: u16 = 1;
pub const VERSION_MINOR: u16 = 0;
pub const HEADER_LEN: usize = 64;
pub const FRAME_LEN: usize = 16;

pub mod cap {
    pub const STDIO: u64 = 1 << 0;
    pub const FS_READ: u64 = 1 << 1;
    pub const FS_WRITE: u64 = 1 << 2;
    pub const NET: u64 = 1 << 3;
    pub const CLOCK: u64 = 1 << 4;
    pub const ALL: u64 = STDIO | FS_READ | FS_WRITE | NET | CLOCK;

    pub fn parse(name: &str) -> Option<u64> {
        match name {
            "stdio" => Some(STDIO),
            "fs_read" => Some(FS_READ),
            "fs_write" => Some(FS_WRITE),
            "net" => Some(NET),
            "clock" => Some(CLOCK),
            _ => None,
        }
    }

    pub fn names(mask: u64) -> Vec<&'static str> {
        let mut out = Vec::new();
        if mask & STDIO != 0 { out.push("stdio"); }
        if mask & FS_READ != 0 { out.push("fs_read"); }
        if mask & FS_WRITE != 0 { out.push("fs_write"); }
        if mask & NET != 0 { out.push("net"); }
        if mask & CLOCK != 0 { out.push("clock"); }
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
}

impl Lane {
    pub fn code(self) -> u8 {
        match self {
            Lane::F64 => 0,
            Lane::I64 => 1,
            Lane::Bool => 2,
            Lane::VecF64 => 3,
            Lane::VecBool => 4,
        }
    }
    pub fn from_code(c: u8) -> Option<Lane> {
        match c {
            0 => Some(Lane::F64),
            1 => Some(Lane::I64),
            2 => Some(Lane::Bool),
            3 => Some(Lane::VecF64),
            4 => Some(Lane::VecBool),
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
}

impl Op {
    pub fn code(self) -> u8 {
        match self {
            Op::ConstF64 => 0x01,
            Op::ConstI64 => 0x02,
            Op::LoadArena => 0x03,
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
        }
    }
    pub fn from_code(c: u8) -> Option<Op> {
        Some(match c {
            0x01 => Op::ConstF64,
            0x02 => Op::ConstI64,
            0x03 => Op::LoadArena,
            0x10 => Op::AddF,
            0x11 => Op::SubF,
            0x12 => Op::MulF,
            0x13 => Op::DivF,
            0x14 => Op::NegF,
            0x18 => Op::AddI,
            0x19 => Op::SubI,
            0x1a => Op::MulI,
            0x1b => Op::DivI,
            0x20 => Op::CmpGtF,
            0x21 => Op::CmpLtF,
            0x22 => Op::CmpEqF,
            0x23 => Op::CmpGtI,
            0x24 => Op::CmpLtI,
            0x25 => Op::CmpEqI,
            0x30 => Op::Select,
            0x31 => Op::SelectZero,
            0x40 => Op::ReduceSum,
            0x41 => Op::ReduceCount,
            0x50 => Op::AssertFinite,
            0x51 => Op::PrintF,
            0x52 => Op::PrintI,
            0x60 => Op::JumpIfFalse,
            0x61 => Op::LoopStart,
            0x62 => Op::LoopEnd,
            0x63 => Op::LoopIndex,
            _ => return None,
        })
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
        [
            Op::ConstF64, Op::ConstI64, Op::LoadArena, Op::AddF, Op::SubF,
            Op::MulF, Op::DivF, Op::NegF, Op::AddI, Op::SubI, Op::MulI,
            Op::DivI, Op::CmpGtF, Op::CmpLtF, Op::CmpEqF, Op::CmpGtI,
            Op::CmpLtI, Op::CmpEqI, Op::Select, Op::SelectZero,
            Op::ReduceSum, Op::ReduceCount, Op::AssertFinite, Op::PrintF,
            Op::PrintI, Op::JumpIfFalse, Op::LoopStart, Op::LoopEnd,
            Op::LoopIndex,
        ]
        .into_iter()
        .find(|op| op.name() == s)
    }
    pub fn required_cap(self) -> u64 {
        match self {
            Op::PrintF | Op::PrintI => cap::STDIO,
            _ => 0,
        }
    }
}

/// One 16-byte instruction frame.
/// Layout: [0]=opcode [1]=lane [2]=flags [3]=reserved
///         [4..8]=src_a i32 [8..12]=src_b i32 [12..16]=imm i32
/// The destination slot is the frame's own index (SSA form).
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
        Frame { op, lane: Lane::F64, flags: 0, a, b, imm }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ArenaDesc {
    pub count: u64,
    /// 0 = f64 elements (only kind in Phase 1)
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

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Program {
    pub caps: u64,
    /// Constant pool entries as raw 64-bit patterns (f64 bits or i64).
    pub consts: Vec<u64>,
    pub arenas: Vec<ArenaDesc>,
    pub frames: Vec<Frame>,
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

impl Program {
    /// Encode to the .pd binary format described in SPEC.md.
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
        out[20..24].copy_from_slice(&0u32.to_le_bytes()); // flags
        out[24..32].copy_from_slice(&self.caps.to_le_bytes());
        out[32..40].copy_from_slice(&fnv1a(&body).to_le_bytes());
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
        if major != VERSION_MAJOR {
            return Err(format!("unsupported .pd major version {major}"));
        }
        let rd32 = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as usize;
        let frame_count = rd32(8);
        let const_count = rd32(12);
        let arena_count = rd32(16);
        let caps = u64::from_le_bytes(bytes[24..32].try_into().unwrap());
        let checksum = u64::from_le_bytes(bytes[32..40].try_into().unwrap());
        let body = &bytes[HEADER_LEN..];
        let expected = const_count * 8 + arena_count * 16 + frame_count * FRAME_LEN;
        if body.len() != expected {
            return Err(format!(
                "truncated or trailing data: body {} bytes, expected {}",
                body.len(),
                expected
            ));
        }
        if fnv1a(body) != checksum {
            return Err("checksum mismatch: file is corrupted or tampered".into());
        }
        let mut off = 0usize;
        let mut consts = Vec::with_capacity(const_count);
        for _ in 0..const_count {
            consts.push(u64::from_le_bytes(body[off..off + 8].try_into().unwrap()));
            off += 8;
        }
        let mut arenas = Vec::with_capacity(arena_count);
        for _ in 0..arena_count {
            let count = u64::from_le_bytes(body[off..off + 8].try_into().unwrap());
            let kind = body[off + 8];
            let gen = body[off + 9];
            let gen_param = i32::from_le_bytes(body[off + 12..off + 16].try_into().unwrap());
            arenas.push(ArenaDesc { count, kind, gen, gen_param });
            off += 16;
        }
        let mut frames = Vec::with_capacity(frame_count);
        for i in 0..frame_count {
            let f = &body[off + i * FRAME_LEN..off + (i + 1) * FRAME_LEN];
            let op = Op::from_code(f[0])
                .ok_or_else(|| format!("frame {i}: unknown opcode {:#04x}", f[0]))?;
            let lane = Lane::from_code(f[1])
                .ok_or_else(|| format!("frame {i}: unknown lane {}", f[1]))?;
            frames.push(Frame {
                op,
                lane,
                flags: f[2],
                a: i32::from_le_bytes(f[4..8].try_into().unwrap()),
                b: i32::from_le_bytes(f[8..12].try_into().unwrap()),
                imm: i32::from_le_bytes(f[12..16].try_into().unwrap()),
            });
        }
        Ok(Program { caps, consts, arenas, frames })
    }
}

/// Static verifier. Checks, in one forward pass:
/// - SSA order: operands only reference earlier frames
/// - bounds: constant / arena / jump / loop indices are in range
/// - capabilities: every frame's required capability is granted
/// - type lanes: operand lanes match the opcode, scalar broadcast allowed
/// - control flow: forward jumps only; loops are properly nested and
///   jumps never land inside a loop body from outside it
/// Returns the inferred lane of every frame.
pub fn verify(prog: &Program) -> Result<Vec<Lane>, String> {
    if prog.caps & !cap::ALL != 0 {
        return Err(format!("unknown capability bits {:#x}", prog.caps & !cap::ALL));
    }
    let n = prog.frames.len();

    // First pass: match loop pairs.
    let mut loop_ranges: Vec<(usize, usize)> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (i, f) in prog.frames.iter().enumerate() {
        match f.op {
            Op::LoopStart => {
                if f.imm < 0 || f.imm as usize >= n {
                    return Err(format!("frame {i}: loop_start target {} out of bounds", f.imm));
                }
                stack.push(i);
            }
            Op::LoopEnd => {
                let start = stack
                    .pop()
                    .ok_or_else(|| format!("frame {i}: loop_end without loop_start"))?;
                if prog.frames[start].imm as usize != i || f.imm as usize != start {
                    return Err(format!("frame {i}: loop_start/loop_end do not reference each other"));
                }
                loop_ranges.push((start, i));
            }
            _ => {}
        }
    }
    if let Some(start) = stack.pop() {
        return Err(format!("frame {start}: loop_start without matching loop_end"));
    }
    let inside_loop = |pc: usize, ranges: &[(usize, usize)]| -> Vec<(usize, usize)> {
        ranges.iter().cloned().filter(|&(s, e)| pc > s && pc < e).collect()
    };

    let mut lanes: Vec<Lane> = Vec::with_capacity(n);
    let src_lane = |lanes: &Vec<Lane>, pc: usize, idx: i32, what: &str| -> Result<Lane, String> {
        if idx < 0 || idx as usize >= pc {
            return Err(format!(
                "frame {pc}: {what} references %{idx}, which is not an earlier frame (SSA order / bounds)"
            ));
        }
        Ok(lanes[idx as usize])
    };

    for (pc, f) in prog.frames.iter().enumerate() {
        let need = f.op.required_cap();
        if need != 0 && prog.caps & need == 0 {
            return Err(format!(
                "frame {pc}: {} requires capability {:?}, not granted in header",
                f.op.name(),
                cap::names(need)
            ));
        }
        let lane = match f.op {
            Op::ConstF64 => {
                if f.imm < 0 || f.imm as usize >= prog.consts.len() {
                    return Err(format!("frame {pc}: const index {} out of bounds", f.imm));
                }
                Lane::F64
            }
            Op::ConstI64 => {
                if f.imm < 0 || f.imm as usize >= prog.consts.len() {
                    return Err(format!("frame {pc}: const index {} out of bounds", f.imm));
                }
                Lane::I64
            }
            Op::LoadArena => {
                if f.imm < 0 || f.imm as usize >= prog.arenas.len() {
                    return Err(format!("frame {pc}: arena index {} out of bounds", f.imm));
                }
                if prog.arenas[f.imm as usize].kind != 0 {
                    return Err(format!("frame {pc}: unsupported arena kind"));
                }
                Lane::VecF64
            }
            Op::AddF | Op::SubF | Op::MulF | Op::DivF => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                let lb = src_lane(&lanes, pc, f.b, "src_b")?;
                match (la, lb) {
                    (Lane::F64, Lane::F64) => Lane::F64,
                    (Lane::VecF64, Lane::F64)
                    | (Lane::F64, Lane::VecF64)
                    | (Lane::VecF64, Lane::VecF64) => Lane::VecF64,
                    _ => return Err(format!("frame {pc}: {} needs f64 operands, got {la} and {lb}", f.op.name())),
                }
            }
            Op::NegF => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                if la != Lane::F64 && la != Lane::VecF64 {
                    return Err(format!("frame {pc}: neg_f needs f64 operand, got {la}"));
                }
                la
            }
            Op::AddI | Op::SubI | Op::MulI | Op::DivI => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                let lb = src_lane(&lanes, pc, f.b, "src_b")?;
                if la != Lane::I64 || lb != Lane::I64 {
                    return Err(format!("frame {pc}: {} needs i64 operands, got {la} and {lb}", f.op.name()));
                }
                Lane::I64
            }
            Op::CmpGtF | Op::CmpLtF | Op::CmpEqF => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                let lb = src_lane(&lanes, pc, f.b, "src_b")?;
                match (la, lb) {
                    (Lane::F64, Lane::F64) => Lane::Bool,
                    (Lane::VecF64, Lane::F64)
                    | (Lane::F64, Lane::VecF64)
                    | (Lane::VecF64, Lane::VecF64) => Lane::VecBool,
                    _ => return Err(format!("frame {pc}: {} needs f64 operands, got {la} and {lb}", f.op.name())),
                }
            }
            Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                let lb = src_lane(&lanes, pc, f.b, "src_b")?;
                if la != Lane::I64 || lb != Lane::I64 {
                    return Err(format!("frame {pc}: {} needs i64 operands, got {la} and {lb}", f.op.name()));
                }
                Lane::Bool
            }
            Op::Select => {
                let lm = src_lane(&lanes, pc, f.a, "mask")?;
                let la = src_lane(&lanes, pc, f.b, "src_b")?;
                let lb = src_lane(&lanes, pc, f.imm, "else branch")?;
                if la != lb {
                    return Err(format!("frame {pc}: select branches differ: {la} vs {lb}"));
                }
                match (lm, la) {
                    (Lane::Bool, Lane::F64) | (Lane::Bool, Lane::I64) => la,
                    (Lane::VecBool, Lane::VecF64) => Lane::VecF64,
                    _ => return Err(format!("frame {pc}: select mask {lm} does not match value lane {la}")),
                }
            }
            Op::SelectZero => {
                let lm = src_lane(&lanes, pc, f.a, "mask")?;
                let lv = src_lane(&lanes, pc, f.b, "src_b")?;
                match (lm, lv) {
                    (Lane::Bool, Lane::F64) => Lane::F64,
                    (Lane::VecBool, Lane::VecF64) => Lane::VecF64,
                    _ => return Err(format!("frame {pc}: select_zero mask {lm} does not match value lane {lv}")),
                }
            }
            Op::ReduceSum => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                if la != Lane::VecF64 {
                    return Err(format!("frame {pc}: reduce_sum needs vec<f64>, got {la}"));
                }
                Lane::F64
            }
            Op::ReduceCount => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                if la != Lane::VecBool {
                    return Err(format!("frame {pc}: reduce_count needs vec<bool>, got {la}"));
                }
                Lane::I64
            }
            Op::AssertFinite => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                if la != Lane::F64 && la != Lane::VecF64 {
                    return Err(format!("frame {pc}: assert_finite needs f64, got {la}"));
                }
                la
            }
            Op::PrintF => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                if la != Lane::F64 {
                    return Err(format!("frame {pc}: print_f needs f64, got {la}"));
                }
                Lane::F64
            }
            Op::PrintI => {
                let la = src_lane(&lanes, pc, f.a, "src_a")?;
                if la != Lane::I64 {
                    return Err(format!("frame {pc}: print_i needs i64, got {la}"));
                }
                Lane::I64
            }
            Op::JumpIfFalse => {
                let la = src_lane(&lanes, pc, f.a, "condition")?;
                if la != Lane::Bool {
                    return Err(format!("frame {pc}: jump_if_false needs bool, got {la}"));
                }
                if f.imm <= pc as i32 || f.imm as usize > n {
                    return Err(format!(
                        "frame {pc}: jump target {} must be a later frame (forward jumps only)",
                        f.imm
                    ));
                }
                // A jump may not land inside a loop body it is not part of.
                for (s, e) in inside_loop(f.imm as usize, &loop_ranges) {
                    if !(pc > s && pc < e) {
                        return Err(format!("frame {pc}: jump lands inside loop body {s}..{e}"));
                    }
                }
                Lane::Bool
            }
            Op::LoopStart => {
                let la = src_lane(&lanes, pc, f.a, "loop count")?;
                if la != Lane::I64 {
                    return Err(format!("frame {pc}: loop count must be i64, got {la}"));
                }
                Lane::I64
            }
            Op::LoopEnd => Lane::I64,
            Op::LoopIndex => {
                if inside_loop(pc, &loop_ranges).is_empty() {
                    return Err(format!("frame {pc}: loop_index outside a loop"));
                }
                Lane::I64
            }
        };
        lanes.push(lane);
    }
    Ok(lanes)
}

/// Verify and stamp the inferred lanes into the frames.
pub fn verify_and_stamp(prog: &mut Program) -> Result<Vec<Lane>, String> {
    let lanes = verify(prog)?;
    for (f, lane) in prog.frames.iter_mut().zip(lanes.iter()) {
        f.lane = *lane;
    }
    Ok(lanes)
}

/// Symbolic assembler for `.pds` text. Syntax (original to this design):
///
/// ```text
/// # comment
/// cap stdio
/// arena a0 f64 4096 gen seq_mod 200
/// %data  = load_arena a0
/// %limit = const_f64 100.0
/// %mask  = cmp_gt %data %limit
/// %sq    = mul_f %data %data
/// %kept  = select_zero %mask %sq
/// %total = reduce_sum %kept
/// %ok    = assert_finite %total
/// %out   = print_f %ok
/// ```
///
/// Loops use braces; labels use `label name:` and forward jumps only.
pub fn assemble(source: &str) -> Result<Program, String> {
    let mut prog = Program::default();
    let mut names: HashMap<String, i32> = HashMap::new();
    let mut arenas: HashMap<String, i32> = HashMap::new();
    let mut labels: HashMap<String, i32> = HashMap::new();
    let mut pending_jumps: Vec<(usize, String)> = Vec::new();
    let mut loop_stack: Vec<usize> = Vec::new();

    let const_idx = |prog: &mut Program, bits: u64| -> i32 {
        if let Some(i) = prog.consts.iter().position(|&c| c == bits) {
            i as i32
        } else {
            prog.consts.push(bits);
            (prog.consts.len() - 1) as i32
        }
    };
    let resolve = |names: &HashMap<String, i32>, tok: &str, line: usize| -> Result<i32, String> {
        let t = tok.strip_prefix('%').unwrap_or(tok);
        if let Ok(n) = t.parse::<i32>() {
            return Ok(n);
        }
        names
            .get(t)
            .cloned()
            .ok_or_else(|| format!("line {line}: unknown value %{t}"))
    };

    for (ln, raw) in source.lines().enumerate() {
        let line = ln + 1;
        let text = raw.split('#').next().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        if text == "}" {
            let start = loop_stack
                .pop()
                .ok_or_else(|| format!("line {line}: closing brace without loop"))?;
            let end = prog.frames.len();
            prog.frames[start].imm = end as i32;
            prog.frames.push(Frame::new(Op::LoopEnd, -1, -1, start as i32));
            continue;
        }
        if let Some(rest) = text.strip_prefix("cap ") {
            for name in rest.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()) {
                let bit = cap::parse(name)
                    .ok_or_else(|| format!("line {line}: unknown capability {name}"))?;
                prog.caps |= bit;
            }
            continue;
        }
        if let Some(rest) = text.strip_prefix("arena ") {
            // arena NAME f64 COUNT gen KIND [PARAM]
            let parts: Vec<&str> = rest.split_whitespace().collect();
            if parts.len() < 5 || parts[1] != "f64" || parts[3] != "gen" {
                return Err(format!("line {line}: expected: arena NAME f64 COUNT gen KIND [PARAM]"));
            }
            let count: u64 = parts[2]
                .parse()
                .map_err(|_| format!("line {line}: bad arena count"))?;
            let (gen, param) = match parts[4] {
                "zeros" => (0u8, 0i32),
                "seq" => (1u8, 0i32),
                "seq_mod" => (
                    2u8,
                    parts.get(5).and_then(|s| s.parse().ok())
                        .ok_or_else(|| format!("line {line}: seq_mod needs a parameter"))?,
                ),
                "const" => (
                    3u8,
                    parts.get(5).and_then(|s| s.parse().ok())
                        .ok_or_else(|| format!("line {line}: const needs a parameter"))?,
                ),
                other => return Err(format!("line {line}: unknown arena generator {other}")),
            };
            arenas.insert(parts[0].to_string(), prog.arenas.len() as i32);
            prog.arenas.push(ArenaDesc { count, kind: 0, gen, gen_param: param });
            continue;
        }
        if let Some(rest) = text.strip_prefix("label ") {
            let name = rest.trim().trim_end_matches(':').to_string();
            labels.insert(name, prog.frames.len() as i32);
            continue;
        }
        if let Some(rest) = text.strip_prefix("loop ") {
            // loop %count {
            let rest = rest.trim().trim_end_matches('{').trim();
            let count = resolve(&names, rest, line)?;
            loop_stack.push(prog.frames.len());
            prog.frames.push(Frame::new(Op::LoopStart, count, -1, -1));
            continue;
        }
        // %name = op args...
        let (lhs, rhs) = text
            .split_once('=')
            .ok_or_else(|| format!("line {line}: expected `%name = op args`, got: {text}"))?;
        let name = lhs.trim().strip_prefix('%').unwrap_or(lhs.trim()).to_string();
        let parts: Vec<&str> = rhs.split_whitespace().collect();
        if parts.is_empty() {
            return Err(format!("line {line}: missing opcode"));
        }
        let op = Op::from_name(parts[0])
            .ok_or_else(|| format!("line {line}: unknown opcode {}", parts[0]))?;
        let args = &parts[1..];
        let need = |k: usize| -> Result<(), String> {
            if args.len() != k {
                Err(format!("line {line}: {} takes {k} argument(s), got {}", op.name(), args.len()))
            } else {
                Ok(())
            }
        };
        let frame = match op {
            Op::ConstF64 => {
                need(1)?;
                let v: f64 = args[0].parse().map_err(|_| format!("line {line}: bad f64 constant"))?;
                let idx = const_idx(&mut prog, v.to_bits());
                Frame::new(op, -1, -1, idx)
            }
            Op::ConstI64 => {
                need(1)?;
                let v: i64 = args[0].parse().map_err(|_| format!("line {line}: bad i64 constant"))?;
                let idx = const_idx(&mut prog, v as u64);
                Frame::new(op, -1, -1, idx)
            }
            Op::LoadArena => {
                need(1)?;
                let idx = *arenas
                    .get(args[0])
                    .ok_or_else(|| format!("line {line}: unknown arena {}", args[0]))?;
                Frame::new(op, -1, -1, idx)
            }
            Op::Select => {
                need(3)?;
                Frame::new(
                    op,
                    resolve(&names, args[0], line)?,
                    resolve(&names, args[1], line)?,
                    resolve(&names, args[2], line)?,
                )
            }
            Op::JumpIfFalse => {
                need(2)?;
                let cond = resolve(&names, args[0], line)?;
                pending_jumps.push((prog.frames.len(), args[1].to_string()));
                Frame::new(op, cond, -1, -1)
            }
            Op::LoopIndex => {
                need(0)?;
                Frame::new(op, -1, -1, -1)
            }
            Op::NegF | Op::ReduceSum | Op::ReduceCount | Op::AssertFinite
            | Op::PrintF | Op::PrintI => {
                need(1)?;
                Frame::new(op, resolve(&names, args[0], line)?, -1, -1)
            }
            _ => {
                need(2)?;
                Frame::new(
                    op,
                    resolve(&names, args[0], line)?,
                    resolve(&names, args[1], line)?,
                    -1,
                )
            }
        };
        names.insert(name, prog.frames.len() as i32);
        prog.frames.push(frame);
    }
    if !loop_stack.is_empty() {
        return Err("unclosed loop: missing }".into());
    }
    for (idx, label) in pending_jumps {
        let target = labels
            .get(&label)
            .cloned()
            .ok_or_else(|| format!("unknown label {label}"))?;
        prog.frames[idx].imm = target;
    }
    verify_and_stamp(&mut prog)?;
    Ok(prog)
}

/// Human-readable listing of a program (used by `pmd decompile`).
pub fn decompile(prog: &Program) -> String {
    let mut out = String::new();
    let caps = cap::names(prog.caps);
    if !caps.is_empty() {
        out.push_str(&format!("cap {}\n", caps.join(",")));
    }
    for (i, a) in prog.arenas.iter().enumerate() {
        let gen = match a.gen {
            1 => "seq".to_string(),
            2 => format!("seq_mod {}", a.gen_param),
            3 => format!("const {}", a.gen_param),
            _ => "zeros".to_string(),
        };
        out.push_str(&format!("arena a{i} f64 {} gen {gen}\n", a.count));
    }
    for (i, f) in prog.frames.iter().enumerate() {
        let args = match f.op {
            Op::ConstF64 => format!("{}", f64::from_bits(prog.consts[f.imm as usize])),
            Op::ConstI64 => format!("{}", prog.consts[f.imm as usize] as i64),
            Op::LoadArena => format!("a{}", f.imm),
            Op::Select => format!("%{} %{} %{}", f.a, f.b, f.imm),
            Op::JumpIfFalse => format!("%{} -> frame {}", f.a, f.imm),
            Op::LoopStart => format!("%{} -> end frame {}", f.a, f.imm),
            Op::LoopEnd => format!("-> start frame {}", f.imm),
            Op::LoopIndex => String::new(),
            Op::NegF | Op::ReduceSum | Op::ReduceCount | Op::AssertFinite
            | Op::PrintF | Op::PrintI => format!("%{}", f.a),
            _ => format!("%{} %{}", f.a, f.b),
        };
        out.push_str(&format!("%{i} = {} {args}  # {}\n", f.op.name(), f.lane));
    }
    out
}

pub fn inspect(prog: &Program) -> String {
    format!(
        "Pmd clean-room .pd v{VERSION_MAJOR}.{VERSION_MINOR}\nframes: {}\nconstants: {}\narenas: {}\ncapabilities: {}\n",
        prog.frames.len(),
        prog.consts.len(),
        prog.arenas.len(),
        if prog.caps == 0 { "(none)".to_string() } else { cap::names(prog.caps).join(",") }
    )
}

#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    F64(f64),
    I64(i64),
    Bool(bool),
    VecF64(Vec<f64>),
    VecBool(Vec<bool>),
}

impl Value {
    pub fn lane(&self) -> Lane {
        match self {
            Value::F64(_) => Lane::F64,
            Value::I64(_) => Lane::I64,
            Value::Bool(_) => Lane::Bool,
            Value::VecF64(_) => Lane::VecF64,
            Value::VecBool(_) => Lane::VecBool,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RunOutput {
    pub lines: Vec<String>,
    pub last: Option<Value>,
}

struct LoopState {
    start: usize,
    remaining: i64,
    index: i64,
}

const MAX_STEPS: u64 = 100_000_000;
const MAX_LOOP_ITERATIONS: i64 = 10_000_000;

/// Interpreter. Verifies first; a program that fails verification never runs.
pub fn run(prog: &Program) -> Result<RunOutput, String> {
    verify(prog)?;
    let n = prog.frames.len();
    let mut slots: Vec<Option<Value>> = vec![None; n];
    let mut out = RunOutput::default();
    let mut loops: Vec<LoopState> = Vec::new();
    let mut pc: usize = 0;
    let mut steps: u64 = 0;

    let get = |slots: &Vec<Option<Value>>, idx: i32, pc: usize| -> Result<Value, String> {
        slots
            .get(idx as usize)
            .cloned()
            .flatten()
            .ok_or_else(|| format!("frame {pc}: value %{idx} has not been computed"))
    };

    while pc < n {
        steps += 1;
        if steps > MAX_STEPS {
            return Err("step limit exceeded".into());
        }
        let f = prog.frames[pc];
        let mut next = pc + 1;
        let value: Value = match f.op {
            Op::ConstF64 => Value::F64(f64::from_bits(prog.consts[f.imm as usize])),
            Op::ConstI64 => Value::I64(prog.consts[f.imm as usize] as i64),
            Op::LoadArena => Value::VecF64(prog.arenas[f.imm as usize].generate()),
            Op::AddF | Op::SubF | Op::MulF | Op::DivF => {
                let a = get(&slots, f.a, pc)?;
                let b = get(&slots, f.b, pc)?;
                let apply = |x: f64, y: f64| match f.op {
                    Op::AddF => x + y,
                    Op::SubF => x - y,
                    Op::MulF => x * y,
                    _ => x / y,
                };
                match (a, b) {
                    (Value::F64(x), Value::F64(y)) => Value::F64(apply(x, y)),
                    (Value::VecF64(xs), Value::F64(y)) => {
                        Value::VecF64(xs.iter().map(|&x| apply(x, y)).collect())
                    }
                    (Value::F64(x), Value::VecF64(ys)) => {
                        Value::VecF64(ys.iter().map(|&y| apply(x, y)).collect())
                    }
                    (Value::VecF64(xs), Value::VecF64(ys)) => {
                        if xs.len() != ys.len() {
                            return Err(format!("frame {pc}: vector length mismatch"));
                        }
                        Value::VecF64(xs.iter().zip(&ys).map(|(&x, &y)| apply(x, y)).collect())
                    }
                    _ => return Err(format!("frame {pc}: bad operands")),
                }
            }
            Op::NegF => match get(&slots, f.a, pc)? {
                Value::F64(x) => Value::F64(-x),
                Value::VecF64(xs) => Value::VecF64(xs.iter().map(|x| -x).collect()),
                _ => return Err(format!("frame {pc}: bad operand")),
            },
            Op::AddI | Op::SubI | Op::MulI | Op::DivI => {
                let (x, y) = match (get(&slots, f.a, pc)?, get(&slots, f.b, pc)?) {
                    (Value::I64(x), Value::I64(y)) => (x, y),
                    _ => return Err(format!("frame {pc}: bad operands")),
                };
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
                let a = get(&slots, f.a, pc)?;
                let b = get(&slots, f.b, pc)?;
                let apply = |x: f64, y: f64| match f.op {
                    Op::CmpGtF => x > y,
                    Op::CmpLtF => x < y,
                    _ => x == y,
                };
                match (a, b) {
                    (Value::F64(x), Value::F64(y)) => Value::Bool(apply(x, y)),
                    (Value::VecF64(xs), Value::F64(y)) => {
                        Value::VecBool(xs.iter().map(|&x| apply(x, y)).collect())
                    }
                    (Value::F64(x), Value::VecF64(ys)) => {
                        Value::VecBool(ys.iter().map(|&y| apply(x, y)).collect())
                    }
                    (Value::VecF64(xs), Value::VecF64(ys)) => {
                        if xs.len() != ys.len() {
                            return Err(format!("frame {pc}: vector length mismatch"));
                        }
                        Value::VecBool(xs.iter().zip(&ys).map(|(&x, &y)| apply(x, y)).collect())
                    }
                    _ => return Err(format!("frame {pc}: bad operands")),
                }
            }
            Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                let (x, y) = match (get(&slots, f.a, pc)?, get(&slots, f.b, pc)?) {
                    (Value::I64(x), Value::I64(y)) => (x, y),
                    _ => return Err(format!("frame {pc}: bad operands")),
                };
                Value::Bool(match f.op {
                    Op::CmpGtI => x > y,
                    Op::CmpLtI => x < y,
                    _ => x == y,
                })
            }
            Op::Select => {
                let mask = get(&slots, f.a, pc)?;
                let a = get(&slots, f.b, pc)?;
                let b = get(&slots, f.imm, pc)?;
                match (mask, a, b) {
                    (Value::Bool(m), x, y) => {
                        if m { x } else { y }
                    }
                    (Value::VecBool(ms), Value::VecF64(xs), Value::VecF64(ys)) => {
                        if ms.len() != xs.len() || xs.len() != ys.len() {
                            return Err(format!("frame {pc}: vector length mismatch"));
                        }
                        Value::VecF64(
                            ms.iter()
                                .zip(&xs)
                                .zip(&ys)
                                .map(|((&m, &x), &y)| if m { x } else { y })
                                .collect(),
                        )
                    }
                    _ => return Err(format!("frame {pc}: bad operands")),
                }
            }
            Op::SelectZero => {
                let mask = get(&slots, f.a, pc)?;
                let v = get(&slots, f.b, pc)?;
                match (mask, v) {
                    (Value::Bool(m), Value::F64(x)) => Value::F64(if m { x } else { 0.0 }),
                    (Value::VecBool(ms), Value::VecF64(xs)) => {
                        if ms.len() != xs.len() {
                            return Err(format!("frame {pc}: vector length mismatch"));
                        }
                        Value::VecF64(
                            ms.iter().zip(&xs).map(|(&m, &x)| if m { x } else { 0.0 }).collect(),
                        )
                    }
                    _ => return Err(format!("frame {pc}: bad operands")),
                }
            }
            Op::ReduceSum => match get(&slots, f.a, pc)? {
                Value::VecF64(xs) => Value::F64(xs.iter().sum()),
                _ => return Err(format!("frame {pc}: bad operand")),
            },
            Op::ReduceCount => match get(&slots, f.a, pc)? {
                Value::VecBool(ms) => Value::I64(ms.iter().filter(|&&m| m).count() as i64),
                _ => return Err(format!("frame {pc}: bad operand")),
            },
            Op::AssertFinite => {
                let v = get(&slots, f.a, pc)?;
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
            Op::PrintF => match get(&slots, f.a, pc)? {
                Value::F64(x) => {
                    out.lines.push(format!("{x}"));
                    Value::F64(x)
                }
                _ => return Err(format!("frame {pc}: bad operand")),
            },
            Op::PrintI => match get(&slots, f.a, pc)? {
                Value::I64(x) => {
                    out.lines.push(format!("{x}"));
                    Value::I64(x)
                }
                _ => return Err(format!("frame {pc}: bad operand")),
            },
            Op::JumpIfFalse => match get(&slots, f.a, pc)? {
                Value::Bool(cond) => {
                    if !cond {
                        next = f.imm as usize;
                    }
                    Value::Bool(cond)
                }
                _ => return Err(format!("frame {pc}: bad operand")),
            },
            Op::LoopStart => {
                let count = match get(&slots, f.a, pc)? {
                    Value::I64(c) => c,
                    _ => return Err(format!("frame {pc}: bad loop count")),
                };
                if count < 0 || count > MAX_LOOP_ITERATIONS {
                    return Err(format!("frame {pc}: loop count {count} out of allowed range"));
                }
                if count == 0 {
                    next = f.imm as usize + 1;
                } else {
                    loops.push(LoopState { start: pc, remaining: count, index: 0 });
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
        };
        out.last = Some(value.clone());
        slots[pc] = Some(value);
        pc = next;
    }
    Ok(out)
}
