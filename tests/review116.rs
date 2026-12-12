//! 1.0.16: differential testing engine (`pmd difftest` + MCP
//! `difftest`), static bounds evidence in proof certificates
//! (constant + interval analysis), and opt-in per-instruction
//! telemetry (`pmd telemetry` + MCP `telemetry`).

use std::process::Command;

use pmd::difftest::{run_difftest, DifftestConfig};
use pmd::proof::{certify, verify_certificate};
use pmd::{assemble, parse_json, run_with_telemetry, verify, verify_with_bounds, JsonValue};

fn cli(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_pmd"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

// ---------------------------------------------------------------------
// Differential testing engine
// ---------------------------------------------------------------------

#[test]
fn difftest_seeded_run_passes_and_is_deterministic() {
    let config = DifftestConfig {
        seed: 42,
        count: 400,
        native: 0,
    };
    let first = run_difftest(&config);
    assert!(first.ok(), "{}", first.to_human());
    assert_eq!(first.passed, 400);
    // Same seed, same result (elapsed time aside).
    let second = run_difftest(&config);
    assert_eq!(second.passed, first.passed);
    assert_eq!(second.failures.len(), first.failures.len());
    // A different seed also passes.
    let other = run_difftest(&DifftestConfig {
        seed: 20261212,
        count: 400,
        native: 0,
    });
    assert!(other.ok(), "{}", other.to_human());
}

#[test]
fn difftest_native_subset_passes() {
    let report = run_difftest(&DifftestConfig {
        seed: 7,
        count: 80,
        native: 40,
    });
    assert!(report.ok(), "{}", report.to_human());
    // On Linux every family runs natively; on the Windows/macOS
    // core subset only inline-opcode programs do, so the count is
    // platform-dependent but never zero here (i64 family is core).
    assert!(report.native_run > 0, "{}", report.to_human());
    assert!(report.native_run <= 40);
}

#[test]
fn difftest_cli_json_contract() {
    let (code, stdout, stderr) = cli(&[
        "difftest", "--seed", "9", "--count", "120", "--native", "12", "--json",
    ]);
    assert_eq!(code, 0, "{stdout} {stderr}");
    let doc = parse_json(&stdout).unwrap();
    assert_eq!(doc.get("ok"), Some(&JsonValue::Bool(true)));
    assert_eq!(doc.get("seed").and_then(|v| v.as_str()), Some("9"));
    assert_eq!(doc.get("count"), Some(&JsonValue::Num(120.0)));
    assert_eq!(doc.get("passed"), Some(&JsonValue::Num(120.0)));
    assert_eq!(doc.get("failed"), Some(&JsonValue::Num(0.0)));
    assert!(doc.get("pmdVersion").is_some());
    assert!(doc.get("families").is_some());
    // Human form also exits 0 and names the seed.
    let (code, stdout, _) = cli(&["difftest", "--seed=9", "--count=40"]);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("difftest: OK"), "{stdout}");
    assert!(stdout.contains("seed 9"), "{stdout}");
}

// ---------------------------------------------------------------------
// Static bounds evidence
// ---------------------------------------------------------------------

const PROVEN_SCAN: &str = "cap stdio\n\
    %len = const_i64 4\n%fill = const_i64 7\n%arr = array_i64_new %len %fill\n\
    loop %len {\n  %i = loop_index\n  %v = array_i64_get %arr %i\n  %p = print_i %v\n}\n";

const RUNTIME_PARAM: &str = "cap stdio\n\
    fn get(arr_i64, i64) -> i64 {\n  %a = param 0\n  %i = param 1\n  \
    %v = array_i64_get %a %i\n  %out = return %v\n}\n\
    %len = const_i64 4\n%fill = const_i64 7\n%arr = array_i64_new %len %fill\n\
    %idx = const_i64 2\n%v = call get %arr %idx\n%p = print_i %v\n";

#[test]
fn bounds_loop_index_scan_is_proven_safe() {
    let prog = assemble(PROVEN_SCAN).unwrap();
    let (_, evidence) = verify_with_bounds(&prog).unwrap();
    assert_eq!(evidence.total(), 1);
    assert_eq!(evidence.proven_safe(), 1);
    assert_eq!(evidence.runtime_checked(), 0);
    let site = &evidence.sites[0];
    assert_eq!(site.op, "array_i64_get");
    assert_eq!(site.index_interval, Some((0, 3)));
    assert_eq!(site.length, Some(4));
}

#[test]
fn bounds_param_access_is_runtime_checked() {
    let prog = assemble(RUNTIME_PARAM).unwrap();
    let (_, evidence) = verify_with_bounds(&prog).unwrap();
    assert_eq!(evidence.total(), 1);
    assert_eq!(evidence.proven_safe(), 0);
    assert_eq!(evidence.runtime_checked(), 1);
}

#[test]
fn bounds_proven_out_of_bounds_rejected() {
    // Negative constant index.
    let neg = "cap stdio\n%len = const_i64 4\n%fill = const_i64 7\n\
               %arr = array_i64_new %len %fill\n%idx = const_i64 -1\n\
               %v = array_i64_get %arr %idx\n%p = print_i %v\n";
    assert!(assemble(neg).is_err() || verify(&assemble(neg).unwrap()).is_err());
    // Index == length.
    let at_len = "cap stdio\n%len = const_i64 4\n%fill = const_i64 7\n\
                  %arr = array_i64_new %len %fill\n%idx = const_i64 4\n\
                  %v = array_i64_get %arr %idx\n%p = print_i %v\n";
    assert!(assemble(at_len).is_err() || verify(&assemble(at_len).unwrap()).is_err());
    // Empty array, index 0.
    let empty = "cap stdio\n%len = const_i64 0\n%fill = const_i64 7\n\
                 %arr = array_i64_new %len %fill\n%idx = const_i64 0\n\
                 %v = array_i64_get %arr %idx\n%p = print_i %v\n";
    assert!(assemble(empty).is_err() || verify(&assemble(empty).unwrap()).is_err());
    // Interval entirely past the end (loop_index + len).
    let interval = "cap stdio\n%len = const_i64 4\n%fill = const_i64 7\n\
                    %arr = array_i64_new %len %fill\n%one = const_i64 1\n\
                    loop %one {\n  %i = loop_index\n  %idx = add_i %len %i\n  \
                    %v = array_i64_get %arr %idx\n  %p = print_i %v\n}\n";
    assert!(assemble(interval).is_err() || verify(&assemble(interval).unwrap()).is_err());
    // Overflow in a folded index yields "unknown", never a wrapped
    // constant: the program verifies and the runtime check fires.
    let overflow = "cap stdio\n%len = const_i64 4\n%fill = const_i64 7\n\
                    %arr = array_i64_new %len %fill\n%big = const_i64 3037000500\n\
                    %idx = mul_i %big %big\n%v = array_i64_get %arr %idx\n\
                    %p = print_i %v\n";
    let prog = assemble(overflow).unwrap();
    let (_, evidence) = verify_with_bounds(&prog).unwrap();
    assert_eq!(evidence.runtime_checked(), 1);
    assert!(pmd::run(&prog).is_err());
}

#[test]
fn bounds_certificate_carries_evidence_and_tamper_fails() {
    let prog = assemble(PROVEN_SCAN).unwrap();
    let cert = certify(&prog).unwrap();
    let bounds = cert.get("boundsEvidence").expect("boundsEvidence field");
    assert_eq!(bounds.get("totalAccessSites"), Some(&JsonValue::Num(1.0)));
    assert_eq!(bounds.get("provenSafe"), Some(&JsonValue::Num(1.0)));
    assert_eq!(bounds.get("runtimeChecked"), Some(&JsonValue::Num(0.0)));
    assert!(verify_certificate(&prog, &cert).ok);

    // Tamper: claim more proven-safe sites than recomputed.
    let mut tampered = cert.clone();
    if let JsonValue::Obj(pairs) = &mut tampered {
        for (key, value) in pairs.iter_mut() {
            if key == "boundsEvidence" {
                if let JsonValue::Obj(inner) = value {
                    for (k, v) in inner.iter_mut() {
                        if k == "provenSafe" {
                            *v = JsonValue::Num(99.0);
                        }
                    }
                }
            }
        }
    }
    let check = verify_certificate(&prog, &tampered);
    assert!(!check.ok);
    assert!(
        check
            .mismatches
            .iter()
            .any(|m| m.contains("boundsEvidence")),
        "{:?}",
        check.mismatches
    );

    // A certificate for the runtime-checked program does not
    // validate against the proven program (different fingerprint
    // and different bounds evidence).
    let other = assemble(RUNTIME_PARAM).unwrap();
    let other_cert = certify(&other).unwrap();
    assert!(!verify_certificate(&prog, &other_cert).ok);
}

// ---------------------------------------------------------------------
// Telemetry
// ---------------------------------------------------------------------

#[test]
fn telemetry_counts_match_known_execution() {
    let src = "cap stdio\n%n = const_i64 3\nloop %n {\n  %i = loop_index\n  \
               %p = print_i %i\n}\n";
    let prog = assemble(src).unwrap();
    let run = run_with_telemetry(&prog);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(run.lines, vec!["0", "1", "2"]);
    // const_i64 + loop_start once; loop_index/print_i/loop_end x3.
    assert_eq!(run.telemetry.total_executed, 11);
    let counts: std::collections::HashMap<&str, u64> = run
        .telemetry
        .opcode_counts
        .iter()
        .map(|(op, count)| (op.as_str(), *count))
        .collect();
    assert_eq!(counts.get("const_i64"), Some(&1));
    assert_eq!(counts.get("loop_start"), Some(&1));
    assert_eq!(counts.get("loop_index"), Some(&3));
    assert_eq!(counts.get("print_i"), Some(&3));
    assert_eq!(counts.get("loop_end"), Some(&3));
    // Frame counts sum to the total.
    assert_eq!(
        run.telemetry.frame_counts.iter().sum::<u64>(),
        run.telemetry.total_executed
    );
    // JSON form carries totals and per-frame counts.
    let doc = run.telemetry.to_json(&prog);
    assert_eq!(doc.get("totalExecuted"), Some(&JsonValue::Num(11.0)));
}

#[test]
fn telemetry_keeps_counts_on_error() {
    let src = "cap stdio\n%x = const_i64 1\n%zero = const_i64 0\n\
               %one = const_i64 1\n%den = sub_i %one %one\n\
               %q = div_i %x %den\n%p = print_i %q\n";
    let prog = assemble(src).unwrap();
    let run = run_with_telemetry(&prog);
    assert!(
        run.error
            .as_deref()
            .is_some_and(|e| e.contains("division by zero")),
        "{:?}",
        run.error
    );
    // The failing div_i frame started executing and is counted;
    // print_i never ran.
    let counts: std::collections::HashMap<&str, u64> = run
        .telemetry
        .opcode_counts
        .iter()
        .map(|(op, count)| (op.as_str(), *count))
        .collect();
    assert_eq!(counts.get("div_i"), Some(&1));
    assert_eq!(counts.get("print_i"), None);
}

#[test]
fn telemetry_cli_json_and_text() {
    let dir = std::env::temp_dir().join(format!("pmd_review116_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("prog.pds");
    std::fs::write(
        &path,
        "cap stdio\n%n = const_i64 2\nloop %n {\n  %i = loop_index\n  %p = print_i %i\n}\n",
    )
    .unwrap();
    let path_str = path.to_string_lossy().to_string();
    let (code, stdout, stderr) = cli(&["telemetry", &path_str]);
    assert_eq!(code, 0, "{stdout} {stderr}");
    let doc = parse_json(&stdout).unwrap();
    assert_eq!(doc.get("ok"), Some(&JsonValue::Bool(true)));
    let telemetry = doc.get("telemetry").expect("telemetry field");
    assert_eq!(telemetry.get("totalExecuted"), Some(&JsonValue::Num(8.0)));
    let (code, stdout, _) = cli(&["telemetry", "--text", &path_str]);
    assert_eq!(code, 0, "{stdout}");
    assert!(
        stdout.contains("telemetry: 8 frame(s) executed"),
        "{stdout}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
