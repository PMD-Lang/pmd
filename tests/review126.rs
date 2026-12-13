//! 1.0.26: fixes for defects found by adversarial review of
//! 1.0.25 — repair capability-policy bypass through `cap`
//! whitespace variants, native stack overflow on deep recursion
//! with many locals, JSON `-0` sign loss, arena generator
//! validation, MCP `run` partial-output loss, lane-conversion
//! auto-apply across a semantic-domain change, and typo repair
//! rewriting the LHS instead of the opcode/operand token.

use pmd::agent::{repair_source, repair_source_with_policy, RepairPolicy};
use pmd::{assemble, parse_json, run, run_capturing, stringify_json, JsonValue};

fn deny(cap: &str) -> RepairPolicy {
    RepairPolicy {
        allow: None,
        deny: vec![cap.into()],
        allow_capability_escalation: true,
    }
}

#[test]
fn repair_policy_sees_every_cap_whitespace_variant() {
    // The assembler tokenizes `cap` on any whitespace with commas
    // optional; the repair policy must see the same declarations
    // (it reads them from the assembled Program, like audit).
    for decl in [
        "cap stdio, ffi",
        "cap stdio,ffi",
        "cap stdio ffi",
        "cap\tstdio, ffi",
        "cap\tstdio\tffi",
        "cap\u{b}stdio, ffi", // vertical tab
        "cap\u{c}stdio, ffi", // form feed
        "cap  stdio ,  ffi",
        "cap ffi\ncap stdio",
    ] {
        let src = format!("{decl}\n%x = const_i64 1\n%p = print_i %x\n");
        let report = repair_source_with_policy(&src, 8, &deny("ffi"));
        assert!(!report.ok, "{decl:?} bypassed the deny list");
        assert!(
            report
                .policy_violations
                .iter()
                .any(|v| v.contains("ffi") && v.contains("deny")),
            "{decl:?}: {:?}",
            report.policy_violations
        );
        assert_eq!(
            report.final_diagnostic.map(|d| d.code),
            Some("PMD_POLICY"),
            "{decl:?}"
        );
    }
    // Deny wins even when the program is broken elsewhere and the
    // capability would only be reached after another repair.
    let src = "cap\tstdio ffi\n%x = const_i64 1\n%p = prnt_i %x\n";
    let report = repair_source_with_policy(src, 8, &deny("ffi"));
    assert!(!report.ok);
    assert!(!report.policy_violations.is_empty());
    // Allow-list form: anything outside the list is a violation,
    // however the declaration is spaced.
    let policy = RepairPolicy {
        allow: Some(vec!["stdio".into()]),
        deny: Vec::new(),
        allow_capability_escalation: false,
    };
    let report = repair_source_with_policy(
        "cap stdio ffi\n%x = const_i64 1\n%p = print_i %x\n",
        8,
        &policy,
    );
    assert!(!report.ok && !report.policy_violations.is_empty());
}

#[test]
fn repair_cli_write_is_blocked_by_denied_capability() {
    let dir = std::env::temp_dir().join(format!("pmd126_write_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("prog.pds");
    let src = "cap\tstdio ffi\n%x = const_i64 1\n%p = print_i %x\n";
    std::fs::write(&path, src).expect("write source");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_pmd"))
        .args(["repair", path.to_str().unwrap(), "--deny", "ffi", "--write"])
        .output()
        .expect("run pmd repair");
    assert!(!out.status.success(), "repair --write must fail");
    assert_eq!(
        std::fs::read_to_string(&path).expect("read back"),
        src,
        "--write must not touch a policy-violating program"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn deep_recursion_source(locals: usize, depth: i64, limit: Option<u32>) -> String {
    let mut src = String::from("cap stdio\n");
    if let Some(limit) = limit {
        src.push_str(&format!("limit call_depth {limit}\n"));
    }
    src.push_str("fn f(i64) -> i64 {\n  %n = param 0\n");
    for i in 0..locals {
        src.push_str(&format!("  %v{i} = const_i64 {i}\n"));
    }
    src.push_str(
        "  %zero = const_i64 0\n  %done = cmp_eq_i %n %zero\n  \
         %br = jump_if_false %done cont\n  %r0 = return %v0\n  \
         label cont:\n  %one = const_i64 1\n  %m = sub_i %n %one\n  \
         %rec = call f %m\n",
    );
    src.push_str(&format!(
        "  %s = add_i %rec %v{}\n  %out = return %s\n}}\n",
        locals - 1
    ));
    src.push_str(&format!(
        "%d = const_i64 {depth}\n%r = call f %d\n%p = print_i %r\n"
    ));
    src
}

#[test]
fn native_deep_recursion_with_many_locals_does_not_crash() {
    // 8,000 locals at depth 63 (default limit 64) and 2,000
    // locals at depth 255 overflowed the default 8 MiB process
    // stack natively (SIGSEGV) while the interpreter succeeded.
    // The native entry now reserves a frame stack sized from the
    // declared limits; both must match the interpreter exactly.
    for (locals, depth, limit) in [(8000, 63, None), (2000, 255, Some(256))] {
        let src = deep_recursion_source(locals, depth, limit);
        let prog = assemble(&src).expect("assemble");
        let expected = run(&prog).expect("interpreter").lines;
        assert_eq!(expected.len(), 1);
        let out = run_native_host(&prog);
        assert!(
            out.status.success(),
            "{locals} locals depth {depth}: native exit {:?}, stderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout).trim(),
            expected[0],
            "{locals} locals depth {depth}"
        );
    }
}

fn run_native_host(prog: &pmd::Program) -> std::process::Output {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    let (target, name) = (pmd::AotTarget::X86_64, "prog");
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    let (target, name) = (pmd::AotTarget::AArch64, "prog");
    #[cfg(target_os = "windows")]
    let (target, name) = (pmd::AotTarget::WindowsX86_64, "prog.exe");
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let (target, name) = (pmd::AotTarget::MacosArm64, "prog");
    let bytes = pmd::compile_aot(prog, target).expect("compile native");
    let dir = std::env::temp_dir().join(format!(
        "pmd126_native_{}_{}",
        std::process::id(),
        prog.frames.len()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join(name);
    std::fs::write(&path, &bytes).expect("write binary");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod +x");
    }
    for attempt in 0..50 {
        match std::process::Command::new(&path).output() {
            Ok(out) => return out,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 49 => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => panic!("run native binary: {e}"),
        }
    }
    unreachable!()
}

#[test]
fn json_negative_zero_keeps_its_sign() {
    for (text, canonical) in [
        ("-0", "-0"),
        ("-0.0", "-0"),
        ("-0e0", "-0"),
        ("[-0,0]", "[-0,0]"),
    ] {
        let value = parse_json(text).expect("parse");
        assert_eq!(
            stringify_json(&value).expect("stringify"),
            canonical,
            "{text}"
        );
    }
    match parse_json("-0").expect("parse") {
        JsonValue::Num(x) => assert!(x == 0.0 && x.is_sign_negative()),
        other => panic!("expected number, got {other:?}"),
    }
    assert_eq!(
        stringify_json(&JsonValue::Num(-0.0)).expect("stringify"),
        "-0"
    );
    assert_eq!(
        stringify_json(&JsonValue::Num(0.0)).expect("stringify"),
        "0"
    );
    // End to end through the interpreter opcodes.
    let src = "cap stdio\n%s = const_str \"-0\"\n%j = json_parse %s\n\
               %out = json_stringify %j\n%p = print_str %out\n\
               %f = const_f64 -0.0\n%j2 = json_from_f64 %f\n\
               %out2 = json_stringify %j2\n%p2 = print_str %out2\n";
    let prog = assemble(src).expect("assemble");
    assert_eq!(run(&prog).expect("run").lines, vec!["-0", "-0"]);
    // Native parity (embedded runtime parser/stringifier).
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    {
        let out = run_native_host(&prog);
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout), "-0\n-0\n");
    }
}

#[test]
fn arena_generator_parameter_validation() {
    let prog = |gen: &str| {
        format!(
            "cap stdio\narena a f64 4 gen {gen}\n%v = load_arena a\n\
             %r = reduce_sum %v\n%p = print_f %r\n"
        )
    };
    for gen in ["seq_mod 0", "seq_mod -3"] {
        let err = assemble(&prog(gen)).expect_err("seq_mod must be positive");
        assert!(err.contains("seq_mod") && err.contains("positive"), "{err}");
    }
    // Present but out of i32 range: the message must say so, not
    // claim the parameter is missing.
    for gen in [
        "const 3000000000",
        "seq_mod 3000000000",
        "const -3000000000",
    ] {
        let err = assemble(&prog(gen)).expect_err("parameter out of i32 range");
        assert!(err.contains("i32"), "{gen}: {err}");
        assert!(!err.contains("needs a parameter"), "{gen}: {err}");
    }
    let err = assemble(&prog("const")).expect_err("missing parameter");
    assert!(err.contains("needs an i32 parameter"), "{err}");
    // A hand-crafted .pd descriptor with seq_mod <= 0 fails
    // verification instead of silently generating zeros.
    let mut bad = assemble(&prog("seq_mod 2")).expect("assemble");
    bad.arenas[0].gen_param = 0;
    let err = pmd::verify(&bad).expect_err("verify rejects seq_mod 0");
    assert!(err.contains("seq_mod"), "{err}");
    bad.arenas[0].gen = 9;
    assert!(pmd::verify(&bad).is_err(), "unknown generator rejected");
    // Valid generators still work.
    let ok = assemble(&prog("seq_mod 3")).expect("assemble");
    assert_eq!(run(&ok).expect("run").lines, vec!["3"]);
}

#[test]
fn mcp_run_keeps_partial_stdout_on_runtime_error() {
    let src = "cap stdio\n%x = const_i64 1\n%p = print_i %x\n\
               %y = const_i64 0\n%z = div_i %x %y\n%p2 = print_i %z\n";
    // Library level.
    let prog = assemble(src).expect("assemble");
    let captured = run_capturing(&prog);
    assert_eq!(captured.lines, vec!["1"]);
    assert!(captured.result.is_err());
    // MCP level: lines + error + isError, like telemetry/record.
    let msg = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":\
         {{\"name\":\"run\",\"arguments\":{{\"source\":{}}}}}}}",
        stringify_json(&JsonValue::Str(src.into())).unwrap()
    );
    let resp =
        parse_json(&pmd::mcp::handle_message(&msg).expect("response")).expect("parse response");
    let result = resp.get("result").expect("result");
    assert_eq!(result.get("isError"), Some(&JsonValue::Bool(true)));
    let structured = result.get("structuredContent").expect("structured");
    assert_eq!(structured.get("ok"), Some(&JsonValue::Bool(false)));
    assert_eq!(
        structured.get("lines"),
        Some(&JsonValue::Arr(vec![JsonValue::Str("1".into())]))
    );
    assert!(structured.get("error").is_some());
}

#[test]
fn lane_conversion_to_path_or_sql_is_suggested_not_applied() {
    // i64 -> str for a path/SQL operand changes the semantic
    // domain (digits become a filename/query): suggest only.
    for src in [
        "cap stdio, fs_read\n%n = const_i64 123\n%s = file_read_str %n\n%p = print_str %s\n",
        "cap stdio, db\n%n = const_i64 123\n%db = sqlite_open %n\n%p = print_i %db\n",
        "cap stdio, fs_read\n%n = const_i64 123\n%b = file_exists %n\n%p = print_bool %b\n",
    ] {
        let report = repair_source(src, 8);
        assert!(!report.ok, "{src}");
        assert_eq!(report.applied_patches(), 0, "{src}");
        let patch = &report.steps[0].patches[0];
        assert_eq!(patch.kind, "insert_conversion");
        assert!(!patch.applied && patch.verified);
        assert!(
            patch.description.contains("semantic"),
            "{}",
            patch.description
        );
    }
    // A plain numeric-to-text conversion for printing is still a
    // total fix and applies when it uniquely verifies.
    let report = repair_source(
        "cap stdio\n%n = const_i64 123\n%t = const_str \"!\"\n%s = str_concat %n %t\n%p = print_str %s\n",
        8,
    );
    assert!(report.ok, "{}", report.to_human());
}

#[test]
fn typo_repair_replaces_opcode_and_operand_not_lhs() {
    // LHS spelled like the opcode typo.
    let report = repair_source("cap stdio\n%x = const_i64 7\n%prnt_i = prnt_i %x\n", 8);
    assert!(report.ok, "{}", report.to_human());
    assert!(report.repaired_source.contains("%prnt_i = print_i %x"));
    // LHS spelled like the unknown operand.
    let report = repair_source(
        "cap stdio\n%count = const_i64 7\n%cout = print_i %cout\n",
        8,
    );
    assert!(report.ok, "{}", report.to_human());
    assert!(report.repaired_source.contains("%cout = print_i %count"));
    // LHS spelled like the unknown function name.
    let report = repair_source(
        "cap stdio\nfn double(i64) -> i64 {\n  %x = param 0\n  %r = add_i %x %x\n  %o = return %r\n}\n%three = const_i64 3\n%doubl = call doubl %three\n%p = print_i %doubl\n",
        8,
    );
    assert!(report.ok, "{}", report.to_human());
    assert!(report
        .repaired_source
        .contains("%doubl = call double %three"));
    // Lane-sibling swap with LHS spelled like the opcode.
    let report = repair_source(
        "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%add_f = add_f %a %b\n%p = print_i %add_f\n",
        8,
    );
    assert!(report.ok, "{}", report.to_human());
    assert!(report.repaired_source.contains("%add_f = add_i %a %b"));
}
