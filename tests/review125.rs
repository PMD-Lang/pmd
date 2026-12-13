//! 1.0.25: repair-loop hardening measured against a corpus of
//! deliberately broken programs (examples/apps/repair_lab).
//!
//! Auto-apply rules added: a lane fix applies only when exactly
//! one candidate makes the whole program verify and it is total
//! (no partial conversion); an opcode typo applies when the
//! closest verified candidate beats alternatives by an
//! edit-distance margin of at least 2; unknown function/label/
//! global/arena names get the same unique-close-typo treatment
//! as unknown values. Bounds diagnostics are no longer
//! misclassified as jump errors by their hint text.

use pmd::agent::{repair_source, repair_source_with_policy, RepairPolicy};
use pmd::{assemble, diagnose_error, run};

fn repaired_lines(src: &str) -> Vec<String> {
    let report = repair_source(src, 8);
    assert!(report.ok, "repair failed: {}", report.to_human());
    let prog = assemble(&report.repaired_source).expect("repaired source assembles");
    run(&prog).expect("repaired program runs").lines
}

#[test]
fn lane_fix_applies_when_downstream_disambiguates() {
    // print_i downstream: only the swap verifies fully.
    assert_eq!(
        repaired_lines(
            "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = add_f %a %b\n%p = print_i %s\n"
        ),
        vec!["7"]
    );
    // print_f downstream: only the conversion verifies fully.
    assert_eq!(
        repaired_lines(
            "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = add_f %a %b\n%p = print_f %s\n"
        ),
        vec!["7"]
    );
    // Mixed lanes: only converting the i64 operand works.
    assert_eq!(
        repaired_lines(
            "cap stdio\n%a = const_f64 1.5\n%b = const_i64 4\n%s = add_f %a %b\n%p = print_f %s\n"
        ),
        vec!["5.5"]
    );
}

#[test]
fn lane_fix_not_applied_when_ambiguous_or_partial() {
    // Both swap and conversion fully verify: suggest, never guess.
    let report = repair_source(
        "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = add_f %a %b\n%p = print_i %a\n",
        8,
    );
    assert!(!report.ok && report.applied_patches() == 0);
    assert_eq!(report.steps[0].patches.len(), 2);
    // Partial conversion (str -> i64 can fail at run time) is
    // suggested, never auto-applied, even though it verifies.
    let report = repair_source(
        "cap stdio\n%a = const_i64 3\n%b = const_str \"x\"\n%s = add_i %a %b\n%p = print_i %s\n",
        8,
    );
    assert!(!report.ok && report.applied_patches() == 0);
    // f64 -> i64 return conversion is partial too.
    let report = repair_source(
        "cap stdio\nfn f() -> i64 {\n  %x = const_f64 1.5\n  %r = return %x\n}\n%v = call f\n%p = print_i %v\n",
        8,
    );
    assert!(!report.ok && report.applied_patches() == 0);
}

#[test]
fn opcode_typo_applies_with_clear_margin_only() {
    // addd_i -> add_i (1) vs div_i (3): clear winner, applied.
    assert_eq!(
        repaired_lines(
            "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = addd_i %a %b\n%p = print_i %s\n"
        ),
        vec!["7"]
    );
    // add -> add_i/add_f tied: suggested, never applied.
    let report = repair_source(
        "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = add %a %b\n%p = print_i %s\n",
        8,
    );
    assert!(!report.ok && report.applied_patches() == 0);
    assert!(report.steps[0].patches.len() >= 2);
}

#[test]
fn unknown_function_and_label_typos_repair() {
    assert_eq!(
        repaired_lines(
            "cap stdio\nfn double(i64) -> i64 {\n  %x = param 0\n  %r0 = add_i %x %x\n  %r = return %r0\n}\n%three = const_i64 3\n%v = call doubl %three\n%p = print_i %v\n"
        ),
        vec!["6"]
    );
    assert_eq!(
        repaired_lines(
            "cap stdio\n%a = const_i64 1\n%b = const_i64 2\n%c = cmp_gt_i %a %b\n%j = jump_if_false %c skp\n%p = print_i %a\nlabel skip:\n%q = print_i %b\n"
        ),
        vec!["2"]
    );
    // No close declaration: manual, nothing invented.
    let report = repair_source(
        "cap stdio\n%three = const_i64 3\n%v = call frobnicate %three\n%p = print_i %v\n",
        8,
    );
    assert!(!report.ok && report.applied_patches() == 0);
    assert_eq!(report.steps[0].patches[0].kind, "manual");
}

#[test]
fn bounds_diagnostic_not_misclassified_as_jump() {
    let src = "cap stdio\n%len = const_i64 3\n%fill = const_i64 7\n%arr = array_i64_new %len %fill\n%idx = const_i64 5\n%v = array_i64_get %arr %idx\n%p = print_i %v\n";
    let err = assemble(src).expect_err("statically out of bounds");
    let diag = diagnose_error(&err);
    assert_eq!(diag.code, "PMD_BOUNDS", "{}", diag.message);
    assert!(diag.hint.unwrap().contains("bounds-checked"));
    // Limit messages keep PMD_LIMIT (not stolen by bounds).
    let err = assemble("cap stdio\nlimit call_depth 9999\n%a = const_i64 1\n%p = print_i %a\n")
        .expect_err("limit out of range");
    assert_eq!(diagnose_error(&err).code, "PMD_LIMIT");
    // Repair does not change the index (that would change logic).
    let report = repair_source(src, 8);
    assert!(!report.ok && report.applied_patches() == 0);
    assert_eq!(report.repaired_source, src);
}

#[test]
fn repair_never_changes_verifying_logic_or_widens_capabilities() {
    // Wrong business logic that verifies: unchanged, byte for byte.
    let src = "cap stdio\n%price = const_i64 100\n%qty = const_i64 3\n%total = sub_i %price %qty\n%p = print_i %total\n";
    let report = repair_source(src, 8);
    assert!(report.ok && report.applied_patches() == 0);
    assert_eq!(report.repaired_source, src);
    // Deny wins over escalation; audit trail records the block.
    let policy = RepairPolicy {
        allow: None,
        deny: vec!["stdio".into()],
        allow_capability_escalation: true,
    };
    let report =
        repair_source_with_policy("%m = const_str \"hi\"\n%p = print_str %m\n", 8, &policy);
    assert!(!report.ok && report.applied_patches() == 0);
    assert!(report
        .audit_trail
        .iter()
        .any(|a| a.action == "add_capability" && a.decision == "blocked"));
    // Declared-but-denied capability is a policy violation, not ok.
    let report = repair_source_with_policy(
        "cap stdio, ffi\n%x = const_i64 -9\n%a = ffi_call_i64 \"libc.so.6\" \"abs\" \"w:i\" %x\n%p = print_i %a\n",
        8,
        &RepairPolicy {
            allow: None,
            deny: vec!["ffi".into()],
            allow_capability_escalation: false,
        },
    );
    assert!(!report.ok);
    assert_eq!(report.final_diagnostic.map(|d| d.code), Some("PMD_POLICY"));
}
