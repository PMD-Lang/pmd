//! Formal soundness verification for a core opcode fragment (1.0.23).
//!
//! This module gives Pmd a small, precisely scoped formal result. It
//! does **not** prove the whole language: 116 opcodes, native AOT
//! code generation, the host runtime, and whole-program memory
//! safety are all outside the claim. What is proved is stated as a
//! theorem about an explicit reference semantics for a 21-opcode
//! core fragment, and every program that wants the guarantee carries
//! a machine-checkable proof object that an independent checker in
//! this module re-validates from the program itself.
//!
//! ## The core fragment
//!
//! A program is in the fragment when all of the following hold:
//!
//! - every frame uses one of the 21 core opcodes ([`CORE_OPS`]):
//!   `const_i64`, `const_bool`, `param`, `arg`, `arg_push`, `call`,
//!   `return`, `add_i`, `sub_i`, `mul_i`, `div_i`, `cmp_gt_i`,
//!   `cmp_lt_i`, `cmp_eq_i`, `select`, `not_bool`, `and_bool`,
//!   `or_bool`, `jump_if_false`, `print_i`, `print_bool`;
//! - values are only `i64` and `bool` (plus transient argument
//!   lists); function parameters and returns are `i64`/`bool`, and
//!   functions have no captures;
//! - there are no arenas, globals, or constants of other lanes, and
//!   the only capability that may be declared is `stdio` (required
//!   by the print opcodes);
//! - segments are laid out as the verifier requires (function bodies
//!   contiguous from frame 0, then main), call limits are in range,
//!   operands are earlier frames of the same segment (SSA order),
//!   and operand lanes match each opcode's rule;
//! - **definedness (dominance):** no operand use can be reached by a
//!   forward jump that skips the operand's definition. The general
//!   verifier accepts such a program and the interpreter then
//!   raises the defined error "value %N has not been computed"; the
//!   fragment excludes the shape so the theorem can promise it
//!   never happens;
//! - jumps land strictly inside their segment, and the last frame
//!   of every function is a `return`, so a call cannot fall off the
//!   end of a function body.
//!
//! ## Reference semantics and theorem
//!
//! [`eval_core`] is a reference evaluator for the fragment, written
//! independently of the interpreter's execution loop. Its outcomes
//! are: normal completion (printed lines plus the last main value),
//! or one of four *defined errors* — integer overflow, integer
//! division by zero, call-depth limit, call-budget limit — matching
//! the interpreter's checked arithmetic and call limits. Any other
//! outcome (reading an uncomputed slot, a lane mismatch at run
//! time, a jump or call leaving its segment, falling off a
//! function) is *stuck* and is reported as an error by the
//! evaluator; it is never a silent wrong result.
//!
//! **Theorem (core soundness, `core-soundness/1`).** If
//! [`check_proof`] accepts a proof object for a program `P`, then
//! evaluating `P` in the reference semantics is never stuck: it
//! completes normally or ends in one of the four defined errors,
//! and it does so within `(call_budget + 1) * frames` frame steps.
//! The proof is by progress and preservation over the typing
//! derivation the proof object carries, plus a dominance lemma for
//! definedness and a step bound from forward-only jumps (each
//! segment activation executes each of its frames at most once, and
//! there is one main activation plus at most `call_budget` call
//! activations). `docs/FORMAL.md` states the semantics rules, the
//! typing rules, and the argument in full.
//!
//! ## Machine checking
//!
//! Three layers are checked by code in this repository, not by
//! assertion in prose:
//!
//! 1. [`prove`] builds a typing derivation (one step per frame:
//!    opcode, inferred lane, rule name) sealed with the `.pd`
//!    SHA-256 of the exact program encoding and a digest over
//!    the proof.
//! 2. [`check_proof`] is a separate, small checker. It does not call
//!    the prover or the general verifier; it re-derives every
//!    premise (segment layout, SSA order, dominance, lanes, call
//!    signatures, capability, limits) from the program and requires
//!    each proof step to match. Editing a lane, a rule, an opcode,
//!    the program binding, the version, or the digest — or
//!    presenting a proof for a different program — is rejected.
//! 3. [`check_progress_lemmas`] enumerates the progress cases for
//!    the scalar opcodes over boundary values (`i64::MIN`, -2, -1,
//!    0, 1, 2, `i64::MAX`, both booleans, both jump directions,
//!    call/return, and the depth/budget limits) as tiny programs
//!    that must prove, check, and evaluate to a value of the claimed
//!    lane or a defined error — never stuck. This is a boundary
//!    enumeration, not an enumeration of all `i64` pairs; totality
//!    for arbitrary values rests on Rust's checked arithmetic,
//!    which is part of the trusted computing base below.
//!
//! ## Trusted computing base (TCB)
//!
//! The guarantee trusts: this module's checker and reference
//! semantics as the definition of the fragment; the shared program
//! representation (`Program`, `Frame`, `Op`, `Lane`) and the
//! assembler/decoder that produced it; the semantic fingerprint and
//! SHA-256 seal that bind a proof to one exact program; and Rust's
//! checked `i64` arithmetic. It does **not** trust the general
//! verifier, the interpreter, or the AOT compiler — the checker
//! re-derives its premises, and agreement between the reference
//! semantics and the interpreter on the fragment is tested, not
//! assumed. Native AOT output, the other 95 opcodes, host effects,
//! and memory safety of the host runtime are outside the theorem.

use crate::agent::sha256_hex;
use crate::{cap, JsonValue, Lane, Op, Program, VERSION};

/// Proof document format identifier.
pub const FORMAL_FORMAT: &str = "pmd-formal-proof/1";
/// Identifier of the soundness theorem a proof object claims.
pub const THEOREM_ID: &str = "core-soundness/1";

/// The 21 opcodes of the formal core fragment.
pub const CORE_OPS: &[Op] = &[
    Op::ConstI64,
    Op::ConstBool,
    Op::Param,
    Op::Arg,
    Op::ArgPush,
    Op::Call,
    Op::Return,
    Op::AddI,
    Op::SubI,
    Op::MulI,
    Op::DivI,
    Op::CmpGtI,
    Op::CmpLtI,
    Op::CmpEqI,
    Op::Select,
    Op::NotBool,
    Op::AndBool,
    Op::OrBool,
    Op::JumpIfFalse,
    Op::PrintI,
    Op::PrintBool,
];

/// Names of the core opcodes, in [`CORE_OPS`] order.
pub fn core_opcode_names() -> Vec<&'static str> {
    CORE_OPS.iter().map(|op| op.name()).collect()
}

fn is_core(op: Op) -> bool {
    CORE_OPS.contains(&op)
}

/// A value of the reference semantics: only the fragment's lanes.
#[derive(Clone, Debug, PartialEq)]
pub enum FormalValue {
    I64(i64),
    Bool(bool),
    Args(Vec<FormalValue>),
}

impl FormalValue {
    pub fn lane(&self) -> Lane {
        match self {
            FormalValue::I64(_) => Lane::I64,
            FormalValue::Bool(_) => Lane::Bool,
            FormalValue::Args(_) => Lane::Args,
        }
    }

    fn to_json(&self) -> JsonValue {
        match self {
            FormalValue::I64(n) => JsonValue::Num(*n as f64),
            FormalValue::Bool(b) => JsonValue::Bool(*b),
            FormalValue::Args(items) => {
                JsonValue::Arr(items.iter().map(FormalValue::to_json).collect())
            }
        }
    }
}

/// A defined error outcome of the reference semantics. These are
/// part of the language semantics (the interpreter raises the same
/// errors), not stuck states.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinedError {
    Overflow { frame: usize },
    DivByZero { frame: usize },
    CallDepth { frame: usize },
    CallBudget { frame: usize },
}

impl DefinedError {
    pub fn kind(&self) -> &'static str {
        match self {
            DefinedError::Overflow { .. } => "integer_overflow",
            DefinedError::DivByZero { .. } => "integer_division_by_zero",
            DefinedError::CallDepth { .. } => "call_depth_limit",
            DefinedError::CallBudget { .. } => "call_budget_limit",
        }
    }

    pub fn frame(&self) -> usize {
        match self {
            DefinedError::Overflow { frame }
            | DefinedError::DivByZero { frame }
            | DefinedError::CallDepth { frame }
            | DefinedError::CallBudget { frame } => *frame,
        }
    }
}

impl std::fmt::Display for DefinedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DefinedError::Overflow { frame } => write!(f, "frame {frame}: integer overflow"),
            DefinedError::DivByZero { frame } => {
                write!(f, "frame {frame}: integer division by zero")
            }
            DefinedError::CallDepth { frame } => {
                write!(f, "frame {frame}: call depth limit exceeded")
            }
            DefinedError::CallBudget { frame } => {
                write!(f, "frame {frame}: call budget exceeded")
            }
        }
    }
}

/// Outcome of evaluating a fragment program in the reference
/// semantics: printed lines, the last main value (when main
/// executed at least one frame and completed), the defined error
/// (when evaluation ended in one), and the exact step count.
#[derive(Clone, Debug, PartialEq)]
pub struct FormalOutcome {
    pub lines: Vec<String>,
    pub last: Option<FormalValue>,
    pub error: Option<DefinedError>,
    pub steps: u64,
}

impl FormalOutcome {
    pub fn to_json(&self) -> JsonValue {
        obj(vec![
            (
                "lines",
                JsonValue::Arr(self.lines.iter().cloned().map(text).collect()),
            ),
            (
                "last",
                match &self.last {
                    Some(v) => v.to_json(),
                    None => JsonValue::Null,
                },
            ),
            (
                "error",
                match &self.error {
                    Some(e) => obj(vec![
                        ("kind", text(e.kind())),
                        ("frame", num(e.frame() as u64)),
                        ("message", text(e.to_string())),
                    ]),
                    None => JsonValue::Null,
                },
            ),
            ("steps", num(self.steps)),
        ])
    }
}

/// One step of a typing derivation: the frame, its opcode, the
/// inferred lane (`i64`, `bool`, or `args[...]` for argument
/// lists), and the typing rule that justifies it.
#[derive(Clone, Debug, PartialEq)]
pub struct ProofStep {
    pub frame: usize,
    pub op: String,
    pub lane: String,
    pub rule: String,
}

/// A machine-checkable proof object for one exact program: the
/// typing derivation plus the binding to the program (the `.pd`
/// SHA-256 of its exact encoding) and a digest seal. The seal is
/// tamper-evidence only; [`check_proof`] re-derives every premise
/// and never trusts the seal or the issuer.
#[derive(Clone, Debug, PartialEq)]
pub struct FormalProof {
    pub pmd_version: String,
    pub pd_sha256: String,
    pub frames: usize,
    pub steps: Vec<ProofStep>,
    pub digest: String,
}

impl FormalProof {
    fn body_json(&self) -> JsonValue {
        obj(vec![
            ("format", text(FORMAL_FORMAT)),
            ("theorem", text(THEOREM_ID)),
            ("pmdVersion", text(self.pmd_version.clone())),
            ("pdSha256", text(self.pd_sha256.clone())),
            ("frames", num(self.frames as u64)),
            (
                "steps",
                JsonValue::Arr(
                    self.steps
                        .iter()
                        .map(|s| {
                            obj(vec![
                                ("frame", num(s.frame as u64)),
                                ("op", text(s.op.clone())),
                                ("lane", text(s.lane.clone())),
                                ("rule", text(s.rule.clone())),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }

    fn compute_digest(&self) -> String {
        // Compact line form, not canonical JSON: the digest is
        // recomputed on every check, and building a JSON tree for
        // a 100k-step derivation would dominate the checker cost
        // (measured in benchmarks/RESULTS.md).
        let mut input = String::with_capacity(128 + self.steps.len() * 40);
        input.push_str(FORMAL_FORMAT);
        input.push('\n');
        input.push_str(THEOREM_ID);
        input.push('\n');
        input.push_str(&self.pmd_version);
        input.push('\n');
        input.push_str(&self.pd_sha256);
        input.push('\n');
        input.push_str(&self.frames.to_string());
        for step in &self.steps {
            input.push('\n');
            input.push_str(&step.frame.to_string());
            input.push(' ');
            input.push_str(&step.op);
            input.push(' ');
            input.push_str(&step.lane);
            input.push(' ');
            input.push_str(&step.rule);
        }
        sha256_hex(input.as_bytes())
    }

    pub fn to_json(&self) -> JsonValue {
        let mut body = self.body_json();
        if let JsonValue::Obj(pairs) = &mut body {
            pairs.push(("digest".to_string(), text(self.digest.clone())));
        }
        body
    }

    /// Parse a proof document strictly: unknown fields, wrong
    /// format/theorem, or malformed steps are errors, never
    /// silently ignored.
    pub fn from_json(doc: &JsonValue) -> Result<FormalProof, String> {
        let pairs = match doc {
            JsonValue::Obj(pairs) => pairs,
            _ => return Err("formal proof is not a JSON object".into()),
        };
        const FIELDS: &[&str] = &[
            "format",
            "theorem",
            "pmdVersion",
            "pdSha256",
            "frames",
            "steps",
            "digest",
        ];
        for (key, _) in pairs {
            if !FIELDS.contains(&key.as_str()) {
                return Err(format!("formal proof: unknown field {key:?}"));
            }
        }
        if doc.get("format").and_then(|v| v.as_str()) != Some(FORMAL_FORMAT) {
            return Err(format!(
                "formal proof: format is {:?}, expected {FORMAL_FORMAT:?}",
                doc.get("format").and_then(|v| v.as_str())
            ));
        }
        if doc.get("theorem").and_then(|v| v.as_str()) != Some(THEOREM_ID) {
            return Err(format!(
                "formal proof: theorem is {:?}, expected {THEOREM_ID:?}",
                doc.get("theorem").and_then(|v| v.as_str())
            ));
        }
        let get_str = |key: &str| -> Result<String, String> {
            doc.get(key)
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .ok_or_else(|| format!("formal proof: missing string field {key:?}"))
        };
        let frames = match doc.get("frames") {
            Some(JsonValue::Num(n)) if *n >= 0.0 && n.fract() == 0.0 => *n as usize,
            _ => return Err("formal proof: missing numeric field \"frames\"".into()),
        };
        let step_items = match doc.get("steps") {
            Some(JsonValue::Arr(items)) => items,
            _ => return Err("formal proof: missing array field \"steps\"".into()),
        };
        let mut steps = Vec::with_capacity(step_items.len());
        for (i, item) in step_items.iter().enumerate() {
            if let JsonValue::Obj(step_pairs) = item {
                for (key, _) in step_pairs {
                    if !["frame", "op", "lane", "rule"].contains(&key.as_str()) {
                        return Err(format!("formal proof step {i}: unknown field {key:?}"));
                    }
                }
            } else {
                return Err(format!("formal proof step {i}: not an object"));
            }
            let frame = match item.get("frame") {
                Some(JsonValue::Num(n)) if *n >= 0.0 && n.fract() == 0.0 => *n as usize,
                _ => return Err(format!("formal proof step {i}: missing numeric frame")),
            };
            let field = |key: &str| -> Result<String, String> {
                item.get(key)
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .ok_or_else(|| format!("formal proof step {i}: missing string field {key:?}"))
            };
            steps.push(ProofStep {
                frame,
                op: field("op")?,
                lane: field("lane")?,
                rule: field("rule")?,
            });
        }
        Ok(FormalProof {
            pmd_version: get_str("pmdVersion")?,
            pd_sha256: get_str("pdSha256")?,
            frames,
            steps,
            digest: get_str("digest")?,
        })
    }
}

/// Summary of an accepted proof, for CLI/MCP/certificate reporting.
#[derive(Clone, Debug, PartialEq)]
pub struct FormalReport {
    pub frames: usize,
    pub functions: usize,
    pub main_frames: usize,
    pub core_opcodes_used: Vec<&'static str>,
    pub step_bound: u64,
    pub proof_digest: String,
    pub progress_cases_checked: usize,
}

const DEFINED_ERRORS: &[&str] = &[
    "integer_overflow",
    "integer_division_by_zero",
    "call_depth_limit",
    "call_budget_limit",
];

const NOT_COVERED: &[&str] = &[
    "the other 95 opcodes (f64/vector/string/bytes/array/JSON/closure/global/result/FFI/SQLite and host effects)",
    "native AOT code generation (x86_64/AArch64/Windows/macOS)",
    "whole-program memory safety of the host runtime",
    "program correctness or business-logic validity",
    "wall-clock or resource bounds beyond the stated frame-step bound",
];

const TCB: &[&str] = &[
    "the core proof checker and reference semantics in src/formal.rs",
    "the shared program representation (Program/Frame/Op/Lane) and the assembler/decoder that produced it",
    "the SHA-256 seal binding a proof to one exact program encoding",
    "Rust checked i64 arithmetic",
];

impl FormalReport {
    pub fn to_json(&self) -> JsonValue {
        obj(vec![
            ("eligible", JsonValue::Bool(true)),
            ("status", text("proven_core")),
            ("format", text(FORMAL_FORMAT)),
            ("theorem", text(THEOREM_ID)),
            ("frames", num(self.frames as u64)),
            ("functions", num(self.functions as u64)),
            ("mainFrames", num(self.main_frames as u64)),
            ("coreOpcodeCount", num(CORE_OPS.len() as u64)),
            (
                "coreOpcodesUsed",
                JsonValue::Arr(self.core_opcodes_used.iter().map(|s| text(*s)).collect()),
            ),
            ("stepBound", num(self.step_bound)),
            ("proofDigest", text(self.proof_digest.clone())),
            (
                "progressCasesChecked",
                num(self.progress_cases_checked as u64),
            ),
            (
                "definedErrors",
                JsonValue::Arr(DEFINED_ERRORS.iter().map(|s| text(*s)).collect()),
            ),
            (
                "guarantee",
                text(
                    "reference-semantics evaluation is never stuck: it completes \
                     normally or ends in a defined error, within stepBound frame steps",
                ),
            ),
            (
                "notCovered",
                JsonValue::Arr(NOT_COVERED.iter().map(|s| text(*s)).collect()),
            ),
            (
                "trustedComputingBase",
                JsonValue::Arr(TCB.iter().map(|s| text(*s)).collect()),
            ),
        ])
    }

    pub fn to_text(&self) -> String {
        format!(
            "formal: PROVEN (core fragment, theorem {THEOREM_ID})\n  \
             frames: {} ({} function(s), {} main)  core opcodes used: {}\n  \
             guarantee: reference-semantics evaluation is never stuck; it \
             completes or ends in a defined error (overflow, division by \
             zero, call depth, call budget) within {} frame steps\n  \
             proof digest: {}\n  progress cases machine-checked: {}\n  \
             not covered: the other 95 opcodes, native AOT codegen, \
             whole-program memory safety (see docs/FORMAL.md)\n",
            self.frames,
            self.functions,
            self.main_frames,
            self.core_opcodes_used.join(", "),
            self.step_bound,
            self.proof_digest,
            self.progress_cases_checked,
        )
    }
}

/// Result of assessing a program against the core fragment: either
/// a checked proof and report, or the precise reason the program is
/// outside the fragment (which is not a verifier failure — most
/// programs use opcodes outside the fragment).
#[derive(Clone, Debug)]
pub struct FormalAssessment {
    pub eligible: bool,
    pub reason: Option<String>,
    pub report: Option<FormalReport>,
    pub proof: Option<FormalProof>,
}

impl FormalAssessment {
    pub fn to_json(&self) -> JsonValue {
        match (&self.report, &self.reason) {
            (Some(report), _) => report.to_json(),
            (None, reason) => obj(vec![
                ("eligible", JsonValue::Bool(false)),
                ("status", text("not_in_core_fragment")),
                ("format", text(FORMAL_FORMAT)),
                ("theorem", text(THEOREM_ID)),
                ("coreOpcodeCount", num(CORE_OPS.len() as u64)),
                (
                    "coreOpcodes",
                    JsonValue::Arr(core_opcode_names().iter().map(|s| text(*s)).collect()),
                ),
                (
                    "reason",
                    text(
                        reason
                            .clone()
                            .unwrap_or_else(|| "outside the core fragment".into()),
                    ),
                ),
                (
                    "notCovered",
                    JsonValue::Arr(NOT_COVERED.iter().map(|s| text(*s)).collect()),
                ),
            ]),
        }
    }

    pub fn to_text(&self) -> String {
        match (&self.report, &self.reason) {
            (Some(report), _) => report.to_text(),
            (None, reason) => format!(
                "formal: NOT IN CORE FRAGMENT\n  reason: {}\n  \
                 the fragment is the {}-opcode i64/bool core ({}); \
                 this is a scope statement, not a verifier failure\n",
                reason.as_deref().unwrap_or("outside the core fragment"),
                CORE_OPS.len(),
                core_opcode_names().join(", "),
            ),
        }
    }

    /// The `formalEvidence` object embedded in proof certificates:
    /// exactly what the checker recomputes for this program, whether
    /// or not it is in the fragment.
    pub fn evidence_json(&self) -> JsonValue {
        match &self.report {
            Some(report) => obj(vec![
                ("status", text("proven_core")),
                ("theorem", text(THEOREM_ID)),
                ("coreOpcodeCount", num(CORE_OPS.len() as u64)),
                ("framesChecked", num(report.frames as u64)),
                ("stepBound", num(report.step_bound)),
                ("proofDigest", text(report.proof_digest.clone())),
                (
                    "progressCasesChecked",
                    num(report.progress_cases_checked as u64),
                ),
                ("reason", JsonValue::Null),
                (
                    "method",
                    text(
                        "typing derivation for the 21-opcode i64/bool core fragment, \
                         re-derived by the independent checker in src/formal.rs; \
                         reference-semantics evaluation is then never stuck \
                         (defined errors only) within stepBound frame steps",
                    ),
                ),
            ]),
            None => obj(vec![
                ("status", text("not_in_core_fragment")),
                ("theorem", text(THEOREM_ID)),
                ("coreOpcodeCount", num(CORE_OPS.len() as u64)),
                ("framesChecked", num(0)),
                ("stepBound", JsonValue::Null),
                ("proofDigest", JsonValue::Null),
                ("progressCasesChecked", num(0)),
                (
                    "reason",
                    text(
                        self.reason
                            .clone()
                            .unwrap_or_else(|| "outside the core fragment".into()),
                    ),
                ),
                (
                    "method",
                    text(
                        "typing derivation for the 21-opcode i64/bool core fragment, \
                         re-derived by the independent checker in src/formal.rs; \
                         this program is outside that fragment, so no formal \
                         guarantee is claimed for it",
                    ),
                ),
            ]),
        }
    }
}

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn text(s: impl Into<String>) -> JsonValue {
    JsonValue::Str(s.into())
}

fn num(n: u64) -> JsonValue {
    JsonValue::Num(n as f64)
}

/// The typing rule name for a core opcode. Rule names are part of
/// the proof format; the checker requires the exact rule for each
/// opcode so a proof cannot relabel a step.
fn rule_for(op: Op) -> Option<&'static str> {
    Some(match op {
        Op::ConstI64 => "T-ConstI64",
        Op::ConstBool => "T-ConstBool",
        Op::Param => "T-Param",
        Op::Arg => "T-Arg",
        Op::ArgPush => "T-ArgPush",
        Op::Call => "T-Call",
        Op::Return => "T-Return",
        Op::AddI | Op::SubI | Op::MulI | Op::DivI => "T-ArithI",
        Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => "T-CmpI",
        Op::Select => "T-Select",
        Op::NotBool => "T-Not",
        Op::AndBool | Op::OrBool => "T-Logic",
        Op::JumpIfFalse => "T-JumpIfFalse",
        Op::PrintI | Op::PrintBool => "T-Print",
        _ => return None,
    })
}

fn lane_label(lane: Lane, arg_types: Option<&[Lane]>) -> String {
    match (lane, arg_types) {
        (Lane::Args, Some(types)) => format!(
            "args[{}]",
            types.iter().map(|l| l.name()).collect::<Vec<_>>().join(",")
        ),
        _ => lane.name().to_string(),
    }
}

/// Segment layout shared by the prover and the evaluator: function
/// bodies contiguous from frame 0 in table order, then main. Each
/// entry is `(start, end, function_index)`.
fn segments(prog: &Program) -> Result<Vec<(usize, usize, Option<usize>)>, String> {
    let n = prog.frames.len();
    let mut out = Vec::with_capacity(prog.functions.len() + 1);
    let mut expect = 0usize;
    for (fi, f) in prog.functions.iter().enumerate() {
        if f.entry as usize != expect {
            return Err(format!(
                "function {fi}: entry {} is not contiguous (expected {expect})",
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
        out.push((expect, end, Some(fi)));
        expect = end;
    }
    if prog.main_entry != expect {
        return Err(format!(
            "main_entry {} does not follow function bodies (expected {expect})",
            prog.main_entry
        ));
    }
    out.push((prog.main_entry, n, None));
    Ok(out)
}

fn segment_of(segs: &[(usize, usize, Option<usize>)], pc: usize) -> (usize, usize, Option<usize>) {
    for &(s, e, f) in segs {
        if pc >= s && pc < e {
            return (s, e, f);
        }
    }
    // pc == frames.len() (empty main): the main segment.
    *segs.last().expect("segments always ends with main")
}

/// Build a proof object for a fragment program, or explain exactly
/// why the program is outside the fragment. The prover is not
/// trusted: [`check_proof`] re-derives everything.
pub fn prove(prog: &Program) -> Result<FormalProof, String> {
    if prog.caps & !cap::STDIO != 0 {
        return Err(format!(
            "capabilities {:?} are outside the core fragment (only stdio may be declared)",
            cap::names(prog.caps & !cap::STDIO)
        ));
    }
    if !prog.arenas.is_empty() {
        return Err("arena buffers are outside the core fragment".into());
    }
    if !prog.globals.is_empty() {
        return Err("globals/constants are outside the core fragment".into());
    }
    if prog.max_call_depth == 0 || prog.max_call_depth > crate::MAX_CALL_DEPTH_LIMIT {
        return Err(format!(
            "max_call_depth {} out of allowed range 1..={}",
            prog.max_call_depth,
            crate::MAX_CALL_DEPTH_LIMIT
        ));
    }
    if prog.call_budget == 0 || prog.call_budget > crate::MAX_CALL_BUDGET {
        return Err(format!(
            "call_budget {} out of allowed range 1..={}",
            prog.call_budget,
            crate::MAX_CALL_BUDGET
        ));
    }
    for (fi, f) in prog.functions.iter().enumerate() {
        if !f.captures.is_empty() {
            return Err(format!(
                "function {} captures values; closures are outside the core fragment",
                prog.function_name(f)
            ));
        }
        if f.params.len() > crate::MAX_PARAMS {
            return Err(format!("function {fi}: too many parameters"));
        }
        for lane in f.params.iter().chain(std::iter::once(&f.ret)) {
            if !matches!(lane, Lane::I64 | Lane::Bool) {
                return Err(format!(
                    "function {} signature lane {lane} is outside the core fragment (i64/bool only)",
                    prog.function_name(f)
                ));
            }
        }
    }
    let segs = segments(prog)?;
    // Every function must end in a return, so a call cannot fall
    // off the end of the body (jumps land strictly inside, below).
    for &(start, end, fi) in &segs {
        if let Some(fi) = fi {
            if prog.frames[end - 1].op != Op::Return {
                return Err(format!(
                    "function {} does not end in a return frame; the core fragment requires the last frame of a function to be return",
                    prog.function_name(&prog.functions[fi])
                ));
            }
            let _ = start;
        }
    }
    // Dominance (definedness) table: for each frame `d`,
    // `skip_until[d]` is the smallest jump target `t > d` among
    // jumps starting before `d`, or usize::MAX. A use of `%d` at
    // `pc` can be reached by a jump skipping the definition iff
    // `skip_until[d] <= pc`. One sweep with an ordered set of
    // pending targets: O(frames log jumps), not quadratic.
    let skip_until: Vec<usize> = {
        let mut jumps: Vec<(usize, usize)> = prog
            .frames
            .iter()
            .enumerate()
            .filter(|(_, f)| f.op == Op::JumpIfFalse)
            .map(|(pc, f)| (pc, f.imm as usize))
            .collect();
        jumps.sort_unstable();
        let mut pending: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        let mut table = Vec::with_capacity(prog.frames.len());
        let mut next_jump = 0usize;
        for d in 0..prog.frames.len() {
            while next_jump < jumps.len() && jumps[next_jump].0 < d {
                pending.insert(jumps[next_jump].1);
                next_jump += 1;
            }
            table.push(pending.range(d + 1..).next().copied().unwrap_or(usize::MAX));
        }
        table
    };

    let n = prog.frames.len();
    let mut lanes: Vec<Lane> = Vec::with_capacity(n);
    let mut arg_types: Vec<Option<Vec<Lane>>> = Vec::with_capacity(n);
    let mut steps: Vec<ProofStep> = Vec::with_capacity(n);

    for pc in 0..n {
        let f = prog.frames[pc];
        let (seg_start, seg_end, seg_fn) = segment_of(&segs, pc);
        let rule = rule_for(f.op).ok_or_else(|| {
            format!(
                "frame {pc}: opcode {} is outside the {}-opcode core fragment",
                f.op.name(),
                CORE_OPS.len()
            )
        })?;
        if f.flags != 0 {
            return Err(format!(
                "frame {pc}: flags {} are not defined in the core fragment",
                f.flags
            ));
        }
        // Operand reference: SSA order, same segment, and dominance
        // (no jump from before the definition to at/before this use
        // may skip the definition).
        let src = |idx: i32, what: &str| -> Result<Lane, String> {
            if idx < seg_start as i32 || idx as usize >= pc {
                return Err(format!(
                    "frame {pc}: {what} references %{idx}, which is not an earlier frame of the same segment"
                ));
            }
            let def = idx as usize;
            if skip_until[def] <= pc {
                return Err(format!(
                    "frame {pc}: {what} references %{def}, whose definition a jump can skip on the way to this use (definedness/dominance is required in the core fragment)"
                ));
            }
            Ok(lanes[def])
        };
        let expect = |idx: i32, what: &str, want: Lane| -> Result<(), String> {
            let got = src(idx, what)?;
            if got != want {
                return Err(format!(
                    "frame {pc}: {} needs {want} operand ({what}), got {got}",
                    f.op.name()
                ));
            }
            Ok(())
        };
        let mut this_args: Option<Vec<Lane>> = None;
        let lane = match f.op {
            Op::ConstI64 => {
                if f.imm < 0 || f.imm as usize >= prog.consts.len() {
                    return Err(format!("frame {pc}: const index {} out of bounds", f.imm));
                }
                Lane::I64
            }
            Op::ConstBool => {
                if f.imm != 0 && f.imm != 1 {
                    return Err(format!("frame {pc}: const_bool immediate must be 0 or 1"));
                }
                Lane::Bool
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
                this_args = Some(vec![la]);
                Lane::Args
            }
            Op::ArgPush => {
                expect(f.a, "src_a", Lane::Args)?;
                let lb = src(f.b, "src_b")?;
                if lb == Lane::Args {
                    return Err(format!(
                        "frame {pc}: arg_push cannot append an argument list"
                    ));
                }
                let mut types = arg_types[f.a as usize].clone().unwrap_or_default();
                types.push(lb);
                if types.len() > crate::MAX_PARAMS {
                    return Err(format!(
                        "frame {pc}: too many call arguments (max {})",
                        crate::MAX_PARAMS
                    ));
                }
                this_args = Some(types);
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
                if callee.params.is_empty() {
                    if f.a != -1 {
                        return Err(format!(
                            "frame {pc}: call to {} takes no arguments",
                            prog.function_name(callee)
                        ));
                    }
                } else {
                    expect(f.a, "arguments", Lane::Args)?;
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
            Op::AddI | Op::SubI | Op::MulI | Op::DivI => {
                expect(f.a, "src_a", Lane::I64)?;
                expect(f.b, "src_b", Lane::I64)?;
                Lane::I64
            }
            Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                expect(f.a, "src_a", Lane::I64)?;
                expect(f.b, "src_b", Lane::I64)?;
                Lane::Bool
            }
            Op::Select => {
                expect(f.a, "mask", Lane::Bool)?;
                let la = src(f.b, "src_b")?;
                let lb = src(f.imm, "else branch")?;
                if la != lb || !matches!(la, Lane::I64 | Lane::Bool) {
                    return Err(format!(
                        "frame {pc}: select branches must both be i64 or both be bool, got {la} and {lb}"
                    ));
                }
                la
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
            Op::JumpIfFalse => {
                expect(f.a, "condition", Lane::Bool)?;
                if f.imm <= pc as i32 || f.imm as usize >= seg_end {
                    return Err(format!(
                        "frame {pc}: jump target {} must be a later frame strictly inside the same segment in the core fragment",
                        f.imm
                    ));
                }
                Lane::Bool
            }
            Op::PrintI | Op::PrintBool => {
                if prog.caps & cap::STDIO == 0 {
                    return Err(format!(
                        "frame {pc}: {} requires capability [\"stdio\"], not granted in header",
                        f.op.name()
                    ));
                }
                let want = if f.op == Op::PrintI {
                    Lane::I64
                } else {
                    Lane::Bool
                };
                expect(f.a, "src_a", want)?;
                want
            }
            _ => unreachable!("rule_for already rejected non-core opcodes"),
        };
        steps.push(ProofStep {
            frame: pc,
            op: f.op.name().to_string(),
            lane: lane_label(lane, this_args.as_deref()),
            rule: rule.to_string(),
        });
        lanes.push(lane);
        arg_types.push(this_args);
    }

    let mut proof = FormalProof {
        pmd_version: VERSION.to_string(),
        pd_sha256: sha256_hex(&prog.encode()),
        frames: n,
        steps,
        digest: String::new(),
    };
    proof.digest = proof.compute_digest();
    Ok(proof)
}

/// Independently check a proof object against a program. This is
/// the trusted checker: it does not call [`prove`] or the general
/// verifier, and it re-derives segment layout, SSA order,
/// dominance, operand lanes, call signatures, capability, and
/// limits from the program, requiring every proof step to match
/// the re-derivation exactly. A forged, edited, stale, or
/// wrong-program proof is rejected with the first mismatch named.
pub fn check_proof(prog: &Program, proof: &FormalProof) -> Result<FormalReport, String> {
    if proof.pmd_version != VERSION {
        return Err(format!(
            "formal proof is from toolchain {}, this checker is {VERSION}; re-prove with the current toolchain",
            proof.pmd_version
        ));
    }
    let pd = sha256_hex(&prog.encode());
    if proof.pd_sha256 != pd {
        return Err("formal proof pdSha256 does not match the program encoding".into());
    }
    if proof.digest != proof.compute_digest() {
        return Err("formal proof digest seal does not match its contents (tampered?)".into());
    }
    let n = prog.frames.len();
    if proof.frames != n || proof.steps.len() != n {
        return Err(format!(
            "formal proof covers {} frame(s) with {} step(s), program has {n} frame(s)",
            proof.frames,
            proof.steps.len()
        ));
    }
    // --- Re-derive every premise from the program alone. ---
    if prog.caps & !cap::STDIO != 0 {
        return Err("program declares a capability outside the core fragment".into());
    }
    if !prog.arenas.is_empty() || !prog.globals.is_empty() {
        return Err("program has arenas/globals, outside the core fragment".into());
    }
    if prog.max_call_depth == 0 || prog.max_call_depth > crate::MAX_CALL_DEPTH_LIMIT {
        return Err("max_call_depth out of allowed range".into());
    }
    if prog.call_budget == 0 || prog.call_budget > crate::MAX_CALL_BUDGET {
        return Err("call_budget out of allowed range".into());
    }
    // Segment layout, recomputed here rather than shared with the
    // prover so a prover-side layout bug cannot validate itself.
    let mut segs: Vec<(usize, usize, Option<usize>)> = Vec::new();
    let mut cursor = 0usize;
    for (fi, f) in prog.functions.iter().enumerate() {
        if f.entry as usize != cursor || f.len == 0 || cursor + f.len as usize > n {
            return Err(format!(
                "function {fi}: body is not a contiguous in-bounds segment"
            ));
        }
        if !f.captures.is_empty() || f.params.len() > crate::MAX_PARAMS {
            return Err(format!(
                "function {fi}: captures/parameter count outside the fragment"
            ));
        }
        if f.params
            .iter()
            .chain(std::iter::once(&f.ret))
            .any(|l| !matches!(l, Lane::I64 | Lane::Bool))
        {
            return Err(format!("function {fi}: signature lane outside i64/bool"));
        }
        let end = cursor + f.len as usize;
        if prog.frames[end - 1].op != Op::Return {
            return Err(format!("function {fi}: last frame is not return"));
        }
        segs.push((cursor, end, Some(fi)));
        cursor = end;
    }
    if prog.main_entry != cursor {
        return Err("main_entry does not follow the function bodies".into());
    }
    segs.push((cursor, n, None));
    let seg_of = |pc: usize| -> (usize, usize, Option<usize>) {
        segs.iter()
            .copied()
            .find(|&(s, e, _)| pc >= s && pc < e)
            .unwrap_or((cursor, n, None))
    };

    // Dominance table, recomputed here (not shared with the
    // prover): `skip_until[d]` is the smallest jump target past
    // `d` among jumps starting before `d`; a use of `%d` at `pc`
    // is undefined on some path iff `skip_until[d] <= pc`.
    let skip_until: Vec<usize> = {
        let mut pending: std::collections::BTreeSet<usize> = std::collections::BTreeSet::new();
        let mut table = Vec::with_capacity(n);
        for d in 0..n {
            if d > 0 {
                let prev = prog.frames[d - 1];
                if prev.op == Op::JumpIfFalse && prev.imm > 0 {
                    pending.insert(prev.imm as usize);
                }
            }
            table.push(pending.range(d + 1..).next().copied().unwrap_or(usize::MAX));
        }
        table
    };
    let mut lanes: Vec<Lane> = Vec::with_capacity(n);
    let mut arg_types: Vec<Option<Vec<Lane>>> = Vec::with_capacity(n);
    let mut used: Vec<&'static str> = Vec::new();
    for pc in 0..n {
        let f = prog.frames[pc];
        let (seg_start, seg_end, seg_fn) = seg_of(pc);
        if !is_core(f.op) {
            return Err(format!(
                "frame {pc}: opcode {} is outside the core fragment",
                f.op.name()
            ));
        }
        if f.flags != 0 {
            return Err(format!("frame {pc}: nonzero flags outside the fragment"));
        }
        // Operand premise: earlier frame, same segment, dominated
        // (no jump skips the definition on the way to this use).
        let operand = |idx: i32| -> Result<Lane, String> {
            if idx < seg_start as i32 || idx as usize >= pc {
                return Err(format!(
                    "frame {pc}: operand %{idx} is not an earlier frame of the same segment"
                ));
            }
            let def = idx as usize;
            if skip_until[def] <= pc {
                return Err(format!(
                    "frame {pc}: operand %{def} can be skipped by a jump on the way to this use (definedness)"
                ));
            }
            Ok(lanes[def])
        };
        let mut this_args: Option<Vec<Lane>> = None;
        let lane = match f.op {
            Op::ConstI64 => {
                if f.imm < 0 || f.imm as usize >= prog.consts.len() {
                    return Err(format!("frame {pc}: const index out of bounds"));
                }
                Lane::I64
            }
            Op::ConstBool => {
                if f.imm != 0 && f.imm != 1 {
                    return Err(format!("frame {pc}: const_bool immediate must be 0 or 1"));
                }
                Lane::Bool
            }
            Op::Param => {
                let fi = seg_fn.ok_or_else(|| format!("frame {pc}: param outside a function"))?;
                let params = &prog.functions[fi].params;
                if f.imm < 0 || f.imm as usize >= params.len() {
                    return Err(format!("frame {pc}: param index out of bounds"));
                }
                params[f.imm as usize]
            }
            Op::Arg => {
                let la = operand(f.a)?;
                if la == Lane::Args {
                    return Err(format!("frame {pc}: arg cannot wrap an argument list"));
                }
                this_args = Some(vec![la]);
                Lane::Args
            }
            Op::ArgPush => {
                if operand(f.a)? != Lane::Args {
                    return Err(format!("frame {pc}: arg_push needs an argument list"));
                }
                let lb = operand(f.b)?;
                if lb == Lane::Args {
                    return Err(format!(
                        "frame {pc}: arg_push cannot append an argument list"
                    ));
                }
                let mut types = arg_types[f.a as usize].clone().unwrap_or_default();
                types.push(lb);
                if types.len() > crate::MAX_PARAMS {
                    return Err(format!("frame {pc}: too many call arguments"));
                }
                this_args = Some(types);
                Lane::Args
            }
            Op::Call => {
                if f.imm < 0 || f.imm as usize >= prog.functions.len() {
                    return Err(format!("frame {pc}: function index out of bounds"));
                }
                let callee = &prog.functions[f.imm as usize];
                if callee.params.is_empty() {
                    if f.a != -1 {
                        return Err(format!("frame {pc}: call takes no arguments"));
                    }
                } else {
                    if operand(f.a)? != Lane::Args {
                        return Err(format!("frame {pc}: call needs an argument list"));
                    }
                    if arg_types[f.a as usize].clone().unwrap_or_default() != callee.params {
                        return Err(format!(
                            "frame {pc}: call argument lanes do not match the callee signature"
                        ));
                    }
                }
                callee.ret
            }
            Op::Return => {
                let fi = seg_fn.ok_or_else(|| format!("frame {pc}: return outside a function"))?;
                let want = prog.functions[fi].ret;
                if operand(f.a)? != want {
                    return Err(format!(
                        "frame {pc}: return lane does not match the signature"
                    ));
                }
                want
            }
            Op::AddI | Op::SubI | Op::MulI | Op::DivI => {
                if operand(f.a)? != Lane::I64 || operand(f.b)? != Lane::I64 {
                    return Err(format!("frame {pc}: {} needs i64 operands", f.op.name()));
                }
                Lane::I64
            }
            Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                if operand(f.a)? != Lane::I64 || operand(f.b)? != Lane::I64 {
                    return Err(format!("frame {pc}: {} needs i64 operands", f.op.name()));
                }
                Lane::Bool
            }
            Op::Select => {
                if operand(f.a)? != Lane::Bool {
                    return Err(format!("frame {pc}: select mask must be bool"));
                }
                let la = operand(f.b)?;
                let lb = operand(f.imm)?;
                if la != lb || !matches!(la, Lane::I64 | Lane::Bool) {
                    return Err(format!(
                        "frame {pc}: select branches must agree on i64/bool"
                    ));
                }
                la
            }
            Op::NotBool => {
                if operand(f.a)? != Lane::Bool {
                    return Err(format!("frame {pc}: not_bool needs a bool operand"));
                }
                Lane::Bool
            }
            Op::AndBool | Op::OrBool => {
                if operand(f.a)? != Lane::Bool || operand(f.b)? != Lane::Bool {
                    return Err(format!("frame {pc}: {} needs bool operands", f.op.name()));
                }
                Lane::Bool
            }
            Op::JumpIfFalse => {
                if operand(f.a)? != Lane::Bool {
                    return Err(format!("frame {pc}: jump condition must be bool"));
                }
                if f.imm <= pc as i32 || f.imm as usize >= seg_end {
                    return Err(format!(
                        "frame {pc}: jump target is not a later frame strictly inside the segment"
                    ));
                }
                Lane::Bool
            }
            Op::PrintI | Op::PrintBool => {
                if prog.caps & cap::STDIO == 0 {
                    return Err(format!("frame {pc}: print without the stdio capability"));
                }
                let want = if f.op == Op::PrintI {
                    Lane::I64
                } else {
                    Lane::Bool
                };
                if operand(f.a)? != want {
                    return Err(format!("frame {pc}: {} operand lane mismatch", f.op.name()));
                }
                want
            }
            _ => unreachable!("is_core already rejected non-core opcodes"),
        };
        // The proof step must match the re-derivation exactly.
        let step = &proof.steps[pc];
        let want_lane = lane_label(lane, this_args.as_deref());
        let want_rule = rule_for(f.op).expect("core opcode has a rule");
        if step.frame != pc || step.op != f.op.name() {
            return Err(format!(
                "formal proof step {pc} claims frame {} opcode {:?}, program has {}",
                step.frame,
                step.op,
                f.op.name()
            ));
        }
        if step.lane != want_lane {
            return Err(format!(
                "formal proof step {pc} claims lane {:?}, checker re-derives {want_lane:?}",
                step.lane
            ));
        }
        if step.rule != want_rule {
            return Err(format!(
                "formal proof step {pc} claims rule {:?}, expected {want_rule:?}",
                step.rule
            ));
        }
        if !used.contains(&f.op.name()) {
            used.push(f.op.name());
        }
        lanes.push(lane);
        arg_types.push(this_args);
    }

    Ok(FormalReport {
        frames: n,
        functions: prog.functions.len(),
        main_frames: n - prog.main_entry,
        core_opcodes_used: used,
        step_bound: (prog.call_budget as u64 + 1).saturating_mul(n as u64),
        proof_digest: proof.digest.clone(),
        progress_cases_checked: 0,
    })
}

/// Assess a program: prove, independently check the proof, and run
/// the machine-checked progress cases. A program outside the
/// fragment yields `eligible: false` with the precise reason.
pub fn assess(prog: &Program) -> FormalAssessment {
    let proof = match prove(prog) {
        Ok(proof) => proof,
        Err(reason) => {
            return FormalAssessment {
                eligible: false,
                reason: Some(reason),
                report: None,
                proof: None,
            }
        }
    };
    match check_proof(prog, &proof) {
        Ok(mut report) => match check_progress_lemmas() {
            Ok(cases) => {
                report.progress_cases_checked = cases;
                FormalAssessment {
                    eligible: true,
                    reason: None,
                    report: Some(report),
                    proof: Some(proof),
                }
            }
            Err(e) => FormalAssessment {
                eligible: false,
                reason: Some(format!("progress lemma check failed: {e}")),
                report: None,
                proof: None,
            },
        },
        Err(e) => FormalAssessment {
            eligible: false,
            reason: Some(format!("proof checker rejected the generated proof: {e}")),
            report: None,
            proof: None,
        },
    }
}

// ---------------------------------------------------------------------
// Reference semantics
// ---------------------------------------------------------------------

enum EvalError {
    Defined(DefinedError),
    Stuck(String),
}

struct Evaluator<'a> {
    prog: &'a Program,
    lines: Vec<String>,
    calls: u64,
    steps: u64,
}

/// Evaluate a fragment program in the reference semantics. Returns
/// the outcome (normal completion or a defined error), or `Err`
/// naming the stuck state. For a program with an accepted proof,
/// the theorem says the `Err` case cannot happen; for other
/// programs the evaluator still fails closed with a stuck report
/// instead of guessing.
pub fn eval_core(prog: &Program) -> Result<FormalOutcome, String> {
    let segs = segments(prog).map_err(|e| format!("stuck: {e}"))?;
    let mut ev = Evaluator {
        prog,
        lines: Vec::new(),
        calls: 0,
        steps: 0,
    };
    let (start, end, _) = *segs.last().expect("segments always ends with main");
    match ev.exec_segment(start, end, &[], 0) {
        Ok((_returned, last)) => Ok(FormalOutcome {
            lines: ev.lines,
            last,
            error: None,
            steps: ev.steps,
        }),
        Err(EvalError::Defined(e)) => Ok(FormalOutcome {
            lines: ev.lines,
            last: None,
            error: Some(e),
            steps: ev.steps,
        }),
        Err(EvalError::Stuck(msg)) => Err(format!("stuck: {msg}")),
    }
}

impl Evaluator<'_> {
    /// Execute one segment. Returns `(return_value, last_value)`:
    /// the value of a `return` frame when one executed, and the
    /// value of the last frame executed in this segment.
    fn exec_segment(
        &mut self,
        start: usize,
        end: usize,
        args: &[FormalValue],
        depth: u32,
    ) -> Result<(Option<FormalValue>, Option<FormalValue>), EvalError> {
        let prog = self.prog;
        let mut slots: Vec<Option<FormalValue>> = vec![None; end - start];
        let mut last: Option<FormalValue> = None;
        let mut pc = start;
        let slot = |slots: &[Option<FormalValue>], idx: i32, pc: usize| {
            if idx < start as i32 || idx as usize >= end {
                return Err(EvalError::Stuck(format!(
                    "frame {pc}: operand %{idx} is outside the segment"
                )));
            }
            slots[idx as usize - start].clone().ok_or_else(|| {
                EvalError::Stuck(format!("frame {pc}: value %{idx} has not been computed"))
            })
        };
        let as_i64 = |v: FormalValue, pc: usize| match v {
            FormalValue::I64(n) => Ok(n),
            other => Err(EvalError::Stuck(format!(
                "frame {pc}: expected i64, got {}",
                other.lane()
            ))),
        };
        let as_bool = |v: FormalValue, pc: usize| match v {
            FormalValue::Bool(b) => Ok(b),
            other => Err(EvalError::Stuck(format!(
                "frame {pc}: expected bool, got {}",
                other.lane()
            ))),
        };
        while pc < end {
            self.steps += 1;
            let f = prog.frames[pc];
            let mut next = pc + 1;
            let value: FormalValue = match f.op {
                Op::ConstI64 => {
                    let bits = prog.consts.get(f.imm as usize).copied().ok_or_else(|| {
                        EvalError::Stuck(format!("frame {pc}: const index out of bounds"))
                    })?;
                    FormalValue::I64(bits as i64)
                }
                Op::ConstBool => match f.imm {
                    0 => FormalValue::Bool(false),
                    1 => FormalValue::Bool(true),
                    _ => {
                        return Err(EvalError::Stuck(format!(
                            "frame {pc}: const_bool immediate must be 0 or 1"
                        )))
                    }
                },
                Op::Param => args.get(f.imm as usize).cloned().ok_or_else(|| {
                    EvalError::Stuck(format!("frame {pc}: param {} not supplied", f.imm))
                })?,
                Op::Arg => FormalValue::Args(vec![slot(&slots, f.a, pc)?]),
                Op::ArgPush => {
                    let mut list = match slot(&slots, f.a, pc)? {
                        FormalValue::Args(list) => list,
                        other => {
                            return Err(EvalError::Stuck(format!(
                                "frame {pc}: arg_push needs args, got {}",
                                other.lane()
                            )))
                        }
                    };
                    list.push(slot(&slots, f.b, pc)?);
                    FormalValue::Args(list)
                }
                Op::Call => {
                    let callee = prog.functions.get(f.imm as usize).ok_or_else(|| {
                        EvalError::Stuck(format!("frame {pc}: function index out of bounds"))
                    })?;
                    if depth + 1 > prog.max_call_depth {
                        return Err(EvalError::Defined(DefinedError::CallDepth { frame: pc }));
                    }
                    self.calls += 1;
                    if self.calls > prog.call_budget as u64 {
                        return Err(EvalError::Defined(DefinedError::CallBudget { frame: pc }));
                    }
                    let call_args: Vec<FormalValue> = if f.a < 0 {
                        Vec::new()
                    } else {
                        match slot(&slots, f.a, pc)? {
                            FormalValue::Args(list) => list,
                            other => {
                                return Err(EvalError::Stuck(format!(
                                    "frame {pc}: call needs args, got {}",
                                    other.lane()
                                )))
                            }
                        }
                    };
                    if call_args.len() != callee.params.len()
                        || call_args
                            .iter()
                            .zip(callee.params.iter())
                            .any(|(v, want)| v.lane() != *want)
                    {
                        return Err(EvalError::Stuck(format!(
                            "frame {pc}: call arguments do not match the callee signature"
                        )));
                    }
                    let (entry, len) = (callee.entry as usize, callee.len as usize);
                    match self.exec_segment(entry, entry + len, &call_args, depth + 1)? {
                        (Some(v), _) => v,
                        (None, _) => {
                            return Err(EvalError::Stuck(format!(
                                "frame {pc}: function ended without a return"
                            )))
                        }
                    }
                }
                Op::Return => {
                    let v = slot(&slots, f.a, pc)?;
                    return Ok((Some(v.clone()), Some(v)));
                }
                Op::AddI | Op::SubI | Op::MulI | Op::DivI => {
                    let x = as_i64(slot(&slots, f.a, pc)?, pc)?;
                    let y = as_i64(slot(&slots, f.b, pc)?, pc)?;
                    let r = match f.op {
                        Op::AddI => x.checked_add(y),
                        Op::SubI => x.checked_sub(y),
                        Op::MulI => x.checked_mul(y),
                        _ => {
                            if y == 0 {
                                return Err(EvalError::Defined(DefinedError::DivByZero {
                                    frame: pc,
                                }));
                            }
                            x.checked_div(y)
                        }
                    };
                    match r {
                        Some(n) => FormalValue::I64(n),
                        None => {
                            return Err(EvalError::Defined(DefinedError::Overflow { frame: pc }))
                        }
                    }
                }
                Op::CmpGtI | Op::CmpLtI | Op::CmpEqI => {
                    let x = as_i64(slot(&slots, f.a, pc)?, pc)?;
                    let y = as_i64(slot(&slots, f.b, pc)?, pc)?;
                    FormalValue::Bool(match f.op {
                        Op::CmpGtI => x > y,
                        Op::CmpLtI => x < y,
                        _ => x == y,
                    })
                }
                Op::Select => {
                    let mask = as_bool(slot(&slots, f.a, pc)?, pc)?;
                    let a = slot(&slots, f.b, pc)?;
                    let b = slot(&slots, f.imm, pc)?;
                    if a.lane() != b.lane() || !matches!(a.lane(), Lane::I64 | Lane::Bool) {
                        return Err(EvalError::Stuck(format!(
                            "frame {pc}: select branches disagree"
                        )));
                    }
                    if mask {
                        a
                    } else {
                        b
                    }
                }
                Op::NotBool => FormalValue::Bool(!as_bool(slot(&slots, f.a, pc)?, pc)?),
                Op::AndBool | Op::OrBool => {
                    let x = as_bool(slot(&slots, f.a, pc)?, pc)?;
                    let y = as_bool(slot(&slots, f.b, pc)?, pc)?;
                    FormalValue::Bool(if f.op == Op::AndBool { x && y } else { x || y })
                }
                Op::JumpIfFalse => {
                    let cond = as_bool(slot(&slots, f.a, pc)?, pc)?;
                    if !cond {
                        if f.imm <= pc as i32 || f.imm as usize >= end {
                            return Err(EvalError::Stuck(format!(
                                "frame {pc}: jump target {} leaves the segment",
                                f.imm
                            )));
                        }
                        next = f.imm as usize;
                    }
                    FormalValue::Bool(cond)
                }
                Op::PrintI => {
                    if prog.caps & cap::STDIO == 0 {
                        return Err(EvalError::Stuck(format!(
                            "frame {pc}: print_i without the stdio capability"
                        )));
                    }
                    let x = as_i64(slot(&slots, f.a, pc)?, pc)?;
                    self.lines.push(format!("{x}"));
                    FormalValue::I64(x)
                }
                Op::PrintBool => {
                    if prog.caps & cap::STDIO == 0 {
                        return Err(EvalError::Stuck(format!(
                            "frame {pc}: print_bool without the stdio capability"
                        )));
                    }
                    let b = as_bool(slot(&slots, f.a, pc)?, pc)?;
                    self.lines.push(format!("{b}"));
                    FormalValue::Bool(b)
                }
                other => {
                    return Err(EvalError::Stuck(format!(
                        "frame {pc}: opcode {} is outside the core fragment",
                        other.name()
                    )))
                }
            };
            slots[pc - start] = Some(value.clone());
            last = Some(value);
            pc = next;
        }
        Ok((None, last))
    }
}

// ---------------------------------------------------------------------
// Machine-checked progress cases
// ---------------------------------------------------------------------

/// Enumerate the progress cases for the scalar core opcodes over
/// boundary values. Each case is a tiny program that must prove,
/// pass the independent checker, and evaluate in the reference
/// semantics to a value of the claimed lane or a defined error —
/// never stuck. Returns the number of cases checked. The result is
/// cached per process; the enumeration is deterministic.
pub fn check_progress_lemmas() -> Result<usize, String> {
    use std::sync::OnceLock;
    static CACHE: OnceLock<Result<usize, String>> = OnceLock::new();
    CACHE.get_or_init(run_progress_cases).clone()
}

fn tiny_program(
    caps: u64,
    consts: Vec<i64>,
    functions: Vec<crate::FunctionDesc>,
    frames: Vec<crate::Frame>,
) -> Program {
    let main_entry = functions.iter().map(|f| f.len as usize).sum();
    Program {
        caps,
        consts: consts.iter().map(|n| *n as u64).collect(),
        strings: functions.iter().map(|_| b"f".to_vec()).collect(),
        functions,
        main_entry,
        frames,
        ..Program::default()
    }
}

fn run_progress_cases() -> Result<usize, String> {
    use crate::{Frame, FunctionDesc};
    let mut cases = 0usize;
    let boundary: [i64; 7] = [i64::MIN, -2, -1, 0, 1, 2, i64::MAX];

    // One case: prove + check + evaluate; the outcome must be a
    // value of `want_lane` (when it completes) or a defined error.
    let mut run_case = |prog: &Program, want_lane: Lane, what: &str| -> Result<(), String> {
        let proof = prove(prog).map_err(|e| format!("{what}: prover rejected: {e}"))?;
        check_proof(prog, &proof).map_err(|e| format!("{what}: checker rejected: {e}"))?;
        let outcome = eval_core(prog).map_err(|e| format!("{what}: {e}"))?;
        if outcome.error.is_none() {
            match &outcome.last {
                Some(v) if v.lane() == want_lane => {}
                other => {
                    return Err(format!(
                        "{what}: completed with {other:?}, expected a {want_lane} value"
                    ))
                }
            }
        }
        cases += 1;
        Ok(())
    };

    // Arithmetic and comparison progress over boundary pairs:
    // every pair yields an i64/bool value or a defined error
    // (overflow / division by zero), never a stuck state.
    for op in [Op::AddI, Op::SubI, Op::MulI, Op::DivI] {
        for &x in &boundary {
            for &y in &boundary {
                let prog = tiny_program(
                    0,
                    vec![x, y],
                    vec![],
                    vec![
                        Frame::new(Op::ConstI64, -1, -1, 0),
                        Frame::new(Op::ConstI64, -1, -1, 1),
                        Frame::new(op, 0, 1, -1),
                    ],
                );
                run_case(&prog, Lane::I64, &format!("{} {x} {y}", op.name()))?;
            }
        }
    }
    for op in [Op::CmpGtI, Op::CmpLtI, Op::CmpEqI] {
        for &x in &boundary {
            for &y in &boundary {
                let prog = tiny_program(
                    0,
                    vec![x, y],
                    vec![],
                    vec![
                        Frame::new(Op::ConstI64, -1, -1, 0),
                        Frame::new(Op::ConstI64, -1, -1, 1),
                        Frame::new(op, 0, 1, -1),
                    ],
                );
                run_case(&prog, Lane::Bool, &format!("{} {x} {y}", op.name()))?;
            }
        }
    }
    // Logic, select, print, and jump progress over both booleans.
    for op in [Op::AndBool, Op::OrBool] {
        for x in [false, true] {
            for y in [false, true] {
                let prog = tiny_program(
                    0,
                    vec![],
                    vec![],
                    vec![
                        Frame::new(Op::ConstBool, -1, -1, x as i32),
                        Frame::new(Op::ConstBool, -1, -1, y as i32),
                        Frame::new(op, 0, 1, -1),
                    ],
                );
                run_case(&prog, Lane::Bool, &format!("{} {x} {y}", op.name()))?;
            }
        }
    }
    for mask in [false, true] {
        let prog = tiny_program(
            cap::STDIO,
            vec![7, 9],
            vec![],
            vec![
                Frame::new(Op::ConstBool, -1, -1, mask as i32),
                Frame::new(Op::NotBool, 0, -1, -1),
                Frame::new(Op::ConstI64, -1, -1, 0),
                Frame::new(Op::ConstI64, -1, -1, 1),
                Frame::new(Op::Select, 0, 2, 3),
                Frame::new(Op::PrintI, 4, -1, -1),
                Frame::new(Op::PrintBool, 1, -1, -1),
            ],
        );
        run_case(&prog, Lane::Bool, &format!("select/print mask={mask}"))?;
        // Jump both directions over a print whose operand is
        // defined before the jump (dominance holds).
        let prog = tiny_program(
            cap::STDIO,
            vec![7],
            vec![],
            vec![
                Frame::new(Op::ConstBool, -1, -1, mask as i32),
                Frame::new(Op::ConstI64, -1, -1, 0),
                Frame::new(Op::JumpIfFalse, 0, -1, 4),
                Frame::new(Op::PrintI, 1, -1, -1),
                Frame::new(Op::PrintI, 1, -1, -1),
            ],
        );
        run_case(&prog, Lane::I64, &format!("jump_if_false cond={mask}"))?;
    }
    // Call/return/param/arg progress, including recursion hitting
    // the depth limit and repeated calls hitting the budget limit:
    // both are defined errors, never stuck.
    let add_fn = FunctionDesc {
        name_idx: 0,
        entry: 0,
        len: 4,
        params: vec![Lane::I64, Lane::I64],
        ret: Lane::I64,
        captures: vec![],
    };
    let prog = tiny_program(
        0,
        vec![40, 2],
        vec![add_fn],
        vec![
            Frame::new(Op::Param, -1, -1, 0),
            Frame::new(Op::Param, -1, -1, 1),
            Frame::new(Op::AddI, 0, 1, -1),
            Frame::new(Op::Return, 2, -1, -1),
            Frame::new(Op::ConstI64, -1, -1, 0),
            Frame::new(Op::ConstI64, -1, -1, 1),
            Frame::new(Op::Arg, 4, -1, -1),
            Frame::new(Op::ArgPush, 6, 5, -1),
            Frame::new(Op::Call, 7, -1, 0),
        ],
    );
    run_case(&prog, Lane::I64, "call/return/param/arg")?;

    let recurse_fn = FunctionDesc {
        name_idx: 0,
        entry: 0,
        len: 4,
        params: vec![Lane::I64],
        ret: Lane::I64,
        captures: vec![],
    };
    let mut prog = tiny_program(
        0,
        vec![1],
        vec![recurse_fn],
        vec![
            Frame::new(Op::Param, -1, -1, 0),
            Frame::new(Op::Arg, 0, -1, -1),
            Frame::new(Op::Call, 1, -1, 0),
            Frame::new(Op::Return, 2, -1, -1),
            Frame::new(Op::ConstI64, -1, -1, 0),
            Frame::new(Op::Arg, 4, -1, -1),
            Frame::new(Op::Call, 5, -1, 0),
        ],
    );
    prog.max_call_depth = 8;
    run_case(&prog, Lane::I64, "recursion depth limit")?;
    prog.max_call_depth = 256;
    prog.call_budget = 16;
    run_case(&prog, Lane::I64, "recursion budget limit")?;

    Ok(cases)
}
