//! Agent-facing program analysis (1.0.3): repair loop, capability
//! audit, semantic diff/fingerprint, and budget estimation.
//!
//! These four tools exist because Pmd programs are usually written by
//! AI agents, and agents need machine-readable answers, not prose:
//!
//! - [`repair_source`] — feed it a broken `.pds` program; it returns
//!   the structured diagnostic for each failure round plus concrete
//!   patches (add a capability, fix an opcode typo, swap a lane
//!   opcode, insert a conversion, ...). Patches that are safe and
//!   unambiguous (an opcode/value typo with a single verified
//!   candidate) are applied automatically and the loop repeats
//!   until the program verifies or no safe patch remains. Repair
//!   never widens capabilities by default (1.0.15, PMD-002): adding
//!   a capability needs explicit policy approval
//!   ([`RepairPolicy`], CLI `--allow-capability-escalation` /
//!   `--allow` / `--deny`, denylist wins) and every capability
//!   decision is recorded in the report's audit trail. Every patch
//!   is type-aware and verified by re-assembling the patched source
//!   before it is returned (PMD-004/005), so a wrong-type suggestion
//!   (e.g. `add_f` for `i64 + str`) is filtered out, not offered.
//!   Everything else is a suggestion patch for the agent to apply
//!   itself; repair never guesses at program logic.
//! - [`audit_program`] — which capabilities a program declares vs.
//!   actually uses, every effect site (file / clock / random / FFI /
//!   stdio) with its frame, and a policy verdict against an
//!   allow/deny list, for CI gating (`pmd audit --deny ffi,fs_write`).
//! - [`diff_programs`] / [`fingerprint`] — a canonical SHA-256
//!   fingerprint of the frame graph (comments, source lines, SSA
//!   names, and pool ordering do not affect it; operand references
//!   are hashed Merkle-style through their defining frames), plus a
//!   semantic diff: opcode-mix delta, capability changes, function
//!   signature changes, frames added/removed, and behavior-risk
//!   flags (capability widened, new effect, limits raised, ...).
//! - [`estimate_budget`] — static cost estimate: frame counts,
//!   executed-frame estimate with constant loop bounds folded,
//!   call-graph depth / estimated calls, arena memory, and a verdict
//!   against caller-supplied budgets. Unknowns (runtime loop counts,
//!   recursion, closure targets) are reported as unknown, never
//!   silently treated as zero.
//!
//! All four are pure functions over [`Program`] / source text; the
//! CLI (`pmd repair|audit|diff|budget`) and the MCP tools of the same
//! names are thin shells over them. Nothing here executes the
//! program being analyzed.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::{
    assemble, cap, diagnose_error, parse_ffi_spec, Diagnostic, JsonValue, Lane, Op, Program,
};

// ---------------------------------------------------------------------
// Small JSON helpers (shared shape with the MCP structuredContent).
// ---------------------------------------------------------------------

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn text(s: impl Into<String>) -> JsonValue {
    JsonValue::Str(s.into())
}

fn num(n: u64) -> JsonValue {
    JsonValue::Num(n as f64)
}

fn opt_num(n: Option<u64>) -> JsonValue {
    match n {
        Some(v) => num(v),
        None => JsonValue::Null,
    }
}

fn str_arr(items: &[String]) -> JsonValue {
    JsonValue::Arr(items.iter().cloned().map(text).collect())
}

fn diagnostic_json(diag: &Diagnostic) -> JsonValue {
    let mut fields = vec![
        ("code", text(diag.code)),
        ("message", text(diag.message.clone())),
    ];
    if let Some(frame) = diag.frame {
        fields.push(("frame", num(frame as u64)));
    }
    if let Some(line) = diag.line {
        fields.push(("line", num(line as u64)));
    }
    if let Some(hint) = &diag.hint {
        fields.push(("hint", text(hint.clone())));
    }
    obj(fields)
}

// ---------------------------------------------------------------------
// SHA-256 (FIPS 180-4), implemented here so the crate stays
// dependency-free. Verified against the standard test vectors in
// tests/agent_tools.rs.
// ---------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 of `data` as a lowercase hex string.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in 0..msg.len() / 64 {
        let chunk = &msg[block * 64..(block + 1) * 64];
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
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
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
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
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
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

/// Closest candidate to `name` by edit distance. Returns the best
/// candidate, its distance, and whether it is the unique closest
/// (no other candidate at the same distance). Uniqueness is what
/// makes an automatic typo fix safe: `add` is equally close to
/// `add_f` and `add_i`, so it is suggested, never applied.
fn closest<'a>(name: &str, candidates: &[&'a str]) -> Option<(&'a str, usize, bool)> {
    let mut best: Option<(&str, usize)> = None;
    let mut unique = true;
    for cand in candidates {
        if *cand == name {
            continue;
        }
        let d = edit_distance(name, cand);
        match best {
            None => {
                best = Some((cand, d));
                unique = true;
            }
            Some((_, bd)) if d < bd => {
                best = Some((cand, d));
                unique = true;
            }
            Some((_, bd)) if d == bd => {
                unique = false;
            }
            _ => {}
        }
    }
    best.map(|(cand, d)| (cand, d, unique))
}

pub const CAPABILITY_NAMES: [&str; 8] = [
    "stdio", "fs_read", "fs_write", "net", "clock", "random", "ffi", "db",
];

/// Parse a comma-separated capability list (`stdio,fs_read`),
/// rejecting unknown names so a typo in a CI policy fails loudly
/// instead of silently allowing everything.
pub fn parse_capability_list(list: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for name in list.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if cap::parse(name).is_none() {
            return Err(format!(
                "unknown capability {name:?} (valid: {})",
                CAPABILITY_NAMES.join(", ")
            ));
        }
        if !out.iter().any(|n: &String| n == name) {
            out.push(name.to_string());
        }
    }
    Ok(out)
}

fn cap_mask(names: &[String]) -> u64 {
    names
        .iter()
        .filter_map(|n| cap::parse(n))
        .fold(0, |m, b| m | b)
}

fn cap_name_list(mask: u64) -> Vec<String> {
    cap::names(mask)
        .into_iter()
        .map(|s| s.to_string())
        .collect()
}

// ---------------------------------------------------------------------
// 1. Repair loop
// ---------------------------------------------------------------------

/// Capability policy for the repair loop (1.0.15, PMD-002).
///
/// Repair must never silently widen what a program may do. By
/// default (`RepairPolicy::default()`) a missing-capability patch is
/// only *suggested*, never applied: the caller has to approve the
/// escalation explicitly, either wholesale
/// (`allow_capability_escalation`, CLI `--allow-capability-escalation`)
/// or per capability (`allow`, CLI `--allow stdio,db` — naming a
/// capability in the allow list pre-approves adding exactly it).
/// The deny list always wins: a denied capability is never added,
/// even with escalation enabled and even if it is also allowed, and
/// a program that already declares a denied (or non-allowed)
/// capability fails the policy check even when it verifies.
/// Declaring a capability in the source is not the same as the host
/// granting it — `audit` remains the CI gate for the final program.
#[derive(Clone, Debug, Default)]
pub struct RepairPolicy {
    /// Pre-approved capabilities. When set, repair may add a
    /// capability only if it is listed here, and a final program
    /// declaring anything outside the list violates the policy.
    pub allow: Option<Vec<String>>,
    /// Capabilities repair must never add and the final program
    /// must not declare. Wins over `allow` and over
    /// `allow_capability_escalation`.
    pub deny: Vec<String>,
    /// Approve adding any missing capability (except denied /
    /// non-allowed ones) without per-capability approval.
    pub allow_capability_escalation: bool,
}

impl RepairPolicy {
    /// May repair add `capability` to the program? `Ok(())` when
    /// approved, otherwise the reason it is blocked (for the audit
    /// trail and the patch description).
    pub fn permits_adding(&self, capability: &str) -> Result<(), String> {
        if self.deny.iter().any(|c| c == capability) {
            return Err(format!(
                "capability {capability} is on the deny list (denylist wins)"
            ));
        }
        if let Some(allow) = &self.allow {
            if allow.iter().any(|c| c == capability) {
                return Ok(());
            }
            return Err(format!(
                "capability {capability} is not in the allow list [{}]",
                allow.join(", ")
            ));
        }
        if self.allow_capability_escalation {
            return Ok(());
        }
        Err(format!(
            "adding capability {capability} needs explicit approval \
             (--allow-capability-escalation or --allow {capability}); \
             repair does not widen capabilities by default"
        ))
    }

    /// Policy violations of a set of declared capabilities.
    pub fn violations(&self, declared: &[String]) -> Vec<String> {
        let mut out = Vec::new();
        for cap in declared {
            if self.deny.iter().any(|c| c == cap) {
                out.push(format!("capability {cap} is declared but on the deny list"));
            } else if let Some(allow) = &self.allow {
                if !allow.iter().any(|c| c == cap) {
                    out.push(format!(
                        "capability {cap} is declared but not in the allow list [{}]",
                        allow.join(", ")
                    ));
                }
            }
        }
        out
    }
}

/// Capabilities declared by a program, for repair policy checks.
///
/// The assembled [`Program`] is the authority, exactly as in
/// `audit`: the assembler tokenizes `cap` directives on any
/// whitespace (space, tab, vertical tab, form feed, ...) with
/// commas optional, so a source-text scan that only recognises
/// `cap ` plus comma-separated names can be bypassed by a denied
/// capability written `cap\tstdio ffi` (1.0.26). When the source
/// does not assemble yet (a broken program mid-repair), fall back
/// to a token scan with the assembler's token boundaries —
/// whitespace and commas — so the policy check still fails closed
/// on a denied declaration instead of waiting for a verifying
/// program.
#[cold]
fn declared_capabilities(source: &str) -> Vec<String> {
    if let Ok(prog) = assemble(source) {
        return cap_name_list(prog.caps);
    }
    let mut out: Vec<String> = Vec::new();
    for line in source.lines() {
        let code = line.split('#').next().unwrap_or("");
        let mut tokens = code
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|t| !t.is_empty());
        if tokens.next() != Some("cap") {
            continue;
        }
        for name in tokens {
            if cap::parse(name).is_some() && !out.iter().any(|c| c == name) {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// One audit-trail entry: every capability decision repair made,
/// in order, so a reviewer can see exactly what was widened,
/// blocked, or merely suggested (PMD-002).
#[derive(Clone, Debug, PartialEq)]
pub struct AuditTrailEntry {
    pub round: usize,
    /// `policy`, `add_capability`, `fix_capability_name`,
    /// `policy_violation`, or `verified`.
    pub action: &'static str,
    pub capability: Option<String>,
    /// `applied`, `blocked`, `suggested`, `violation`, or `info`.
    pub decision: &'static str,
    pub reason: String,
}

impl AuditTrailEntry {
    fn to_json(&self) -> JsonValue {
        let mut fields = vec![
            ("round", num(self.round as u64)),
            ("action", text(self.action)),
            ("decision", text(self.decision)),
            ("reason", text(self.reason.clone())),
        ];
        if let Some(capability) = &self.capability {
            fields.push(("capability", text(capability.clone())));
        }
        obj(fields)
    }
}

/// One concrete, machine-readable repair suggestion. `applied` is
/// true only for the safe patches the repair loop applied itself;
/// the rest are for the calling agent to apply (or reject).
/// `verified` (1.0.15, PMD-004) means the patched source was
/// re-assembled before the patch was returned and either verifies
/// outright or fails on a *different* diagnostic than the one being
/// repaired — a patch that leaves the same type error in place is
/// filtered out, never presented as a fix.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    /// `add_capability`, `fix_capability_name`, `fix_opcode`,
    /// `swap_lane_opcode`, `insert_conversion`, `fix_value_name`,
    /// `fix_function_name`, `fix_label_name`, `fix_global_name`,
    /// `fix_arena_name`,
    /// `clamp_limit`, or `manual`.
    pub kind: &'static str,
    pub description: String,
    /// 1-based source line the patch touches, when known.
    pub line: Option<usize>,
    /// Text to find / the line before the patch, when applicable.
    pub before: Option<String>,
    /// Replacement text / the line after the patch, when applicable.
    pub after: Option<String>,
    pub applied: bool,
    pub verified: bool,
}

impl Patch {
    fn to_json(&self) -> JsonValue {
        let mut fields = vec![
            ("kind", text(self.kind)),
            ("description", text(self.description.clone())),
            ("applied", JsonValue::Bool(self.applied)),
            ("verified", JsonValue::Bool(self.verified)),
        ];
        if let Some(line) = self.line {
            fields.push(("line", num(line as u64)));
        }
        if let Some(before) = &self.before {
            fields.push(("before", text(before.clone())));
        }
        if let Some(after) = &self.after {
            fields.push(("after", text(after.clone())));
        }
        obj(fields)
    }
}

/// One round of the repair loop: the failure it saw and the patches
/// it derived (at most one of them applied, then the loop re-checks).
#[derive(Clone, Debug)]
pub struct RepairStep {
    pub round: usize,
    pub diagnostic: Diagnostic,
    pub patches: Vec<Patch>,
}

#[derive(Clone, Debug)]
pub struct RepairReport {
    /// True when the (possibly repaired) source assembles + verifies
    /// *and* satisfies the capability policy.
    pub ok: bool,
    pub max_rounds: usize,
    /// Source after all applied patches (the original when `ok`
    /// needed no repair, the best effort when it could not finish).
    pub repaired_source: String,
    pub steps: Vec<RepairStep>,
    /// Every capability decision, in order (PMD-002 audit trail).
    pub audit_trail: Vec<AuditTrailEntry>,
    /// Capability-policy violations of the final source, if any.
    pub policy_violations: Vec<String>,
    /// The failure that stopped the loop, when `ok` is false.
    pub final_diagnostic: Option<Diagnostic>,
    /// Frame count of the verified program, when `ok`.
    pub frames: Option<usize>,
}

impl RepairReport {
    pub fn applied_patches(&self) -> usize {
        self.steps
            .iter()
            .flat_map(|s| &s.patches)
            .filter(|p| p.applied)
            .count()
    }

    pub fn to_json(&self) -> JsonValue {
        let steps: Vec<JsonValue> = self
            .steps
            .iter()
            .map(|s| {
                obj(vec![
                    ("round", num(s.round as u64)),
                    ("diagnostic", diagnostic_json(&s.diagnostic)),
                    (
                        "patches",
                        JsonValue::Arr(s.patches.iter().map(|p| p.to_json()).collect()),
                    ),
                ])
            })
            .collect();
        let mut fields = vec![
            ("ok", JsonValue::Bool(self.ok)),
            ("rounds", num(self.steps.len() as u64)),
            ("maxRounds", num(self.max_rounds as u64)),
            ("appliedPatches", num(self.applied_patches() as u64)),
            ("steps", JsonValue::Arr(steps)),
            (
                "auditTrail",
                JsonValue::Arr(self.audit_trail.iter().map(|e| e.to_json()).collect()),
            ),
            ("policyViolations", str_arr(&self.policy_violations)),
            ("repairedSource", text(self.repaired_source.clone())),
        ];
        if let Some(frames) = self.frames {
            fields.push(("frames", num(frames as u64)));
        }
        if let Some(diag) = &self.final_diagnostic {
            fields.push(("finalDiagnostic", diagnostic_json(diag)));
        }
        obj(fields)
    }

    pub fn to_human(&self) -> String {
        let mut out = String::new();
        if self.steps.is_empty() && self.policy_violations.is_empty() {
            out.push_str(&format!(
                "OK: program already verifies ({} frames); no repair needed\n",
                self.frames.unwrap_or(0)
            ));
            return out;
        }
        for step in &self.steps {
            out.push_str(&format!(
                "round {}: {}: {}\n",
                step.round, step.diagnostic.code, step.diagnostic.message
            ));
            for patch in &step.patches {
                out.push_str(&format!(
                    "  {} [{}]{} {}\n",
                    if patch.applied {
                        "applied "
                    } else {
                        "suggest "
                    },
                    patch.kind,
                    if patch.verified { " (verified)" } else { "" },
                    patch.description
                ));
                if let (Some(before), Some(after)) = (&patch.before, &patch.after) {
                    out.push_str(&format!("    - {before}\n    + {after}\n"));
                }
            }
        }
        for entry in &self.audit_trail {
            out.push_str(&format!(
                "  audit round {}: {} {} — {}\n",
                entry.round, entry.action, entry.decision, entry.reason
            ));
        }
        for violation in &self.policy_violations {
            out.push_str(&format!("  POLICY VIOLATION: {violation}\n"));
        }
        if self.ok {
            out.push_str(&format!(
                "OK: repaired program verifies ({} frames, {} patch(es) applied)\n",
                self.frames.unwrap_or(0),
                self.applied_patches()
            ));
        } else if let Some(diag) = &self.final_diagnostic {
            out.push_str(&format!(
                "NOT REPAIRED: {}: {} (apply a suggested patch, then re-run repair)\n",
                diag.code, diag.message
            ));
        }
        out
    }
}

/// Replace the first whole-token occurrence of `from` with `to` on
/// one source line (token = separated by non-identifier characters),
/// preserving indentation and any trailing comment.
fn replace_token_on_line(line: &str, from: &str, to: &str) -> Option<String> {
    let bytes = line.as_bytes();
    let mut start = 0;
    while start < bytes.len() {
        let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        if is_ident(bytes[start]) {
            let mut end = start;
            while end < bytes.len() && is_ident(bytes[end]) {
                end += 1;
            }
            if &line[start..end] == from {
                return Some(format!("{}{}{}", &line[..start], to, &line[end..]));
            }
            start = end;
        } else if bytes[start] == b'"' {
            // Skip string literals so a typo fix never rewrites text.
            start += 1;
            while start < bytes.len() && bytes[start] != b'"' {
                if bytes[start] == b'\\' {
                    start += 1;
                }
                start += 1;
            }
            start += 1;
        } else if bytes[start] == b'#' {
            break;
        } else {
            start += 1;
        }
    }
    None
}

/// Identifier-token spans on one source line, skipping string
/// literals and trailing comments (same boundaries as
/// [`replace_token_on_line`]).
#[cold]
fn token_spans(line: &str) -> Vec<(usize, usize)> {
    let bytes = line.as_bytes();
    let mut spans = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let is_ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        if is_ident(bytes[start]) {
            let mut end = start;
            while end < bytes.len() && is_ident(bytes[end]) {
                end += 1;
            }
            spans.push((start, end));
            start = end;
        } else if bytes[start] == b'"' {
            start += 1;
            while start < bytes.len() && bytes[start] != b'"' {
                if bytes[start] == b'\\' {
                    start += 1;
                }
                start += 1;
            }
            start += 1;
        } else if bytes[start] == b'#' {
            break;
        } else {
            start += 1;
        }
    }
    spans
}

/// Replace the opcode token of a `%lhs = opcode operands` line.
/// Position matters (1.0.26): when the LHS name is spelled like
/// the typo (`%prnt_i = prnt_i %x`), replacing the first matching
/// token rewrites the LHS and leaves the broken opcode in place.
#[cold]
fn replace_opcode_token(line: &str, from: &str, to: &str) -> Option<String> {
    let spans = token_spans(line);
    // The opcode is the first token after the `=` that separates
    // the LHS; string literals cannot contain that `=` here
    // because token_spans already skipped them, and the first
    // `=` byte outside a string is the assignment.
    let eq = line.bytes().position(|b| b == b'=')?;
    let (start, end) = spans.iter().copied().find(|(start, _)| *start > eq)?;
    if &line[start..end] != from {
        return None;
    }
    Some(format!("{}{}{}", &line[..start], to, &line[end..]))
}

/// Replace every operand token equal to `from` on a
/// `%lhs = opcode operands` line — never the LHS and never the
/// opcode (1.0.26: `%cout = print_i %cout` must fix the operand,
/// not rename the result). Falls back to the first-token replace
/// for lines without an assignment (directives).
#[cold]
fn replace_operand_token(line: &str, from: &str, to: &str) -> Option<String> {
    let spans = token_spans(line);
    let Some(eq) = line.bytes().position(|b| b == b'=') else {
        return replace_token_on_line(line, from, to);
    };
    let opcode_end = spans
        .iter()
        .copied()
        .find(|(start, _)| *start > eq)
        .map(|(_, end)| end)?;
    let mut out = String::with_capacity(line.len());
    let mut cursor = 0;
    let mut replaced = false;
    for (start, end) in spans {
        if start < opcode_end || &line[start..end] != from {
            continue;
        }
        out.push_str(&line[cursor..start]);
        out.push_str(to);
        cursor = end;
        replaced = true;
    }
    if !replaced {
        return None;
    }
    out.push_str(&line[cursor..]);
    Some(out)
}

fn source_line(source: &str, line: usize) -> Option<String> {
    source.lines().nth(line - 1).map(|s| s.to_string())
}

fn with_replaced_line(source: &str, line: usize, new_line: &str) -> String {
    let mut lines: Vec<String> = source.lines().map(|s| s.to_string()).collect();
    if line >= 1 && line <= lines.len() {
        lines[line - 1] = new_line.to_string();
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// The lane-sibling opcode: `add_f` <-> `add_i`, `print_i` ->
/// `print_str`, ... when the operands' actual lane names one.
fn lane_sibling(op_name: &str, got_lane: &str) -> Option<&'static str> {
    let pair = |a: &'static str, b: &'static str| -> Option<&'static str> {
        if op_name == a {
            Some(b)
        } else if op_name == b {
            Some(a)
        } else {
            None
        }
    };
    for (a, b) in [
        ("add_f", "add_i"),
        ("sub_f", "sub_i"),
        ("mul_f", "mul_i"),
        ("div_f", "div_i"),
        ("cmp_gt_f", "cmp_gt_i"),
        ("cmp_lt_f", "cmp_lt_i"),
        ("cmp_eq_f", "cmp_eq_i"),
    ] {
        if let Some(sibling) = pair(a, b) {
            return Some(sibling);
        }
    }
    if op_name.starts_with("print_") {
        return match got_lane {
            "f64" => Some("print_f"),
            "i64" => Some("print_i"),
            "str" => Some("print_str"),
            "bool" => Some("print_bool"),
            _ => None,
        };
    }
    None
}

/// Conversion opcode that turns `got` into `want`, when one exists.
fn conversion_op(got: &str, want: &str) -> Option<&'static str> {
    match (got, want) {
        ("i64", "f64") => Some("i64_to_f64"),
        ("f64", "i64") => Some("f64_to_i64"),
        ("i64", "str") => Some("i64_to_str"),
        ("f64", "str") => Some("f64_to_str"),
        ("str", "i64") => Some("str_to_i64"),
        ("str", "f64") => Some("str_to_f64"),
        ("str", "bytes") => Some("str_to_bytes"),
        ("bytes", "str") => Some("bytes_to_str"),
        _ => None,
    }
}

/// Re-assemble a patched source and decide whether the patch is a
/// real fix for `diag` (PMD-004): it verifies outright, or it moves
/// the failure to a different diagnostic (different code, or same
/// code at a different line). A patch that leaves the same error on
/// the same line — e.g. swapping `add_i` to `add_f` for
/// `i64 + str`, still a lane mismatch — is not verified and is
/// filtered out by the callers.
fn patch_verified(patched: &str, diag: &Diagnostic) -> bool {
    // A missing-capability error masks the type correctness of the
    // patched line (the verifier checks capabilities first), so
    // verification retries with the missing declaration added
    // temporarily. This only *checks* the patch; applying a
    // capability still needs policy approval (PMD-002).
    let mut current = patched.to_string();
    let mut added_lines = 0usize;
    for _ in 0..4 {
        match assemble(&current) {
            Ok(_) => return true,
            Err(message) => {
                let next = diagnose_error(&message);
                if next.code == "PMD_CAPABILITY" && message.contains("requires capability") {
                    let caps: Vec<String> = message
                        .split("capability [")
                        .nth(1)
                        .and_then(|rest| rest.split(']').next())
                        .map(|inner| {
                            inner
                                .replace('"', "")
                                .split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| cap::parse(s).is_some())
                                .collect()
                        })
                        .unwrap_or_default();
                    if caps.is_empty() {
                        return false;
                    }
                    current = format!("cap {}\n{current}", caps.join(", "));
                    added_lines += 1;
                    continue;
                }
                // A lane mismatch left on the patched line means the
                // patch is wrong-typed for these operands, whatever
                // the original diagnostic was (e.g. `prnt_i` ->
                // `print_f` on an i64 operand). Line numbers shift
                // by the temporary cap lines added above, so compare
                // against the shifted diagnostic line too.
                if next.code == "PMD_LANE_MISMATCH" {
                    if let (Some(next_line), Some(diag_line)) = (next.line, diag.line) {
                        if next_line == diag_line + added_lines {
                            return false;
                        }
                    }
                }
                return next.code != diag.code || next.line != diag.line;
            }
        }
    }
    false
}

/// Operand `%name`s of a `%lhs = opcode %a %b ...` source line, in
/// order, with the lhs name and opcode. `None` for other lines.
fn parse_value_line(line: &str) -> Option<(String, String, Vec<String>)> {
    let code = line.split('#').next().unwrap_or("").trim();
    let (lhs, rest) = code.split_once('=')?;
    let lhs = lhs.trim().strip_prefix('%')?.trim().to_string();
    let mut tokens = rest.split_whitespace();
    let opcode = tokens.next()?.to_string();
    let operands = tokens
        .filter_map(|t| t.strip_prefix('%').map(|s| s.to_string()))
        .collect();
    Some((lhs, opcode, operands))
}

/// Insert `new_lines` before 1-based `line` and replace that line
/// with `replacement`.
fn with_inserted_lines(
    source: &str,
    line: usize,
    new_lines: &[String],
    replacement: &str,
) -> String {
    let mut lines: Vec<String> = source.lines().map(|s| s.to_string()).collect();
    if line >= 1 && line <= lines.len() {
        let indent: String = lines[line - 1]
            .chars()
            .take_while(|c| c.is_whitespace())
            .collect();
        let mut block: Vec<String> = new_lines.iter().map(|l| format!("{indent}{l}")).collect();
        block.push(format!("{indent}{replacement}"));
        lines.splice(line - 1..line, block);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Defined `%name`s visible at 1-based `use_line`: defined by an
/// earlier line of the same segment (the enclosing `fn` body, or
/// main). Names from other segments are not candidates (PMD-005:
/// shadowing / out-of-scope names must not be suggested as fixes).
fn defined_names_before(source: &str, use_line: usize) -> Vec<String> {
    let lines: Vec<&str> = source.lines().collect();
    // Segment id per line: index of the enclosing fn, or usize::MAX
    // for main/top level. Brace depth tracking is enough for .pds
    // layout (fn bodies are the only braced blocks besides loops,
    // which nest inside a segment and do not change scope).
    let mut segment_of_line: Vec<usize> = Vec::with_capacity(lines.len());
    let mut fn_count = 0usize;
    let mut current: Option<usize> = None;
    let mut depth = 0i32;
    for line in &lines {
        let code = line.split('#').next().unwrap_or("").trim();
        if current.is_none() && code.starts_with("fn ") && code.contains('{') {
            current = Some(fn_count);
            fn_count += 1;
            depth = 0;
        }
        segment_of_line.push(current.unwrap_or(usize::MAX));
        if current.is_some() {
            depth += code.matches('{').count() as i32;
            depth -= code.matches('}').count() as i32;
            if depth <= 0 {
                current = None;
            }
        }
    }
    let use_segment = segment_of_line
        .get(use_line.saturating_sub(1))
        .copied()
        .unwrap_or(usize::MAX);
    let mut defined: Vec<String> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        if i + 1 >= use_line {
            break;
        }
        if segment_of_line[i] != use_segment {
            continue;
        }
        if let Some((name, _, _)) = parse_value_line(line) {
            if !defined.contains(&name) {
                defined.push(name);
            }
        }
    }
    defined
}

/// Derive patches for one failure. Returns the patches and, when a
/// safe patch can be applied automatically, the patched source.
/// Capability decisions are appended to `audit` (PMD-002).
fn patches_for(
    source: &str,
    diag: &Diagnostic,
    policy: &RepairPolicy,
    round: usize,
    audit: &mut Vec<AuditTrailEntry>,
) -> (Vec<Patch>, Option<String>) {
    let message = &diag.message;
    let mut patches: Vec<Patch> = Vec::new();

    // Missing capability: `frame N: print_i requires capability
    // ["stdio"], not granted in header`. Adding the declaration
    // widens what the program may do, so it is applied only when
    // the policy approves every missing capability (PMD-002);
    // otherwise it is a suggestion that needs explicit approval.
    if message.contains("requires capability") {
        let caps: Vec<String> = message
            .split("capability [")
            .nth(1)
            .and_then(|rest| rest.split(']').next())
            .map(|inner| {
                inner
                    .replace('"', "")
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| cap::parse(s).is_some())
                    .collect()
            })
            .unwrap_or_default();
        if !caps.is_empty() {
            let decl = format!("cap {}", caps.join(", "));
            let patched = format!("{decl}\n{source}");
            let verified = patch_verified(&patched, diag);
            let mut blocked: Vec<String> = Vec::new();
            for cap_name in &caps {
                match policy.permits_adding(cap_name) {
                    Ok(()) => audit.push(AuditTrailEntry {
                        round,
                        action: "add_capability",
                        capability: Some(cap_name.clone()),
                        decision: "applied",
                        reason: format!(
                            "capability {cap_name} approved by policy; declaration added"
                        ),
                    }),
                    Err(reason) => {
                        blocked.push(reason.clone());
                        audit.push(AuditTrailEntry {
                            round,
                            action: "add_capability",
                            capability: Some(cap_name.clone()),
                            decision: "blocked",
                            reason,
                        });
                    }
                }
            }
            let apply = blocked.is_empty();
            patches.push(Patch {
                kind: "add_capability",
                description: if apply {
                    format!(
                        "declare the missing capability at the top of the program: `{decl}` \
                         (approved by the repair capability policy)"
                    )
                } else {
                    format!(
                        "declare the missing capability at the top of the program: `{decl}` \
                         — NOT applied: {}",
                        blocked.join("; ")
                    )
                },
                line: Some(1),
                before: None,
                after: Some(decl),
                applied: apply,
                verified,
            });
            return (patches, if apply { Some(patched) } else { None });
        }
    }

    // Capability-name typo: `line N: unknown capability stdi`.
    // Fixing the name also grants the capability, so the same
    // policy gate applies before auto-applying (PMD-002).
    if let Some(name) = message.split("unknown capability ").nth(1) {
        let name = name.split([' ', ';', ':']).next().unwrap_or("");
        if let Some((candidate, dist, unique)) = closest(name, &CAPABILITY_NAMES) {
            if dist <= 3 {
                if let Some(line) = diag.line {
                    if let Some(old) = source_line(source, line) {
                        if let Some(new) = replace_token_on_line(&old, name, candidate) {
                            let patched = with_replaced_line(source, line, &new);
                            let verified = patch_verified(&patched, diag);
                            let policy_ok = policy.permits_adding(candidate);
                            let apply = unique && dist <= 2 && verified && policy_ok.is_ok();
                            audit.push(AuditTrailEntry {
                                round,
                                action: "fix_capability_name",
                                capability: Some(candidate.to_string()),
                                decision: if apply {
                                    "applied"
                                } else if policy_ok.is_err() {
                                    "blocked"
                                } else {
                                    "suggested"
                                },
                                reason: match &policy_ok {
                                    Ok(()) => format!(
                                        "capability name `{name}` -> `{candidate}` \
                                         (edit distance {dist}{})",
                                        if unique { ", unique" } else { ", ambiguous" }
                                    ),
                                    Err(reason) => reason.clone(),
                                },
                            });
                            patches.push(Patch {
                                kind: "fix_capability_name",
                                description: format!(
                                    "unknown capability `{name}`; closest valid capability is \
                                     `{candidate}`{}",
                                    match &policy_ok {
                                        Ok(()) => String::new(),
                                        Err(reason) => format!(" — NOT applied: {reason}"),
                                    }
                                ),
                                line: Some(line),
                                before: Some(old),
                                after: Some(new),
                                applied: apply,
                                verified,
                            });
                            if apply {
                                return (patches, Some(patched));
                            }
                            return (patches, None);
                        }
                    }
                }
            }
        }
    }

    // Opcode typo: `line N: unknown opcode prnt_i`. Type-aware
    // (PMD-004): every near candidate is tried against the actual
    // operand lanes by re-assembling; candidates that leave a lane
    // mismatch on the same line are filtered out. Auto-apply only
    // a single verified candidate at edit distance <= 2.
    if let Some(name) = message.split("unknown opcode ").nth(1) {
        let name = name.split([' ', ';', ':']).next().unwrap_or("");
        let mut candidates: Vec<(&str, usize)> = Op::ALL
            .iter()
            .map(|op| (op.name(), edit_distance(name, op.name())))
            .filter(|(_, dist)| *dist <= 3)
            .collect();
        candidates.sort_by_key(|(_, dist)| *dist);
        if let Some(line) = diag.line {
            if let Some(old) = source_line(source, line) {
                let mut verified_candidates: Vec<(Patch, String)> = Vec::new();
                for (candidate, dist) in candidates.iter().take(6) {
                    if let Some(new) = replace_opcode_token(&old, name, candidate) {
                        let patched = with_replaced_line(source, line, &new);
                        if patch_verified(&patched, diag) {
                            verified_candidates.push((
                                Patch {
                                    kind: "fix_opcode",
                                    description: format!(
                                        "unknown opcode `{name}`; `{candidate}` fits the \
                                         operand lanes (edit distance {dist})"
                                    ),
                                    line: Some(line),
                                    before: Some(old.clone()),
                                    after: Some(new),
                                    applied: false,
                                    verified: true,
                                },
                                patched,
                            ));
                        }
                    }
                }
                if !verified_candidates.is_empty() {
                    // Auto-apply only a clear winner (1.0.25): the
                    // closest verified candidate at edit distance
                    // <= 2 whose distance beats every other verified
                    // candidate by at least 2 (`addd_i` -> `add_i`
                    // at 1 vs `div_i` at 3 is a typo, not a guess;
                    // `add` -> add_f/add_i tied at 2 stays a
                    // suggestion). Candidates are in distance order.
                    let dist_of = |patch: &Patch| {
                        candidates
                            .iter()
                            .find(|(c, _)| patch.description.contains(&format!("`{c}`")))
                            .map(|(_, d)| *d)
                            .unwrap_or(usize::MAX)
                    };
                    let best_dist = dist_of(&verified_candidates[0].0);
                    let clear = best_dist <= 2
                        && verified_candidates[1..]
                            .iter()
                            .all(|(p, _)| dist_of(p) >= best_dist + 2);
                    if clear {
                        let (mut patch, patched) = verified_candidates.remove(0);
                        patch.applied = true;
                        patch.description.push_str(
                            "; applied: unique closest verified candidate \
                             (edit-distance margin >= 2 over alternatives)",
                        );
                        patches.push(patch);
                        patches.extend(verified_candidates.into_iter().map(|(p, _)| p));
                        return (patches, Some(patched));
                    }
                    // Several type-compatible candidates without a
                    // clear winner: suggest them, never guess.
                    patches.extend(verified_candidates.into_iter().map(|(p, _)| p));
                    return (patches, None);
                }
                if !candidates.is_empty() {
                    patches.push(Patch {
                        kind: "manual",
                        description: format!(
                            "unknown opcode `{name}`; near matches ({}) do not fit the \
                             operand lanes on this line, so none is suggested as a fix — \
                             check the operand types and the opcode table \
                             (MCP resource pmd://opcodes)",
                            candidates
                                .iter()
                                .take(4)
                                .map(|(c, _)| *c)
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        line: Some(line),
                        before: Some(old),
                        after: None,
                        applied: false,
                        verified: false,
                    });
                    return (patches, None);
                }
            }
        }
        patches.push(Patch {
            kind: "manual",
            description:
                "opcode names are exact; check the opcode table (MCP resource pmd://opcodes)"
                    .into(),
            line: diag.line,
            before: None,
            after: None,
            applied: false,
            verified: false,
        });
        return (patches, None);
    }

    // Lane mismatch (PMD-004, type-aware): parse the wanted lane
    // and every operand's actual lane. A lane-sibling opcode is
    // suggested only when *all* operands already have the sibling's
    // lane (`add_i` on i64+str must not suggest `add_f`), and every
    // suggestion is verified by re-assembling the patched source
    // before it is returned. Conversion patches are concrete:
    // they insert the conversion frame and rewrite the operand.
    if diag.code == "PMD_LANE_MISMATCH" {
        // `frame N: add_f needs f64 operands, got i64 and i64` or
        // `frame N: print_f needs f64 operand (src_a), got i64`.
        let op_name = message
            .split(": ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .unwrap_or("");
        let want = message
            .split(" needs ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .unwrap_or("");
        let got: Vec<String> = message
            .split(", got ")
            .nth(1)
            .map(|rest| {
                rest.split(';')
                    .next()
                    .unwrap_or("")
                    .split('(')
                    .next()
                    .unwrap_or("")
                    .split(" and ")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let first_got = got.first().map(|s| s.as_str()).unwrap_or("");
        // (patch, patched source, total) — total means the fix
        // cannot introduce a new runtime failure: a lane-sibling
        // swap, or conversions that never fail (i64->f64/str,
        // f64->str, str->bytes). Partial conversions (str->i64,
        // f64->i64, bytes->str) are suggested, never auto-applied.
        let mut lane_candidates: Vec<(Patch, String, bool)> = Vec::new();
        if let Some(sibling) = lane_sibling(op_name, first_got) {
            // The sibling's lane: the other side of the pair, or
            // the operand lane for print_*.
            let sibling_lane = if op_name.starts_with("print_") {
                first_got
            } else if want == "f64" {
                "i64"
            } else {
                "f64"
            };
            if !got.is_empty() && got.iter().all(|g| g == sibling_lane) {
                if let Some(line) = diag.line {
                    if let Some(old) = source_line(source, line) {
                        if let Some(new) = replace_opcode_token(&old, op_name, sibling) {
                            let patched = with_replaced_line(source, line, &new);
                            if patch_verified(&patched, diag) {
                                lane_candidates.push((
                                    Patch {
                                        kind: "swap_lane_opcode",
                                        description: format!(
                                            "`{op_name}` needs {want} operands but got {}; \
                                         the {} sibling is `{sibling}` (verified)",
                                            got.join(" and "),
                                            got.join("/")
                                        ),
                                        line: Some(line),
                                        before: Some(old),
                                        after: Some(new),
                                        applied: false,
                                        verified: true,
                                    },
                                    patched,
                                    true,
                                ));
                            }
                        }
                    }
                }
            }
        }
        // Concrete conversion patch(es): convert each mismatched
        // operand to the wanted lane before this line.
        if let Some(line) = diag.line {
            if let Some(old) = source_line(source, line) {
                if let Some((lhs, opcode, operands)) = parse_value_line(&old) {
                    if opcode == op_name && operands.len() >= got.len() && !got.is_empty() {
                        let mut inserts: Vec<String> = Vec::new();
                        let mut new_operands = operands.clone();
                        let mut convertible = true;
                        let mut total = true;
                        // Converting a number to a path/SQL string
                        // changes the semantic domain: the digits
                        // becoming a filename or a query is a
                        // guess about intent, not a typo fix, so
                        // it is suggested, never auto-applied
                        // (1.0.26).
                        let domain_change = matches!(
                            opcode.as_str(),
                            "file_read_str"
                                | "file_write_str"
                                | "file_append_str"
                                | "file_exists"
                                | "sqlite_open"
                                | "sqlite_exec"
                                | "sqlite_query"
                        ) && want == "str"
                            && got.iter().any(|g| g == "i64" || g == "f64");
                        if domain_change {
                            total = false;
                        }
                        let mut converted: Vec<String> = Vec::new();
                        for (i, got_lane) in got.iter().enumerate() {
                            if got_lane == want {
                                continue;
                            }
                            match conversion_op(got_lane, want) {
                                Some(conv) => {
                                    if !matches!(
                                        conv,
                                        "i64_to_f64" | "i64_to_str" | "f64_to_str" | "str_to_bytes"
                                    ) {
                                        total = false;
                                    }
                                    let base = format!("{}_as_{}", operands[i], want);
                                    let mut fresh = base.clone();
                                    let mut suffix = 2;
                                    while source.contains(&format!("%{fresh}")) {
                                        fresh = format!("{base}{suffix}");
                                        suffix += 1;
                                    }
                                    inserts.push(format!("%{fresh} = {conv} %{}", operands[i]));
                                    converted.push(format!(
                                        "%{} ({got_lane} -> {want} via {conv})",
                                        operands[i]
                                    ));
                                    // Rewrite every use of this operand
                                    // on the line (same SSA value).
                                    for operand in new_operands.iter_mut() {
                                        if *operand == operands[i] {
                                            *operand = fresh.clone();
                                        }
                                    }
                                }
                                None => convertible = false,
                            }
                        }
                        if convertible && !inserts.is_empty() {
                            let replacement = format!(
                                "%{lhs} = {opcode}{}",
                                new_operands
                                    .iter()
                                    .map(|o| format!(" %{o}"))
                                    .collect::<String>()
                            );
                            let patched = with_inserted_lines(source, line, &inserts, &replacement);
                            if patch_verified(&patched, diag) {
                                lane_candidates.push((
                                    Patch {
                                        kind: "insert_conversion",
                                        description: format!(
                                            "convert {} explicitly before this line \
                                         (Pmd has no implicit conversion; verified){}",
                                            converted.join(", "),
                                            if domain_change {
                                                "; not applied: converting a number to a \
                                                 path/SQL string changes the semantic \
                                                 domain, so repair suggests rather than \
                                                 guesses intent"
                                            } else {
                                                ""
                                            }
                                        ),
                                        line: Some(line),
                                        before: Some(old),
                                        after: Some(format!(
                                            "{}\n{replacement}",
                                            inserts.join("\n")
                                        )),
                                        applied: false,
                                        verified: true,
                                    },
                                    patched,
                                    total,
                                ));
                            }
                        }
                    }
                }
            }
        }
        // Auto-apply (1.0.25) only when exactly one candidate
        // makes the whole program verify and that candidate is
        // total: downstream lanes then disambiguate intent
        // (`add_f` on i64s feeding print_i -> swap; feeding
        // print_f -> conversion). When both verify, or neither
        // fully verifies, or the only full fix is a partial
        // conversion, suggest and let the agent choose.
        let full: Vec<usize> = lane_candidates
            .iter()
            .enumerate()
            .filter(|(_, (_, patched, _))| assemble(patched).is_ok())
            .map(|(i, _)| i)
            .collect();
        if full.len() == 1 && lane_candidates[full[0]].2 {
            let (mut patch, patched, _) = lane_candidates.remove(full[0]);
            patch.applied = true;
            patch.description.push_str(
                "; applied: the only candidate that makes the whole \
                 program verify",
            );
            patches.push(patch);
            patches.extend(lane_candidates.into_iter().map(|(p, _, _)| p));
            return (patches, Some(patched));
        }
        patches.extend(lane_candidates.into_iter().map(|(p, _, _)| p));
        if patches.is_empty() {
            patches.push(Patch {
                kind: "manual",
                description: format!(
                    "`{op_name}` needs {want} operands but got {}; no lane-sibling \
                     opcode or conversion fits these operand types — fix the \
                     operand values or the opcode (repair does not guess intent)",
                    if got.is_empty() {
                        "other lanes".to_string()
                    } else {
                        got.join(" and ")
                    }
                ),
                line: diag.line,
                before: diag.line.and_then(|l| source_line(source, l)),
                after: None,
                applied: false,
                verified: false,
            });
        }
        return (patches, None);
    }

    // Unknown value name (PMD-005): auto-fix only a unique, close
    // candidate defined earlier in the same segment whose patched
    // source verifies / progresses. Ambiguous ties are suggested,
    // never applied; no fake value is ever invented.
    if let Some(name) = message.split("unknown value %").nth(1) {
        let name = name.split([' ', ';', ':']).next().unwrap_or("");
        if let Some(line) = diag.line {
            let defined = defined_names_before(source, line);
            let candidates: Vec<&str> = defined.iter().map(|s| s.as_str()).collect();
            if let Some((candidate, dist, unique)) = closest(name, &candidates) {
                if dist <= 3 {
                    if let Some(old) = source_line(source, line) {
                        if unique {
                            if let Some(new) = replace_operand_token(&old, name, candidate) {
                                let patched = with_replaced_line(source, line, &new);
                                let verified = patch_verified(&patched, diag);
                                let apply = dist <= 2 && verified;
                                patches.push(Patch {
                                    kind: "fix_value_name",
                                    description: format!(
                                        "unknown value `%{name}`; the only close defined \
                                         value in this segment is `%{candidate}` \
                                         (edit distance {dist}){}",
                                        if apply {
                                            "; applied after verification"
                                        } else if !verified {
                                            "; not applied: the patched source does not \
                                             verify past this error"
                                        } else {
                                            ""
                                        }
                                    ),
                                    line: Some(line),
                                    before: Some(old),
                                    after: Some(new),
                                    applied: apply,
                                    verified,
                                });
                                if apply {
                                    return (patches, Some(patched));
                                }
                                return (patches, None);
                            }
                        } else {
                            // Ambiguous: list every candidate tied at
                            // the best distance as a suggestion.
                            let tied: Vec<&str> = candidates
                                .iter()
                                .copied()
                                .filter(|c| edit_distance(name, c) == dist)
                                .take(4)
                                .collect();
                            for candidate in tied {
                                if let Some(new) = replace_operand_token(&old, name, candidate) {
                                    let patched = with_replaced_line(source, line, &new);
                                    patches.push(Patch {
                                        kind: "fix_value_name",
                                        description: format!(
                                            "unknown value `%{name}`; `%{candidate}` is one \
                                             of several equally close defined values — \
                                             ambiguous, so repair does not choose"
                                        ),
                                        line: Some(line),
                                        before: Some(old.clone()),
                                        after: Some(new),
                                        applied: false,
                                        verified: patch_verified(&patched, diag),
                                    });
                                }
                            }
                            return (patches, None);
                        }
                    }
                }
            }
            patches.push(Patch {
                kind: "manual",
                description: format!(
                    "unknown value `%{name}`; no close defined value in this segment \
                     (names are scoped to one function/main segment and must be \
                     defined before use; repair does not invent values)"
                ),
                line: Some(line),
                before: source_line(source, line),
                after: None,
                applied: false,
                verified: false,
            });
            return (patches, None);
        }
    }

    // Unknown function/label/global/arena name (1.0.25): same
    // rule as unknown values — auto-fix only a unique close
    // declared name at edit distance <= 2 whose patched source
    // verifies past this error; ties are suggested, never chosen,
    // and no declaration is invented.
    for (what, kind) in [
        ("function", "fix_function_name"),
        ("label", "fix_label_name"),
        ("global", "fix_global_name"),
        ("arena", "fix_arena_name"),
    ] {
        let Some(rest) = message.split(&format!("unknown {what} ")).nth(1) else {
            continue;
        };
        let name = rest.split([' ', ';', ':']).next().unwrap_or("");
        if name.is_empty() {
            continue;
        }
        // Declared names of this kind, from source declarations.
        let mut declared: Vec<String> = Vec::new();
        for line in source.lines() {
            let code = line.split('#').next().unwrap_or("").trim();
            let decl = match what {
                "function" => code
                    .strip_prefix("fn ")
                    .and_then(|r| r.split('(').next())
                    .map(|n| n.trim().to_string()),
                "label" => code
                    .strip_prefix("label ")
                    .and_then(|r| r.split(':').next())
                    .map(|n| n.trim().to_string()),
                "global" => code
                    .strip_prefix("global ")
                    .and_then(|r| r.split_whitespace().next())
                    .map(|n| n.to_string()),
                _ => code
                    .strip_prefix("arena ")
                    .and_then(|r| r.split_whitespace().next())
                    .map(|n| n.to_string()),
            };
            if let Some(decl) = decl {
                if !decl.is_empty() && !declared.contains(&decl) {
                    declared.push(decl);
                }
            }
        }
        // Use site: first line using the unknown name in operand
        // position (after the opcode), not as an LHS name that
        // happens to share the spelling and not as its own
        // (nonexistent) declaration (1.0.26).
        let use_line = source.lines().position(|line| {
            let code = line.split('#').next().unwrap_or("");
            if code.trim_start().starts_with(&format!("fn {name}"))
                || code.trim_start().starts_with(&format!("label {name}"))
            {
                return false;
            }
            match code.bytes().position(|b| b == b'=') {
                Some(eq) => {
                    let spans = token_spans(code);
                    let opcode_end = spans
                        .iter()
                        .copied()
                        .find(|(start, _)| *start > eq)
                        .map(|(_, end)| end);
                    match opcode_end {
                        Some(opcode_end) => spans.iter().any(|(start, end)| {
                            *start >= opcode_end && &code[*start..*end] == name
                        }),
                        None => false,
                    }
                }
                None => code
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .any(|t| t == name),
            }
        });
        let candidates: Vec<&str> = declared.iter().map(|d| d.as_str()).collect();
        if let (Some((candidate, dist, unique)), Some(idx)) = (closest(name, &candidates), use_line)
        {
            let line = idx + 1;
            if dist <= 3 {
                if let Some(old) = source_line(source, line) {
                    if unique {
                        if let Some(new) = replace_operand_token(&old, name, candidate) {
                            let patched = with_replaced_line(source, line, &new);
                            let verified = patch_verified(&patched, diag);
                            let apply = dist <= 2 && verified;
                            patches.push(Patch {
                                kind,
                                description: format!(
                                    "unknown {what} `{name}`; the only close declared \
                                     {what} is `{candidate}` (edit distance {dist}){}",
                                    if apply {
                                        "; applied after verification"
                                    } else {
                                        ""
                                    }
                                ),
                                line: Some(line),
                                before: Some(old),
                                after: Some(new),
                                applied: apply,
                                verified,
                            });
                            if apply {
                                return (patches, Some(patched));
                            }
                            return (patches, None);
                        }
                    } else {
                        let tied: Vec<&str> = candidates
                            .iter()
                            .copied()
                            .filter(|c| edit_distance(name, c) == dist)
                            .take(4)
                            .collect();
                        for candidate in tied {
                            if let Some(new) = replace_operand_token(&old, name, candidate) {
                                let patched = with_replaced_line(source, line, &new);
                                patches.push(Patch {
                                    kind,
                                    description: format!(
                                        "unknown {what} `{name}`; `{candidate}` is one of \
                                         several equally close declared {what}s — \
                                         ambiguous, so repair does not choose"
                                    ),
                                    line: Some(line),
                                    before: Some(old.clone()),
                                    after: Some(new),
                                    applied: false,
                                    verified: patch_verified(&patched, diag),
                                });
                            }
                        }
                        return (patches, None);
                    }
                }
            }
        }
        patches.push(Patch {
            kind: "manual",
            description: format!(
                "unknown {what} `{name}`; no close declared {what} in this \
                 program (repair does not invent declarations)"
            ),
            line: use_line.map(|i| i + 1),
            before: use_line.and_then(|i| source_line(source, i + 1)),
            after: None,
            applied: false,
            verified: false,
        });
        return (patches, None);
    }

    // Out-of-range limit: suggest clamping to the allowed maximum.
    if message.contains("max_call_depth") || message.contains("call_depth") {
        patches.push(Patch {
            kind: "clamp_limit",
            description: "set `limit call_depth N` with N in 1..=256 (default 64), \
                          or make the recursion shallower"
                .into(),
            line: diag.line,
            before: None,
            after: Some("limit call_depth 256".into()),
            applied: false,
            verified: false,
        });
        return (patches, None);
    }
    if message.contains("call_budget") {
        patches.push(Patch {
            kind: "clamp_limit",
            description: "set `limit call_budget N` with N in 1..=1000000 (default 10000), \
                          or reduce the total number of calls"
                .into(),
            line: diag.line,
            before: None,
            after: Some("limit call_budget 1000000".into()),
            applied: false,
            verified: false,
        });
        return (patches, None);
    }

    // Anything else: the diagnostic hint is the suggestion.
    patches.push(Patch {
        kind: "manual",
        description: diag
            .hint
            .clone()
            .unwrap_or_else(|| "no automatic repair is known for this error".into()),
        line: diag.line,
        before: diag.line.and_then(|l| source_line(source, l)),
        after: None,
        applied: false,
        verified: false,
    });
    (patches, None)
}

/// Run the repair loop with the default capability policy: repair
/// never adds a capability without explicit approval (PMD-002).
/// Use [`repair_source_with_policy`] to approve escalation.
pub fn repair_source(source: &str, max_rounds: usize) -> RepairReport {
    repair_source_with_policy(source, max_rounds, &RepairPolicy::default())
}

/// Run the repair loop over `.pds` source under a capability
/// policy: assemble + verify, and on failure derive patches, apply
/// at most one safe patch, and repeat, up to `max_rounds` rounds
/// (clamped to 1..=32). Stops early when the program verifies and
/// satisfies the policy, when no safe patch exists, or when a
/// patch fails to change the error (no-progress guard). The policy
/// is checked before and after every applied patch and on the
/// final source; every capability decision lands in the report's
/// audit trail.
pub fn repair_source_with_policy(
    source: &str,
    max_rounds: usize,
    policy: &RepairPolicy,
) -> RepairReport {
    let max_rounds = max_rounds.clamp(1, 32);
    let mut current = source.to_string();
    let mut steps: Vec<RepairStep> = Vec::new();
    let mut audit: Vec<AuditTrailEntry> = vec![AuditTrailEntry {
        round: 0,
        action: "policy",
        capability: None,
        decision: "info",
        reason: format!(
            "repair capability policy: allow={}, deny=[{}], \
             allow_capability_escalation={}",
            match &policy.allow {
                Some(allow) => format!("[{}]", allow.join(", ")),
                None => "any (with approval)".to_string(),
            },
            policy.deny.join(", "),
            policy.allow_capability_escalation
        ),
    }];
    let mut last_error: Option<String> = None;

    // Finish helper: policy-check the final source and build the
    // report. A verifying program that violates the policy is not
    // `ok` — repair must not launder a denied capability.
    let finish = |ok: bool,
                  current: String,
                  steps: Vec<RepairStep>,
                  mut audit: Vec<AuditTrailEntry>,
                  final_diagnostic: Option<Diagnostic>,
                  frames: Option<usize>|
     -> RepairReport {
        let violations = policy.violations(&declared_capabilities(&current));
        for violation in &violations {
            audit.push(AuditTrailEntry {
                round: steps.len(),
                action: "policy_violation",
                capability: None,
                decision: "violation",
                reason: violation.clone(),
            });
        }
        let (ok, final_diagnostic, frames) = if ok && !violations.is_empty() {
            (
                false,
                Some(Diagnostic {
                    code: "PMD_POLICY",
                    message: format!("capability policy violation: {}", violations.join("; ")),
                    frame: None,
                    line: None,
                    hint: Some(
                        "remove the denied/non-allowed capability declaration, \
                         or change the repair policy (--allow/--deny)"
                            .into(),
                    ),
                }),
                None,
            )
        } else {
            (ok, final_diagnostic, frames)
        };
        if ok {
            audit.push(AuditTrailEntry {
                round: steps.len(),
                action: "verified",
                capability: None,
                decision: "info",
                reason: format!(
                    "final program verifies and declares [{}] within policy",
                    declared_capabilities(&current).join(", ")
                ),
            });
        }
        RepairReport {
            ok,
            max_rounds,
            repaired_source: current,
            steps,
            audit_trail: audit,
            policy_violations: violations,
            final_diagnostic,
            frames,
        }
    };

    for round in 1..=max_rounds {
        match assemble(&current) {
            Ok(prog) => {
                return finish(true, current, steps, audit, None, Some(prog.frames.len()));
            }
            Err(message) => {
                let diag = diagnose_error(&message);
                let (patches, patched) = patches_for(&current, &diag, policy, round, &mut audit);
                steps.push(RepairStep {
                    round,
                    diagnostic: diag.clone(),
                    patches,
                });
                match patched {
                    Some(next) if last_error.as_deref() != Some(message.as_str()) => {
                        // Policy check after the patch, before the
                        // next round builds on it.
                        let violations = policy.violations(&declared_capabilities(&next));
                        if !violations.is_empty() {
                            return finish(false, next, steps, audit, Some(diag), None);
                        }
                        last_error = Some(message);
                        current = next;
                    }
                    _ => {
                        return finish(false, current, steps, audit, Some(diag), None);
                    }
                }
            }
        }
    }
    // Rounds exhausted: one last check so a final applied patch that
    // fixed everything still counts as success.
    match assemble(&current) {
        Ok(prog) => finish(true, current, steps, audit, None, Some(prog.frames.len())),
        Err(message) => finish(
            false,
            current,
            steps,
            audit,
            Some(diagnose_error(&message)),
            None,
        ),
    }
}

// ---------------------------------------------------------------------
// 2. Capability audit
// ---------------------------------------------------------------------

/// Policy for [`audit_program`]: an optional allow-list (anything
/// declared or used outside it is a violation), a deny-list, and
/// whether declared-but-unused capabilities fail the audit.
#[derive(Clone, Debug, Default)]
pub struct AuditPolicy {
    pub allow: Option<Vec<String>>,
    pub deny: Vec<String>,
    pub fail_on_unused: bool,
}

/// One frame that touches the outside world.
#[derive(Clone, Debug)]
pub struct EffectSite {
    pub frame: usize,
    pub op: &'static str,
    pub capability: &'static str,
    /// File path literal / FFI `library:symbol` / handler note, when
    /// statically known.
    pub detail: Option<String>,
}

#[derive(Clone, Debug)]
pub struct AuditReport {
    pub frames: usize,
    pub declared: Vec<String>,
    pub used: Vec<String>,
    /// Declared but no frame uses them (least-privilege warning).
    pub unused_declared: Vec<String>,
    /// Used by a frame but not declared (only possible for a `.pd`
    /// that was never verified; assembled source cannot do this).
    pub missing: Vec<String>,
    pub effects: Vec<EffectSite>,
    pub ffi_libraries: Vec<String>,
    pub violations: Vec<String>,
    pub warnings: Vec<String>,
}

impl AuditReport {
    pub fn passed(&self) -> bool {
        self.violations.is_empty()
    }

    pub fn to_json(&self) -> JsonValue {
        let effects: Vec<JsonValue> = self
            .effects
            .iter()
            .map(|e| {
                let mut fields = vec![
                    ("frame", num(e.frame as u64)),
                    ("op", text(e.op)),
                    ("capability", text(e.capability)),
                ];
                if let Some(detail) = &e.detail {
                    fields.push(("detail", text(detail.clone())));
                }
                obj(fields)
            })
            .collect();
        obj(vec![
            ("ok", JsonValue::Bool(self.passed())),
            ("verdict", text(if self.passed() { "pass" } else { "fail" })),
            ("frames", num(self.frames as u64)),
            ("declared", str_arr(&self.declared)),
            ("used", str_arr(&self.used)),
            ("unusedDeclared", str_arr(&self.unused_declared)),
            ("missing", str_arr(&self.missing)),
            ("effects", JsonValue::Arr(effects)),
            ("ffiLibraries", str_arr(&self.ffi_libraries)),
            ("violations", str_arr(&self.violations)),
            ("warnings", str_arr(&self.warnings)),
        ])
    }

    pub fn to_human(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "audit: {} frames, declared [{}], used [{}]\n",
            self.frames,
            self.declared.join(", "),
            self.used.join(", ")
        ));
        if !self.unused_declared.is_empty() {
            out.push_str(&format!(
                "  unused declared: [{}] (least privilege: drop them)\n",
                self.unused_declared.join(", ")
            ));
        }
        if !self.missing.is_empty() {
            out.push_str(&format!(
                "  MISSING declarations: [{}] (frames use them; the verifier would reject this program)\n",
                self.missing.join(", ")
            ));
        }
        for effect in &self.effects {
            out.push_str(&format!(
                "  frame {}: {} ({}){}\n",
                effect.frame,
                effect.op,
                effect.capability,
                effect
                    .detail
                    .as_ref()
                    .map(|d| format!(" — {d}"))
                    .unwrap_or_default()
            ));
        }
        for warning in &self.warnings {
            out.push_str(&format!("  warning: {warning}\n"));
        }
        for violation in &self.violations {
            out.push_str(&format!("  VIOLATION: {violation}\n"));
        }
        out.push_str(&format!(
            "verdict: {}\n",
            if self.passed() { "pass" } else { "FAIL" }
        ));
        out
    }
}

/// The string literal a frame's operand refers to, when the operand
/// is a `const_str` frame (e.g. a literal file path).
fn const_str_operand(prog: &Program, operand: i32) -> Option<String> {
    let frame = prog.frames.get(operand as usize)?;
    if frame.op != Op::ConstStr {
        return None;
    }
    let bytes = prog.strings.get(frame.imm as usize)?;
    String::from_utf8(bytes.clone()).ok()
}

/// Audit a program's capabilities and effect sites against a policy.
/// Works on unverified programs too (a decoded `.pd`), reporting
/// used-but-undeclared capabilities instead of failing.
pub fn audit_program(prog: &Program, policy: &AuditPolicy) -> AuditReport {
    let mut used_mask: u64 = 0;
    let mut effects: Vec<EffectSite> = Vec::new();
    let mut ffi_libraries: Vec<String> = Vec::new();
    for (pc, frame) in prog.frames.iter().enumerate() {
        let need = frame.op.required_cap();
        if need == 0 {
            continue;
        }
        used_mask |= need;
        let capability = cap::names(need).first().copied().unwrap_or("");
        let detail = match frame.op {
            Op::FileReadStr | Op::FileWriteStr | Op::FileAppendStr | Op::FileExists => {
                const_str_operand(prog, frame.a).map(|p| format!("path {p:?}"))
            }
            Op::FfiCallI64 | Op::FfiCallStr => prog
                .strings
                .get(frame.imm as usize)
                .and_then(|spec| parse_ffi_spec(spec).ok())
                .map(|spec| {
                    if !ffi_libraries.contains(&spec.library) {
                        ffi_libraries.push(spec.library.clone());
                    }
                    format!("{}:{}", spec.library, spec.symbol)
                }),
            _ => None,
        };
        effects.push(EffectSite {
            frame: pc,
            op: frame.op.name(),
            capability,
            detail,
        });
    }
    // `net` has no opcode: it is used by being an HTTP handler
    // (`fn handle(str, str, str, str, str) -> str` under `pmd serve`).
    let has_handler = prog.functions.iter().any(|f| {
        prog.function_name(f) == "handle"
            && f.params.len() == 5
            && f.params.iter().all(|l| *l == Lane::Str)
            && f.ret == Lane::Str
    });
    if has_handler && prog.caps & cap::NET != 0 {
        used_mask |= cap::NET;
        effects.push(EffectSite {
            frame: prog
                .functions
                .iter()
                .find(|f| prog.function_name(f) == "handle")
                .map(|f| f.entry as usize)
                .unwrap_or(0),
            op: "http_handler",
            capability: "net",
            detail: Some("fn handle is the pmd serve request handler".into()),
        });
        effects.sort_by_key(|e| e.frame);
    }

    let declared = cap_name_list(prog.caps);
    let used = cap_name_list(used_mask);
    let unused_declared = cap_name_list(prog.caps & !used_mask);
    let missing = cap_name_list(used_mask & !prog.caps);

    let mut violations: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    if !missing.is_empty() {
        violations.push(format!(
            "capabilities used but not declared: [{}]",
            missing.join(", ")
        ));
    }
    if let Some(allow) = &policy.allow {
        let allow_mask = cap_mask(allow);
        for name in cap_name_list((prog.caps | used_mask) & !allow_mask) {
            violations.push(format!(
                "capability {name} is declared/used but not in the allow list [{}]",
                allow.join(", ")
            ));
        }
    }
    let deny_mask = cap_mask(&policy.deny);
    for name in cap_name_list((prog.caps | used_mask) & deny_mask) {
        violations.push(format!("capability {name} is on the deny list"));
    }
    if !unused_declared.is_empty() {
        let message = format!(
            "declared but unused capabilities: [{}]",
            unused_declared.join(", ")
        );
        if policy.fail_on_unused {
            violations.push(message);
        } else {
            warnings.push(message);
        }
    }
    if used_mask & cap::FFI != 0 {
        warnings.push(
            "ffi is full native-code trust (dlopen/dlsym); only run this program \
             if you would run native code from the same source"
                .into(),
        );
    }

    AuditReport {
        frames: prog.frames.len(),
        declared,
        used,
        unused_declared,
        missing,
        effects,
        ffi_libraries,
        violations,
        warnings,
    }
}

// ---------------------------------------------------------------------
// 3. Semantic fingerprint + diff
// ---------------------------------------------------------------------

/// Which segment a frame belongs to: `main`, or a function's
/// signature (name deliberately excluded from frame hashes so an
/// internal rename does not rewrite every frame hash; the function
/// table in the program fingerprint still carries names).
fn segment_label(prog: &Program, pc: usize) -> String {
    for f in &prog.functions {
        let entry = f.entry as usize;
        if pc >= entry && pc < entry + f.len as usize {
            let params: Vec<&str> = f.params.iter().map(|l| l.name()).collect();
            let captures: Vec<&str> = f.captures.iter().map(|l| l.name()).collect();
            return format!(
                "fn({})->{} captures({})",
                params.join(","),
                f.ret.name(),
                captures.join(",")
            );
        }
    }
    "main".to_string()
}

fn signature_of(prog: &Program, f: &crate::FunctionDesc) -> String {
    let params: Vec<&str> = f.params.iter().map(|l| l.name()).collect();
    let captures: Vec<&str> = f.captures.iter().map(|l| l.name()).collect();
    let mut sig = format!(
        "{}({}) -> {}",
        prog.function_name(f),
        params.join(", "),
        f.ret.name()
    );
    if !captures.is_empty() {
        sig.push_str(&format!(" captures({})", captures.join(", ")));
    }
    sig
}

/// Canonical per-frame hashes. Each frame hash covers its opcode,
/// its segment signature, the hashes of the frames it reads
/// (Merkle-style through the SSA graph), and the *resolved* meaning
/// of its immediate (constant value, string bytes, arena descriptor,
/// callee signature, global identity, FFI spec, jump distance).
/// Comments, source lines, SSA names, and constant/string pool
/// ordering therefore do not affect the hashes; changing any value,
/// operand, or effect does.
pub fn frame_hashes(prog: &Program) -> Vec<String> {
    let mut hashes: Vec<String> = Vec::with_capacity(prog.frames.len());
    for (pc, frame) in prog.frames.iter().enumerate() {
        let mut input: Vec<u8> = Vec::new();
        let mut push = |bytes: &[u8]| {
            input.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
            input.extend_from_slice(bytes);
        };
        push(b"pmd-frame-v1");
        push(segment_label(prog, pc).as_bytes());
        push(&[frame.op.code()]);
        // Operand references: hash of the defining frame. A missing
        // or forward reference (unverified .pd) hashes as a marker
        // with the raw index so the fingerprint stays deterministic.
        let operand = |idx: i32, hashes: &[String]| -> String {
            if idx >= 0 && (idx as usize) < hashes.len() {
                hashes[idx as usize].clone()
            } else if idx == -1 {
                "none".to_string()
            } else {
                format!("ref:{idx}")
            }
        };
        let no_a = matches!(
            frame.op,
            Op::ConstF64
                | Op::ConstI64
                | Op::ConstBool
                | Op::ConstStr
                | Op::ConstBytes
                | Op::LoadArena
                | Op::Param
                | Op::Capture
                | Op::LoopEnd
                | Op::LoopIndex
                | Op::JsonNull
                | Op::TimeNowMs
                | Op::RandomNextI64
                | Op::RandomF64
                | Op::GlobalGet
        );
        if !no_a {
            push(operand(frame.a, &hashes).as_bytes());
        }
        if frame.b != -1 {
            push(operand(frame.b, &hashes).as_bytes());
        }
        // Immediate meaning.
        match frame.op {
            Op::ConstF64 | Op::ConstI64 => {
                let bits = prog.consts.get(frame.imm as usize).copied().unwrap_or(0);
                push(&bits.to_be_bytes());
            }
            Op::ConstStr | Op::ConstBytes | Op::FfiCallI64 | Op::FfiCallStr => {
                let bytes = prog
                    .strings
                    .get(frame.imm as usize)
                    .map(|s| s.as_slice())
                    .unwrap_or(&[]);
                push(bytes);
            }
            Op::LoadArena => {
                if let Some(arena) = prog.arenas.get(frame.imm as usize) {
                    push(
                        format!(
                            "arena:{}:{}:{}:{}",
                            arena.count, arena.kind, arena.gen, arena.gen_param
                        )
                        .as_bytes(),
                    );
                } else {
                    push(format!("arena:{}", frame.imm).as_bytes());
                }
            }
            Op::Call | Op::ClosureNew => {
                if let Some(callee) = prog.functions.get(frame.imm as usize) {
                    push(signature_of(prog, callee).as_bytes());
                } else {
                    push(format!("fn:{}", frame.imm).as_bytes());
                }
            }
            Op::GlobalGet | Op::GlobalSet => {
                if let Some(global) = prog.globals.get(frame.imm as usize) {
                    let init = if global.lane == Lane::Str {
                        prog.strings
                            .get(global.init_str_idx as usize)
                            .map(|s| String::from_utf8_lossy(s).to_string())
                            .unwrap_or_default()
                    } else {
                        global.init_bits.to_string()
                    };
                    push(
                        format!(
                            "global:{}:{}:{}:{init}",
                            prog.global_name(global),
                            global.lane.name(),
                            global.is_const
                        )
                        .as_bytes(),
                    );
                } else {
                    push(format!("global:{}", frame.imm).as_bytes());
                }
            }
            Op::JumpIfFalse | Op::LoopStart => {
                push(format!("fwd:{}", frame.imm as i64 - pc as i64).as_bytes());
            }
            Op::LoopEnd => {
                push(format!("back:{}", pc as i64 - frame.imm as i64).as_bytes());
            }
            Op::Select
            | Op::StrSlice
            | Op::BytesSlice
            | Op::ArrayI64Set
            | Op::ArrayF64Set
            | Op::JsonSet => {
                push(operand(frame.imm, &hashes).as_bytes());
            }
            _ => {
                push(format!("imm:{}", frame.imm).as_bytes());
            }
        }
        hashes.push(sha256_hex(&input));
    }
    hashes
}

/// Canonical fingerprint of a whole program: SHA-256 over the
/// capability mask, call limits, arenas, globals, function table
/// (name + signature + ordered body frame hashes), and the ordered
/// main frame hashes. Two programs with the same fingerprint have
/// the same frame graph, effects, and limits; source formatting,
/// comments, and SSA naming are invisible to it.
pub fn fingerprint(prog: &Program) -> String {
    let hashes = frame_hashes(prog);
    let mut input: Vec<u8> = Vec::new();
    let mut push = |bytes: &[u8]| {
        input.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
        input.extend_from_slice(bytes);
    };
    push(b"pmd-program-v1");
    push(&prog.caps.to_be_bytes());
    push(&prog.max_call_depth.to_be_bytes());
    push(&prog.call_budget.to_be_bytes());
    for arena in &prog.arenas {
        push(
            format!(
                "arena:{}:{}:{}:{}",
                arena.count, arena.kind, arena.gen, arena.gen_param
            )
            .as_bytes(),
        );
    }
    for global in &prog.globals {
        let init = if global.lane == Lane::Str {
            prog.strings
                .get(global.init_str_idx as usize)
                .map(|s| String::from_utf8_lossy(s).to_string())
                .unwrap_or_default()
        } else {
            global.init_bits.to_string()
        };
        push(
            format!(
                "global:{}:{}:{}:{init}",
                prog.global_name(global),
                global.lane.name(),
                global.is_const
            )
            .as_bytes(),
        );
    }
    for f in &prog.functions {
        push(signature_of(prog, f).as_bytes());
        let entry = f.entry as usize;
        let end = (entry + f.len as usize).min(hashes.len());
        for hash in &hashes[entry.min(end)..end] {
            push(hash.as_bytes());
        }
    }
    push(b"main");
    for hash in hashes.iter().skip(prog.main_entry.min(hashes.len())) {
        push(hash.as_bytes());
    }
    sha256_hex(&input)
}

#[derive(Clone, Debug)]
pub struct DiffReport {
    pub fingerprint_a: String,
    pub fingerprint_b: String,
    pub identical: bool,
    pub frames_a: usize,
    pub frames_b: usize,
    /// (op, count in a, count in b) for opcodes whose count changed.
    pub opcode_delta: Vec<(String, usize, usize)>,
    pub capabilities_added: Vec<String>,
    pub capabilities_removed: Vec<String>,
    pub functions_added: Vec<String>,
    pub functions_removed: Vec<String>,
    /// `name: old signature -> new signature`.
    pub signatures_changed: Vec<String>,
    pub globals_added: Vec<String>,
    pub globals_removed: Vec<String>,
    /// (op, short hash) of frames present in b but not a (multiset).
    pub frames_added: Vec<(String, String)>,
    pub frames_removed: Vec<(String, String)>,
    pub limits_changed: Vec<String>,
    /// Potential behavior changes a reviewer should look at.
    pub behavior_risks: Vec<String>,
}

impl DiffReport {
    pub fn to_json(&self) -> JsonValue {
        let frame_list = |frames: &[(String, String)]| {
            JsonValue::Arr(
                frames
                    .iter()
                    .map(|(op, hash)| {
                        obj(vec![("op", text(op.clone())), ("hash", text(hash.clone()))])
                    })
                    .collect(),
            )
        };
        obj(vec![
            ("ok", JsonValue::Bool(true)),
            ("identical", JsonValue::Bool(self.identical)),
            ("fingerprintA", text(self.fingerprint_a.clone())),
            ("fingerprintB", text(self.fingerprint_b.clone())),
            ("framesA", num(self.frames_a as u64)),
            ("framesB", num(self.frames_b as u64)),
            (
                "opcodeDelta",
                JsonValue::Arr(
                    self.opcode_delta
                        .iter()
                        .map(|(op, a, b)| {
                            obj(vec![
                                ("op", text(op.clone())),
                                ("a", num(*a as u64)),
                                ("b", num(*b as u64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("capabilitiesAdded", str_arr(&self.capabilities_added)),
            ("capabilitiesRemoved", str_arr(&self.capabilities_removed)),
            ("functionsAdded", str_arr(&self.functions_added)),
            ("functionsRemoved", str_arr(&self.functions_removed)),
            ("signaturesChanged", str_arr(&self.signatures_changed)),
            ("globalsAdded", str_arr(&self.globals_added)),
            ("globalsRemoved", str_arr(&self.globals_removed)),
            ("framesAdded", frame_list(&self.frames_added)),
            ("framesRemoved", frame_list(&self.frames_removed)),
            ("limitsChanged", str_arr(&self.limits_changed)),
            ("behaviorRisks", str_arr(&self.behavior_risks)),
        ])
    }

    pub fn to_human(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("fingerprint A: {}\n", self.fingerprint_a));
        out.push_str(&format!("fingerprint B: {}\n", self.fingerprint_b));
        if self.identical {
            out.push_str(&format!(
                "identical: same frame graph, capabilities, signatures, and limits ({} frames)\n",
                self.frames_a
            ));
            return out;
        }
        out.push_str(&format!(
            "frames: {} -> {} (+{} added, -{} removed)\n",
            self.frames_a,
            self.frames_b,
            self.frames_added.len(),
            self.frames_removed.len()
        ));
        for (op, a, b) in &self.opcode_delta {
            out.push_str(&format!("  opcode {op}: {a} -> {b}\n"));
        }
        if !self.capabilities_added.is_empty() {
            out.push_str(&format!(
                "  capabilities added: [{}]\n",
                self.capabilities_added.join(", ")
            ));
        }
        if !self.capabilities_removed.is_empty() {
            out.push_str(&format!(
                "  capabilities removed: [{}]\n",
                self.capabilities_removed.join(", ")
            ));
        }
        for name in &self.functions_added {
            out.push_str(&format!("  function added: {name}\n"));
        }
        for name in &self.functions_removed {
            out.push_str(&format!("  function removed: {name}\n"));
        }
        for change in &self.signatures_changed {
            out.push_str(&format!("  signature changed: {change}\n"));
        }
        for name in &self.globals_added {
            out.push_str(&format!("  global added: {name}\n"));
        }
        for name in &self.globals_removed {
            out.push_str(&format!("  global removed: {name}\n"));
        }
        for change in &self.limits_changed {
            out.push_str(&format!("  limit changed: {change}\n"));
        }
        for (op, hash) in &self.frames_added {
            out.push_str(&format!("  + frame {op} ({hash})\n"));
        }
        for (op, hash) in &self.frames_removed {
            out.push_str(&format!("  - frame {op} ({hash})\n"));
        }
        for risk in &self.behavior_risks {
            out.push_str(&format!("  BEHAVIOR RISK: {risk}\n"));
        }
        out
    }
}

fn opcode_counts(prog: &Program) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for frame in &prog.frames {
        *counts.entry(frame.op.name()).or_insert(0) += 1;
    }
    counts
}

/// Semantic diff of two programs (see [`DiffReport`]). Frame
/// added/removed is a multiset difference over canonical frame
/// hashes, so renaming SSA values or reformatting source produces
/// an empty diff, while changing a constant, an operand, or an
/// effect shows up as the affected frames.
pub fn diff_programs(a: &Program, b: &Program) -> DiffReport {
    let fingerprint_a = fingerprint(a);
    let fingerprint_b = fingerprint(b);
    let identical = fingerprint_a == fingerprint_b;

    let counts_a = opcode_counts(a);
    let counts_b = opcode_counts(b);
    let mut opcode_delta = Vec::new();
    let mut ops: Vec<&str> = counts_a.keys().chain(counts_b.keys()).copied().collect();
    ops.sort_unstable();
    ops.dedup();
    for op in ops {
        let (ca, cb) = (
            counts_a.get(op).copied().unwrap_or(0),
            counts_b.get(op).copied().unwrap_or(0),
        );
        if ca != cb {
            opcode_delta.push((op.to_string(), ca, cb));
        }
    }

    let sigs = |prog: &Program| -> BTreeMap<String, String> {
        prog.functions
            .iter()
            .map(|f| (prog.function_name(f).to_string(), signature_of(prog, f)))
            .collect()
    };
    let (sigs_a, sigs_b) = (sigs(a), sigs(b));
    let functions_added: Vec<String> = sigs_b
        .keys()
        .filter(|name| !sigs_a.contains_key(*name))
        .cloned()
        .collect();
    let functions_removed: Vec<String> = sigs_a
        .keys()
        .filter(|name| !sigs_b.contains_key(*name))
        .cloned()
        .collect();
    let signatures_changed: Vec<String> = sigs_a
        .iter()
        .filter_map(|(name, sig_a)| {
            sigs_b
                .get(name)
                .filter(|sig_b| *sig_b != sig_a)
                .map(|sig_b| format!("{name}: {sig_a} -> {sig_b}"))
        })
        .collect();

    let global_names = |prog: &Program| -> HashSet<String> {
        prog.globals
            .iter()
            .map(|g| prog.global_name(g).to_string())
            .collect()
    };
    let (globals_a, globals_b) = (global_names(a), global_names(b));
    let mut globals_added: Vec<String> = globals_b.difference(&globals_a).cloned().collect();
    let mut globals_removed: Vec<String> = globals_a.difference(&globals_b).cloned().collect();
    globals_added.sort();
    globals_removed.sort();

    // Multiset difference of frame hashes.
    let hashes_a = frame_hashes(a);
    let hashes_b = frame_hashes(b);
    let mut remaining: HashMap<&str, usize> = HashMap::new();
    for hash in &hashes_a {
        *remaining.entry(hash.as_str()).or_insert(0) += 1;
    }
    let mut frames_added = Vec::new();
    for (pc, hash) in hashes_b.iter().enumerate() {
        match remaining.get_mut(hash.as_str()) {
            Some(count) if *count > 0 => *count -= 1,
            _ => frames_added.push((b.frames[pc].op.name().to_string(), hash[..12].to_string())),
        }
    }
    let mut remaining_b: HashMap<&str, usize> = HashMap::new();
    for hash in &hashes_b {
        *remaining_b.entry(hash.as_str()).or_insert(0) += 1;
    }
    let mut frames_removed = Vec::new();
    for (pc, hash) in hashes_a.iter().enumerate() {
        match remaining_b.get_mut(hash.as_str()) {
            Some(count) if *count > 0 => *count -= 1,
            _ => frames_removed.push((a.frames[pc].op.name().to_string(), hash[..12].to_string())),
        }
    }

    let mut limits_changed = Vec::new();
    if a.max_call_depth != b.max_call_depth {
        limits_changed.push(format!(
            "call_depth {} -> {}",
            a.max_call_depth, b.max_call_depth
        ));
    }
    if a.call_budget != b.call_budget {
        limits_changed.push(format!(
            "call_budget {} -> {}",
            a.call_budget, b.call_budget
        ));
    }

    let capabilities_added = cap_name_list(b.caps & !a.caps);
    let capabilities_removed = cap_name_list(a.caps & !b.caps);

    let mut behavior_risks: Vec<String> = Vec::new();
    if !capabilities_added.is_empty() {
        behavior_risks.push(format!(
            "capability widened: [{}] newly granted",
            capabilities_added.join(", ")
        ));
    }
    if !signatures_changed.is_empty() || !functions_removed.is_empty() {
        behavior_risks
            .push("function signature removed/changed: existing callers may break".into());
    }
    let effect_ops = [
        "print_f",
        "print_i",
        "print_str",
        "print_bool",
        "file_read_str",
        "file_write_str",
        "file_append_str",
        "file_exists",
        "time_now_ms",
        "random_seed",
        "random_next_i64",
        "random_range",
        "random_f64",
        "ffi_call_i64",
        "ffi_call_str",
        "global_set",
    ];
    let new_effects: Vec<&str> = opcode_delta
        .iter()
        .filter(|(op, ca, cb)| cb > ca && effect_ops.contains(&op.as_str()))
        .map(|(op, _, _)| op.as_str())
        .collect();
    if !new_effects.is_empty() {
        behavior_risks.push(format!("new effect site(s): {}", new_effects.join(", ")));
    }
    if b.max_call_depth > a.max_call_depth || b.call_budget > a.call_budget {
        behavior_risks.push("call limits raised: deeper/longer recursion now allowed".into());
    }
    if !identical && behavior_risks.is_empty() {
        behavior_risks.push(
            "frame graph changed without capability/signature/effect changes: \
             computed values or control flow may differ"
                .into(),
        );
    }

    DiffReport {
        fingerprint_a,
        fingerprint_b,
        identical,
        frames_a: a.frames.len(),
        frames_b: b.frames.len(),
        opcode_delta,
        capabilities_added,
        capabilities_removed,
        functions_added,
        functions_removed,
        signatures_changed,
        globals_added,
        globals_removed,
        frames_added,
        frames_removed,
        limits_changed,
        behavior_risks,
    }
}

// ---------------------------------------------------------------------
// 4. Budget estimate
// ---------------------------------------------------------------------

/// Caller-supplied budgets for [`estimate_budget`]; every field is
/// optional, and only set fields produce verdict violations.
#[derive(Clone, Debug, Default)]
pub struct BudgetLimits {
    pub max_frames: Option<u64>,
    pub max_executed_frames: Option<u64>,
    pub max_arena_bytes: Option<u64>,
    pub max_call_depth: Option<u64>,
    pub max_call_budget: Option<u64>,
    /// Fail when an estimate needed for a set budget is unknown
    /// (runtime loop count, recursion, closure target).
    pub strict_unknown: bool,
}

#[derive(Clone, Debug)]
pub struct LoopEstimate {
    pub frame: usize,
    pub segment: String,
    /// Constant iteration count, when statically known.
    pub count: Option<u64>,
    pub body_frames: usize,
    pub nesting: usize,
}

#[derive(Clone, Debug)]
pub struct BudgetReport {
    pub frames: usize,
    pub main_frames: usize,
    pub function_frames: usize,
    pub functions: usize,
    pub call_sites: usize,
    pub recursive_functions: Vec<String>,
    /// Longest static call chain from main; `None` when recursion
    /// makes it data-dependent (then the declared limit bounds it).
    pub static_call_depth: Option<u64>,
    pub declared_call_depth: u32,
    pub declared_call_budget: u32,
    /// Estimated executed frames for one main run, folding constant
    /// loop counts and expanding non-recursive calls. An upper bound
    /// when jumps skip frames; `None` when a component is unknown.
    pub estimated_executed_frames: Option<u64>,
    pub estimated_calls: Option<u64>,
    pub loops: Vec<LoopEstimate>,
    pub arena_bytes: u64,
    pub arena_elements: u64,
    pub string_pool_bytes: u64,
    pub frame_bytes: u64,
    /// Why an estimate is unknown, when it is.
    pub unknowns: Vec<String>,
    pub violations: Vec<String>,
}

impl BudgetReport {
    pub fn passed(&self) -> bool {
        self.violations.is_empty()
    }

    pub fn to_json(&self) -> JsonValue {
        obj(vec![
            ("ok", JsonValue::Bool(self.passed())),
            ("verdict", text(if self.passed() { "pass" } else { "fail" })),
            ("frames", num(self.frames as u64)),
            ("mainFrames", num(self.main_frames as u64)),
            ("functionFrames", num(self.function_frames as u64)),
            ("functions", num(self.functions as u64)),
            ("callSites", num(self.call_sites as u64)),
            ("recursiveFunctions", str_arr(&self.recursive_functions)),
            ("staticCallDepth", opt_num(self.static_call_depth)),
            ("declaredCallDepth", num(self.declared_call_depth as u64)),
            ("declaredCallBudget", num(self.declared_call_budget as u64)),
            (
                "estimatedExecutedFrames",
                opt_num(self.estimated_executed_frames),
            ),
            ("estimatedCalls", opt_num(self.estimated_calls)),
            (
                "loops",
                JsonValue::Arr(
                    self.loops
                        .iter()
                        .map(|l| {
                            obj(vec![
                                ("frame", num(l.frame as u64)),
                                ("segment", text(l.segment.clone())),
                                ("count", opt_num(l.count)),
                                ("bodyFrames", num(l.body_frames as u64)),
                                ("nesting", num(l.nesting as u64)),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("arenaBytes", num(self.arena_bytes)),
            ("arenaElements", num(self.arena_elements)),
            ("stringPoolBytes", num(self.string_pool_bytes)),
            ("frameBytes", num(self.frame_bytes)),
            ("unknowns", str_arr(&self.unknowns)),
            ("violations", str_arr(&self.violations)),
        ])
    }

    pub fn to_human(&self) -> String {
        let show = |v: Option<u64>| v.map(|n| n.to_string()).unwrap_or_else(|| "unknown".into());
        let mut out = String::new();
        out.push_str(&format!(
            "budget: {} frames ({} main + {} in {} function(s)), {} call site(s)\n",
            self.frames, self.main_frames, self.function_frames, self.functions, self.call_sites
        ));
        out.push_str(&format!(
            "  call depth: static {} (declared limit {}), declared call budget {}\n",
            show(self.static_call_depth),
            self.declared_call_depth,
            self.declared_call_budget
        ));
        if !self.recursive_functions.is_empty() {
            out.push_str(&format!(
                "  recursive function(s): {} (depth/calls bounded by the declared limits)\n",
                self.recursive_functions.join(", ")
            ));
        }
        out.push_str(&format!(
            "  estimated executed frames: {}, estimated calls: {}\n",
            show(self.estimated_executed_frames),
            show(self.estimated_calls)
        ));
        for lp in &self.loops {
            out.push_str(&format!(
                "  loop at frame {} in {}: count {}, body {} frame(s), nesting {}\n",
                lp.frame,
                lp.segment,
                show(lp.count),
                lp.body_frames,
                lp.nesting
            ));
        }
        out.push_str(&format!(
            "  memory: arena {} bytes ({} f64 elements), string pool {} bytes, frames {} bytes\n",
            self.arena_bytes, self.arena_elements, self.string_pool_bytes, self.frame_bytes
        ));
        for unknown in &self.unknowns {
            out.push_str(&format!("  unknown: {unknown}\n"));
        }
        for violation in &self.violations {
            out.push_str(&format!("  VIOLATION: {violation}\n"));
        }
        out.push_str(&format!(
            "verdict: {}\n",
            if self.passed() { "pass" } else { "FAIL" }
        ));
        out
    }
}

/// Constant-folded i64 value of each frame, when statically known:
/// `const_i64` plus add/sub/mul/div of constants. Everything else
/// (params, loop_index, calls, ...) is unknown.
fn const_i64_values(prog: &Program) -> Vec<Option<i64>> {
    let mut values: Vec<Option<i64>> = Vec::with_capacity(prog.frames.len());
    for frame in &prog.frames {
        let get = |idx: i32, values: &[Option<i64>]| -> Option<i64> {
            if idx >= 0 {
                values.get(idx as usize).copied().flatten()
            } else {
                None
            }
        };
        let value = match frame.op {
            Op::ConstI64 => prog.consts.get(frame.imm as usize).map(|bits| *bits as i64),
            Op::AddI => match (get(frame.a, &values), get(frame.b, &values)) {
                (Some(x), Some(y)) => x.checked_add(y),
                _ => None,
            },
            Op::SubI => match (get(frame.a, &values), get(frame.b, &values)) {
                (Some(x), Some(y)) => x.checked_sub(y),
                _ => None,
            },
            Op::MulI => match (get(frame.a, &values), get(frame.b, &values)) {
                (Some(x), Some(y)) => x.checked_mul(y),
                _ => None,
            },
            Op::DivI => match (get(frame.a, &values), get(frame.b, &values)) {
                (Some(x), Some(y)) if y != 0 => x.checked_div(y),
                _ => None,
            },
            _ => None,
        };
        values.push(value);
    }
    values
}

struct SegmentEstimate {
    /// Frames executed by this segment alone (calls counted as 1),
    /// with constant loop multipliers folded; `None` if unknown.
    own_executed: Option<u64>,
    /// (callee function index, execution multiplier) per call site.
    call_sites: Vec<(usize, Option<u64>)>,
    /// Closure calls whose target is not statically known.
    closure_calls: usize,
}

/// Estimate the static cost of a program and check it against
/// `limits`. The executed-frame estimate folds constant loop counts
/// (including nested loops and constant arithmetic for the count)
/// and expands non-recursive calls; forward jumps make it an upper
/// bound. Recursion, runtime loop counts, and closure calls make
/// the affected estimate unknown and are listed in `unknowns` —
/// with `strict_unknown`, an unknown estimate that a budget depends
/// on is a violation instead of a pass.
pub fn estimate_budget(prog: &Program, limits: &BudgetLimits) -> BudgetReport {
    let consts = const_i64_values(prog);
    let mut unknowns: Vec<String> = Vec::new();
    let mut loops: Vec<LoopEstimate> = Vec::new();

    // Segments: each function, then main (index == functions.len()).
    let mut segments: Vec<(usize, usize, String)> = prog
        .functions
        .iter()
        .map(|f| {
            (
                f.entry as usize,
                f.entry as usize + f.len as usize,
                prog.function_name(f).to_string(),
            )
        })
        .collect();
    segments.push((prog.main_entry, prog.frames.len(), "main".to_string()));

    let mut estimates: Vec<SegmentEstimate> = Vec::new();
    let mut total_call_sites = 0usize;
    for (start, end, name) in &segments {
        let mut own: Option<u64> = Some(0);
        let mut call_sites: Vec<(usize, Option<u64>)> = Vec::new();
        let mut closure_calls = 0usize;
        // Stack of (loop_end frame, multiplier contribution).
        let mut loop_stack: Vec<(usize, Option<u64>)> = Vec::new();
        for pc in *start..*end {
            let frame = &prog.frames[pc];
            // Current multiplier = product of enclosing loop counts.
            let multiplier: Option<u64> = loop_stack.iter().try_fold(1u64, |acc, (_, count)| {
                count.and_then(|c| acc.checked_mul(c))
            });
            if frame.op == Op::LoopStart {
                let count = consts
                    .get(frame.a as usize)
                    .copied()
                    .flatten()
                    .filter(|c| *c >= 0)
                    .map(|c| c as u64);
                if count.is_none() {
                    unknowns.push(format!(
                        "loop at frame {pc} in {name} has a runtime count \
                         (bounded by 10000000 iterations per entry at run time)"
                    ));
                }
                loops.push(LoopEstimate {
                    frame: pc,
                    segment: name.clone(),
                    count,
                    body_frames: (frame.imm as usize).saturating_sub(pc + 1),
                    nesting: loop_stack.len() + 1,
                });
                // The loop_start frame itself executes once per entry
                // (at the enclosing multiplier), its body `count` times.
                own = match (own, multiplier) {
                    (Some(total), Some(m)) => total.checked_add(m),
                    _ => None,
                };
                loop_stack.push((frame.imm as usize, count));
                continue;
            }
            if frame.op == Op::LoopEnd {
                // loop_end executes once per iteration.
                own = match (own, multiplier) {
                    (Some(total), Some(m)) => total.checked_add(m),
                    _ => None,
                };
                if loop_stack.last().map(|(end, _)| *end) == Some(pc) {
                    loop_stack.pop();
                }
                continue;
            }
            own = match (own, multiplier) {
                (Some(total), Some(m)) => total.checked_add(m),
                _ => None,
            };
            match frame.op {
                Op::Call => {
                    total_call_sites += 1;
                    if frame.imm >= 0 && (frame.imm as usize) < prog.functions.len() {
                        call_sites.push((frame.imm as usize, multiplier));
                    }
                }
                Op::CallClosure => {
                    total_call_sites += 1;
                    closure_calls += 1;
                }
                _ => {}
            }
        }
        if closure_calls > 0 {
            unknowns.push(format!(
                "{name} has {closure_calls} closure call(s) with no static target"
            ));
        }
        estimates.push(SegmentEstimate {
            own_executed: own,
            call_sites,
            closure_calls,
        });
    }

    // Call graph: recursion detection + static depth + expansion.
    let n_fn = prog.functions.len();
    let callees: Vec<Vec<usize>> = estimates[..n_fn]
        .iter()
        .map(|e| e.call_sites.iter().map(|(callee, _)| *callee).collect())
        .collect();
    let mut recursive_functions: Vec<String> = Vec::new();
    for fi in 0..n_fn {
        // fi is recursive when it can reach itself.
        let mut seen: HashSet<usize> = HashSet::new();
        let mut stack: Vec<usize> = callees[fi].clone();
        let mut reaches_self = false;
        while let Some(cur) = stack.pop() {
            if cur == fi {
                reaches_self = true;
                break;
            }
            if seen.insert(cur) {
                stack.extend(callees[cur].iter().copied());
            }
        }
        if reaches_self {
            recursive_functions.push(prog.function_name(&prog.functions[fi]).to_string());
        }
    }

    // Expanded executed frames / calls per segment, memoized;
    // a cycle (recursion) or an unknown component yields None.
    fn expand(
        segment: usize,
        estimates: &[SegmentEstimate],
        memo: &mut HashMap<usize, (Option<u64>, Option<u64>)>,
        visiting: &mut HashSet<usize>,
    ) -> (Option<u64>, Option<u64>) {
        if let Some(done) = memo.get(&segment) {
            return *done;
        }
        if !visiting.insert(segment) {
            return (None, None); // recursion cycle
        }
        let est = &estimates[segment];
        let mut executed = est.own_executed;
        let mut calls: Option<u64> = Some(0);
        if est.closure_calls > 0 {
            executed = None;
            calls = None;
        }
        for (callee, multiplier) in &est.call_sites {
            let (callee_executed, callee_calls) = expand(*callee, estimates, memo, visiting);
            executed = match (executed, multiplier, callee_executed) {
                (Some(total), Some(m), Some(per_call)) => m
                    .checked_mul(per_call)
                    .and_then(|extra| total.checked_add(extra)),
                _ => None,
            };
            calls = match (calls, multiplier, callee_calls) {
                (Some(total), Some(m), Some(per_call)) => m
                    .checked_mul(per_call.saturating_add(1))
                    .and_then(|extra| total.checked_add(extra)),
                _ => None,
            };
        }
        visiting.remove(&segment);
        memo.insert(segment, (executed, calls));
        (executed, calls)
    }
    let mut memo: HashMap<usize, (Option<u64>, Option<u64>)> = HashMap::new();
    let (estimated_executed_frames, estimated_calls) =
        expand(n_fn, &estimates, &mut memo, &mut HashSet::new());
    if !recursive_functions.is_empty() {
        unknowns.push(format!(
            "recursive function(s) {}: executed frames/calls depend on runtime \
             arguments (bounded by limit call_depth {} and call_budget {})",
            recursive_functions.join(", "),
            prog.max_call_depth,
            prog.call_budget
        ));
    }

    // Static call depth from main (None when recursion is reachable).
    fn depth(
        segment: usize,
        estimates: &[SegmentEstimate],
        memo: &mut HashMap<usize, Option<u64>>,
        visiting: &mut HashSet<usize>,
    ) -> Option<u64> {
        if let Some(done) = memo.get(&segment) {
            return *done;
        }
        if !visiting.insert(segment) {
            return None;
        }
        let mut best: Option<u64> = Some(0);
        for (callee, _) in &estimates[segment].call_sites {
            best = match (best, depth(*callee, estimates, memo, visiting)) {
                (Some(cur), Some(d)) => Some(cur.max(d + 1)),
                _ => None,
            };
        }
        if estimates[segment].closure_calls > 0 {
            best = None;
        }
        visiting.remove(&segment);
        memo.insert(segment, best);
        best
    }
    let static_call_depth = depth(n_fn, &estimates, &mut HashMap::new(), &mut HashSet::new());

    let arena_elements: u64 = prog.arenas.iter().map(|a| a.count).sum();
    let arena_bytes = arena_elements.saturating_mul(8);
    let string_pool_bytes: u64 = prog.strings.iter().map(|s| s.len() as u64).sum();
    let frame_bytes = (prog.frames.len() as u64).saturating_mul(16);

    let mut violations: Vec<String> = Vec::new();
    let check =
        |label: &str, value: Option<u64>, max: Option<u64>, violations: &mut Vec<String>| {
            if let Some(max) = max {
                match value {
                    Some(v) if v > max => {
                        violations.push(format!("{label} {v} exceeds budget {max}"));
                    }
                    None if limits.strict_unknown => {
                        violations.push(format!(
                            "{label} is unknown and --strict-unknown is set (budget {max})"
                        ));
                    }
                    _ => {}
                }
            }
        };
    check(
        "frames",
        Some(prog.frames.len() as u64),
        limits.max_frames,
        &mut violations,
    );
    check(
        "estimated executed frames",
        estimated_executed_frames,
        limits.max_executed_frames,
        &mut violations,
    );
    check(
        "arena bytes",
        Some(arena_bytes),
        limits.max_arena_bytes,
        &mut violations,
    );
    check(
        "declared call_depth",
        Some(prog.max_call_depth as u64),
        limits.max_call_depth,
        &mut violations,
    );
    check(
        "declared call_budget",
        Some(prog.call_budget as u64),
        limits.max_call_budget,
        &mut violations,
    );

    BudgetReport {
        frames: prog.frames.len(),
        main_frames: prog.frames.len() - prog.main_entry,
        function_frames: prog.main_entry,
        functions: n_fn,
        call_sites: total_call_sites,
        recursive_functions,
        static_call_depth,
        declared_call_depth: prog.max_call_depth,
        declared_call_budget: prog.call_budget,
        estimated_executed_frames,
        estimated_calls,
        loops,
        arena_bytes,
        arena_elements,
        string_pool_bytes,
        frame_bytes,
        unknowns,
        violations,
    }
}
