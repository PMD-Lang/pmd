//! 1.0.3 agent tools: repair loop, capability audit, semantic
//! diff/fingerprint, budget estimate — library API, MCP tools, and
//! the CLI subcommands with their CI exit codes.

use std::path::PathBuf;
use std::process::Command;

use pmd::agent::{
    audit_program, diff_programs, estimate_budget, fingerprint, parse_capability_list,
    repair_source, repair_source_with_policy, sha256_hex, AuditPolicy, BudgetLimits, RepairPolicy,
};

/// Repair with capability escalation explicitly approved (the
/// pre-1.0.15 default behaviour; PMD-002 made it opt-in).
fn repair_approved(source: &str, max_rounds: usize) -> pmd::agent::RepairReport {
    repair_source_with_policy(
        source,
        max_rounds,
        &RepairPolicy {
            allow_capability_escalation: true,
            ..RepairPolicy::default()
        },
    )
}
use pmd::mcp::handle_message;
use pmd::{assemble, parse_json, run, stringify_json, JsonValue, Program};

#[cfg(target_os = "macos")]
const LIBC: &str = "libSystem.B.dylib";
#[cfg(target_os = "windows")]
const LIBC: &str = "msvcrt.dll";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
const LIBC: &str = "libc.so.6";

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "pmd_agent_tools_{}_{}_{}",
        std::process::id(),
        name,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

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

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn text(s: &str) -> JsonValue {
    JsonValue::Str(s.to_string())
}

fn mcp_call(name: &str, arguments: JsonValue) -> JsonValue {
    let msg = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{{\"name\":{},\"arguments\":{}}}}}",
        stringify_json(&text(name)).unwrap(),
        stringify_json(&arguments).unwrap()
    );
    let resp = parse_json(&handle_message(&msg).unwrap()).unwrap();
    resp.get("result")
        .and_then(|r| r.get("structuredContent"))
        .cloned()
        .unwrap_or_else(|| panic!("no structuredContent in {resp:?}"))
}

// ---------------------------------------------------------------------
// SHA-256 + fingerprint basics
// ---------------------------------------------------------------------

#[test]
fn sha256_matches_standard_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
}

// ---------------------------------------------------------------------
// Repair loop
// ---------------------------------------------------------------------

#[test]
fn repair_fixes_opcode_typo_and_missing_capability_to_pass() {
    // Simulates an agent: broken program in, repaired program out,
    // then the agent runs it and gets the intended output.
    let broken = "\
# agent wrote this
%x = const_i64 40
%y = const_i64 2
%sum = add_i %x %y
%p = prnt_i %sum
";
    // Default policy (PMD-002): the opcode typo is fixed, but
    // adding `cap stdio` is blocked without explicit approval.
    let blocked = repair_source(broken, 8);
    assert!(!blocked.ok, "{}", blocked.to_human());
    assert_eq!(blocked.applied_patches(), 1);
    assert!(!blocked.repaired_source.starts_with("cap stdio"));
    assert!(blocked
        .audit_trail
        .iter()
        .any(|e| e.action == "add_capability" && e.decision == "blocked"));
    let report = repair_approved(broken, 8);
    assert!(report.ok, "{}", report.to_human());
    assert_eq!(report.steps.len(), 2);
    assert_eq!(report.applied_patches(), 2);
    assert_eq!(report.steps[0].diagnostic.code, "PMD_UNKNOWN_OPCODE");
    assert_eq!(report.steps[0].patches[0].kind, "fix_opcode");
    assert!(report.steps[0].patches[0].applied);
    assert_eq!(report.steps[1].diagnostic.code, "PMD_CAPABILITY");
    assert_eq!(report.steps[1].patches[0].kind, "add_capability");
    assert!(report.repaired_source.starts_with("cap stdio\n"));
    let prog = assemble(&report.repaired_source).unwrap();
    assert_eq!(run(&prog).unwrap().lines, vec!["42".to_string()]);
    // JSON form carries the same machine-readable patches.
    let json = report.to_json();
    assert_eq!(json.get("ok"), Some(&JsonValue::Bool(true)));
    assert_eq!(json.get("appliedPatches"), Some(&JsonValue::Num(2.0)));
}

#[test]
fn repair_fixes_capability_name_typo() {
    let broken = "cap stdi\n%x = const_i64 1\n%p = print_i %x\n";
    assert!(
        !repair_source(broken, 8).ok,
        "capability grant needs approval"
    );
    let report = repair_approved(broken, 8);
    assert!(report.ok, "{}", report.to_human());
    assert_eq!(report.steps[0].patches[0].kind, "fix_capability_name");
    assert!(report.repaired_source.contains("cap stdio"));
}

#[test]
fn repair_applies_lane_fix_when_downstream_disambiguates() {
    // 1.0.25: print_i downstream means only the swap makes the
    // whole program verify, so it is applied; the conversion
    // stays a listed alternative. (Ambiguous lane fixes are
    // still suggest-only; see tests/review125.rs.)
    let broken = "\
cap stdio
%x = const_i64 40
%y = const_i64 2
%sum = add_f %x %y
%p = print_i %sum
";
    let report = repair_source(broken, 8);
    assert!(report.ok, "{}", report.to_human());
    assert_eq!(report.applied_patches(), 1);
    let kinds: Vec<&str> = report.steps[0].patches.iter().map(|p| p.kind).collect();
    assert_eq!(kinds, vec!["swap_lane_opcode", "insert_conversion"]);
    let swap = &report.steps[0].patches[0];
    assert!(swap.applied);
    assert_eq!(swap.after.as_deref(), Some("%sum = add_i %x %y"));
    assert!(report.repaired_source.contains("add_i"));
}

#[test]
fn repair_does_not_guess_ambiguous_opcode() {
    // `add` is equally close to add_f and add_i: suggest, never apply.
    let broken =
        "cap stdio\n%x = const_i64 1\n%y = const_i64 2\n%sum = add %x %y\n%p = print_i %sum\n";
    let report = repair_source(broken, 8);
    assert!(!report.ok);
    assert_eq!(report.applied_patches(), 0);
    assert_eq!(report.steps[0].patches[0].kind, "fix_opcode");
    assert!(!report.steps[0].patches[0].applied);
}

#[test]
fn repair_already_valid_and_unrepairable() {
    let valid = "cap stdio\n%x = const_i64 1\n%p = print_i %x\n";
    let report = repair_source(valid, 8);
    assert!(report.ok);
    assert!(report.steps.is_empty());
    assert_eq!(report.frames, Some(2));

    let hopeless = "%x = frobnicate %y\n";
    let report = repair_source(hopeless, 8);
    assert!(!report.ok);
    assert!(report.final_diagnostic.is_some());
}

#[test]
fn repair_respects_max_rounds() {
    // Needs two rounds (typo, then capability); one round is not enough.
    let broken = "%x = const_i64 1\n%p = prnt_i %x\n";
    let report = repair_approved(broken, 1);
    assert!(!report.ok);
    assert_eq!(report.steps.len(), 1);
    assert!(repair_approved(broken, 2).ok);
}

// ---------------------------------------------------------------------
// Capability audit
// ---------------------------------------------------------------------

const FILE_PROG: &str = "\
cap stdio, fs_read, fs_write, clock
%path = const_str \"data.txt\"
%content = const_str \"hi\"
%w = file_write_str %path %content
%back = file_read_str %path
%now = time_now_ms
%p = print_str %back
";

#[test]
fn audit_reports_declared_used_and_effect_sites() {
    let prog = assemble(FILE_PROG).unwrap();
    let report = audit_program(&prog, &AuditPolicy::default());
    assert!(report.passed(), "{}", report.to_human());
    assert_eq!(
        report.declared,
        vec!["stdio", "fs_read", "fs_write", "clock"]
    );
    assert_eq!(report.used, vec!["stdio", "fs_read", "fs_write", "clock"]);
    assert!(report.unused_declared.is_empty());
    let ops: Vec<&str> = report.effects.iter().map(|e| e.op).collect();
    assert_eq!(
        ops,
        vec![
            "file_write_str",
            "file_read_str",
            "time_now_ms",
            "print_str"
        ]
    );
    assert_eq!(
        report.effects[0].detail.as_deref(),
        Some("path \"data.txt\"")
    );
}

#[test]
fn audit_policy_allow_deny_and_unused() {
    let prog = assemble("cap stdio, ffi, random\n%x = const_i64 1\n%p = print_i %x\n").unwrap();
    // Default: unused is a warning, verdict passes.
    let report = audit_program(&prog, &AuditPolicy::default());
    assert!(report.passed());
    assert_eq!(report.unused_declared, vec!["random", "ffi"]);
    assert!(!report.warnings.is_empty());
    // Deny list catches even a declared-but-unused capability.
    let report = audit_program(
        &prog,
        &AuditPolicy {
            deny: vec!["ffi".into()],
            ..Default::default()
        },
    );
    assert!(!report.passed());
    assert!(report.violations[0].contains("ffi"));
    // Allow list: anything outside it violates.
    let report = audit_program(
        &prog,
        &AuditPolicy {
            allow: Some(vec!["stdio".into()]),
            ..Default::default()
        },
    );
    assert!(!report.passed());
    assert_eq!(report.violations.len(), 2);
    // fail_on_unused promotes the warning to a violation.
    let report = audit_program(
        &prog,
        &AuditPolicy {
            fail_on_unused: true,
            ..Default::default()
        },
    );
    assert!(!report.passed());
    // Unknown capability names in a policy are rejected loudly.
    assert!(parse_capability_list("stdio,root").is_err());
    assert_eq!(
        parse_capability_list("stdio, fs_read").unwrap(),
        vec!["stdio", "fs_read"]
    );
}

#[test]
fn audit_ffi_sites_and_missing_declaration() {
    let prog = assemble(&format!(
        "cap ffi\n%x = const_i64 -5\n%r = ffi_call_i64 \"{LIBC}\" \"abs\" \"w:i\" %x\n"
    ))
    .unwrap();
    let report = audit_program(&prog, &AuditPolicy::default());
    assert_eq!(report.ffi_libraries, vec![LIBC]);
    assert_eq!(
        report.effects[0].detail.as_deref(),
        Some(format!("{LIBC}:abs").as_str())
    );
    assert!(report
        .warnings
        .iter()
        .any(|w| w.contains("native-code trust")));

    // A decoded .pd that was never verified: used but not declared.
    let mut unverified = assemble("cap stdio\n%x = const_i64 1\n%p = print_i %x\n").unwrap();
    unverified.caps = 0;
    let decoded = Program::decode(&unverified.encode()).unwrap();
    let report = audit_program(&decoded, &AuditPolicy::default());
    assert_eq!(report.missing, vec!["stdio"]);
    assert!(!report.passed());
}

#[test]
fn audit_net_handler_counts_as_used() {
    let prog = assemble(
        "\
cap net
fn handle(str, str, str, str, str) -> str {
  %body = param 3
  %out = return %body
}
%x = const_i64 1
",
    )
    .unwrap();
    let report = audit_program(&prog, &AuditPolicy::default());
    assert_eq!(report.used, vec!["net"]);
    assert!(report.effects.iter().any(|e| e.op == "http_handler"));
}

// ---------------------------------------------------------------------
// Semantic diff / fingerprint
// ---------------------------------------------------------------------

const PROG_A: &str = "\
cap stdio
%x = const_i64 40
%y = const_i64 2
%sum = add_i %x %y
%p = print_i %sum
";

#[test]
fn fingerprint_ignores_comments_renames_and_pool_order() {
    let renamed = "\
# a different comment

cap stdio
%alpha = const_i64 40
%beta = const_i64 2
%total = add_i %alpha %beta
%out = print_i %total
";
    let a = assemble(PROG_A).unwrap();
    let b = assemble(renamed).unwrap();
    assert_eq!(fingerprint(&a), fingerprint(&b));
    let diff = diff_programs(&a, &b);
    assert!(diff.identical);
    assert!(diff.frames_added.is_empty() && diff.frames_removed.is_empty());
    assert!(diff.behavior_risks.is_empty());
    // Encode/decode roundtrip keeps the fingerprint.
    let decoded = Program::decode(&a.encode()).unwrap();
    assert_eq!(fingerprint(&a), fingerprint(&decoded));
}

#[test]
fn diff_reports_value_capability_and_effect_changes() {
    let changed = "\
cap stdio, fs_write
%x = const_i64 41
%y = const_i64 2
%sum = add_i %x %y
%p = print_i %sum
%path = const_str \"out.txt\"
%w = file_write_str %path %path
";
    let diff = diff_programs(&assemble(PROG_A).unwrap(), &assemble(changed).unwrap());
    assert!(!diff.identical);
    assert_eq!(diff.capabilities_added, vec!["fs_write"]);
    assert!(diff
        .opcode_delta
        .iter()
        .any(|(op, a, b)| op == "file_write_str" && *a == 0 && *b == 1));
    // The changed constant and everything downstream of it differ.
    assert_eq!(diff.frames_added.len(), 5);
    assert_eq!(diff.frames_removed.len(), 3);
    assert!(diff
        .behavior_risks
        .iter()
        .any(|r| r.contains("capability widened")));
    assert!(diff.behavior_risks.iter().any(|r| r.contains("new effect")));
}

#[test]
fn diff_reports_signature_and_limit_changes() {
    let a = assemble(
        "\
cap stdio
fn add(i64, i64) -> i64 {
  %x = param 0
  %y = param 1
  %s = add_i %x %y
  %out = return %s
}
%one = const_i64 1
%two = const_i64 2
%r = call add %one %two
%p = print_i %r
",
    )
    .unwrap();
    let b = assemble(
        "\
cap stdio
limit call_depth 128
fn add(i64) -> i64 {
  %x = param 0
  %out = return %x
}
%one = const_i64 1
%r = call add %one
%p = print_i %r
",
    )
    .unwrap();
    let diff = diff_programs(&a, &b);
    assert_eq!(diff.signatures_changed.len(), 1);
    assert!(diff.signatures_changed[0].contains("add(i64, i64)"));
    assert_eq!(diff.limits_changed, vec!["call_depth 64 -> 128"]);
    assert!(diff.behavior_risks.iter().any(|r| r.contains("signature")));
    assert!(diff
        .behavior_risks
        .iter()
        .any(|r| r.contains("limits raised")));
}

// ---------------------------------------------------------------------
// Budget estimate
// ---------------------------------------------------------------------

#[test]
fn budget_folds_constant_loops_and_calls() {
    let prog = assemble(
        "\
cap stdio
arena a0 f64 4096 gen seq_mod 200
fn double(i64) -> i64 {
  %x = param 0
  %two = const_i64 2
  %r = mul_i %x %two
  %out = return %r
}
%n = const_i64 5
loop %n {
  %i = loop_index
  %d = call double %i
  %p = print_i %d
}
",
    )
    .unwrap();
    let report = estimate_budget(&prog, &BudgetLimits::default());
    assert!(report.passed(), "{}", report.to_human());
    // main: const + loop_start + 5*(loop_index + arg + call + print
    // + loop_end) = 2 + 25 = 27; each call runs double's 4 frames,
    // 5 calls = 20. Total 47.
    assert_eq!(report.estimated_executed_frames, Some(47));
    assert_eq!(report.estimated_calls, Some(5));
    assert_eq!(report.static_call_depth, Some(1));
    assert_eq!(report.loops.len(), 1);
    assert_eq!(report.loops[0].count, Some(5));
    assert_eq!(report.arena_bytes, 4096 * 8);
    // Over-budget verdicts.
    let report = estimate_budget(
        &prog,
        &BudgetLimits {
            max_executed_frames: Some(46),
            ..Default::default()
        },
    );
    assert!(!report.passed());
    assert!(report.violations[0].contains("47 exceeds budget 46"));
    let report = estimate_budget(
        &prog,
        &BudgetLimits {
            max_executed_frames: Some(47),
            max_arena_bytes: Some(4096 * 8),
            ..Default::default()
        },
    );
    assert!(report.passed());
}

#[test]
fn budget_nested_loops_and_constant_arithmetic() {
    let prog = assemble(
        "\
cap stdio
%n = const_i64 3
%m = const_i64 4
%total = mul_i %n %m
loop %total {
  %i = loop_index
  loop %n {
    %j = loop_index
    %p = print_i %j
  }
}
",
    )
    .unwrap();
    let report = estimate_budget(&prog, &BudgetLimits::default());
    assert_eq!(report.loops[0].count, Some(12));
    assert_eq!(report.loops[1].count, Some(3));
    assert_eq!(report.loops[1].nesting, 2);
    // 3 consts + loop_start + 12*(loop_index + loop_start
    //   + 3*(loop_index + print + loop_end) + loop_end)
    // = 4 + 12*(2 + 9 + 1) = 148
    assert_eq!(report.estimated_executed_frames, Some(148));
}

#[test]
fn budget_unknowns_for_recursion_and_runtime_loops() {
    let recursive = assemble(
        "\
cap stdio
fn fact(i64) -> i64 {
  %n = param 0
  %one = const_i64 1
  %two = const_i64 2
  %is_base = cmp_lt_i %n %two
  %j = jump_if_false %is_base recurse
  %r = return %one
  label recurse:
  %n1 = sub_i %n %one
  %rec = call fact %n1
  %res = mul_i %n %rec
  %out = return %res
}
%ten = const_i64 10
%f = call fact %ten
%p = print_i %f
",
    )
    .unwrap();
    let report = estimate_budget(&recursive, &BudgetLimits::default());
    assert_eq!(report.recursive_functions, vec!["fact"]);
    assert_eq!(report.estimated_executed_frames, None);
    assert_eq!(report.static_call_depth, None);
    assert!(report.unknowns.iter().any(|u| u.contains("recursive")));
    // Unknown passes by default, fails under strict_unknown.
    let limits = BudgetLimits {
        max_executed_frames: Some(1000),
        ..Default::default()
    };
    assert!(estimate_budget(&recursive, &limits).passed());
    let strict = BudgetLimits {
        strict_unknown: true,
        ..limits
    };
    assert!(!estimate_budget(&recursive, &strict).passed());
    // Declared-limit budgets still apply to recursive programs.
    let report = estimate_budget(
        &recursive,
        &BudgetLimits {
            max_call_depth: Some(8),
            ..Default::default()
        },
    );
    assert!(!report.passed());
    assert!(report.violations[0].contains("call_depth 64 exceeds budget 8"));
}

// ---------------------------------------------------------------------
// MCP tools
// ---------------------------------------------------------------------

#[test]
fn mcp_tools_list_has_twenty_one_tools() {
    let msg = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}";
    let resp = parse_json(&handle_message(msg).unwrap()).unwrap();
    let tools = resp
        .get("result")
        .and_then(|r| r.get("tools"))
        .cloned()
        .unwrap();
    let names: Vec<String> = match tools {
        JsonValue::Arr(items) => items
            .iter()
            .filter_map(|t| {
                t.get("name")
                    .and_then(|n| n.as_str())
                    .map(|s| s.to_string())
            })
            .collect(),
        _ => panic!("tools is not an array"),
    };
    assert_eq!(names.len(), 22);
    for expected in [
        "repair",
        "audit",
        "diff",
        "budget",
        "certify",
        "verify_cert",
        "record",
        "replay",
        "difftest",
        "telemetry",
        "ownership",
    ] {
        assert!(names.iter().any(|n| n == expected), "{names:?}");
    }
}

#[test]
fn mcp_repair_audit_diff_budget() {
    // Default MCP repair policy blocks capability escalation.
    let structured = mcp_call(
        "repair",
        obj(vec![("source", text("%x = const_i64 1\n%p = prnt_i %x\n"))]),
    );
    assert_eq!(structured.get("ok"), Some(&JsonValue::Bool(false)));
    let structured = mcp_call(
        "repair",
        obj(vec![
            ("source", text("%x = const_i64 1\n%p = prnt_i %x\n")),
            ("allowCapabilityEscalation", JsonValue::Bool(true)),
        ]),
    );
    assert_eq!(structured.get("ok"), Some(&JsonValue::Bool(true)));
    assert_eq!(structured.get("appliedPatches"), Some(&JsonValue::Num(2.0)));
    assert!(structured
        .get("repairedSource")
        .and_then(|s| s.as_str())
        .unwrap()
        .contains("cap stdio"));

    let structured = mcp_call(
        "audit",
        obj(vec![
            ("source", text(FILE_PROG)),
            (
                "deny",
                JsonValue::Arr(vec![text("fs_write"), text("clock")]),
            ),
        ]),
    );
    assert_eq!(structured.get("ok"), Some(&JsonValue::Bool(false)));
    assert_eq!(
        structured.get("verdict").and_then(|v| v.as_str()),
        Some("fail")
    );

    let structured = mcp_call(
        "diff",
        obj(vec![("sourceA", text(PROG_A)), ("sourceB", text(PROG_A))]),
    );
    assert_eq!(structured.get("identical"), Some(&JsonValue::Bool(true)));

    let structured = mcp_call(
        "budget",
        obj(vec![
            (
                "source",
                text("cap stdio\n%n = const_i64 5\nloop %n {\n  %i = loop_index\n  %p = print_i %i\n}\n"),
            ),
            ("maxExecutedFrames", JsonValue::Num(10.0)),
        ]),
    );
    assert_eq!(structured.get("ok"), Some(&JsonValue::Bool(false)));
    assert_eq!(
        structured.get("estimatedExecutedFrames"),
        Some(&JsonValue::Num(17.0))
    );

    // Bad policy input is a tool error, not a silent pass.
    let structured = mcp_call(
        "audit",
        obj(vec![
            ("source", text(PROG_A)),
            ("deny", JsonValue::Arr(vec![text("root")])),
        ]),
    );
    assert_eq!(structured.get("ok"), Some(&JsonValue::Bool(false)));
    assert!(structured.get("error").is_some());
}

// ---------------------------------------------------------------------
// CLI subcommands + exit codes
// ---------------------------------------------------------------------

#[test]
fn cli_repair_audit_diff_budget() {
    let dir = temp_dir("cli");
    let broken = dir.join("broken.pds");
    std::fs::write(&broken, "%x = const_i64 42\n%p = prnt_i %x\n").unwrap();
    let broken = broken.to_str().unwrap().to_string();

    // Default CLI policy: capability escalation is blocked (exit 1).
    let (code, stdout, _) = cli(&["repair", &broken, "--json"]);
    assert_eq!(code, 1, "{stdout}");
    let report = parse_json(stdout.trim()).unwrap();
    assert_eq!(report.get("ok"), Some(&JsonValue::Bool(false)));
    assert!(report.get("auditTrail").is_some());
    let (code, stdout, _) = cli(&["repair", &broken, "--json", "--allow-capability-escalation"]);
    assert_eq!(code, 0, "{stdout}");
    let report = parse_json(stdout.trim()).unwrap();
    assert_eq!(report.get("ok"), Some(&JsonValue::Bool(true)));

    // --write saves the repaired source; then it runs.
    let (code, _, _) = cli(&[
        "repair",
        &broken,
        "--write",
        "--allow-capability-escalation",
    ]);
    assert_eq!(code, 0);
    let (code, stdout, _) = cli(&["run", &broken]);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "42");

    // Ambiguous lane fix (result unused: swap and conversion
    // both verify) exits 1 and does not write.
    let lane = dir.join("lane.pds");
    std::fs::write(
        &lane,
        "cap stdio\n%x = const_i64 1\n%y = const_i64 2\n%s = add_f %x %y\n%p = print_i %x\n",
    )
    .unwrap();
    let lane = lane.to_str().unwrap().to_string();
    let before = std::fs::read_to_string(&lane).unwrap();
    let (code, stdout, _) = cli(&["repair", &lane, "--write"]);
    assert_eq!(code, 1);
    assert!(stdout.contains("swap_lane_opcode"), "{stdout}");
    assert_eq!(std::fs::read_to_string(&lane).unwrap(), before);

    // Audit gate.
    let file_prog = dir.join("file.pds");
    std::fs::write(&file_prog, FILE_PROG).unwrap();
    let file_prog = file_prog.to_str().unwrap().to_string();
    let (code, stdout, _) = cli(&["audit", &file_prog, "--deny", "fs_write", "--json"]);
    assert_eq!(code, 1, "{stdout}");
    let report = parse_json(stdout.trim()).unwrap();
    assert_eq!(report.get("verdict").and_then(|v| v.as_str()), Some("fail"));
    let (code, _, _) = cli(&[
        "audit",
        &file_prog,
        "--allow",
        "stdio,fs_read,fs_write,clock",
    ]);
    assert_eq!(code, 0);

    // Diff: identical (rename only) vs changed, with --fail-on-diff.
    let a = dir.join("a.pds");
    let b = dir.join("b.pds");
    std::fs::write(&a, PROG_A).unwrap();
    std::fs::write(&b, "# renamed\ncap stdio\n%alpha = const_i64 40\n%beta = const_i64 2\n%total = add_i %alpha %beta\n%out = print_i %total\n").unwrap();
    let (a, b) = (
        a.to_str().unwrap().to_string(),
        b.to_str().unwrap().to_string(),
    );
    let (code, stdout, _) = cli(&["diff", &a, &b, "--fail-on-diff"]);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("identical"), "{stdout}");
    std::fs::write(&b, PROG_A.replace("40", "41")).unwrap();
    let (code, stdout, _) = cli(&["diff", &a, &b, "--fail-on-diff", "--json"]);
    assert_eq!(code, 1, "{stdout}");
    let report = parse_json(stdout.trim()).unwrap();
    assert_eq!(report.get("identical"), Some(&JsonValue::Bool(false)));

    // Budget gate.
    let (code, stdout, _) = cli(&["budget", &a, "--max-frames", "3"]);
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("VIOLATION"), "{stdout}");
    let (code, _, _) = cli(&["budget", &a, "--max-frames", "4", "--json"]);
    assert_eq!(code, 0);
}
