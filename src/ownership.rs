//! Versioned memory ownership for buffer/vector kernels (1.0.18).
//!
//! An *owned buffer* is a `vec<f64>` cell whose mutations are
//! mediated by a generation token. Reading a buffer yields an
//! immutable snapshot value plus the token for the generation that
//! snapshot came from; mutating requires presenting the current
//! token and produces the next generation's token. A token from an
//! older generation is *stale* and is rejected — statically by the
//! verifier where it can prove staleness, and again at run time by
//! a generation check that is never elided. Snapshots themselves
//! stay valid forever: they are plain immutable `vec<f64>` values,
//! which is exactly the distinction between a snapshot and a
//! reference into mutable storage.
//!
//! Scope (deliberately narrow, see `docs/LIMITATIONS.md`): owned
//! buffers are declared with `own NAME vec_f64 COUNT gen KIND
//! [PARAM]` and used from main code with `own_snapshot NAME` /
//! `own_mutate %token %vec`. No new opcodes and no binary-format
//! change: an owned buffer is an arena descriptor with `kind = 1`
//! (older verifiers reject that kind, fail-closed), and the two
//! operations ride the existing `load_arena` frame with a flags
//! byte (1 = snapshot, 2 = mutate). The host-side [`OwnedVec`]
//! exposes the same discipline to Rust embedders with a
//! thread-safe generation check, so concurrent mutation attempts
//! with one token have exactly one winner.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::{JsonValue, Lane, Op, Program};

/// Frame flag: `load_arena` reads an owned buffer snapshot.
pub const OWN_SNAPSHOT: u8 = 1;
/// Frame flag: `load_arena` mutates an owned buffer, consuming
/// the token in src_a and installing the vector in src_b.
pub const OWN_MUTATE: u8 = 2;
/// Arena descriptor kind marking an owned buffer.
pub const OWNED_ARENA_KIND: u8 = 1;

/// A generation token for one owned buffer. Tokens are values:
/// copying one does not copy the right to mutate twice, because
/// the first successful mutation advances the generation and every
/// other copy of the old token becomes stale.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OwnershipToken {
    pub buffer_id: u64,
    pub generation: u64,
}

static NEXT_BUFFER_ID: AtomicU64 = AtomicU64::new(1);

struct OwnedInner {
    data: Vec<f64>,
    generation: u64,
}

/// A thread-safe owned `vec<f64>` buffer for host embedders.
///
/// `snapshot` returns an immutable copy plus the current token;
/// `mutate` / `try_mutate` require the current token and advance
/// the generation atomically under the lock, so two threads racing
/// with copies of one token produce exactly one success and one
/// stale-token error.
#[derive(Clone)]
pub struct OwnedVec {
    id: u64,
    inner: Arc<Mutex<OwnedInner>>,
}

impl OwnedVec {
    pub fn new(data: Vec<f64>) -> OwnedVec {
        OwnedVec {
            id: NEXT_BUFFER_ID.fetch_add(1, Ordering::Relaxed),
            inner: Arc::new(Mutex::new(OwnedInner {
                data,
                generation: 0,
            })),
        }
    }

    pub fn buffer_id(&self) -> u64 {
        self.id
    }

    pub fn generation(&self) -> u64 {
        self.inner.lock().unwrap().generation
    }

    /// Immutable snapshot of the current data plus its token. The
    /// snapshot stays valid after later mutations.
    pub fn snapshot(&self) -> (Vec<f64>, OwnershipToken) {
        let inner = self.inner.lock().unwrap();
        (
            inner.data.clone(),
            OwnershipToken {
                buffer_id: self.id,
                generation: inner.generation,
            },
        )
    }

    /// Replace the buffer contents, consuming `token`. Returns
    /// the new snapshot and the next generation's token, or a
    /// stale-token error naming both generations.
    pub fn mutate(
        &self,
        token: OwnershipToken,
        data: Vec<f64>,
    ) -> Result<(Vec<f64>, OwnershipToken), String> {
        self.try_mutate(token, |_| data)
    }

    /// Mutate in place through a closure, consuming `token`. The
    /// generation check and the write happen under one lock hold,
    /// so concurrent attempts cannot both succeed.
    pub fn try_mutate(
        &self,
        token: OwnershipToken,
        f: impl FnOnce(&mut Vec<f64>) -> Vec<f64>,
    ) -> Result<(Vec<f64>, OwnershipToken), String> {
        if token.buffer_id != self.id {
            return Err(format!(
                "ownership: token belongs to buffer {}, not buffer {} (alias conflict)",
                token.buffer_id, self.id
            ));
        }
        let mut inner = self.inner.lock().unwrap();
        if token.generation != inner.generation {
            return Err(format!(
                "ownership: stale token for buffer {}: token generation {} but current generation is {}",
                self.id, token.generation, inner.generation
            ));
        }
        let mut data = std::mem::take(&mut inner.data);
        data = f(&mut data);
        inner.data = data;
        inner.generation += 1;
        Ok((
            inner.data.clone(),
            OwnershipToken {
                buffer_id: self.id,
                generation: inner.generation,
            },
        ))
    }
}

/// One ownership operation site in a program.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnershipSite {
    pub frame: usize,
    /// `own_snapshot` or `own_mutate`.
    pub op: &'static str,
    /// Arena index of the owned buffer.
    pub buffer: usize,
    /// Token frame consumed by a mutation (snapshot: none).
    pub token_frame: Option<usize>,
}

/// Static ownership evidence for a verified program: the owned
/// buffers and every snapshot/mutation site, in program order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnershipReport {
    /// Arena indices declared as owned buffers.
    pub buffers: Vec<usize>,
    pub sites: Vec<OwnershipSite>,
}

impl OwnershipReport {
    pub fn snapshots(&self) -> usize {
        self.sites.iter().filter(|s| s.op == "own_snapshot").count()
    }
    pub fn mutations(&self) -> usize {
        self.sites.iter().filter(|s| s.op == "own_mutate").count()
    }

    pub fn to_json(&self) -> JsonValue {
        let num = |n: usize| JsonValue::Num(n as f64);
        JsonValue::Obj(vec![
            (
                "buffers".to_string(),
                JsonValue::Arr(self.buffers.iter().map(|&b| num(b)).collect()),
            ),
            ("snapshots".to_string(), num(self.snapshots())),
            ("mutations".to_string(), num(self.mutations())),
            (
                "sites".to_string(),
                JsonValue::Arr(
                    self.sites
                        .iter()
                        .map(|s| {
                            JsonValue::Obj(vec![
                                ("frame".to_string(), num(s.frame)),
                                ("op".to_string(), JsonValue::Str(s.op.to_string())),
                                ("buffer".to_string(), num(s.buffer)),
                                (
                                    "tokenFrame".to_string(),
                                    s.token_frame.map(num).unwrap_or(JsonValue::Null),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
            (
                "scope".to_string(),
                JsonValue::Str(
                    "owned vec<f64> buffers in main code; verifier tracks the live token per buffer and rejects stale/alias/double mutation statically where provable; the runtime generation check always remains enabled"
                        .to_string(),
                ),
            ),
        ])
    }
}

/// Verify a program and return its ownership evidence. This is
/// the same forward pass as `verify`; ownership violations are
/// verification errors, not warnings.
pub fn ownership_report(prog: &Program) -> Result<OwnershipReport, String> {
    crate::verify(prog)?;
    Ok(collect_report(prog))
}

pub(crate) fn collect_report(prog: &Program) -> OwnershipReport {
    let mut report = OwnershipReport {
        buffers: prog
            .arenas
            .iter()
            .enumerate()
            .filter(|(_, a)| a.kind == OWNED_ARENA_KIND)
            .map(|(i, _)| i)
            .collect(),
        sites: Vec::new(),
    };
    for (pc, f) in prog.frames.iter().enumerate() {
        if f.op == Op::LoadArena && f.flags == OWN_SNAPSHOT {
            report.sites.push(OwnershipSite {
                frame: pc,
                op: "own_snapshot",
                buffer: f.imm as usize,
                token_frame: None,
            });
        } else if f.op == Op::LoadArena && f.flags == OWN_MUTATE {
            report.sites.push(OwnershipSite {
                frame: pc,
                op: "own_mutate",
                buffer: f.imm as usize,
                token_frame: Some(f.a as usize),
            });
        }
    }
    report
}

/// Static ownership analysis, run by the verifier.
///
/// Rules (conservative; anything unprovable is rejected with a
/// diagnostic rather than left to chance):
/// - ownership operations only in main code, never in functions;
/// - only the most recently issued token for a buffer may mutate
///   it (an older snapshot token is an alias conflict, a consumed
///   token is a double mutation);
/// - a snapshot may only be taken before the buffer's first
///   mutation — after mutation, the mutation result is the new
///   snapshot/token pair (this keeps native code, which
///   regenerates the initial arena, bit-identical);
/// - mutation inside a counted loop is rejected: there is no
///   loop-carried token, so the second iteration would present a
///   stale token;
/// - mutation inside a conditional jump region makes the live
///   token unknowable after the merge, so later mutation of that
///   buffer is rejected.
///
/// The runtime generation check stays enabled regardless: this
/// analysis proves the common cases, it does not replace it.
pub(crate) fn analyze(prog: &Program, lanes: &[Lane]) -> Result<(), String> {
    // Loop body ranges and conditional jump regions in main code.
    let mut loop_ranges: Vec<(usize, usize)> = Vec::new();
    let mut jump_regions: Vec<(usize, usize)> = Vec::new();
    for (pc, f) in prog.frames.iter().enumerate().skip(prog.main_entry) {
        match f.op {
            Op::LoopStart if f.imm >= 0 => loop_ranges.push((pc, f.imm as usize)),
            Op::JumpIfFalse if f.imm > pc as i32 => {
                jump_regions.push((pc + 1, f.imm as usize));
            }
            _ => {}
        }
    }
    let in_loop = |pc: usize| loop_ranges.iter().any(|&(s, e)| s < pc && pc < e);
    let in_jump = |pc: usize| jump_regions.iter().any(|&(s, e)| s <= pc && pc < e);

    #[derive(Default)]
    struct BufState {
        /// Frame that issued the currently live token.
        current: Option<usize>,
        mutated: bool,
        /// A conditional mutation made the live token unknowable.
        unknown: bool,
    }
    let mut state: HashMap<usize, BufState> = HashMap::new();
    // Buffers conditionally mutated, keyed by merge frame: the
    // state becomes unknown once execution reaches the merge.
    let mut pending_unknown: Vec<(usize, usize)> = Vec::new();

    for (pc, f) in prog.frames.iter().enumerate() {
        for &(merge, buffer) in &pending_unknown {
            if merge == pc {
                state.entry(buffer).or_default().unknown = true;
                state.entry(buffer).or_default().current = None;
            }
        }
        if f.op != Op::LoadArena || f.flags == 0 {
            continue;
        }
        if pc < prog.main_entry {
            return Err(format!(
                "frame {pc}: ownership operations are only allowed in main code, not in functions"
            ));
        }
        let buffer = f.imm as usize;
        let st = state.entry(buffer).or_default();
        match f.flags {
            OWN_SNAPSHOT => {
                if f.a != -1 || f.b != -1 {
                    return Err(format!("frame {pc}: own_snapshot takes no operands"));
                }
                if st.mutated {
                    return Err(format!(
                        "frame {pc}: own_snapshot of buffer a{buffer} after mutation; use the own_mutate result as the new snapshot/token"
                    ));
                }
                st.current = Some(pc);
            }
            OWN_MUTATE => {
                if in_loop(pc) {
                    return Err(format!(
                        "frame {pc}: own_mutate inside a loop would present a stale token on the second iteration (no loop-carried token); mutate outside the loop"
                    ));
                }
                if lanes.get(f.a as usize) != Some(&Lane::VecF64)
                    || lanes.get(f.b as usize) != Some(&Lane::VecF64)
                {
                    return Err(format!(
                        "frame {pc}: own_mutate needs a vec<f64> token snapshot and a vec<f64> value"
                    ));
                }
                if st.unknown {
                    return Err(format!(
                        "frame {pc}: own_mutate of buffer a{buffer} after a conditional mutation; the live token is unknowable at the merge"
                    ));
                }
                match st.current {
                    Some(cur) if cur == f.a as usize => {}
                    Some(cur) => {
                        return Err(format!(
                            "frame {pc}: stale ownership token for buffer a{buffer}: token frame {} is not the live token (live token is frame {cur}); an older snapshot token cannot mutate after a newer snapshot or mutation",
                            f.a
                        ));
                    }
                    None => {
                        return Err(format!(
                            "frame {pc}: own_mutate of buffer a{buffer} without a live token; take own_snapshot first"
                        ));
                    }
                }
                st.current = Some(pc);
                st.mutated = true;
                if in_jump(pc) {
                    if let Some(&(_, merge)) =
                        jump_regions.iter().find(|&&(s, e)| s <= pc && pc < e)
                    {
                        pending_unknown.push((merge, buffer));
                    }
                }
            }
            other => {
                return Err(format!("frame {pc}: unknown load_arena flags {other}"));
            }
        }
    }
    Ok(())
}
