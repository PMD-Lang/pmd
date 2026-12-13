//! Proof certificates and deterministic replay recordings (1.0.4).
//!
//! Two agent-facing trust tools built on the 1.0.3 analysis layer:
//!
//! - **Proof certificate** ([`certify`] / [`verify_certificate`]) —
//!   a JSON document stating, for one exact program: its canonical
//!   semantic fingerprint (see `agent::fingerprint`), the SHA-256 of
//!   its encoded `.pd` bytes, frame/function counts, capabilities
//!   declared vs used vs unused, every effect site, the declared
//!   call limits, a static budget summary, the format version, and
//!   the verifier/toolchain version that checked it. The whole
//!   document is sealed with a SHA-256 digest over its canonical
//!   form. Verification is *independent*: the checker re-runs the
//!   verifier on the program it was handed and recomputes every
//!   field, so it never has to trust whoever produced the
//!   certificate. Honest limit: this is a recomputable
//!   proof-carrying certificate, not a cryptographic signature —
//!   anyone can mint a certificate for a program that really
//!   verifies with those capabilities, but nobody can make a
//!   certificate validate for a different program, a widened
//!   capability set, raised limits, or a program the verifier
//!   rejects. That is the property a consumer (CI gate, registry,
//!   another agent) actually needs.
//!
//!   Scope, stated precisely (1.0.15, PMD-013; also embedded in
//!   every certificate as the `scope` object, which verification
//!   recomputes and requires to match exactly): a valid certificate
//!   guarantees only that this exact program (semantic fingerprint
//!   and `.pd` SHA-256) passes the Pmd verifier at the named
//!   `verifierVersion`, declares/uses exactly the listed
//!   capabilities and effect sites, and carries the listed call
//!   limits and budget summary. It does **not** guarantee that the
//!   program is correct, safe, terminates within any wall-clock
//!   bound, or was approved by any trusted party; it is not a
//!   formal proof, not a signature, and not an OS sandbox. The
//!   trusted computing base is the verifier + fingerprint code in
//!   this toolchain version, the SHA-256 implementation, and the
//!   host runtime that later executes the program (capabilities are
//!   a manifest the runtime enforces for its own opcodes; `ffi` and
//!   file paths still run with host-process trust). Certificates
//!   from another toolchain version, with unknown/extra fields, or
//!   with any edited byte fail verification: re-certify with the
//!   current toolchain instead of trusting a stale document.
//!   Since 1.0.23 the certificate also carries `formalEvidence`:
//!   exactly what the core-fragment proof checker (`src/formal.rs`)
//!   recomputes — `proven_core` with a proof digest and step bound
//!   for programs inside the 21-opcode i64/bool core fragment, or
//!   `not_in_core_fragment` with the precise reason and no formal
//!   claim. It never widens the guarantee to the other 95 opcodes,
//!   native AOT code generation, or host memory safety.
//! - **Deterministic replay** ([`make_recording`] /
//!   [`replay_recording`]) — run a program recording every
//!   capability effect in order (clock reads, random draws, file
//!   reads/writes/existence, FFI calls, printed lines; see
//!   `EffectEvent`), sealed with a hash chain over the events plus
//!   the program fingerprint and the observed output. Replay
//!   re-executes the program feeding the recorded outputs back:
//!   the clock and RNG are never read, no file is touched, no FFI
//!   symbol is called. If execution reaches a different effect, a
//!   different input, extra/missing effects, or different output,
//!   replay fails with a `replay divergence:` error naming the
//!   first mismatching effect. Handler invocations (web/Lambda)
//!   are recorded through `call_function_recorded` with the request
//!   arguments as the recorded input. Honest limits: replay is an
//!   interpreter feature (native AOT binaries do not record or
//!   replay), file writes are virtualized during replay (matched
//!   and counted, not performed), and a recording contains whatever
//!   the effects returned — file contents, FFI results — so treat
//!   recordings as sensitive as the data the program touched.

use crate::agent::{
    audit_program, estimate_budget, fingerprint, sha256_hex, AuditPolicy, BudgetLimits,
};
use crate::{
    call_function_recorded, call_function_replay, encode_effect_value, parse_json, run_recorded,
    run_replay, stringify_json, verify_with_bounds, EffectEvent, JsonValue, Program, RecordedRun,
    Value, VERSION, VERSION_MAJOR, VERSION_MINOR,
};

/// Certificate document format identifier.
pub const CERT_FORMAT: &str = "pmd-proof-certificate/1";
/// Recording document format identifier.
pub const RECORDING_FORMAT: &str = "pmd-replay-recording/1";

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn text(s: impl Into<String>) -> JsonValue {
    JsonValue::Str(s.into())
}

fn num(n: u64) -> JsonValue {
    JsonValue::Num(n as f64)
}

fn str_arr(items: &[String]) -> JsonValue {
    JsonValue::Arr(items.iter().cloned().map(text).collect())
}

/// Canonical JSON for digesting: object keys sorted recursively,
/// no insignificant whitespace. Two documents with the same content
/// digest identically regardless of key order in the file.
pub fn canonical_json(value: &JsonValue) -> String {
    match value {
        JsonValue::Obj(pairs) => {
            let mut sorted: Vec<&(String, JsonValue)> = pairs.iter().collect();
            sorted.sort_by(|a, b| a.0.cmp(&b.0));
            let inner: Vec<String> = sorted
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{}:{}",
                        stringify_json(&JsonValue::Str(k.clone())).unwrap_or_default(),
                        canonical_json(v)
                    )
                })
                .collect();
            format!("{{{}}}", inner.join(","))
        }
        JsonValue::Arr(items) => {
            let inner: Vec<String> = items.iter().map(canonical_json).collect();
            format!("[{}]", inner.join(","))
        }
        other => stringify_json(other).unwrap_or_default(),
    }
}

fn digest_of(document: &JsonValue, digest_field: &str) -> String {
    let stripped = match document {
        JsonValue::Obj(pairs) => JsonValue::Obj(
            pairs
                .iter()
                .filter(|(k, _)| k != digest_field)
                .cloned()
                .collect(),
        ),
        other => other.clone(),
    };
    sha256_hex(canonical_json(&stripped).as_bytes())
}

fn seal(document: JsonValue, digest_field: &str) -> JsonValue {
    let digest = digest_of(&document, digest_field);
    match document {
        JsonValue::Obj(mut pairs) => {
            pairs.push((digest_field.to_string(), text(digest)));
            JsonValue::Obj(pairs)
        }
        other => other,
    }
}

// ---------------------------------------------------------------------
// Proof certificate
// ---------------------------------------------------------------------

/// The certificate body for `prog`, without the digest seal. The
/// program must verify; certifying an unverified program is an
/// error, never a certificate with a warning.
fn certificate_body(prog: &Program) -> Result<JsonValue, String> {
    let (_, bounds) = verify_with_bounds(prog)?;
    let bounds_sites: Vec<JsonValue> = bounds
        .sites
        .iter()
        .map(|site| {
            obj(vec![
                ("frame", num(site.frame as u64)),
                ("op", text(site.op)),
                (
                    "status",
                    text(if site.proven_safe {
                        "proven_safe"
                    } else {
                        "runtime_checked"
                    }),
                ),
                (
                    "indexInterval",
                    match site.index_interval {
                        Some((lo, hi)) => JsonValue::Arr(vec![
                            JsonValue::Num(lo as f64),
                            JsonValue::Num(hi as f64),
                        ]),
                        None => JsonValue::Null,
                    },
                ),
                (
                    "length",
                    match site.length {
                        Some(len) => JsonValue::Num(len as f64),
                        None => JsonValue::Null,
                    },
                ),
            ])
        })
        .collect();
    let audit = audit_program(prog, &AuditPolicy::default());
    let budget = estimate_budget(prog, &BudgetLimits::default());
    let effects: Vec<JsonValue> = audit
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
    let functions: Vec<JsonValue> = prog
        .functions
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
                ("frames", num(f.len as u64)),
            ])
        })
        .collect();
    Ok(obj(vec![
        ("format", text(CERT_FORMAT)),
        ("pmdVersion", text(VERSION)),
        ("verifierVersion", text(VERSION)),
        (
            "formatVersion",
            text(format!("{VERSION_MAJOR}.{VERSION_MINOR}")),
        ),
        ("fingerprint", text(fingerprint(prog))),
        ("pdSha256", text(sha256_hex(&prog.encode()))),
        ("pdBytes", num(prog.encode().len() as u64)),
        ("frames", num(prog.frames.len() as u64)),
        (
            "mainFrames",
            num((prog.frames.len() - prog.main_entry) as u64),
        ),
        ("functions", JsonValue::Arr(functions)),
        ("globals", num(prog.globals.len() as u64)),
        ("arenas", num(prog.arenas.len() as u64)),
        ("capabilitiesDeclared", str_arr(&audit.declared)),
        ("capabilitiesUsed", str_arr(&audit.used)),
        ("capabilitiesUnused", str_arr(&audit.unused_declared)),
        ("effectSites", JsonValue::Arr(effects)),
        ("ffiLibraries", str_arr(&audit.ffi_libraries)),
        ("maxCallDepth", num(prog.max_call_depth as u64)),
        ("callBudget", num(prog.call_budget as u64)),
        (
            "budget",
            obj(vec![
                (
                    "estimatedExecutedFrames",
                    match budget.estimated_executed_frames {
                        Some(n) => num(n),
                        None => JsonValue::Null,
                    },
                ),
                (
                    "estimatedCalls",
                    match budget.estimated_calls {
                        Some(n) => num(n),
                        None => JsonValue::Null,
                    },
                ),
                ("arenaBytes", num(budget.arena_bytes)),
                ("unknowns", str_arr(&budget.unknowns)),
            ]),
        ),
        (
            "boundsEvidence",
            obj(vec![
                ("totalAccessSites", num(bounds.total() as u64)),
                ("provenSafe", num(bounds.proven_safe() as u64)),
                ("runtimeChecked", num(bounds.runtime_checked() as u64)),
                ("sites", JsonValue::Arr(bounds_sites)),
                (
                    "method",
                    text(
                        "constant + interval analysis in the verifier at                          verifierVersion; proven_safe sites are in bounds on                          every execution, runtime_checked sites keep their                          runtime bounds check (which always remains enabled)",
                    ),
                ),
            ]),
        ),
        (
            "formalEvidence",
            crate::formal::assess(prog).evidence_json(),
        ),
        (
            "scope",
            obj(vec![
                (
                    "guarantees",
                    JsonValue::Arr(
                        [
                            "the program identified by fingerprint + pdSha256 passes the Pmd verifier at verifierVersion",
                            "capabilitiesDeclared/capabilitiesUsed/effectSites are exactly what the verifier and audit recompute for that program",
                            "maxCallDepth/callBudget and the budget summary are the values declared in / computed from that program",
                            "boundsEvidence is exactly what constant + interval analysis recomputes for that program: proven_safe access sites are in bounds on every execution, runtime_checked sites rely on the runtime bounds check",
                            "formalEvidence is exactly what the core-fragment proof checker recomputes for that program: when its status is proven_core, reference-semantics evaluation of the 21-opcode i64/bool core fragment is never stuck (defined errors only) within the stated step bound; when not_in_core_fragment, no formal guarantee is claimed",
                        ]
                        .iter()
                        .map(|g| text(*g))
                        .collect(),
                    ),
                ),
                (
                    "notGuaranteed",
                    JsonValue::Arr(
                        [
                            "program correctness or business-logic validity",
                            "approval by any trusted party (this is not a cryptographic signature; anyone can certify a program that truly verifies)",
                            "termination or any wall-clock/resource bound beyond the declared call limits",
                            "OS-level sandboxing: file paths and ffi run with host-process trust",
                            "safety of native AOT binaries built from the program (certify the source/.pd, build with the same toolchain)",
                            "whole-program memory safety: boundsEvidence covers the listed access sites only, not every memory operation of the host runtime",
                            "formal soundness beyond the 21-opcode core fragment: the other 95 opcodes, native AOT code generation, and host-runtime memory safety are outside the formal theorem (see formalEvidence status)",
                        ]
                        .iter()
                        .map(|g| text(*g))
                        .collect(),
                    ),
                ),
                (
                    "trustedComputingBase",
                    JsonValue::Arr(
                        [
                            "the Pmd verifier and semantic fingerprint in verifierVersion",
                            "the SHA-256 digest seal (tamper-evidence for the document, not authenticity of the issuer)",
                            "the host runtime/interpreter or native runtime that executes the program",
                            "the core proof checker and reference semantics (src/formal.rs) for formalEvidence, when its status is proven_core",
                        ]
                        .iter()
                        .map(|g| text(*g))
                        .collect(),
                    ),
                ),
                (
                    "assumptions",
                    JsonValue::Arr(
                        [
                            "the verifier is sound for the properties it checks (SSA order, lanes, capabilities, limits, statically proven array bounds)",
                            "runtime bounds/type checks remain enabled for everything not proven statically",
                            "the formal reference semantics models the interpreter on the core fragment (agreement is differential-tested; native AOT output is not covered by the formal theorem)",
                        ]
                        .iter()
                        .map(|g| text(*g))
                        .collect(),
                    ),
                ),
            ]),
        ),
        (
            "claim",
            text(
                "this exact program (fingerprint + pdSha256) passes the Pmd verifier \
                 at verifierVersion, declares exactly capabilitiesDeclared, uses \
                 exactly capabilitiesUsed, and runs under maxCallDepth/callBudget",
            ),
        ),
    ]))
}

/// Issue a proof certificate for a verified program, sealed with a
/// SHA-256 digest over its canonical form.
pub fn certify(prog: &Program) -> Result<JsonValue, String> {
    Ok(seal(certificate_body(prog)?, "digest"))
}

/// Outcome of independently checking a certificate against a
/// program: every field recomputed, every mismatch named.
#[derive(Clone, Debug)]
pub struct CertificateCheck {
    pub ok: bool,
    pub fingerprint: String,
    pub mismatches: Vec<String>,
}

impl CertificateCheck {
    pub fn to_json(&self) -> JsonValue {
        obj(vec![
            ("ok", JsonValue::Bool(self.ok)),
            ("verdict", text(if self.ok { "valid" } else { "INVALID" })),
            ("fingerprint", text(self.fingerprint.clone())),
            ("mismatches", str_arr(&self.mismatches)),
        ])
    }

    pub fn to_human(&self) -> String {
        let mut out = format!(
            "certificate: {} (program fingerprint {})\n",
            if self.ok { "VALID" } else { "INVALID" },
            self.fingerprint
        );
        for mismatch in &self.mismatches {
            out.push_str(&format!("  MISMATCH: {mismatch}\n"));
        }
        out
    }
}

/// Independently verify `certificate` (parsed JSON) against `prog`:
/// the seal must match the document, and every claimed field must
/// match a fresh recomputation from the program itself — including
/// re-running the verifier. The issuer is never trusted.
pub fn verify_certificate(prog: &Program, certificate: &JsonValue) -> CertificateCheck {
    let mut mismatches: Vec<String> = Vec::new();
    let fingerprint_now = fingerprint(prog);

    if certificate.get("format").and_then(|v| v.as_str()) != Some(CERT_FORMAT) {
        mismatches.push(format!(
            "format is {:?}, expected {CERT_FORMAT:?}",
            certificate.get("format").and_then(|v| v.as_str())
        ));
    }
    match certificate.get("digest").and_then(|v| v.as_str()) {
        Some(digest) if digest == digest_of(certificate, "digest") => {}
        Some(_) => mismatches
            .push("digest seal does not match the certificate contents (tampered?)".into()),
        None => mismatches.push("certificate has no digest seal".into()),
    }

    let expected = match certificate_body(prog) {
        Ok(body) => body,
        Err(e) => {
            mismatches.push(format!("program does not verify: {e}"));
            return CertificateCheck {
                ok: false,
                fingerprint: fingerprint_now,
                mismatches,
            };
        }
    };
    // Unknown/extra fields are a mismatch: a certificate is an
    // exact document, not a bag of claims a consumer might read
    // selectively (PMD-013 tamper surface).
    if let (JsonValue::Obj(cert_pairs), JsonValue::Obj(expected_pairs)) = (certificate, &expected) {
        for (key, _) in cert_pairs {
            if key != "digest" && !expected_pairs.iter().any(|(k, _)| k == key) {
                mismatches.push(format!("{key}: unknown field in certificate"));
            }
        }
    }
    if let JsonValue::Obj(expected_pairs) = &expected {
        for (key, want) in expected_pairs {
            // Version fields must match this toolchain exactly
            // (PMD-013): a stale certificate from another verifier
            // version is re-issued, never trusted as-is, because
            // verifier semantics are part of the claim.
            if key == "pmdVersion" || key == "verifierVersion" {
                match certificate.get(key).and_then(|v| v.as_str()) {
                    Some(got) if got == VERSION => {}
                    Some(got) => mismatches.push(format!(
                        "{key}: certificate is from toolchain {got}, this verifier is \
                         {VERSION}; re-certify with the current toolchain"
                    )),
                    None => mismatches.push(format!("{key}: missing from certificate")),
                }
                continue;
            }
            match certificate.get(key) {
                Some(got) if canonical_json(got) == canonical_json(want) => {}
                Some(got) => mismatches.push(format!(
                    "{key}: certificate claims {}, program recomputes {}",
                    canonical_json(got),
                    canonical_json(want)
                )),
                None => mismatches.push(format!("{key}: missing from certificate")),
            }
        }
    }
    CertificateCheck {
        ok: mismatches.is_empty(),
        fingerprint: fingerprint_now,
        mismatches,
    }
}

/// Human-readable certificate summary (the JSON is the artifact;
/// this is for terminal output).
pub fn certificate_human(certificate: &JsonValue) -> String {
    let get_str = |key: &str| {
        certificate
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("?")
            .to_string()
    };
    let get_arr = |key: &str| match certificate.get(key) {
        Some(JsonValue::Arr(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    };
    format!(
        "proof certificate ({})\n  fingerprint: {}\n  pd sha256:   {}\n  frames: {}  verifier: {}\n  capabilities declared [{}] used [{}]\n  bounds: {} access site(s), {} proven safe, {} runtime-checked\n  formal: {} (21-opcode core fragment)\n  limits: call_depth {} call_budget {}\n  digest: {}\n",
        get_str("format"),
        get_str("fingerprint"),
        get_str("pdSha256"),
        certificate
            .get("frames")
            .map(canonical_json)
            .unwrap_or_default(),
        get_str("verifierVersion"),
        get_arr("capabilitiesDeclared"),
        get_arr("capabilitiesUsed"),
        certificate
            .get("boundsEvidence")
            .and_then(|b| b.get("totalAccessSites"))
            .map(canonical_json)
            .unwrap_or_default(),
        certificate
            .get("boundsEvidence")
            .and_then(|b| b.get("provenSafe"))
            .map(canonical_json)
            .unwrap_or_default(),
        certificate
            .get("boundsEvidence")
            .and_then(|b| b.get("runtimeChecked"))
            .map(canonical_json)
            .unwrap_or_default(),
        certificate
            .get("formalEvidence")
            .and_then(|b| b.get("status"))
            .and_then(|v| v.as_str())
            .unwrap_or("?"),
        certificate
            .get("maxCallDepth")
            .map(canonical_json)
            .unwrap_or_default(),
        certificate
            .get("callBudget")
            .map(canonical_json)
            .unwrap_or_default(),
        get_str("digest"),
    )
}

// ---------------------------------------------------------------------
// Deterministic replay recording
// ---------------------------------------------------------------------

fn event_json(event: &EffectEvent, chain: &str) -> JsonValue {
    obj(vec![
        ("seq", num(event.seq)),
        ("frame", num(event.frame as u64)),
        ("op", text(event.op.clone())),
        ("input", event.input.clone()),
        ("output", event.output.clone()),
        ("chain", text(chain)),
    ])
}

/// Hash chain over the event log: each link covers the previous
/// link plus the canonical event, so editing, reordering, dropping,
/// or inserting an event breaks every later link.
fn event_chains(fingerprint: &str, events: &[EffectEvent]) -> Vec<String> {
    let mut chain = sha256_hex(format!("pmd-replay-v1:{fingerprint}").as_bytes());
    let mut out = Vec::with_capacity(events.len());
    for event in events {
        let canonical = canonical_json(&obj(vec![
            ("seq", num(event.seq)),
            ("frame", num(event.frame as u64)),
            ("op", text(event.op.clone())),
            ("input", event.input.clone()),
            ("output", event.output.clone()),
        ]));
        chain = sha256_hex(format!("{chain}:{canonical}").as_bytes());
        out.push(chain.clone());
    }
    out
}

fn recording_document(prog: &Program, entry: JsonValue, run: &RecordedRun) -> JsonValue {
    let fp = fingerprint(prog);
    let chains = event_chains(&fp, &run.events);
    let events: Vec<JsonValue> = run
        .events
        .iter()
        .zip(chains.iter())
        .map(|(event, chain)| event_json(event, chain))
        .collect();
    seal(
        obj(vec![
            ("format", text(RECORDING_FORMAT)),
            ("pmdVersion", text(VERSION)),
            ("fingerprint", text(fp)),
            ("entry", entry),
            ("events", JsonValue::Arr(events)),
            (
                "finalChain",
                text(chains.last().cloned().unwrap_or_else(|| {
                    sha256_hex(format!("pmd-replay-v1:{}", fingerprint(prog)).as_bytes())
                })),
            ),
            ("lines", str_arr(&run.lines)),
            (
                "last",
                match &run.last {
                    Some(v) => encode_effect_value(v),
                    None => JsonValue::Null,
                },
            ),
            (
                "error",
                match &run.error {
                    Some(e) => text(e.clone()),
                    None => JsonValue::Null,
                },
            ),
        ]),
        "digest",
    )
}

/// Record a `main` run of `prog` as a replay recording document.
/// Returns the document and the run itself (printed lines / error),
/// so callers can show what the program did while recording it.
pub fn make_recording(prog: &Program) -> (JsonValue, RecordedRun) {
    let run = run_recorded(prog);
    let document = recording_document(prog, obj(vec![("kind", text("main"))]), &run);
    (document, run)
}

/// Record one handler/function invocation (the request `args` are
/// the recorded input; the return value is the recorded output).
pub fn make_call_recording(
    prog: &Program,
    function: &str,
    args: &[Value],
) -> (JsonValue, RecordedRun) {
    let run = call_function_recorded(prog, function, args);
    let entry = obj(vec![
        ("kind", text("call")),
        ("function", text(function)),
        (
            "args",
            JsonValue::Arr(args.iter().map(encode_effect_value).collect()),
        ),
    ]);
    let document = recording_document(prog, entry, &run);
    (document, run)
}

fn parse_events(recording: &JsonValue) -> Result<Vec<EffectEvent>, String> {
    let Some(JsonValue::Arr(items)) = recording.get("events") else {
        return Err("recording has no events array".into());
    };
    let mut events = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let seq = match item.get("seq") {
            Some(JsonValue::Num(n)) => *n as u64,
            _ => return Err(format!("event {i}: missing numeric seq")),
        };
        let frame = match item.get("frame") {
            Some(JsonValue::Num(n)) => *n as usize,
            _ => return Err(format!("event {i}: missing numeric frame")),
        };
        let op = item
            .get("op")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("event {i}: missing op"))?
            .to_string();
        events.push(EffectEvent {
            seq,
            frame,
            op,
            input: item.get("input").cloned().unwrap_or(JsonValue::Null),
            output: item.get("output").cloned().unwrap_or(JsonValue::Null),
        });
    }
    Ok(events)
}

/// Outcome of replaying a recording against a program.
#[derive(Clone, Debug)]
pub struct ReplayCheck {
    pub ok: bool,
    pub events: usize,
    pub lines: Vec<String>,
    pub last: Option<Value>,
    pub error: Option<String>,
    pub mismatches: Vec<String>,
}

impl ReplayCheck {
    pub fn to_json(&self) -> JsonValue {
        obj(vec![
            ("ok", JsonValue::Bool(self.ok)),
            (
                "verdict",
                text(if self.ok { "replayed" } else { "DIVERGED" }),
            ),
            ("events", num(self.events as u64)),
            ("lines", str_arr(&self.lines)),
            (
                "last",
                match &self.last {
                    Some(v) => encode_effect_value(v),
                    None => JsonValue::Null,
                },
            ),
            (
                "error",
                match &self.error {
                    Some(e) => text(e.clone()),
                    None => JsonValue::Null,
                },
            ),
            ("mismatches", str_arr(&self.mismatches)),
        ])
    }

    pub fn to_human(&self) -> String {
        let mut out = format!(
            "replay: {} ({} effect(s) replayed)\n",
            if self.ok {
                "OK — identical"
            } else {
                "DIVERGED"
            },
            self.events
        );
        for line in &self.lines {
            out.push_str(&format!("  {line}\n"));
        }
        if let Some(error) = &self.error {
            out.push_str(&format!("  program error (as recorded): {error}\n"));
        }
        for mismatch in &self.mismatches {
            out.push_str(&format!("  MISMATCH: {mismatch}\n"));
        }
        out
    }
}

/// Replay `recording` against `prog`: seal, fingerprint, and hash
/// chain are checked first, then the program is re-executed with
/// recorded effect outputs fed back (no clock/RNG/file/FFI access),
/// and the reproduced lines / last value / error are compared with
/// the recording. Every divergence is named.
pub fn replay_recording(prog: &Program, recording: &JsonValue) -> ReplayCheck {
    let mut mismatches: Vec<String> = Vec::new();
    let fp = fingerprint(prog);

    if recording.get("format").and_then(|v| v.as_str()) != Some(RECORDING_FORMAT) {
        mismatches.push(format!(
            "format is {:?}, expected {RECORDING_FORMAT:?}",
            recording.get("format").and_then(|v| v.as_str())
        ));
    }
    match recording.get("digest").and_then(|v| v.as_str()) {
        Some(digest) if digest == digest_of(recording, "digest") => {}
        Some(_) => {
            mismatches.push("digest seal does not match the recording contents (tampered?)".into())
        }
        None => mismatches.push("recording has no digest seal".into()),
    }
    if recording.get("fingerprint").and_then(|v| v.as_str()) != Some(fp.as_str()) {
        mismatches.push(format!(
            "fingerprint: recording is for {}, program recomputes {fp}",
            recording
                .get("fingerprint")
                .and_then(|v| v.as_str())
                .unwrap_or("<missing>")
        ));
    }
    let events = match parse_events(recording) {
        Ok(events) => events,
        Err(e) => {
            mismatches.push(e);
            return ReplayCheck {
                ok: false,
                events: 0,
                lines: Vec::new(),
                last: None,
                error: None,
                mismatches,
            };
        }
    };
    // Hash chain: recomputed from the recorded fingerprint so a
    // recording replayed against the wrong program still reports
    // chain integrity separately from the fingerprint mismatch.
    let recorded_fp = recording
        .get("fingerprint")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let chains = event_chains(&recorded_fp, &events);
    if let Some(JsonValue::Arr(items)) = recording.get("events") {
        for (i, (item, want)) in items.iter().zip(chains.iter()).enumerate() {
            if item.get("chain").and_then(|v| v.as_str()) != Some(want.as_str()) {
                mismatches.push(format!(
                    "event {i}: hash chain link does not match (event edited, reordered, dropped, or inserted?)"
                ));
                break;
            }
        }
    }
    if !mismatches.is_empty() {
        return ReplayCheck {
            ok: false,
            events: events.len(),
            lines: Vec::new(),
            last: None,
            error: None,
            mismatches,
        };
    }

    let entry = recording.get("entry").cloned().unwrap_or(JsonValue::Null);
    let run = match entry.get("kind").and_then(|v| v.as_str()) {
        Some("call") => {
            let function = entry
                .get("function")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mut args: Vec<Value> = Vec::new();
            if let Some(JsonValue::Arr(items)) = entry.get("args") {
                for item in items {
                    match crate::decode_effect_value(item) {
                        Ok(v) => args.push(v),
                        Err(e) => mismatches.push(format!("recorded argument: {e}")),
                    }
                }
            }
            if mismatches.is_empty() {
                call_function_replay(prog, &function, &args, events.clone())
            } else {
                RecordedRun {
                    events: events.clone(),
                    lines: Vec::new(),
                    last: None,
                    error: None,
                }
            }
        }
        _ => run_replay(prog, events.clone()),
    };

    if let Some(error) = &run.error {
        if error.starts_with("replay divergence:") {
            mismatches.push(error.clone());
        }
    }
    let recorded_lines: Vec<String> = match recording.get("lines") {
        Some(JsonValue::Arr(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    };
    if run.lines != recorded_lines {
        mismatches.push(format!(
            "output lines differ: recording {recorded_lines:?}, replay {:?}",
            run.lines
        ));
    }
    let recorded_last = recording.get("last").cloned().unwrap_or(JsonValue::Null);
    let replay_last = match &run.last {
        Some(v) => encode_effect_value(v),
        None => JsonValue::Null,
    };
    if canonical_json(&recorded_last) != canonical_json(&replay_last) {
        mismatches.push(format!(
            "last value differs: recording {}, replay {}",
            canonical_json(&recorded_last),
            canonical_json(&replay_last)
        ));
    }
    let recorded_error = recording.get("error").and_then(|v| v.as_str());
    let replay_error = run
        .error
        .as_deref()
        .filter(|e| !e.starts_with("replay divergence:"));
    if recorded_error != replay_error {
        mismatches.push(format!(
            "program error differs: recording {recorded_error:?}, replay {replay_error:?}"
        ));
    }

    ReplayCheck {
        ok: mismatches.is_empty(),
        events: events.len(),
        lines: run.lines,
        last: run.last,
        error: replay_error.map(|e| e.to_string()),
        mismatches,
    }
}

/// Parse a certificate/recording JSON document from text.
pub fn parse_document(text: &str) -> Result<JsonValue, String> {
    parse_json(text)
}
