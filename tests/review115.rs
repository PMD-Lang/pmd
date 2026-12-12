//! 1.0.15 technical-review fixes (PMD-001..013): repair capability
//! policy, static bounds analysis, type-aware verified repair,
//! undefined-variable repair, certificate scope/tamper resistance,
//! SQLite loader diagnostics + CRUD, and seeded differential/fuzz
//! testing (interpreter vs oracle vs native).

use std::path::PathBuf;
use std::process::Command;

use pmd::agent::{repair_source, repair_source_with_policy, RepairPolicy};
use pmd::proof::{certify, verify_certificate};
use pmd::{assemble, parse_json, run, stringify_json, JsonValue};

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "pmd_review115_{}_{}_{}",
        std::process::id(),
        name,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn cli_env(args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pmd"));
    cmd.args(args);
    for (key, value) in env {
        cmd.env(key, value);
    }
    let out = cmd.output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

// ---------------------------------------------------------------------
// PMD-002: repair never widens capabilities without policy approval
// ---------------------------------------------------------------------

const NEEDS_STDIO: &str = "%x = const_i64 42\n%p = print_i %x\n";

#[test]
fn pmd002_default_repair_does_not_add_capability() {
    let report = repair_source(NEEDS_STDIO, 8);
    assert!(!report.ok, "{}", report.to_human());
    assert_eq!(report.applied_patches(), 0);
    assert!(!report.repaired_source.contains("cap stdio"));
    let patch = &report.steps[0].patches[0];
    assert_eq!(patch.kind, "add_capability");
    assert!(!patch.applied);
    assert!(
        patch.description.contains("NOT applied"),
        "{}",
        patch.description
    );
    assert!(report.audit_trail.iter().any(|e| {
        e.action == "add_capability"
            && e.decision == "blocked"
            && e.capability.as_deref() == Some("stdio")
    }));
    // The audit trail is in the JSON form too.
    let json = report.to_json();
    assert!(json.get("auditTrail").is_some());
    assert!(json.get("policyViolations").is_some());
}

#[test]
fn pmd002_approved_escalation_and_allow_list_apply() {
    let escalation = RepairPolicy {
        allow_capability_escalation: true,
        ..RepairPolicy::default()
    };
    let report = repair_source_with_policy(NEEDS_STDIO, 8, &escalation);
    assert!(report.ok, "{}", report.to_human());
    assert!(report.repaired_source.starts_with("cap stdio\n"));
    assert!(report
        .audit_trail
        .iter()
        .any(|e| e.action == "add_capability" && e.decision == "applied"));

    // Naming the capability in --allow pre-approves exactly it.
    let allow = RepairPolicy {
        allow: Some(vec!["stdio".to_string()]),
        ..RepairPolicy::default()
    };
    assert!(repair_source_with_policy(NEEDS_STDIO, 8, &allow).ok);
    // An allow list without it blocks, even with escalation on.
    let allow_other = RepairPolicy {
        allow: Some(vec!["clock".to_string()]),
        allow_capability_escalation: true,
        ..RepairPolicy::default()
    };
    let report = repair_source_with_policy(NEEDS_STDIO, 8, &allow_other);
    assert!(!report.ok);
    assert!(!report.repaired_source.contains("cap stdio"));
}

#[test]
fn pmd002_denylist_always_wins() {
    // Deny beats both escalation approval and the allow list.
    for policy in [
        RepairPolicy {
            allow_capability_escalation: true,
            deny: vec!["stdio".to_string()],
            ..RepairPolicy::default()
        },
        RepairPolicy {
            allow: Some(vec!["stdio".to_string()]),
            deny: vec!["stdio".to_string()],
            ..RepairPolicy::default()
        },
    ] {
        let report = repair_source_with_policy(NEEDS_STDIO, 8, &policy);
        assert!(!report.ok, "{}", report.to_human());
        assert!(!report.repaired_source.contains("cap stdio"));
        assert!(report
            .audit_trail
            .iter()
            .any(|e| { e.decision == "blocked" && e.reason.contains("denylist wins") }));
    }
    // A program that already declares a denied capability fails the
    // policy check even though it verifies.
    let declared = "cap stdio\n%x = const_i64 1\n%p = print_i %x\n";
    let policy = RepairPolicy {
        deny: vec!["stdio".to_string()],
        ..RepairPolicy::default()
    };
    let report = repair_source_with_policy(declared, 8, &policy);
    assert!(!report.ok);
    assert_eq!(report.policy_violations.len(), 1);
    assert_eq!(
        report.final_diagnostic.as_ref().map(|d| d.code),
        Some("PMD_POLICY")
    );
    // Same for ffi/fs_write/net/db style grants repair might add.
    let needs_ffi = "%a = const_str \"x\"\n%r = ffi_call_i64 \"libc.so.6:strlen(i)->i\" %a\n";
    let report = repair_source(needs_ffi, 8);
    assert!(!report.ok);
    assert!(!report.repaired_source.contains("cap ffi"));
}

#[test]
fn pmd002_cli_flags_gate_capability_escalation() {
    let dir = temp_dir("policy");
    let file = dir.join("needs.pds");
    std::fs::write(&file, NEEDS_STDIO).unwrap();
    let file = file.to_str().unwrap().to_string();
    let (code, stdout, _) = cli_env(&["repair", &file, "--deny", "stdio"], &[]);
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("blocked"), "{stdout}");
    let (code, stdout, _) = cli_env(&["repair", &file, "--allow", "stdio"], &[]);
    assert_eq!(code, 0, "{stdout}");
    let (code, _, stderr) = cli_env(&["repair", &file, "--allow", "root"], &[]);
    assert_ne!(code, 0);
    assert!(stderr.contains("unknown capability"), "{stderr}");
}

// ---------------------------------------------------------------------
// PMD-003: static bounds analysis for provably out-of-bounds indices
// ---------------------------------------------------------------------

#[test]
fn pmd003_statically_proven_out_of_bounds_rejected() {
    let cases = [
        // index == length
        "%n = const_i64 2\n%z = const_i64 0\n%a = array_i64_new %n %z\n%i = const_i64 2\n%v = array_i64_get %a %i\n",
        // index > length (the review's example: length 2, index 9)
        "%n = const_i64 2\n%z = const_i64 0\n%a = array_i64_new %n %z\n%i = const_i64 9\n%v = array_i64_get %a %i\n",
        // negative index
        "%n = const_i64 2\n%z = const_i64 0\n%a = array_i64_new %n %z\n%i = const_i64 -1\n%v = array_i64_get %a %i\n",
        // empty array, index 0
        "%n = const_i64 0\n%z = const_i64 0\n%a = array_i64_new %n %z\n%i = const_i64 0\n%v = array_i64_get %a %i\n",
        // set out of bounds, f64 array
        "%n = const_i64 3\n%z = const_f64 0.0\n%a = array_f64_new %n %z\n%i = const_i64 3\n%v = const_f64 1.0\n%b = array_f64_set %a %i %v\n",
        // constant-folded index (1 + 2 == length 3)
        "%n = const_i64 3\n%z = const_i64 0\n%a = array_i64_new %n %z\n%one = const_i64 1\n%two = const_i64 2\n%i = add_i %one %two\n%v = array_i64_get %a %i\n",
        // length known through copy-on-write set
        "%n = const_i64 2\n%z = const_i64 0\n%a = array_i64_new %n %z\n%one = const_i64 1\n%b = array_i64_set %a %one %one\n%i = const_i64 2\n%v = array_i64_get %b %i\n",
        // negative index into an array of unknown length (parameter)
        "fn get(arr_i64) -> i64 {\n  %a = param 0\n  %i = const_i64 -5\n  %v = array_i64_get %a %i\n  %out = return %v\n}\n%n = const_i64 4\n%z = const_i64 0\n%arr = array_i64_new %n %z\n%args = arg %arr\n%r = call get %args\n",
    ];
    for src in cases {
        let err = assemble(src).expect_err("must reject statically");
        assert!(err.contains("out of bounds"), "src: {src}\nerr: {err}");
        assert!(err.contains("statically proven"), "src: {src}\nerr: {err}");
    }
}

#[test]
fn pmd003_dynamic_and_in_bounds_indices_still_run() {
    // In-bounds constant index.
    let src = "cap stdio\n%n = const_i64 2\n%z = const_i64 7\n%a = array_i64_new %n %z\n%i = const_i64 1\n%v = array_i64_get %a %i\n%p = print_i %v\n";
    assert_eq!(run(&assemble(src).unwrap()).unwrap().lines, vec!["7"]);
    // Dynamic index in bounds at run time.
    let src = "cap stdio\n%n = const_i64 2\n%z = const_i64 7\n%a = array_i64_new %n %z\n%s = const_str \"1\"\n%i = str_to_i64 %s\n%v = array_i64_get %a %i\n%p = print_i %v\n";
    assert_eq!(run(&assemble(src).unwrap()).unwrap().lines, vec!["7"]);
    // Dynamic index out of bounds: runtime check retained.
    let src = "%n = const_i64 2\n%z = const_i64 7\n%a = array_i64_new %n %z\n%s = const_str \"9\"\n%i = str_to_i64 %s\n%v = array_i64_get %a %i\n";
    let prog = assemble(src).expect("dynamic index assembles");
    let err = run(&prog).unwrap_err();
    assert!(
        err.contains("array index 9 out of bounds (length 2)"),
        "{err}"
    );
    // Loop index into a known-length array is dynamic: assembles,
    // runs in bounds when the loop count matches.
    let src = "cap stdio\n%n = const_i64 3\n%z = const_i64 5\n%a = array_i64_new %n %z\nloop %n {\n  %i = loop_index\n  %v = array_i64_get %a %i\n  %p = print_i %v\n}\n";
    assert_eq!(
        run(&assemble(src).unwrap()).unwrap().lines,
        vec!["5", "5", "5"]
    );
}

// ---------------------------------------------------------------------
// PMD-004: type-aware repair, verified patches
// ---------------------------------------------------------------------

#[test]
fn pmd004_int_plus_string_never_suggests_add_f() {
    // The review's regression case.
    let broken = "cap stdio\n%x = const_i64 40\n%s = const_str \"2\"\n%sum = add_i %x %s\n%p = print_i %sum\n";
    let report = repair_source(broken, 8);
    assert!(!report.ok);
    let patches = &report.steps[0].patches;
    assert!(
        patches.iter().all(|p| !p.description.contains("add_f")
            && p.after
                .as_deref()
                .map(|a| !a.contains("add_f"))
                .unwrap_or(true)),
        "add_f must not be suggested: {patches:?}"
    );
    // The verified conversion patch is offered instead, concretely.
    let conv = patches
        .iter()
        .find(|p| p.kind == "insert_conversion")
        .expect("conversion patch");
    assert!(conv.verified);
    assert!(!conv.applied);
    assert!(
        conv.after.as_deref().unwrap().contains("str_to_i64"),
        "{conv:?}"
    );
    // Every non-manual patch returned is verified.
    assert!(patches
        .iter()
        .filter(|p| p.kind != "manual")
        .all(|p| p.verified));
}

#[test]
fn pmd004_lane_sibling_only_when_operands_fit() {
    // Both operands i64: add_i sibling is correct and verified.
    let broken =
        "cap stdio\n%x = const_i64 40\n%y = const_i64 2\n%sum = add_f %x %y\n%p = print_i %sum\n";
    let report = repair_source(broken, 8);
    let swap = report.steps[0]
        .patches
        .iter()
        .find(|p| p.kind == "swap_lane_opcode")
        .expect("swap patch");
    assert!(swap.verified);
    assert_eq!(swap.after.as_deref(), Some("%sum = add_i %x %y"));
    // Mixed i64/f64: no sibling fits both; conversion is offered.
    let broken =
        "cap stdio\n%x = const_i64 40\n%y = const_f64 2.0\n%sum = add_i %x %y\n%p = print_i %sum\n";
    let report = repair_source(broken, 8);
    assert!(
        report.steps[0]
            .patches
            .iter()
            .all(|p| p.kind != "swap_lane_opcode"),
        "{:?}",
        report.steps[0].patches
    );
    assert!(report.steps[0]
        .patches
        .iter()
        .any(|p| p.kind == "insert_conversion" && p.verified));
}

#[test]
fn pmd004_opcode_typo_candidates_are_type_checked() {
    // `prnt_i` on an i64: print_i fits, print_f does not and must
    // be filtered even though it is a near typo.
    let broken = "cap stdio\n%x = const_i64 1\n%p = prnt_i %x\n";
    let report = repair_source(broken, 8);
    assert!(report.ok, "{}", report.to_human());
    assert_eq!(report.steps[0].patches.len(), 1);
    assert!(report.steps[0].patches[0]
        .after
        .as_deref()
        .unwrap()
        .contains("print_i"));
}

// ---------------------------------------------------------------------
// PMD-005: undefined variable repair
// ---------------------------------------------------------------------

#[test]
fn pmd005_unique_typo_auto_fixed_and_verified() {
    let broken = "cap stdio\n%total = const_i64 42\n%p = print_i %totl\n";
    let report = repair_source(broken, 8);
    assert!(report.ok, "{}", report.to_human());
    assert_eq!(report.applied_patches(), 1);
    let patch = &report.steps[0].patches[0];
    assert_eq!(patch.kind, "fix_value_name");
    assert!(patch.applied && patch.verified);
    let prog = assemble(&report.repaired_source).unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["42"]);
}

#[test]
fn pmd005_ambiguous_name_is_suggested_not_applied() {
    // %cat and %car are equally close to %caz.
    let broken = "cap stdio\n%cat = const_i64 1\n%car = const_i64 2\n%p = print_i %caz\n";
    let report = repair_source(broken, 8);
    assert!(!report.ok);
    assert_eq!(report.applied_patches(), 0);
    let suggestions: Vec<&str> = report.steps[0]
        .patches
        .iter()
        .filter(|p| p.kind == "fix_value_name")
        .map(|p| p.description.as_str())
        .collect();
    assert_eq!(suggestions.len(), 2, "{suggestions:?}");
    assert!(report.steps[0].patches.iter().all(|p| !p.applied));
}

#[test]
fn pmd005_no_candidate_in_scope_no_invention() {
    // Defined only in another segment / later: not a candidate.
    let broken = "cap stdio\n%p = print_i %later\n%later = const_i64 1\n";
    let report = repair_source(broken, 8);
    assert!(!report.ok);
    assert_eq!(report.applied_patches(), 0);
    assert!(!report.repaired_source.contains("const_i64 0"));
    // Nothing close at all: manual patch, no fake value.
    let broken = "cap stdio\n%x = const_i64 1\n%p = print_i %something_else\n";
    let report = repair_source(broken, 8);
    assert!(!report.ok);
    assert_eq!(report.applied_patches(), 0);
}

// ---------------------------------------------------------------------
// PMD-013: certificate scope + tamper tests
// ---------------------------------------------------------------------

const CERT_PROG: &str = "cap stdio, clock\n%x = const_i64 1\n%t = time_now_ms\n%p = print_i %x\n";

fn set_field(doc: &JsonValue, key: &str, value: JsonValue) -> JsonValue {
    match doc {
        JsonValue::Obj(pairs) => JsonValue::Obj(
            pairs
                .iter()
                .map(|(k, v)| {
                    if k == key {
                        (k.clone(), value.clone())
                    } else {
                        (k.clone(), v.clone())
                    }
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

fn remove_field(doc: &JsonValue, key: &str) -> JsonValue {
    match doc {
        JsonValue::Obj(pairs) => {
            JsonValue::Obj(pairs.iter().filter(|(k, _)| k != key).cloned().collect())
        }
        other => other.clone(),
    }
}

#[test]
fn pmd013_certificate_carries_scope_and_tcb() {
    let prog = assemble(CERT_PROG).unwrap();
    let cert = certify(&prog).unwrap();
    let scope = cert.get("scope").expect("scope object");
    for key in [
        "guarantees",
        "notGuaranteed",
        "trustedComputingBase",
        "assumptions",
    ] {
        assert!(scope.get(key).is_some(), "scope.{key} missing");
    }
    let text = stringify_json(&cert).unwrap();
    assert!(text.contains("not a cryptographic signature"), "{text}");
    assert!(verify_certificate(&prog, &cert).ok);
}

#[test]
fn pmd013_tamper_tests() {
    let prog = assemble(CERT_PROG).unwrap();
    let cert = certify(&prog).unwrap();
    assert!(verify_certificate(&prog, &cert).ok);

    // Edited byte in the serialized document.
    let serialized = stringify_json(&cert).unwrap();
    let tampered = serialized.replacen("\"frames\":3", "\"frames\":4", 1);
    assert_ne!(tampered, serialized);
    let tampered = parse_json(&tampered).unwrap();
    assert!(!verify_certificate(&prog, &tampered).ok);

    // Capability change in the claim.
    let forged = set_field(
        &cert,
        "capabilitiesDeclared",
        JsonValue::Arr(vec![JsonValue::Str("stdio".to_string())]),
    );
    let check = verify_certificate(&prog, &forged);
    assert!(!check.ok);
    assert!(
        check
            .mismatches
            .iter()
            .any(|m| m.contains("capabilitiesDeclared")),
        "{:?}",
        check.mismatches
    );

    // Stale certificate: issued by another toolchain version.
    for key in ["pmdVersion", "verifierVersion"] {
        let stale = set_field(&cert, key, JsonValue::Str("1.0.13".to_string()));
        let check = verify_certificate(&prog, &stale);
        assert!(!check.ok, "{key}");
        assert!(
            check.mismatches.iter().any(|m| m.contains("re-certify")),
            "{key}: {:?}",
            check.mismatches
        );
    }

    // Wrong format version.
    let wrong = set_field(
        &cert,
        "format",
        JsonValue::Str("pmd-proof-certificate/2".to_string()),
    );
    assert!(!verify_certificate(&prog, &wrong).ok);
    let wrong = set_field(&cert, "formatVersion", JsonValue::Str("9.9".to_string()));
    assert!(!verify_certificate(&prog, &wrong).ok);

    // Scope stripped (pre-1.0.15 style certificate).
    let stripped = remove_field(&cert, "scope");
    let check = verify_certificate(&prog, &stripped);
    assert!(!check.ok);
    assert!(check.mismatches.iter().any(|m| m.contains("scope")));

    // Extra unknown field smuggled in.
    let extra = match &cert {
        JsonValue::Obj(pairs) => {
            let mut pairs = pairs.clone();
            pairs.push((
                "approvedBy".to_string(),
                JsonValue::Str("trusted-party".to_string()),
            ));
            JsonValue::Obj(pairs)
        }
        other => other.clone(),
    };
    let check = verify_certificate(&prog, &extra);
    assert!(!check.ok);
    assert!(
        check.mismatches.iter().any(|m| m.contains("unknown field")),
        "{:?}",
        check.mismatches
    );

    // Binary/program mismatch: same certificate, different program.
    let other = assemble("cap stdio\n%x = const_i64 2\n%p = print_i %x\n").unwrap();
    assert!(!verify_certificate(&other, &cert).ok);
    // Program with an added capability does not match either.
    let widened =
        assemble("cap stdio, clock, random\n%x = const_i64 1\n%t = time_now_ms\n%p = print_i %x\n")
            .unwrap();
    assert!(!verify_certificate(&widened, &cert).ok);
}

// ---------------------------------------------------------------------
// PMD-001/009: SQLite diagnostics + CRUD
// ---------------------------------------------------------------------

const SQLITE_CRUD: &str = r#"
cap stdio, db
%path = const_str ":memory:"
%db = sqlite_open %path
%ddl = const_str "CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT, score REAL)"
%n0 = sqlite_exec %db %ddl
%ins = const_str "INSERT INTO t (name, score) VALUES ('ada', 9.5), ('grace', 8.25), ('unicode-✓', 1.0)"
%n1 = sqlite_exec %db %ins
%p1 = print_i %n1
%upd = const_str "UPDATE t SET score = 10.0 WHERE name = 'ada'"
%n2 = sqlite_exec %db %upd
%p2 = print_i %n2
%del = const_str "DELETE FROM t WHERE name = 'grace'"
%n3 = sqlite_exec %db %del
%p3 = print_i %n3
%q = const_str "SELECT id, name, score FROM t ORDER BY id"
%rows = sqlite_query %db %q
%p4 = print_str %rows
%closed = sqlite_close %db
%p5 = print_bool %closed
"#;

#[test]
fn pmd001_sqlite_crud_and_loader_report() {
    let report = pmd::sqlite_loader_report();
    let prog = assemble(SQLITE_CRUD).unwrap();
    match run(&prog) {
        Ok(out) => {
            assert!(report.contains("loaded"), "{report}");
            assert_eq!(
                out.lines,
                vec![
                    "3".to_string(),
                    "1".to_string(),
                    "1".to_string(),
                    "[{\"id\":1,\"name\":\"ada\",\"score\":10},{\"id\":3,\"name\":\"unicode-✓\",\"score\":1}]"
                        .to_string(),
                    "true".to_string(),
                ]
            );
        }
        Err(e) => {
            // No system libsqlite3 on this host: the error must
            // name what was tried and why the loader rejected it.
            assert!(e.contains("libsqlite3 not found"), "{e}");
            assert!(e.contains("tried"), "{e}");
            assert!(report.contains("not found"), "{report}");
            eprintln!("sqlite skipped: {e}");
        }
    }
}

#[test]
fn pmd001_sqlite_loader_diagnostics_name_library_and_symbol() {
    let dir = temp_dir("sqlite_diag");
    let file = dir.join("db.pds");
    std::fs::write(&file, SQLITE_CRUD).unwrap();
    let file = file.to_str().unwrap().to_string();

    // Explicit nonexistent library path: named, with loader error.
    let missing = dir.join("no-such-libsqlite3.so");
    let missing = missing.to_str().unwrap().to_string();
    let (code, _, stderr) = cli_env(&["run", &file], &[("PMD_SQLITE_LIBRARY", missing.as_str())]);
    assert_ne!(code, 0);
    assert!(stderr.contains("libsqlite3 not found"), "{stderr}");
    assert!(stderr.contains("no-such-libsqlite3.so"), "{stderr}");
    assert!(stderr.contains("PMD_SQLITE_LIBRARY"), "{stderr}");

    // A real library that is not SQLite: missing symbol is named.
    #[cfg(target_os = "linux")]
    {
        let (code, _, stderr) = cli_env(&["run", &file], &[("PMD_SQLITE_LIBRARY", "libc.so.6")]);
        assert_ne!(code, 0);
        assert!(stderr.contains("libc.so.6"), "{stderr}");
        assert!(stderr.contains("sqlite3_open"), "{stderr}");
        assert!(stderr.contains("symbol"), "{stderr}");
    }
}

// ---------------------------------------------------------------------
// PMD-010: seeded differential + fuzz testing
// ---------------------------------------------------------------------

/// Deterministic xorshift64* PRNG. Seeds are fixed constants in
/// the tests below and printed in assertion messages, so any
/// failure reproduces exactly.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as u64) as i64
    }
}

/// Generate a straight-line i64 program and its oracle result.
/// Values stay small so no overflow/division-by-zero can occur;
/// the oracle is plain Rust arithmetic, independent of Pmd.
fn gen_i64_program(rng: &mut Rng) -> (String, Vec<String>) {
    let mut src = String::from("cap stdio\n");
    let mut values: Vec<i64> = Vec::new();
    let n = 6 + rng.below(10) as usize;
    for i in 0..n {
        if i < 2 || rng.below(4) == 0 {
            let v = rng.range(-50, 50);
            src.push_str(&format!("%v{i} = const_i64 {v}\n"));
            values.push(v);
        } else {
            let a = rng.below(i as u64) as usize;
            let b = rng.below(i as u64) as usize;
            let (op, value) = match rng.below(4) {
                0 => ("add_i", values[a] + values[b]),
                1 => ("sub_i", values[a] - values[b]),
                2 if values[a].abs() < 1000 && values[b].abs() < 1000 => {
                    ("mul_i", values[a] * values[b])
                }
                _ => ("add_i", values[a] + values[b]),
            };
            src.push_str(&format!("%v{i} = {op} %v{a} %v{b}\n"));
            values.push(value);
        }
    }
    let mut expected = Vec::new();
    for (i, v) in values.iter().enumerate() {
        src.push_str(&format!("%p{i} = print_i %v{i}\n"));
        expected.push(v.to_string());
    }
    (src, expected)
}

/// Generate a mixed program: f64 (exact binary fractions), strings,
/// arrays, JSON. Oracle computed in Rust alongside.
fn gen_mixed_program(rng: &mut Rng) -> (String, Vec<String>) {
    let a = rng.range(-16, 16) as f64 / 4.0;
    let b = rng.range(-16, 16) as f64 / 2.0;
    let word_len = 1 + rng.below(6) as usize;
    let word: String = (0..word_len)
        .map(|_| (b'a' + rng.below(26) as u8) as char)
        .collect();
    let arr_len = 1 + rng.below(8);
    let fill = rng.range(-9, 9);
    let idx = rng.below(arr_len);
    let set_value = rng.range(-99, 99);
    let json_value = rng.range(-1000, 1000);
    let json_text = format!("\"{{\\\"v\\\":{json_value}}}\"");
    let src = format!(
        "cap stdio\n\
         %a = const_f64 {a}\n\
         %b = const_f64 {b}\n\
         %sum = add_f %a %b\n\
         %pf = print_f %sum\n\
         %w = const_str \"{word}\"\n\
         %bang = const_str \"!\"\n\
         %cat = str_concat %w %bang\n\
         %ps = print_str %cat\n\
         %len = str_len %cat\n\
         %pl = print_i %len\n\
         %n = const_i64 {arr_len}\n\
         %fill = const_i64 {fill}\n\
         %arr = array_i64_new %n %fill\n\
         %idx = const_i64 {idx}\n\
         %setv = const_i64 {set_value}\n\
         %arr2 = array_i64_set %arr %idx %setv\n\
         %got = array_i64_get %arr2 %idx\n\
         %pa = print_i %got\n\
         %orig = array_i64_get %arr %idx\n\
         %po = print_i %orig\n\
         %json_text = const_str {json_text}\n\
         %doc = json_parse %json_text\n\
         %key = const_str \"v\"\n\
         %jv = json_get %doc %key\n\
         %iv = json_as_i64 %jv\n\
         %pj = print_i %iv\n"
    );
    let sum = a + b;
    // print_f uses shortest-roundtrip formatting ("2", "0", "2.5").
    let sum_text = format!("{sum}");
    (
        src,
        vec![
            sum_text,
            format!("{word}!"),
            (word_len + 1).to_string(),
            set_value.to_string(),
            fill.to_string(),
            json_value.to_string(),
        ],
    )
}

#[test]
fn pmd010_differential_interpreter_vs_oracle() {
    // 240 seeded programs, CI-reasonable (milliseconds each).
    for seed in 1..=240u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (src, expected) = if seed % 2 == 0 {
            gen_i64_program(&mut rng)
        } else {
            gen_mixed_program(&mut rng)
        };
        let prog =
            assemble(&src).unwrap_or_else(|e| panic!("seed {seed}: assemble failed: {e}\n{src}"));
        let out = run(&prog).unwrap_or_else(|e| panic!("seed {seed}: run failed: {e}\n{src}"));
        assert_eq!(out.lines, expected, "seed {seed}\n{src}");
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn pmd010_differential_native_vs_interpreter() {
    use pmd::{compile_aot, AotTarget};
    use std::os::unix::fs::PermissionsExt;
    let dir = temp_dir("differential");
    // 48 seeded programs through the native compiler.
    for seed in 1..=48u64 {
        let mut rng = Rng(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
        let (src, expected) = if seed % 2 == 0 {
            gen_i64_program(&mut rng)
        } else {
            gen_mixed_program(&mut rng)
        };
        let prog =
            assemble(&src).unwrap_or_else(|e| panic!("seed {seed}: assemble failed: {e}\n{src}"));
        let interp = run(&prog).unwrap().lines;
        assert_eq!(interp, expected, "seed {seed} interpreter\n{src}");
        let bytes = compile_aot(&prog, AotTarget::X86_64)
            .unwrap_or_else(|e| panic!("seed {seed}: aot failed: {e}\n{src}"));
        let path = dir.join(format!("prog_{seed}"));
        std::fs::write(&path, &bytes).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        let out = Command::new(&path).output().unwrap();
        assert!(
            out.status.success(),
            "seed {seed}: native exit {:?}, stderr: {}\n{src}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        let native: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|l| l.to_string())
            .collect();
        assert_eq!(native, expected, "seed {seed} native\n{src}");
    }
}

#[test]
fn pmd010_fuzz_parser_and_decoder_never_panic() {
    // Mutations of a valid program + random bytes into the .pd
    // decoder: every input must produce Ok or a named Err, never
    // a panic. Seeds fixed; counts sized for CI.
    let base =
        "cap stdio\n%x = const_i64 40\n%y = const_i64 2\n%sum = add_i %x %y\n%p = print_i %sum\n";
    let mut rng = Rng(0x5EED_0115);
    for case in 0..600u64 {
        let mut bytes = base.as_bytes().to_vec();
        for _ in 0..1 + rng.below(6) {
            let pos = rng.below(bytes.len() as u64) as usize;
            bytes[pos] = (rng.next() & 0x7f) as u8;
        }
        if let Ok(text) = std::str::from_utf8(&bytes) {
            let _ = assemble(text); // Ok or Err; panic fails the test
        }
        let _ = case;
    }
    for _ in 0..300 {
        let len = rng.below(256) as usize;
        let bytes: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        let _ = pmd::Program::decode(&bytes);
    }
    // Truncations of a valid .pd at every length.
    let prog = assemble(base).unwrap();
    let encoded = prog.encode();
    for len in 0..encoded.len() {
        let _ = pmd::Program::decode(&encoded[..len]);
    }
    // Single-byte flips of a valid .pd.
    for pos in 0..encoded.len() {
        let mut mutated = encoded.clone();
        mutated[pos] ^= 0xff;
        if let Ok(decoded) = pmd::Program::decode(&mutated) {
            // A decoded program must verify or fail cleanly, and
            // certifying it must not panic either.
            let _ = pmd::verify(&decoded);
            let _ = certify(&decoded);
        }
    }
}
