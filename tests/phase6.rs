//! Phase 6: full AOT coverage — all 98 Phase 6 opcodes on x86_64 and
//! (Phase 7's 14 new opcodes are covered in tests/phase7.rs).
//! AArch64. Group programs below collectively exercise every opcode
//! (asserted against `Op::ALL`); each is compiled for both targets
//! and executed natively (x86_64 directly, AArch64 under
//! qemu-aarch64 when available) with stdout compared byte-for-byte
//! against the interpreter.

use std::collections::HashSet;
use std::path::PathBuf;
use std::process::{Command, Output};

use pmd::{aot_supported_op, assemble, compile_aot, run, AotTarget, Op};

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "pmd_phase6_{}_{}_{}_{}",
        std::process::id(),
        name,
        nanos,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Escape a host path for embedding in a `.pds` string literal.
/// Windows paths (`C:\\Users\\...`) contain backslashes, which the
/// assembler reads as escapes (`\\U` is an unknown escape), so a raw
/// path must never be interpolated into generated source.
fn pds_escape_path(path: &str) -> String {
    path.replace('\\', "\\\\").replace('"', "\\\"")
}

fn write_executable(path: &PathBuf, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("write binary");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).expect("chmod +x");
    }
}

fn run_executable(cmd: &mut Command) -> Output {
    for attempt in 0..50 {
        match cmd.output() {
            Ok(out) => return out,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 49 => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => panic!("run native binary: {e}"),
        }
    }
    unreachable!()
}

/// qemu-aarch64 binary if available (env override or PATH lookup).
fn qemu_aarch64() -> Option<String> {
    if let Ok(v) = std::env::var("PMD_QEMU_AARCH64") {
        if !v.is_empty() {
            return Some(v);
        }
    }
    for cand in ["qemu-aarch64-static", "qemu-aarch64"] {
        if Command::new(cand)
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Some(cand.to_string());
        }
    }
    None
}

/// Compile `src` for both targets; run x86_64 natively (on x86_64
/// hosts) and AArch64 under qemu when available; stdout must match
/// the interpreter exactly.
fn assert_native_matches(name: &str, src: &str) {
    let prog = assemble(src).unwrap_or_else(|e| panic!("{name}: assemble: {e}"));
    let expected: String = run(&prog)
        .unwrap_or_else(|e| panic!("{name}: interpreter: {e}"))
        .lines
        .iter()
        .map(|l| format!("{l}\n"))
        .collect();
    let dir = temp_dir(name);
    for target in [AotTarget::X86_64, AotTarget::AArch64] {
        let bytes = compile_aot(&prog, target)
            .unwrap_or_else(|e| panic!("{name}/{target:?}: compile: {e}"));
        assert_eq!(&bytes[0..4], b"\x7fELF", "{name}/{target:?}");
        let path = dir.join(format!("prog_{}", target.name()));
        write_executable(&path, &bytes);
        let out = match target {
            AotTarget::X86_64 => {
                if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
                    continue;
                }
                run_executable(Command::new(&path).current_dir(&dir))
            }
            AotTarget::WindowsX86_64 | AotTarget::MacosArm64 => continue,
            AotTarget::AArch64 => match qemu_aarch64() {
                Some(qemu) => run_executable(Command::new(qemu).arg(&path).current_dir(&dir)),
                None => {
                    eprintln!("{name}: qemu-aarch64 not available, AArch64 execution skipped");
                    continue;
                }
            },
        };
        assert!(
            out.status.success(),
            "{name}/{target:?}: exit {:?}, stderr: {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            expected,
            "{name}/{target:?}: native stdout vs interpreter"
        );
    }
}

fn assert_native_error(name: &str, src: &str, needle: &str) {
    let prog = assemble(src).unwrap_or_else(|e| panic!("{name}: assemble: {e}"));
    let interp_err = run(&prog).expect_err("interpreter must also fail");
    assert!(
        interp_err.contains(needle),
        "{name}: interpreter error {interp_err:?} should contain {needle:?}"
    );
    let dir = temp_dir(name);
    for target in [AotTarget::X86_64, AotTarget::AArch64] {
        let bytes = compile_aot(&prog, target).expect("compile");
        let path = dir.join(format!("prog_{}", target.name()));
        write_executable(&path, &bytes);
        let out = match target {
            AotTarget::X86_64 => {
                if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
                    continue;
                }
                run_executable(Command::new(&path).current_dir(&dir))
            }
            AotTarget::WindowsX86_64 | AotTarget::MacosArm64 => continue,
            AotTarget::AArch64 => match qemu_aarch64() {
                Some(qemu) => run_executable(Command::new(qemu).arg(&path).current_dir(&dir)),
                None => continue,
            },
        };
        assert_eq!(
            out.status.code(),
            Some(1),
            "{name}/{target:?}: runtime error must exit 1, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(needle),
            "{name}/{target:?}: stderr {stderr:?} should contain {needle:?}"
        );
    }
}

// ---------- group programs (union covers the 98 Phase 6 opcodes) ----------

const NUMERIC: &str = r#"
cap stdio
arena a0 f64 4 gen seq
fn twice(i64) -> i64 {
  %n = param 0
  %two = const_i64 2
  %r = mul_i %n %two
  %out = return %r
}
fn add3(i64, i64, i64) -> i64 {
  %a = param 0
  %b = param 1
  %c = param 2
  %ab = add_i %a %b
  %sum = add_i %ab %c
  %out = return %sum
}
%data = load_arena a0
%one_f = const_f64 1.0
%plus = add_f %data %one_f
%minus = sub_f %plus %one_f
%times = mul_f %minus %minus
%two_f = const_f64 2.0
%divd = div_f %times %two_f
%neg = neg_f %divd
%neg_sum = reduce_sum %neg
%p1 = print_f %neg_sum
%sum = reduce_sum %divd
%ok = assert_finite %sum
%p2 = print_f %ok
%mask = cmp_gt_f %data %one_f
%cnt = reduce_count %mask
%p3 = print_i %cnt
%mask_lt = cmp_lt_f %data %one_f
%cnt_lt = reduce_count %mask_lt
%p4 = print_i %cnt_lt
%mask_eq = cmp_eq_f %data %one_f
%cnt_eq = reduce_count %mask_eq
%p5 = print_i %cnt_eq
%sel = select %mask %times %data
%sel_sum = reduce_sum %sel
%p6 = print_f %sel_sum
%zeroed = select_zero %mask %times
%z_sum = reduce_sum %zeroed
%p7 = print_f %z_sum
%a = const_f64 1.5
%b = const_f64 2.25
%fa = add_f %a %b
%p8 = print_f %fa
%fs = sub_f %a %b
%p9 = print_f %fs
%fm = mul_f %a %b
%p10 = print_f %fm
%fd = div_f %b %a
%p11 = print_f %fd
%fn = neg_f %a
%p12 = print_f %fn
%gt = cmp_gt_f %b %a
%p13 = print_bool %gt
%lt = cmp_lt_f %b %a
%p14 = print_bool %lt
%eq = cmp_eq_f %a %a
%p15 = print_bool %eq
%i1 = const_i64 17
%i2 = const_i64 5
%ia = add_i %i1 %i2
%p16 = print_i %ia
%is = sub_i %i1 %i2
%p17 = print_i %is
%im = mul_i %i1 %i2
%p18 = print_i %im
%id = div_i %i1 %i2
%p19 = print_i %id
%igt = cmp_gt_i %i1 %i2
%p20 = print_bool %igt
%ilt = cmp_lt_i %i1 %i2
%p21 = print_bool %ilt
%ieq = cmp_eq_i %i1 %i1
%p22 = print_bool %ieq
%t = const_bool true
%f = const_bool false
%nt = not_bool %t
%p23 = print_bool %nt
%and = and_bool %t %f
%p24 = print_bool %and
%or = or_bool %t %f
%p25 = print_bool %or
%pick = select %t %i1 %i2
%p26 = print_i %pick
%sz = select_zero %f %a
%p27 = print_f %sz
%as_f = i64_to_f64 %i1
%p28 = print_f %as_f
%as_i = f64_to_i64 %b
%p29 = print_i %as_i
%five = const_i64 5
%seven = const_i64 7
%arr = array_i64_new %five %seven
%alen = array_len %arr
%p30 = print_i %alen
%two_i = const_i64 2
%answer = const_i64 42
%arr2 = array_i64_set %arr %two_i %answer
%got = array_i64_get %arr2 %two_i
%p31 = print_i %got
%orig = array_i64_get %arr %two_i
%p32 = print_i %orig
%three = const_i64 3
%half = const_f64 0.5
%farr = array_f64_new %three %half
%one_i = const_i64 1
%farr2 = array_f64_set %farr %one_i %b
%fval = array_f64_get %farr2 %one_i
%p33 = print_f %fval
%doubled = call twice %i1
%p34 = print_i %doubled
%sum3 = call add3 %i1 %i2 %seven
%p34b = print_i %sum3
%n = const_i64 3
loop %n {
  %idx = loop_index
  %lp = print_i %idx
}
%skip = jump_if_false %f after
%never = print_i %answer
label after:
%done = const_i64 99
%p35 = print_i %done
"#;

const STRINGS: &str = r#"
cap stdio
%hello = const_str "hello"
%world = const_str ", Pmd"
%greeting = str_concat %hello %world
%p1 = print_str %greeting
%len = str_len %greeting
%p2 = print_i %len
%raw = const_bytes "AB\x00C"
%raw2 = const_bytes "DE"
%joined = bytes_concat %raw %raw2
%blen = bytes_len %joined
%p3 = print_i %blen
%two = const_i64 2
%byte = bytes_get %joined %two
%p4 = print_i %byte
%eq = str_eq %hello %hello
%p5 = print_bool %eq
%cmp = str_cmp %hello %world
%p6 = print_i %cmp
%beq = bytes_eq %raw %raw2
%p7 = print_bool %beq
%as_bytes = str_to_bytes %hello
%back = bytes_to_str %as_bytes
%p8 = print_str %back
%answer = const_i64 42
%answer_s = i64_to_str %answer
%p9 = print_str %answer_s
%pi = const_f64 3.25
%pi_s = f64_to_str %pi
%p10 = print_str %pi_s
%num_s = const_str " 123 "
%num = str_to_i64 %num_s
%p11 = print_i %num
%flt_s = const_str "2.5"
%flt = str_to_f64 %flt_s
%p12 = print_f %flt
%zero = const_i64 0
%five = const_i64 5
%head = str_slice %greeting %zero %five
%p13 = print_str %head
%one = const_i64 1
%three = const_i64 3
%part = bytes_slice %joined %one %three
%plen = bytes_len %part
%p14 = print_i %plen
%needle = const_str "Pmd"
%contains = str_contains %greeting %needle
%p15 = print_bool %contains
%starts = str_starts_with %greeting %hello
%p16 = print_bool %starts
%ends = str_ends_with %greeting %needle
%p17 = print_bool %ends
%at = str_index_of %greeting %needle
%p18 = print_i %at
%missing = const_str "xyz"
%absent = str_index_of %greeting %missing
%p19 = print_i %absent
%empty = const_str ""
%elen = str_len %empty
%p20 = print_i %elen
%uni = const_str "héllo"
%ulen = str_len %uni
%p21 = print_i %ulen
"#;

const JSON_PROG: &str = r#"
cap stdio
%text = const_str "{\"name\":\"Pmd\",\"scores\":[10,20,30],\"stable\":true,\"ratio\":1.5,\"nothing\":null}"
%doc = json_parse %text
%kind = json_type %doc
%p1 = print_str %kind
%name_key = const_str "name"
%name_j = json_get %doc %name_key
%name = json_as_str %name_j
%p2 = print_str %name
%scores_key = const_str "scores"
%scores = json_get %doc %scores_key
%count = json_len %scores
%p3 = print_i %count
%one = const_i64 1
%second_j = json_at %scores %one
%second = json_as_i64 %second_j
%p4 = print_i %second
%stable_key = const_str "stable"
%stable_j = json_get %doc %stable_key
%stable = json_as_bool %stable_j
%p5 = print_bool %stable
%ratio_key = const_str "ratio"
%ratio_j = json_get %doc %ratio_key
%ratio = json_as_f64 %ratio_j
%p6 = print_f %ratio
%absent_key = const_str "absent"
%absent_j = json_get %doc %absent_key
%absent_kind = json_type %absent_j
%p7 = print_str %absent_kind
%round = json_stringify %doc
%p8 = print_str %round
%empty = json_null
%lang_key = const_str "lang"
%lang_j = json_from_str %name
%obj = json_set %empty %lang_key %lang_j
%ver_key = const_str "phase"
%six = const_i64 6
%ver_j = json_from_i64 %six
%obj2 = json_set %obj %ver_key %ver_j
%flag_key = const_str "full"
%yes = const_bool true
%flag_j = json_from_bool %yes
%obj3 = json_set %obj2 %flag_key %flag_j
%pi = const_f64 3.25
%pi_j = json_from_f64 %pi
%pi_key = const_str "pi"
%obj4 = json_set %obj3 %pi_key %pi_j
%out = json_stringify %obj4
%p9 = print_str %out
%arr = json_push %empty %ver_j
%arr2 = json_push %arr %lang_j
%arr_out = json_stringify %arr2
%p10 = print_str %arr_out
%valid = json_valid %text
%p11 = print_bool %valid
%bad = const_str "{oops"
%invalid = json_valid %bad
%p12 = print_bool %invalid
%obj_len = json_len %obj4
%p13 = print_i %obj_len
%str_len_j = json_len %name_j
%p14 = print_i %str_len_j
"#;

fn stdlib_prog(path: &str) -> String {
    let path = pds_escape_path(path);
    format!(
        r#"
cap stdio, random, clock, fs_read, fs_write
%seed = const_i64 42
%s = random_seed %seed
%hundred = const_i64 100
%roll = random_range %hundred
%p1 = print_i %roll
%roll2 = random_range %hundred
%p2 = print_i %roll2
%next = random_next_i64
%p3 = print_i %next
%unit = random_f64
%unit_s = f64_to_str %unit
%p4 = print_str %unit_s
%now = time_now_ms
%zero = const_i64 0
%after = cmp_gt_i %now %zero
%p5 = print_bool %after
%path = const_str "{path}"
%content = const_str "hello native\n"
%written = file_write_str %path %content
%p6 = print_i %written
%more = const_str "second line\n"
%appended = file_append_str %path %more
%p7 = print_i %appended
%back = file_read_str %path
%p8 = print_str %back
%exists = file_exists %path
%p9 = print_bool %exists
%missing = const_str "{path}.missing"
%nope = file_exists %missing
%p10 = print_bool %nope
"#
    )
}

#[test]
fn group_programs_cover_phase6_opcodes() {
    let dir = temp_dir("coverage");
    let path = dir.join("data.txt");
    let progs = [
        NUMERIC.to_string(),
        STRINGS.to_string(),
        JSON_PROG.to_string(),
        stdlib_prog(path.to_str().unwrap()),
    ];
    let mut covered: HashSet<&'static str> = HashSet::new();
    for src in &progs {
        let prog = assemble(src).expect("assemble group program");
        for frame in &prog.frames {
            covered.insert(frame.op.name());
        }
    }
    let all: HashSet<&'static str> = Op::ALL.iter().map(|op| op.name()).collect();
    let mut missing: Vec<&str> = all.difference(&covered).cloned().collect();
    missing.sort();
    // Exactly the 14 Phase 7 opcodes and the 4 SQLite opcodes from
    // 1.0.7 are not in the Phase 6 groups; tests/phase7.rs and
    // tests/platform107.rs exercise those.
    assert_eq!(
        missing,
        vec![
            "call_closure",
            "capture",
            "closure_new",
            "ffi_call_i64",
            "ffi_call_str",
            "global_get",
            "global_set",
            "result_err",
            "result_err_msg",
            "result_is_ok",
            "result_ok",
            "result_try",
            "result_unwrap",
            "result_unwrap_or",
            "sqlite_close",
            "sqlite_exec",
            "sqlite_open",
            "sqlite_query",
        ]
    );
    assert_eq!(covered.len(), 98);
    for op in Op::ALL {
        assert!(aot_supported_op(*op), "{} AOT-supported", op.name());
    }
}

#[test]
fn numeric_group_matches_interpreter() {
    assert_native_matches("numeric", NUMERIC);
}

#[test]
fn strings_group_matches_interpreter() {
    assert_native_matches("strings", STRINGS);
}

#[test]
fn json_group_matches_interpreter() {
    assert_native_matches("json", JSON_PROG);
}

#[test]
fn stdlib_group_matches_interpreter() {
    let dir = temp_dir("stdlib_path");
    let path = dir.join("data.txt");
    assert_native_matches("stdlib", &stdlib_prog(path.to_str().unwrap()));
    // The native run (last writer) left the expected file behind.
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "hello native\nsecond line\n"
    );
}

#[test]
fn examples_match_interpreter_on_both_targets() {
    for (name, src) in [
        ("hello", include_str!("../examples/hello.pds")),
        ("loop", include_str!("../examples/loop.pds")),
        ("functions", include_str!("../examples/functions.pds")),
        ("arrays", include_str!("../examples/arrays.pds")),
        ("strings_ex", include_str!("../examples/strings.pds")),
        ("json_ex", include_str!("../examples/json.pds")),
        ("stdlib_ex", include_str!("../examples/stdlib.pds")),
    ] {
        assert_native_matches(name, src);
    }
}

#[test]
fn string_and_json_functions_and_select() {
    // Functions with str/json params and returns, select over
    // str/json lanes, and a loop building a JSON array.
    let src = r#"
cap stdio
fn greet(str) -> str {
  %name = param 0
  %prefix = const_str "hello, "
  %msg = str_concat %prefix %name
  %out = return %msg
}
fn wrap(json) -> json {
  %v = param 0
  %key = const_str "value"
  %empty = json_null
  %obj = json_set %empty %key %v
  %out = return %obj
}
%who = const_str "Pmd"
%msg = call greet %who
%p1 = print_str %msg
%num = const_i64 7
%num_j = json_from_i64 %num
%wrapped = call wrap %num_j
%text = json_stringify %wrapped
%p2 = print_str %text
%yes = const_bool true
%other = const_str "other"
%picked = select %yes %msg %other
%p3 = print_str %picked
%empty_j = json_null
%picked_j = select %yes %wrapped %empty_j
%picked_text = json_stringify %picked_j
%p4 = print_str %picked_text
%n = const_i64 3
loop %n {
  %idx = loop_index
  %item = json_from_i64 %idx
  %base = json_null
  %arr = json_push %base %item
  %arr_text = json_stringify %arr
  %lp = print_str %arr_text
  %greeting = call greet %who
  %gp = print_str %greeting
}
"#;
    assert_native_matches("fn_str_json", src);
}

#[test]
fn print_f_is_exact() {
    // Values whose shortest-round-trip form needs 17 digits; the
    // Phase 3 inline printer could differ in the last digit.
    let src = r#"
cap stdio
%a = const_f64 0.27860113025513866
%p1 = print_f %a
%b = const_f64 0.1
%p2 = print_f %b
%c = const_f64 123456789.123456789
%p3 = print_f %c
%d = const_f64 1e300
%p4 = print_f %d
%e = f64_to_str %a
%p5 = print_str %e
"#;
    assert_native_matches("print_f_exact", src);
}

#[test]
fn native_runtime_errors_match_interpreter() {
    assert_native_error(
        "err_json_parse",
        "cap stdio\n%s = const_str \"{bad\"\n%j = json_parse %s\n%t = json_type %j\n%p = print_str %t\n",
        "json parse error at byte 1",
    );
    assert_native_error(
        "err_str_slice_boundary",
        "cap stdio\n%s = const_str \"héllo\"\n%zero = const_i64 0\n%two = const_i64 2\n%part = str_slice %s %zero %two\n%p = print_str %part\n",
        "not on a char boundary",
    );
    assert_native_error(
        "err_bytes_get",
        // Dynamic index through a parameter: a constant index is
        // rejected statically since 1.0.16, so the runtime error
        // path is exercised with an unprovable index.
        "cap stdio\nfn get(bytes, i64) -> i64 {\n  %b = param 0\n  %i = param 1\n  %x = bytes_get %b %i\n  %out = return %x\n}\n%b = const_bytes \"AB\"\n%five = const_i64 5\n%x = call get %b %five\n%p = print_i %x\n",
        "bytes index 5 out of bounds (length 2)",
    );
    assert_native_error(
        "err_str_to_i64",
        "cap stdio\n%s = const_str \"abc\"\n%x = str_to_i64 %s\n%p = print_i %x\n",
        "cannot parse \"abc\" as i64",
    );
    assert_native_error(
        "err_bytes_to_str",
        "cap stdio\n%b = const_bytes \"\\xff\\xfe\"\n%s = bytes_to_str %b\n%p = print_str %s\n",
        "bytes are not valid UTF-8",
    );
    assert_native_error(
        "err_json_get_type",
        "cap stdio\n%j = json_null\n%k = const_str \"x\"\n%v = json_get %j %k\n%t = json_type %v\n%p = print_str %t\n",
        "json_get needs an object, got null",
    );
    assert_native_error(
        "err_random_range",
        "cap stdio, random\n%zero = const_i64 0\n%x = random_range %zero\n%p = print_i %x\n",
        "random_range bound must be positive, got 0",
    );
    let dir = temp_dir("err_file");
    let missing = dir.join("nope.txt");
    assert_native_error(
        "err_file_read",
        &format!(
            "cap stdio, fs_read\n%path = const_str \"{}\"\n%text = file_read_str %path\n%p = print_str %text\n",
            pds_escape_path(&missing.to_string_lossy())
        ),
        // OS error text differs per platform ("No such file or
        // directory" vs Windows "The system cannot find the file
        // specified."); the os error code is the stable part.
        "(os error 2)",
    );
    assert_native_error(
        "err_skipped_value",
        "cap stdio\n%f = const_bool false\n%j = jump_if_false %f after\n%s = const_str \"skipped\"\nlabel after:\n%len = str_len %s\n%p = print_i %len\n",
        "has not been computed",
    );
}

#[test]
fn aot_compile_is_deterministic_with_runtime() {
    let prog = assemble(STRINGS).expect("assemble");
    for target in [AotTarget::X86_64, AotTarget::AArch64] {
        let a = compile_aot(&prog, target).expect("compile");
        let b = compile_aot(&prog, target).expect("compile again");
        assert_eq!(a, b, "{target:?} output must be deterministic");
    }
}
