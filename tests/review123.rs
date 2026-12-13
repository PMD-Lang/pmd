//! 1.0.23: formal soundness verification for the 21-opcode
//! i64/bool core fragment. The proof checker must accept exactly
//! the derivations it can re-derive — forged, edited, resealed,
//! stale, or wrong-program proofs are rejected — and the
//! reference semantics must agree with the interpreter on the
//! fragment, ending only in normal completion or a defined error.

use pmd::formal::{
    assess, check_progress_lemmas, check_proof, core_opcode_names, eval_core, prove, DefinedError,
    FormalProof, FormalValue, CORE_OPS,
};
use pmd::{assemble, parse_json, run, stringify_json, JsonValue};

const CORE_PROGRAM: &str = "\
cap stdio
limit call_depth 64
limit call_budget 10000

fn clamp_pos(i64) -> i64 {
  %x = param 0
  %zero = const_i64 0
  %positive = cmp_gt_i %x %zero
  %y = select %positive %x %zero
  %out = return %y
}

%input = const_i64 -5
%args = arg %input
%clamped = call clamp_pos %args
%ten = const_i64 10
%sum = add_i %clamped %ten
%big = cmp_gt_i %sum %ten
%j = jump_if_false %big small
%p1 = print_i %sum
label small:
%p2 = print_bool %big
";

#[test]
fn core_fragment_proves_checks_and_matches_interpreter() {
    assert_eq!(CORE_OPS.len(), 21);
    assert_eq!(core_opcode_names().len(), 21);
    let prog = assemble(CORE_PROGRAM).expect("assemble");
    let assessment = assess(&prog);
    assert!(assessment.eligible, "reason: {:?}", assessment.reason);
    let report = assessment.report.as_ref().expect("report");
    assert_eq!(report.frames, prog.frames.len());
    assert_eq!(report.functions, 1);
    assert_eq!(report.progress_cases_checked, 358);
    assert!(report.step_bound >= prog.frames.len() as u64);

    let outcome = eval_core(&prog).expect("reference semantics must not get stuck");
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.lines, vec!["false".to_string()]);
    assert_eq!(outcome.last, Some(FormalValue::Bool(false)));
    assert!(outcome.steps <= report.step_bound);

    let interpreted = run(&prog).expect("interpreter run");
    assert_eq!(interpreted.lines, outcome.lines);
}

#[test]
fn progress_lemmas_are_machine_checked() {
    // 4 arith ops + 3 compares over 7x7 boundary pairs, logic,
    // select/print/jump over both booleans, call/return, and the
    // depth/budget limits.
    assert_eq!(check_progress_lemmas().expect("progress cases"), 358);
}

/// Re-seal a mutated proof document so the digest matches its
/// (forged) contents: the checker must still reject it by
/// re-derivation, proving the seal is not what is trusted.
fn reseal(doc: &mut JsonValue) {
    // Recompute the compact digest exactly as documented in
    // docs/FORMAL.md / src/formal.rs, over the forged contents.
    let get = |key: &str| {
        doc.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let frames = match doc.get("frames") {
        Some(JsonValue::Num(n)) => *n as usize,
        _ => 0,
    };
    let mut input = format!(
        "pmd-formal-proof/1\ncore-soundness/1\n{}\n{}\n{}",
        get("pmdVersion"),
        get("pdSha256"),
        frames
    );
    if let Some(JsonValue::Arr(steps)) = doc.get("steps") {
        for step in steps {
            let frame = match step.get("frame") {
                Some(JsonValue::Num(n)) => *n as usize,
                _ => 0,
            };
            input.push_str(&format!(
                "\n{} {} {} {}",
                frame,
                step.get("op").and_then(|v| v.as_str()).unwrap_or(""),
                step.get("lane").and_then(|v| v.as_str()).unwrap_or(""),
                step.get("rule").and_then(|v| v.as_str()).unwrap_or("")
            ));
        }
    }
    let digest = pmd::agent::sha256_hex(input.as_bytes());
    if let JsonValue::Obj(pairs) = doc {
        for (k, v) in pairs.iter_mut() {
            if k == "digest" {
                *v = JsonValue::Str(digest.clone());
            }
        }
    }
}

fn get_mut<'a>(doc: &'a mut JsonValue, key: &str) -> Option<&'a mut JsonValue> {
    match doc {
        JsonValue::Obj(pairs) => pairs.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

fn set_field(doc: &mut JsonValue, key: &str, value: JsonValue) {
    if let JsonValue::Obj(pairs) = doc {
        for (k, v) in pairs.iter_mut() {
            if k == key {
                *v = value;
                return;
            }
        }
        pairs.push((key.to_string(), value));
    }
}

fn set_step_field(doc: &mut JsonValue, step: usize, key: &str, value: JsonValue) {
    if let Some(JsonValue::Arr(steps)) = get_mut(doc, "steps") {
        if let JsonValue::Obj(pairs) = &mut steps[step] {
            for (k, v) in pairs.iter_mut() {
                if k == key {
                    *v = value;
                    return;
                }
            }
        }
    }
    panic!("step field not found");
}

#[test]
fn checker_rejects_forged_edited_and_wrong_program_proofs() {
    let prog = assemble(CORE_PROGRAM).expect("assemble");
    let proof = prove(&prog).expect("prove");
    check_proof(&prog, &proof).expect("genuine proof checks");

    // Round-trip through JSON.
    let parsed = FormalProof::from_json(&proof.to_json()).expect("parse proof");
    assert_eq!(parsed, proof);
    check_proof(&prog, &parsed).expect("round-tripped proof checks");

    let base = proof.to_json();
    let reject = |doc: &JsonValue, what: &str| {
        let forged = FormalProof::from_json(doc)
            .unwrap_or_else(|e| panic!("{what}: forged proof should parse, got {e}"));
        assert!(
            check_proof(&prog, &forged).is_err(),
            "{what}: checker accepted a forged proof"
        );
    };

    // Edited lane, resealed so only re-derivation can catch it.
    let mut doc = base.clone();
    set_step_field(&mut doc, 0, "lane", JsonValue::Str("bool".into()));
    reseal(&mut doc);
    reject(&doc, "edited lane resealed");

    // Edited rule, resealed.
    let mut doc = base.clone();
    set_step_field(&mut doc, 2, "rule", JsonValue::Str("T-ArithI".into()));
    reseal(&mut doc);
    reject(&doc, "edited rule resealed");

    // Edited opcode, resealed.
    let mut doc = base.clone();
    set_step_field(&mut doc, 2, "op", JsonValue::Str("add_i".into()));
    reseal(&mut doc);
    reject(&doc, "edited opcode resealed");

    // Dropped step, resealed.
    let mut doc = base.clone();
    if let Some(JsonValue::Arr(steps)) = get_mut(&mut doc, "steps") {
        steps.pop();
    }
    reseal(&mut doc);
    reject(&doc, "dropped step resealed");

    // Stale toolchain version, resealed.
    let mut doc = base.clone();
    set_field(&mut doc, "pmdVersion", JsonValue::Str("1.0.21".into()));
    reseal(&mut doc);
    reject(&doc, "stale version resealed");

    // Tampered digest without resealing.
    let mut doc = base.clone();
    set_field(&mut doc, "digest", JsonValue::Str("00".repeat(32)));
    reject(&doc, "tampered digest");

    // Unknown field is a parse error, never ignored.
    let mut doc = base.clone();
    set_field(&mut doc, "approvedBy", JsonValue::Str("nobody".into()));
    assert!(FormalProof::from_json(&doc).is_err());

    // A genuine proof for a different program.
    let other = assemble("cap stdio\n%x = const_i64 1\n%p = print_i %x\n").expect("assemble");
    let other_proof = prove(&other).expect("prove other");
    assert!(check_proof(&prog, &other_proof).is_err());
    assert!(check_proof(&other, &proof).is_err());
}

#[test]
fn outside_fragment_is_a_scope_statement_with_precise_reason() {
    let cases: &[(&str, &str)] = &[
        (
            "cap stdio\n%x = const_f64 1.5\n%p = print_f %x\n",
            "outside the 21-opcode core fragment",
        ),
        (
            "cap stdio, fs_read\n%x = const_i64 1\n%p = print_i %x\n",
            "only stdio",
        ),
        (
            "global g i64 1\n%x = const_i64 1\n",
            "globals/constants are outside",
        ),
        (
            // The general verifier accepts this; the interpreter
            // raises a defined error. The fragment excludes it so
            // the theorem can promise definedness.
            "cap stdio\n%c = const_bool false\n%j = jump_if_false %c L\n%x = const_i64 1\nlabel L:\n%p = print_i %x\n",
            "dominance",
        ),
        (
            "fn f(i64) -> i64 {\n  %x = param 0\n  %out = return %x\n  %y = add_i %x %x\n}\n%a = const_i64 1\n",
            "does not end in a return",
        ),
        (
            "cap stdio\n%c = const_bool true\n%j = jump_if_false %c end\n%x = const_i64 1\n%p = print_i %x\nlabel end:\n",
            "strictly inside",
        ),
        (
            "fn f(str) -> i64 {\n  %s = param 0\n  %n = str_len %s\n  %out = return %n\n}\n%a = const_i64 1\n",
            "outside the core fragment (i64/bool only)",
        ),
    ];
    for (source, needle) in cases {
        let prog = assemble(source).unwrap_or_else(|e| panic!("assemble {source:?}: {e}"));
        let assessment = assess(&prog);
        assert!(!assessment.eligible, "should be ineligible: {source}");
        let reason = assessment.reason.as_deref().unwrap_or("");
        assert!(
            reason.contains(needle),
            "reason {reason:?} should contain {needle:?} for {source:?}"
        );
        assert!(prove(&prog).is_err());
    }
}

#[test]
fn defined_errors_are_outcomes_not_stuck_states() {
    let cases: &[(&str, &str, &str)] = &[
        (
            "cap stdio\n%a = const_i64 9223372036854775807\n%b = const_i64 1\n%c = add_i %a %b\n%p = print_i %c\n",
            "integer_overflow",
            "integer overflow",
        ),
        (
            "cap stdio\n%a = const_i64 1\n%b = const_i64 0\n%c = div_i %a %b\n%p = print_i %c\n",
            "integer_division_by_zero",
            "division by zero",
        ),
        (
            "limit call_depth 4\nfn f(i64) -> i64 {\n  %x = param 0\n  %args = arg %x\n  %y = call f %args\n  %out = return %y\n}\n%a = const_i64 1\n%args = arg %a\n%r = call f %args\n",
            "call_depth_limit",
            "call depth",
        ),
        (
            "limit call_depth 256\nlimit call_budget 8\nfn f(i64) -> i64 {\n  %x = param 0\n  %args = arg %x\n  %y = call f %args\n  %out = return %y\n}\n%a = const_i64 1\n%args = arg %a\n%r = call f %args\n",
            "call_budget_limit",
            "call budget",
        ),
    ];
    for (source, kind, interpreter_needle) in cases {
        let prog = assemble(source).expect("assemble");
        assert!(assess(&prog).eligible, "eligible: {source}");
        let outcome = eval_core(&prog).expect("defined error, not stuck");
        let error: DefinedError = outcome.error.expect("defined error outcome");
        assert_eq!(error.kind(), *kind);
        let interpreted = run(&prog).expect_err("interpreter also errors");
        assert!(
            interpreted.contains(interpreter_needle),
            "interpreter error {interpreted:?} should contain {interpreter_needle:?}"
        );
    }
}

/// Seeded generator of core-fragment main programs: straight-line
/// SSA over i64/bool pools with occasional dominated jumps over a
/// print. Reference semantics and interpreter must agree exactly.
#[test]
fn generated_core_programs_agree_with_interpreter() {
    let mut state = 0x2026_1213_1023u64;
    let mut next = move || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) as u32
    };
    let mut completed = 0usize;
    let mut defined_errors = 0usize;
    for program_idx in 0..500 {
        let mut src = String::from("cap stdio\n");
        let mut ints: Vec<String> = Vec::new();
        let mut bools: Vec<String> = Vec::new();
        let frames = 6 + (next() % 24) as usize;
        for i in 0..frames {
            let name = format!("%v{i}");
            match next() % 10 {
                0 | 1 => {
                    let value = (next() % 21) as i64 - 10;
                    src.push_str(&format!("{name} = const_i64 {value}\n"));
                    ints.push(name);
                }
                2 if ints.len() >= 2 => {
                    let a = &ints[(next() as usize) % ints.len()];
                    let b = &ints[(next() as usize) % ints.len()];
                    let op = ["add_i", "sub_i", "mul_i", "div_i"][(next() % 4) as usize];
                    src.push_str(&format!("{name} = {op} {a} {b}\n"));
                    ints.push(name);
                }
                3 if ints.len() >= 2 => {
                    let a = &ints[(next() as usize) % ints.len()];
                    let b = &ints[(next() as usize) % ints.len()];
                    let op = ["cmp_gt_i", "cmp_lt_i", "cmp_eq_i"][(next() % 3) as usize];
                    src.push_str(&format!("{name} = {op} {a} {b}\n"));
                    bools.push(name);
                }
                4 => {
                    let value = next() % 2 == 0;
                    src.push_str(&format!("{name} = const_bool {value}\n"));
                    bools.push(name);
                }
                5 if !bools.is_empty() => {
                    let a = &bools[(next() as usize) % bools.len()];
                    src.push_str(&format!("{name} = not_bool {a}\n"));
                    bools.push(name);
                }
                6 if bools.len() >= 2 => {
                    let a = &bools[(next() as usize) % bools.len()];
                    let b = &bools[(next() as usize) % bools.len()];
                    let op = if next() % 2 == 0 {
                        "and_bool"
                    } else {
                        "or_bool"
                    };
                    src.push_str(&format!("{name} = {op} {a} {b}\n"));
                    bools.push(name);
                }
                7 if !bools.is_empty() && ints.len() >= 2 => {
                    let mask = &bools[(next() as usize) % bools.len()];
                    let a = &ints[(next() as usize) % ints.len()];
                    let b = &ints[(next() as usize) % ints.len()];
                    src.push_str(&format!("{name} = select {mask} {a} {b}\n"));
                    ints.push(name);
                }
                8 if !bools.is_empty() && !ints.is_empty() => {
                    // Dominated jump over a print: the printed
                    // value is defined before the jump.
                    let cond = bools[(next() as usize) % bools.len()].clone();
                    let value = ints[(next() as usize) % ints.len()].clone();
                    src.push_str(&format!("{name} = jump_if_false {cond} L{i}\n"));
                    src.push_str(&format!("%skip{i} = print_i {value}\n"));
                    src.push_str(&format!("label L{i}:\n"));
                    bools.push(name);
                }
                _ if !ints.is_empty() => {
                    let a = &ints[(next() as usize) % ints.len()];
                    src.push_str(&format!("{name} = print_i {a}\n"));
                    ints.push(name);
                }
                _ => {
                    src.push_str(&format!("{name} = const_i64 3\n"));
                    ints.push(name);
                }
            }
        }
        if let Some(last) = ints.last() {
            src.push_str(&format!("%final = print_i {last}\n"));
        }
        let prog =
            assemble(&src).unwrap_or_else(|e| panic!("program {program_idx} assemble: {e}\n{src}"));
        let assessment = assess(&prog);
        assert!(
            assessment.eligible,
            "program {program_idx} should be eligible: {:?}\n{src}",
            assessment.reason
        );
        let outcome =
            eval_core(&prog).unwrap_or_else(|e| panic!("program {program_idx} stuck: {e}\n{src}"));
        let report = assessment.report.expect("report");
        assert!(outcome.steps <= report.step_bound, "step bound: {src}");
        match (&outcome.error, run(&prog)) {
            (None, Ok(interpreted)) => {
                assert_eq!(interpreted.lines, outcome.lines, "lines differ:\n{src}");
                completed += 1;
            }
            (Some(_), Err(_)) => defined_errors += 1,
            (None, Err(e)) => panic!("semantics completed, interpreter errored {e}:\n{src}"),
            (Some(e), Ok(out)) => {
                panic!("semantics defined error {e}, interpreter completed {out:?}:\n{src}")
            }
        }
    }
    assert!(completed > 400, "completed {completed}");
    assert!(defined_errors > 0, "expected some defined errors");
}

#[test]
fn certificate_carries_formal_evidence_beside_bounds_evidence() {
    // In-fragment program: proven_core, recomputed on verify.
    let prog = assemble(CORE_PROGRAM).expect("assemble");
    let cert = pmd::proof::certify(&prog).expect("certify");
    let formal = cert.get("formalEvidence").expect("formalEvidence field");
    assert_eq!(
        formal.get("status").and_then(|v| v.as_str()),
        Some("proven_core")
    );
    assert_eq!(
        formal.get("theorem").and_then(|v| v.as_str()),
        Some("core-soundness/1")
    );
    assert!(cert.get("boundsEvidence").is_some());
    let check = pmd::proof::verify_certificate(&prog, &cert);
    assert!(check.ok, "mismatches: {:?}", check.mismatches);

    // Tampering with formalEvidence invalidates the certificate.
    let mut forged = cert.clone();
    if let Some(evidence) = get_mut(&mut forged, "formalEvidence") {
        set_field(
            evidence,
            "status",
            JsonValue::Str("proven_everything".into()),
        );
    }
    let check = pmd::proof::verify_certificate(&prog, &forged);
    assert!(!check.ok);
    assert!(
        check
            .mismatches
            .iter()
            .any(|m| m.contains("formalEvidence")),
        "mismatches: {:?}",
        check.mismatches
    );

    // Out-of-fragment program: honest status, no formal claim,
    // certificate still valid for what it does claim.
    let prog = assemble("cap stdio\n%x = const_f64 1.5\n%p = print_f %x\n").expect("assemble");
    let cert = pmd::proof::certify(&prog).expect("certify");
    let formal = cert.get("formalEvidence").expect("formalEvidence field");
    assert_eq!(
        formal.get("status").and_then(|v| v.as_str()),
        Some("not_in_core_fragment")
    );
    assert!(formal.get("reason").and_then(|v| v.as_str()).is_some());
    assert!(pmd::proof::verify_certificate(&prog, &cert).ok);
}

#[test]
fn cli_and_mcp_formal_surfaces() {
    // CLI: prove + eval, check a supplied proof, reject a fake.
    let dir = std::env::temp_dir().join(format!("pmd-formal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let source_path = dir.join("core.pds");
    std::fs::write(&source_path, CORE_PROGRAM).expect("write source");
    let proof_path = dir.join("core.proof.json");
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let out = std::process::Command::new(pmd)
        .args([
            "formal",
            source_path.to_str().unwrap(),
            "--json",
            "--eval",
            "--proof-out",
            proof_path.to_str().unwrap(),
        ])
        .output()
        .expect("run pmd formal");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let doc = parse_json(&String::from_utf8(out.stdout).unwrap()).expect("json");
    assert_eq!(doc.get("eligible"), Some(&JsonValue::Bool(true)));
    assert_eq!(
        doc.get("status").and_then(|v| v.as_str()),
        Some("proven_core")
    );
    assert!(doc.get("evaluation").is_some());

    let out = std::process::Command::new(pmd)
        .args([
            "formal",
            source_path.to_str().unwrap(),
            "--check-proof",
            proof_path.to_str().unwrap(),
        ])
        .output()
        .expect("run pmd formal --check-proof");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let mut fake = parse_json(&std::fs::read_to_string(&proof_path).unwrap()).unwrap();
    set_step_field(&mut fake, 0, "lane", JsonValue::Str("bool".into()));
    reseal(&mut fake);
    let fake_path = dir.join("fake.proof.json");
    std::fs::write(&fake_path, stringify_json(&fake).unwrap()).unwrap();
    let out = std::process::Command::new(pmd)
        .args([
            "formal",
            source_path.to_str().unwrap(),
            "--check-proof",
            fake_path.to_str().unwrap(),
        ])
        .output()
        .expect("run pmd formal --check-proof fake");
    assert_eq!(out.status.code(), Some(1), "resealed fake must be rejected");

    // MCP: tools/list includes formal (22 tools), and the tool
    // returns structured evidence plus the proof object.
    let requests = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"formal","arguments":{{"source":{},"eval":true}}}}}}"#,
            stringify_json(&JsonValue::Str(CORE_PROGRAM.to_string())).unwrap()
        ),
    ]
    .join("\n")
        + "\n";
    let mut responses: Vec<u8> = Vec::new();
    pmd::mcp::serve_stdio(requests.as_bytes(), &mut responses).expect("mcp serve");
    let lines: Vec<JsonValue> = String::from_utf8(responses)
        .unwrap()
        .lines()
        .map(|line| parse_json(line).expect("mcp json"))
        .collect();
    assert_eq!(lines.len(), 3);
    let tools = match lines[1].get("result").and_then(|r| r.get("tools")) {
        Some(JsonValue::Arr(tools)) => tools.clone(),
        other => panic!("tools/list: {other:?}"),
    };
    assert_eq!(tools.len(), 22);
    assert!(tools
        .iter()
        .any(|t| t.get("name").and_then(|v| v.as_str()) == Some("formal")));
    let structured = lines[2]
        .get("result")
        .and_then(|r| r.get("structuredContent"))
        .expect("structuredContent");
    assert_eq!(structured.get("eligible"), Some(&JsonValue::Bool(true)));
    assert!(structured.get("proof").is_some());
    assert!(structured.get("evaluation").is_some());

    let _ = std::fs::remove_dir_all(&dir);
}
