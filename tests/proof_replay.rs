//! 1.0.4 proof certificates + deterministic replay: library API,
//! MCP tools, and CLI subcommands with exit codes. Tampering and
//! divergence are tested for real: edited certificate fields,
//! edited/reordered/dropped recording events, a changed program,
//! and replay after the recorded file has been deleted (replay
//! must not touch the filesystem).

use std::path::PathBuf;
use std::process::Command;

use pmd::mcp::handle_message;
use pmd::proof::{
    certify, make_call_recording, make_recording, replay_recording, verify_certificate,
};
use pmd::{assemble, parse_json, stringify_json, JsonValue, Value};

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "pmd_proof_replay_{}_{}_{}",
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

/// Set one field of a JSON object document.
fn set_field(doc: &JsonValue, key: &str, value: JsonValue) -> JsonValue {
    let JsonValue::Obj(pairs) = doc else {
        panic!("not an object");
    };
    let mut pairs: Vec<(String, JsonValue)> =
        pairs.iter().filter(|(k, _)| k != key).cloned().collect();
    pairs.push((key.to_string(), value));
    JsonValue::Obj(pairs)
}

const EFFECTS: &str = "\
cap stdio, clock, random
%seed = const_i64 42
%s = random_seed %seed
%r = random_next_i64
%t = time_now_ms
%p1 = print_i %r
%p2 = print_i %t
";

#[test]
fn certificate_validates_and_carries_claims() {
    let prog = assemble(EFFECTS).unwrap();
    let cert = certify(&prog).unwrap();
    assert_eq!(
        cert.get("format").and_then(|v| v.as_str()),
        Some("pmd-proof-certificate/1")
    );
    assert_eq!(
        cert.get("verifierVersion").and_then(|v| v.as_str()),
        Some(pmd::VERSION)
    );
    let used = cert.get("capabilitiesUsed").unwrap().clone();
    assert_eq!(
        used,
        JsonValue::Arr(vec![text("stdio"), text("clock"), text("random")])
    );
    let check = verify_certificate(&prog, &cert);
    assert!(check.ok, "mismatches: {:?}", check.mismatches);
}

#[test]
fn certificate_rejects_tampered_capabilities() {
    let prog = assemble(EFFECTS).unwrap();
    let cert = certify(&prog).unwrap();
    // Attacker strips the clock/random grants from the claim.
    let forged = set_field(
        &cert,
        "capabilitiesUsed",
        JsonValue::Arr(vec![text("stdio")]),
    );
    let check = verify_certificate(&prog, &forged);
    assert!(!check.ok);
    assert!(
        check
            .mismatches
            .iter()
            .any(|m| m.contains("capabilitiesUsed") || m.contains("digest")),
        "{:?}",
        check.mismatches
    );
}

#[test]
fn certificate_rejects_other_program_and_raised_limits() {
    let prog = assemble(EFFECTS).unwrap();
    let cert = certify(&prog).unwrap();
    let other = assemble("cap stdio\n%x = const_i64 1\n%p = print_i %x\n").unwrap();
    assert!(!verify_certificate(&other, &cert).ok);
    // Same program text but raised call budget: different program.
    let raised = assemble(&format!("limit call_budget 999999\n{EFFECTS}")).unwrap();
    let check = verify_certificate(&raised, &cert);
    assert!(!check.ok);
    assert!(
        check.mismatches.iter().any(|m| m.contains("callBudget")),
        "{:?}",
        check.mismatches
    );
}

#[test]
fn certify_refuses_unverified_program() {
    // A decoded .pd whose capability mask was stripped: print_i
    // without cap stdio fails verification, so no certificate.
    let mut prog = assemble("cap stdio\n%x = const_i64 1\n%p = print_i %x\n").unwrap();
    prog.caps = 0;
    assert!(certify(&prog).is_err());
    // And a certificate issued before the strip no longer validates.
    let mut prog = assemble("cap stdio\n%x = const_i64 1\n%p = print_i %x\n").unwrap();
    let cert = certify(&prog).unwrap();
    prog.caps = 0;
    assert!(!verify_certificate(&prog, &cert).ok);
}

#[test]
fn recording_replays_identically() {
    let prog = assemble(EFFECTS).unwrap();
    let (recording, run) = make_recording(&prog);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert_eq!(run.events.len(), 5);
    let check = replay_recording(&prog, &recording);
    assert!(check.ok, "mismatches: {:?}", check.mismatches);
    assert_eq!(check.lines, run.lines);
}

#[test]
fn replay_does_not_touch_filesystem() {
    let dir = temp_dir("fs");
    let data = dir.join("data.txt");
    let source = format!(
        "cap stdio, fs_read, fs_write\n\
         %path = const_str {:?}\n\
         %content = const_str \"hello replay\"\n\
         %w = file_write_str %path %content\n\
         %back = file_read_str %path\n\
         %p = print_str %back\n",
        data.to_string_lossy()
    );
    let prog = assemble(&source).unwrap();
    let (recording, run) = make_recording(&prog);
    assert!(run.error.is_none(), "{:?}", run.error);
    assert!(data.exists(), "record really wrote the file");
    std::fs::remove_file(&data).unwrap();
    let check = replay_recording(&prog, &recording);
    assert!(check.ok, "mismatches: {:?}", check.mismatches);
    assert_eq!(check.lines, vec!["hello replay".to_string()]);
    assert!(!data.exists(), "replay must not recreate the file");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replay_detects_edited_event_output() {
    let prog = assemble(EFFECTS).unwrap();
    let (recording, _) = make_recording(&prog);
    // Forge the recorded random draw.
    let JsonValue::Arr(mut events) = recording.get("events").unwrap().clone() else {
        panic!("events");
    };
    events[1] = set_field(
        &events[1],
        "output",
        obj(vec![(
            "value",
            obj(vec![("lane", text("i64")), ("value", text("123"))]),
        )]),
    );
    let forged = set_field(&recording, "events", JsonValue::Arr(events));
    let check = replay_recording(&prog, &forged);
    assert!(!check.ok);
    assert!(
        check
            .mismatches
            .iter()
            .any(|m| m.contains("digest") || m.contains("hash chain")),
        "{:?}",
        check.mismatches
    );
}

#[test]
fn replay_detects_dropped_and_reordered_events() {
    let prog = assemble(EFFECTS).unwrap();
    let (recording, _) = make_recording(&prog);
    let JsonValue::Arr(events) = recording.get("events").unwrap().clone() else {
        panic!("events");
    };
    let dropped = set_field(
        &recording,
        "events",
        JsonValue::Arr(events[..events.len() - 1].to_vec()),
    );
    assert!(!replay_recording(&prog, &dropped).ok);
    let mut reordered = events.clone();
    reordered.swap(0, 1);
    let reordered = set_field(&recording, "events", JsonValue::Arr(reordered));
    assert!(!replay_recording(&prog, &reordered).ok);
}

#[test]
fn replay_detects_program_change() {
    let prog = assemble(EFFECTS).unwrap();
    let (recording, _) = make_recording(&prog);
    let changed = assemble(&EFFECTS.replace("const_i64 42", "const_i64 43")).unwrap();
    let check = replay_recording(&changed, &recording);
    assert!(!check.ok);
    assert!(
        check.mismatches.iter().any(|m| m.contains("fingerprint")),
        "{:?}",
        check.mismatches
    );
}

#[test]
fn replay_of_failing_run_reproduces_error() {
    let dir = temp_dir("fail");
    let missing = dir.join("missing.txt");
    let source = format!(
        "cap stdio, fs_read\n%path = const_str {:?}\n%back = file_read_str %path\n%p = print_str %back\n",
        missing.to_string_lossy()
    );
    let prog = assemble(&source).unwrap();
    let (recording, run) = make_recording(&prog);
    assert!(run.error.is_some(), "recorded run failed as expected");
    // Even if the file appears later, replay reproduces the error.
    std::fs::write(&missing, "now it exists").unwrap();
    let check = replay_recording(&prog, &recording);
    assert!(check.ok, "mismatches: {:?}", check.mismatches);
    assert_eq!(check.error, run.error);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn handler_call_recording_replays() {
    let source = "\
cap net, clock, random
fn handle(str, str, str, str, str) -> str {
  %t = time_now_ms
  %r = random_next_i64
  %ts = i64_to_str %t
  %rs = i64_to_str %r
  %sep = const_str \":\"
  %a = str_concat %ts %sep
  %b = str_concat %a %rs
  %out = return %b
}
%x = const_i64 0
";
    let prog = assemble(source).unwrap();
    let args: Vec<Value> = ["GET", "/", "", "", ""]
        .iter()
        .map(|s| Value::Str(s.to_string()))
        .collect();
    let (recording, run) = make_call_recording(&prog, "handle", &args);
    assert!(run.error.is_none(), "{:?}", run.error);
    let check = replay_recording(&prog, &recording);
    assert!(check.ok, "mismatches: {:?}", check.mismatches);
    assert_eq!(check.last, run.last);
}

#[test]
fn mcp_certify_verify_record_replay_roundtrip() {
    let cert_result = mcp_call("certify", obj(vec![("source", text(EFFECTS))]));
    assert_eq!(cert_result.get("ok"), Some(&JsonValue::Bool(true)));
    let cert = cert_result.get("certificate").unwrap().clone();
    let verify_result = mcp_call(
        "verify_cert",
        obj(vec![("source", text(EFFECTS)), ("certificate", cert)]),
    );
    assert_eq!(verify_result.get("ok"), Some(&JsonValue::Bool(true)));

    let record_result = mcp_call("record", obj(vec![("source", text(EFFECTS))]));
    assert_eq!(record_result.get("ok"), Some(&JsonValue::Bool(true)));
    let recording = record_result.get("recording").unwrap().clone();
    let replay_result = mcp_call(
        "replay",
        obj(vec![("source", text(EFFECTS)), ("recording", recording)]),
    );
    assert_eq!(replay_result.get("ok"), Some(&JsonValue::Bool(true)));
    assert_eq!(
        replay_result.get("lines"),
        record_result.get("lines"),
        "replayed lines match recorded lines"
    );
}

#[test]
fn cli_certify_verify_record_replay_exit_codes() {
    let dir = temp_dir("cli");
    let prog_path = dir.join("effects.pds");
    std::fs::write(&prog_path, EFFECTS).unwrap();
    let prog_arg = prog_path.to_string_lossy().to_string();

    let (code, stdout, _) = cli(&["certify", &prog_arg]);
    assert_eq!(code, 0, "{stdout}");
    let cert_path = format!("{prog_arg}.cert.json");
    let (code, stdout, _) = cli(&["verify-cert", &prog_arg, &cert_path]);
    assert_eq!(code, 0, "{stdout}");
    assert!(stdout.contains("VALID"), "{stdout}");

    // Tamper with the certificate file: verification must fail.
    let cert_text = std::fs::read_to_string(&cert_path).unwrap();
    std::fs::write(&cert_path, cert_text.replace("\"clock\"", "\"net\"")).unwrap();
    let (code, stdout, _) = cli(&["verify-cert", &prog_arg, &cert_path]);
    assert_eq!(code, 1, "{stdout}");
    assert!(stdout.contains("INVALID"), "{stdout}");

    let (code, stdout, _) = cli(&["record", &prog_arg]);
    assert_eq!(code, 0, "{stdout}");
    let recording_path = format!("{prog_arg}.recording.json");
    let (code, stdout, stderr) = cli(&["replay", &prog_arg, &recording_path]);
    assert_eq!(code, 0, "{stdout} {stderr}");
    assert!(stderr.contains("identical"), "{stderr}");

    // Tamper with the recording: replay must diverge.
    let rec_text = std::fs::read_to_string(&recording_path).unwrap();
    let tampered = rec_text.replacen("random_next_i64", "random_f64", 1);
    std::fs::write(&recording_path, tampered).unwrap();
    let (code, _, stderr) = cli(&["replay", &prog_arg, &recording_path]);
    assert_eq!(code, 1, "{stderr}");
    assert!(stderr.contains("DIVERGED"), "{stderr}");
    let _ = std::fs::remove_dir_all(&dir);
}
