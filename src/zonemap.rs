//! ZoneMap block skipping for numeric buffers (1.0.21).
//!
//! A *zone map* is per-block metadata — minimum, maximum, element
//! count, and NaN count — over a `vec<f64>` buffer, used to skip
//! whole blocks that provably cannot satisfy a comparison predicate
//! during a filter/reduce scan. A block is skipped only when the
//! predicate cannot match any element in it; every other block is
//! scanned element by element, so results are identical to a full
//! scan (matching elements are accumulated in original order).
//!
//! Scope (deliberately narrow, see `docs/LIMITATIONS.md`): the
//! interpreter builds and caches zone maps for arena buffers and
//! owned buffers (1.0.18), keyed by arena index and ownership
//! generation, and applies them to the consecutive
//! `cmp_*_f` + `select_zero` + `reduce_sum` and `cmp_*_f` +
//! `reduce_count` patterns when the compared vector comes directly
//! from such a buffer. Mutation installs a new generation, which
//! invalidates the cached metadata; anything outside this scope
//! falls back to the ordinary full scan. No new opcodes and no
//! binary-format change. `PMD_ZONEMAP=off` disables skipping.
//!
//! NaN/Inf/-0.0 semantics: NaN elements never satisfy `>`, `<`, or
//! `==` (exactly as the unfused comparison), so they are excluded
//! from min/max and counted separately; a NaN threshold matches
//! nothing and may skip every block. Infinities participate in
//! min/max normally. `-0.0 == 0.0`, and the filter-reduce sum adds
//! matching elements in original order starting from `+0.0`, which
//! is bit-identical to summing the `select_zero` output (adding
//! `+0.0` for dropped lanes never changes a finite, infinite, or
//! NaN accumulator, and `-0.0` lanes only enter when they match).

use crate::{JsonValue, Op, Program};

/// Default number of elements per zone-map block.
pub const DEFAULT_BLOCK_SIZE: usize = 1024;

/// Comparison predicate a zone map can prune for: `x OP threshold`
/// where `x` is a buffer element.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Predicate {
    Gt,
    Lt,
    Eq,
    Ge,
    Le,
    Ne,
}

impl Predicate {
    pub fn name(&self) -> &'static str {
        match self {
            Predicate::Gt => "gt",
            Predicate::Lt => "lt",
            Predicate::Eq => "eq",
            Predicate::Ge => "ge",
            Predicate::Le => "le",
            Predicate::Ne => "ne",
        }
    }

    /// The predicate with operands swapped (`threshold OP x` becomes
    /// `x OP' threshold`); equality/inequality are symmetric.
    pub fn flipped(&self) -> Predicate {
        match self {
            Predicate::Gt => Predicate::Lt,
            Predicate::Lt => Predicate::Gt,
            Predicate::Ge => Predicate::Le,
            Predicate::Le => Predicate::Ge,
            Predicate::Eq => Predicate::Eq,
            Predicate::Ne => Predicate::Ne,
        }
    }

    pub fn matches(&self, x: f64, threshold: f64) -> bool {
        match self {
            Predicate::Gt => x > threshold,
            Predicate::Lt => x < threshold,
            Predicate::Eq => x == threshold,
            Predicate::Ge => x >= threshold,
            Predicate::Le => x <= threshold,
            Predicate::Ne => x != threshold,
        }
    }
}

/// Metadata for one block. `min`/`max` cover the non-NaN elements;
/// a block of only NaNs has `min = +inf`, `max = -inf` (empty range)
/// and `nan_count == count`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ZoneBlock {
    pub min: f64,
    pub max: f64,
    pub count: usize,
    pub nan_count: usize,
}

impl ZoneBlock {
    /// True when some element in this block *might* satisfy the
    /// predicate. False is a proof that none can, so the block may
    /// be skipped. Conservative in every doubtful case.
    pub fn may_match(&self, pred: Predicate, threshold: f64) -> bool {
        if self.count == 0 {
            return false;
        }
        if threshold.is_nan() {
            // Every comparison against NaN is false except !=,
            // which is true for every element (NaN included).
            return pred == Predicate::Ne;
        }
        let has_value = self.nan_count < self.count;
        match pred {
            Predicate::Gt => has_value && self.max > threshold,
            Predicate::Ge => has_value && self.max >= threshold,
            Predicate::Lt => has_value && self.min < threshold,
            Predicate::Le => has_value && self.min <= threshold,
            Predicate::Eq => has_value && self.min <= threshold && threshold <= self.max,
            // x != t matches unless every element equals t. NaN
            // elements always match !=; a value range wider than a
            // point also guarantees a match. Only a single-point
            // range equal to t with no NaNs can be skipped.
            Predicate::Ne => {
                self.nan_count > 0 || !has_value || self.min != self.max || self.min != threshold
            }
        }
    }
}

/// What a zonemap scan did, for evidence/benchmark reporting.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct ScanStats {
    pub blocks_total: usize,
    pub blocks_skipped: usize,
    pub elements_scanned: usize,
    pub elements_matched: usize,
}

/// Per-block min/max metadata over one buffer generation.
#[derive(Clone, PartialEq, Debug)]
pub struct ZoneMap {
    pub block_size: usize,
    pub len: usize,
    /// Ownership generation this metadata describes (0 for plain
    /// arenas, whose contents are fixed by the generator).
    pub generation: u64,
    pub blocks: Vec<ZoneBlock>,
}

impl ZoneMap {
    pub fn build(data: &[f64], block_size: usize, generation: u64) -> ZoneMap {
        let block_size = block_size.max(1);
        let blocks = data
            .chunks(block_size)
            .map(|chunk| {
                let mut min = f64::INFINITY;
                let mut max = f64::NEG_INFINITY;
                let mut nan_count = 0usize;
                for &x in chunk {
                    if x.is_nan() {
                        nan_count += 1;
                    } else {
                        if x < min {
                            min = x;
                        }
                        if x > max {
                            max = x;
                        }
                    }
                }
                ZoneBlock {
                    min,
                    max,
                    count: chunk.len(),
                    nan_count,
                }
            })
            .collect();
        ZoneMap {
            block_size,
            len: data.len(),
            generation,
            blocks,
        }
    }

    /// True when this metadata describes `generation` and a buffer
    /// of `len` elements; stale metadata must never be used.
    pub fn is_current(&self, generation: u64, len: usize) -> bool {
        self.generation == generation && self.len == len
    }

    /// Sum of elements satisfying the predicate, accumulated in
    /// original order — bit-identical to
    /// `reduce_sum(select_zero(cmp(data, threshold), data))` for
    /// the gt/lt/eq predicates the language emits, including the
    /// -0.0 empty/all-(-0.0) case (the unfused sum accumulates
    /// from -0.0 adding +0.0 for dropped lanes).
    pub fn filter_reduce_sum(
        &self,
        data: &[f64],
        pred: Predicate,
        threshold: f64,
    ) -> (f64, ScanStats) {
        debug_assert_eq!(data.len(), self.len);
        let mut stats = ScanStats {
            blocks_total: self.blocks.len(),
            ..ScanStats::default()
        };
        let mut sum = 0.0f64;
        for (i, block) in self.blocks.iter().enumerate() {
            if !block.may_match(pred, threshold) {
                stats.blocks_skipped += 1;
                continue;
            }
            let start = i * self.block_size;
            let chunk = &data[start..(start + block.count).min(data.len())];
            stats.elements_scanned += chunk.len();
            // Branchless select: add the element when it matches,
            // +0.0 otherwise, exactly like select_zero+reduce_sum.
            // This keeps unsorted data (where no block can be
            // skipped) from paying branch-misprediction costs.
            // Predicate matched once per block so the inner loop
            // is a plain branchless select the compiler can
            // vectorize like the unfused kernels.
            macro_rules! scan {
                ($cond:expr) => {
                    for &x in chunk {
                        let m = ($cond)(x) as u64;
                        sum += f64::from_bits(x.to_bits() & 0u64.wrapping_sub(m));
                    }
                };
            }
            match pred {
                Predicate::Gt => scan!(|x: f64| x > threshold),
                Predicate::Lt => scan!(|x: f64| x < threshold),
                Predicate::Eq => scan!(|x: f64| x == threshold),
                Predicate::Ge => scan!(|x: f64| x >= threshold),
                Predicate::Le => scan!(|x: f64| x <= threshold),
                Predicate::Ne => scan!(|x: f64| x != threshold),
            }
            stats.elements_matched += chunk
                .iter()
                .filter(|&&x| pred.matches(x, threshold))
                .count();
        }
        if data.is_empty()
            || (stats.elements_matched == data.len()
                && sum == 0.0
                && data.iter().all(|x| x.to_bits() == (-0.0f64).to_bits()))
        {
            sum = -0.0;
        }
        (sum, stats)
    }

    /// Count of elements satisfying the predicate — identical to
    /// `reduce_count(cmp(data, threshold))`.
    pub fn filter_count(&self, data: &[f64], pred: Predicate, threshold: f64) -> (i64, ScanStats) {
        debug_assert_eq!(data.len(), self.len);
        let mut stats = ScanStats {
            blocks_total: self.blocks.len(),
            ..ScanStats::default()
        };
        for (i, block) in self.blocks.iter().enumerate() {
            if !block.may_match(pred, threshold) {
                stats.blocks_skipped += 1;
                continue;
            }
            let start = i * self.block_size;
            let chunk = &data[start..(start + block.count).min(data.len())];
            stats.elements_scanned += chunk.len();
            stats.elements_matched += chunk
                .iter()
                .filter(|&&x| pred.matches(x, threshold))
                .count();
        }
        (stats.elements_matched as i64, stats)
    }
}

/// Static zone-map evidence for a program (`pmd zonemap`): every
/// arena/owned buffer with its block metadata (arena contents are
/// fixed by the generator, so this is exact for generation 0), and
/// every consecutive filter/reduce pattern site the interpreter
/// can prune. Analysis only; never executes the program.
pub struct ZoneMapReport {
    pub buffers: Vec<BufferEvidence>,
    pub sites: Vec<SiteEvidence>,
}

pub struct BufferEvidence {
    pub arena: usize,
    pub owned: bool,
    pub len: usize,
    pub block_size: usize,
    pub blocks: Vec<ZoneBlock>,
}

#[derive(Clone, Copy, Debug)]
pub struct SiteEvidence {
    pub frame: usize,
    pub kind: &'static str,
    pub predicate: Predicate,
    pub arena: usize,
}

pub fn zonemap_report(prog: &Program) -> Result<ZoneMapReport, String> {
    let buffers = prog
        .arenas
        .iter()
        .enumerate()
        .map(|(arena, desc)| {
            let data = desc.generate();
            let map = ZoneMap::build(&data, DEFAULT_BLOCK_SIZE, 0);
            BufferEvidence {
                arena,
                owned: desc.kind == crate::ownership::OWNED_ARENA_KIND,
                len: map.len,
                block_size: map.block_size,
                blocks: map.blocks,
            }
        })
        .collect();
    let mut sites = Vec::new();
    for pc in 0..prog.frames.len() {
        if let Some(site) = pattern_at(prog, pc) {
            sites.push(site);
        }
    }
    Ok(ZoneMapReport { buffers, sites })
}

/// If a prunable filter/reduce pattern starts at frame `pc`,
/// describe it. Shared shape with the interpreter peephole: a
/// vector-vs-scalar comparison whose vector operand is defined by
/// a `load_arena` frame, followed by `select_zero`+`reduce_sum`
/// or by `reduce_count`, with intermediates used only inside the
/// pattern.
pub fn pattern_at(prog: &Program, pc: usize) -> Option<SiteEvidence> {
    let f = *prog.frames.get(pc)?;
    let pred = match f.op {
        Op::CmpGtF => Predicate::Gt,
        Op::CmpLtF => Predicate::Lt,
        Op::CmpEqF => Predicate::Eq,
        _ => return None,
    };
    // Exactly one operand must be an arena/owned buffer load; the
    // other is the scalar threshold (checked again at run time).
    let arena_of = |frame: i32| -> Option<usize> {
        if frame < 0 {
            return None;
        }
        let def = prog.frames.get(frame as usize)?;
        if def.op == Op::LoadArena {
            Some(def.imm as usize)
        } else {
            None
        }
    };
    let (arena, pred) = match (arena_of(f.a), arena_of(f.b)) {
        (Some(arena), None) => (arena, pred),
        (None, Some(arena)) => (arena, pred.flipped()),
        _ => return None,
    };
    let next = *prog.frames.get(pc + 1)?;
    let kind = if next.op == Op::ReduceCount && next.a == pc as i32 {
        if !intermediates_dead(prog, pc, pc + 1) {
            return None;
        }
        "filter_count"
    } else if next.op == Op::SelectZero && next.a == pc as i32 {
        let vec_frame = if arena_of(f.a).is_some() { f.a } else { f.b };
        if next.b != vec_frame {
            return None;
        }
        let last = *prog.frames.get(pc + 2)?;
        if last.op != Op::ReduceSum || last.a != (pc + 1) as i32 {
            return None;
        }
        if !intermediates_dead(prog, pc, pc + 2) {
            return None;
        }
        "filter_reduce_sum"
    } else {
        return None;
    };
    Some(SiteEvidence {
        frame: pc,
        kind,
        predicate: pred,
        arena,
    })
}

/// True when frames `first..last` (the pattern intermediates) are
/// referenced by no frame outside `first..=last`. Only fields that
/// actually hold a frame index for that opcode count as a use:
/// `imm` is a constant-pool index / arena index / function index /
/// literal for most opcodes, and treating it as a frame reference
/// dropped real sites whenever a later constant's pool index
/// numerically equalled an intermediate frame (fixed in 1.0.24).
/// Jump/loop targets in `imm` do count — control flow must not
/// land inside the pattern.
fn intermediates_dead(prog: &Program, first: usize, last: usize) -> bool {
    for (q, fr) in prog.frames.iter().enumerate() {
        if (first..=last).contains(&q) {
            continue;
        }
        let (use_a, use_b, use_imm) = operand_frame_fields(fr.op, fr.flags);
        for (used, v) in [(use_a, fr.a), (use_b, fr.b), (use_imm, fr.imm)] {
            if used && v >= first as i32 && v < last as i32 {
                return false;
            }
        }
    }
    true
}

/// Which of (a, b, imm) hold frame indices for this opcode:
/// the shared operand table, plus control-flow targets in `imm`
/// (jump/loop), which must not land on a pattern intermediate.
/// `own_mutate` reads token + value operands.
fn operand_frame_fields(op: Op, flags: u8) -> (bool, bool, bool) {
    if op == Op::LoadArena && flags == crate::ownership::OWN_MUTATE {
        return (true, true, false);
    }
    match op {
        Op::JumpIfFalse | Op::LoopStart => (true, false, true),
        // imm is the matching loop_start frame.
        Op::LoopEnd => (false, false, true),
        _ => crate::operand_fields(op),
    }
}

impl ZoneMapReport {
    pub fn to_json(&self) -> JsonValue {
        let num = |x: f64| {
            if x.is_finite() {
                JsonValue::Num(x)
            } else if x.is_nan() {
                JsonValue::Str("NaN".into())
            } else if x > 0.0 {
                JsonValue::Str("Infinity".into())
            } else {
                JsonValue::Str("-Infinity".into())
            }
        };
        JsonValue::Obj(vec![
            (
                "buffers".into(),
                JsonValue::Arr(
                    self.buffers
                        .iter()
                        .map(|b| {
                            JsonValue::Obj(vec![
                                ("arena".into(), JsonValue::Num(b.arena as f64)),
                                ("owned".into(), JsonValue::Bool(b.owned)),
                                ("len".into(), JsonValue::Num(b.len as f64)),
                                ("blockSize".into(), JsonValue::Num(b.block_size as f64)),
                                (
                                    "blocks".into(),
                                    JsonValue::Arr(
                                        b.blocks
                                            .iter()
                                            .map(|blk| {
                                                JsonValue::Obj(vec![
                                                    ("min".into(), num(blk.min)),
                                                    ("max".into(), num(blk.max)),
                                                    (
                                                        "count".into(),
                                                        JsonValue::Num(blk.count as f64),
                                                    ),
                                                    (
                                                        "nanCount".into(),
                                                        JsonValue::Num(blk.nan_count as f64),
                                                    ),
                                                ])
                                            })
                                            .collect(),
                                    ),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "sites".into(),
                JsonValue::Arr(
                    self.sites
                        .iter()
                        .map(|s| {
                            JsonValue::Obj(vec![
                                ("frame".into(), JsonValue::Num(s.frame as f64)),
                                ("kind".into(), JsonValue::Str(s.kind.into())),
                                (
                                    "predicate".into(),
                                    JsonValue::Str(s.predicate.name().into()),
                                ),
                                ("arena".into(), JsonValue::Num(s.arena as f64)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }

    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for b in &self.buffers {
            out.push_str(&format!(
                "buffer a{} ({}): {} elements, {} block(s) of {}\n",
                b.arena,
                if b.owned { "owned" } else { "arena" },
                b.len,
                b.blocks.len(),
                b.block_size
            ));
            for (i, blk) in b.blocks.iter().enumerate() {
                out.push_str(&format!(
                    "  block {i}: min {} max {} count {} nan {}\n",
                    blk.min, blk.max, blk.count, blk.nan_count
                ));
            }
        }
        for s in &self.sites {
            out.push_str(&format!(
                "site frame {}: {} {} on buffer a{}\n",
                s.frame,
                s.kind,
                s.predicate.name(),
                s.arena
            ));
        }
        if self.buffers.is_empty() && self.sites.is_empty() {
            out.push_str("no arena/owned buffers or zonemap sites\n");
        }
        out
    }
}
