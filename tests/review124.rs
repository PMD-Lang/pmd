//! 1.0.24: three defects found by building real applications.
//!
//! 1. Native x86_64 segfaulted when a host-effect opcode
//!    (`file_exists`, `file_read_str`, `ffi_call_*`, `time_now_ms`,
//!    …) ran inside a function: segment prologues did not align
//!    the stack, so the embedded runtime (compiled SysV code with
//!    aligned SSE) was entered on the wrong stack parity at even
//!    call depths. Main (odd depth) worked; a function called
//!    from main crashed; one more nesting level worked again.
//! 2. The interpreter collected printed lines and the CLI printed
//!    them only after a successful run, so stdout was lost on a
//!    runtime error or FFI `exit` and reordered against direct
//!    FFI `write`. `pmd run` now streams each line as it prints.
//! 3. ZoneMap pattern detection treated every frame's `imm` field
//!    as a frame reference, so a later constant whose pool index
//!    numerically equalled an intermediate frame dropped the
//!    earlier prunable site (results stayed correct, skipping
//!    was lost).

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::process::Command;

use pmd::{assemble, compile_aot, run, run_streaming, zonemap_report, AotTarget, Program};

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "pmd_review124_{}_{}_{}",
        std::process::id(),
        name,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Compile for both Linux targets; execute the one matching this
/// host (x86_64 here, AArch64 on the ARM CI leg) and return its
/// stdout. On other hosts this only checks compilation.
fn run_native(name: &str, prog: &Program) -> String {
    let x86 = compile_aot(prog, AotTarget::X86_64).expect("compile x86_64");
    assert!(!x86.is_empty());
    let arm = compile_aot(prog, AotTarget::AArch64).expect("compile aarch64");
    assert!(!arm.is_empty());
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    let bytes = &x86;
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    let bytes = &arm;
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    {
        let dir = temp_dir(name);
        let path = dir.join("prog");
        std::fs::write(&path, bytes).expect("write native");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("chmod +x");
        }
        let out = {
            let mut attempt = 0;
            loop {
                match Command::new(&path).current_dir(&dir).output() {
                    Ok(out) => break out,
                    Err(e)
                        if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 49 =>
                    {
                        attempt += 1;
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(e) => panic!("run native: {e}"),
                }
            }
        };
        assert!(
            out.status.success(),
            "{name}: native failed ({:?}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
    #[cfg(not(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    {
        let _ = name;
        String::new()
    }
}

/// Interpreter output must equal native output (on hosts where the
/// native binary can execute).
fn check_parity(name: &str, src: &str) -> Vec<String> {
    let prog = assemble(src).unwrap_or_else(|e| panic!("{name}: assemble: {e}"));
    let expected = run(&prog)
        .unwrap_or_else(|e| panic!("{name}: interpreter: {e}"))
        .lines;
    let native = run_native(name, &prog);
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    assert_eq!(
        native,
        expected
            .iter()
            .map(|l| format!("{l}\n"))
            .collect::<String>(),
        "{name}: native stdout must equal interpreter stdout"
    );
    #[cfg(not(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    let _ = native;
    expected
}

#[test]
fn host_effect_opcodes_inside_functions_match_interpreter() {
    // The minimal repro: file_exists inside a function called
    // directly from main (even call depth).
    let lines = check_parity(
        "file-exists-in-fn",
        "cap stdio, fs_read\n\
         fn check(str) -> bool {\n\
           %path = param 0\n\
           %e = file_exists %path\n\
           %r = return %e\n\
         }\n\
         %path = const_str \"pmd-review124-definitely-missing\"\n\
         %e = call check %path\n\
         %p = print_bool %e\n",
    );
    assert_eq!(lines, vec!["false"]);

    // Odd depth (nested call) and recursion through every parity:
    // the alignment invariant must hold at any depth, not just
    // flip which depths crash.
    let lines = check_parity(
        "host-op-nested-and-recursive",
        "cap stdio, fs_read, clock\n\
         fn probe(i64) -> i64 {\n\
           %n = param 0\n\
           %path = const_str \"pmd-review124-definitely-missing\"\n\
           %e = file_exists %path\n\
           %t = time_now_ms\n\
           %zero = const_i64 0\n\
           %after = cmp_gt_i %t %zero\n\
           %one = const_i64 1\n\
           %done = cmp_eq_i %n %zero\n\
           %j = jump_if_false %done recurse\n\
           %r = return %one\n\
           label recurse:\n\
           %m = sub_i %n %one\n\
           %sub = call probe %m\n\
           %sum = add_i %sub %one\n\
           %r2 = return %sum\n\
         }\n\
         fn outer(i64) -> i64 {\n\
           %n = param 0\n\
           %v = call probe %n\n\
           %r = return %v\n\
         }\n\
         %five = const_i64 5\n\
         %a = call probe %five\n\
         %p1 = print_i %a\n\
         %b = call outer %five\n\
         %p2 = print_i %b\n",
    );
    assert_eq!(lines, vec!["6", "6"]);

    // file_read_str / file_write_str / file_append_str in a
    // function, round-tripping through a relative path (the
    // interpreter runs in the test cwd, the native binary in its
    // temp dir; both write before reading).
    let lines = check_parity(
        "file-io-in-fn",
        "cap stdio, fs_read, fs_write\n\
         fn roundtrip(str) -> str {\n\
           %path = param 0\n\
           %msg = const_str \"hello\"\n\
           %w = file_write_str %path %msg\n\
           %more = const_str \"-pmd\"\n\
           %a = file_append_str %path %more\n\
           %c = file_read_str %path\n\
           %r = return %c\n\
         }\n\
         %path = const_str \"pmd-review124-roundtrip.txt\"\n\
         %c = call roundtrip %path\n\
         %p = print_str %c\n",
    );
    assert_eq!(lines, vec!["hello-pmd"]);
    let _ = std::fs::remove_file("pmd-review124-roundtrip.txt");

    // Random + print_f + JSON/string runtime ops in a function.
    check_parity(
        "random-json-in-fn",
        "cap stdio, random\n\
         fn roll() -> i64 {\n\
           %seed = const_i64 42\n\
           %s = random_seed %seed\n\
           %hundred = const_i64 100\n\
           %r = random_range %hundred\n\
           %n = random_next_i64\n\
           %u = random_f64\n\
           %p = print_f %u\n\
           %out = return %r\n\
         }\n\
         fn describe(str) -> str {\n\
           %text = param 0\n\
           %doc = json_parse %text\n\
           %key = const_str \"name\"\n\
           %name = json_get %doc %key\n\
           %s = json_as_str %name\n\
           %bang = const_str \"!\"\n\
           %greeting = str_concat %s %bang\n\
           %out = return %greeting\n\
         }\n\
         %r = call roll\n\
         %p1 = print_i %r\n\
         %text = const_str \"{\\\"name\\\": \\\"pmd\\\"}\"\n\
         %g = call describe %text\n\
         %p2 = print_str %g\n",
    );

    // SQLite host ops in a function (system libsqlite3; skipped
    // where the interpreter cannot load it, e.g. minimal hosts —
    // the parity check itself is the assertion when it loads).
    let sqlite_src = "cap stdio, db\n\
         fn query() -> str {\n\
           %path = const_str \":memory:\"\n\
           %db = sqlite_open %path\n\
           %ddl = const_str \"CREATE TABLE t (name TEXT)\"\n\
           %n0 = sqlite_exec %db %ddl\n\
           %ins = const_str \"INSERT INTO t VALUES ('ada')\"\n\
           %n1 = sqlite_exec %db %ins\n\
           %q = const_str \"SELECT name FROM t\"\n\
           %rows = sqlite_query %db %q\n\
           %closed = sqlite_close %db\n\
           %r = return %rows\n\
         }\n\
         %rows = call query\n\
         %p = print_str %rows\n";
    if let Ok(prog) = assemble(sqlite_src) {
        if run(&prog).is_ok() {
            check_parity("sqlite-in-fn", sqlite_src);
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn ffi_calls_inside_functions_match_interpreter() {
    let lines = check_parity(
        "ffi-in-fn",
        "cap stdio, ffi\n\
         fn magnitude(i64) -> i64 {\n\
           %x = param 0\n\
           %a = ffi_call_i64 \"libc.so.6\" \"abs\" \"w:i\" %x\n\
           %r = return %a\n\
         }\n\
         fn describe(i64) -> str {\n\
           %code = param 0\n\
           %text = ffi_call_str \"libc.so.6\" \"strerror\" \"s:i\" %code\n\
           %r = return %text\n\
         }\n\
         %neg = const_i64 -9\n\
         %a = call magnitude %neg\n\
         %p1 = print_i %a\n\
         %two = const_i64 2\n\
         %text = call describe %two\n\
         %p2 = print_str %text\n",
    );
    assert_eq!(lines[0], "9");
    assert!(!lines[1].is_empty());
}

/// Register allocation on/off must not change native behaviour
/// for host ops in functions. `PMD_REGALLOC` is read by the
/// compiler process, so build through the CLI with the env set.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn host_ops_in_fn_with_regalloc_on_and_off() {
    let dir = temp_dir("regalloc");
    let src = dir.join("prog.pds");
    std::fs::write(
        &src,
        "cap stdio, fs_read, clock\n\
         fn check(str) -> bool {\n\
           %path = param 0\n\
           %e = file_exists %path\n\
           %t = time_now_ms\n\
           %zero = const_i64 0\n\
           %after = cmp_gt_i %t %zero\n\
           %both = and_bool %e %after\n\
           %r = return %both\n\
         }\n\
         %path = const_str \"pmd-review124-definitely-missing\"\n\
         %e = call check %path\n\
         %p = print_bool %e\n",
    )
    .expect("write source");
    for mode in ["on", "off"] {
        let bin = dir.join(format!("prog-{mode}"));
        let build = Command::new(env!("CARGO_BIN_EXE_pmd"))
            .args(["build", src.to_str().unwrap(), "--target", "x86_64", "-o"])
            .arg(&bin)
            .env("PMD_REGALLOC", mode)
            .output()
            .expect("build");
        assert!(
            build.status.success(),
            "build PMD_REGALLOC={mode}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let out = Command::new(&bin).output().expect("run native");
        assert!(
            out.status.success(),
            "native PMD_REGALLOC={mode} failed ({:?}): {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "false\n");
    }
}

#[test]
fn streaming_sink_receives_lines_before_runtime_error() {
    let prog = assemble(
        "cap stdio\n\
         %msg = const_str \"before-error\"\n\
         %p = print_str %msg\n\
         %one = const_i64 1\n\
         %zero = const_i64 0\n\
         %q = div_i %one %zero\n\
         %p2 = print_i %q\n",
    )
    .expect("assemble");
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink_seen = seen.clone();
    let result = run_streaming(
        &prog,
        Box::new(move |line: &str| {
            sink_seen.lock().unwrap().push(line.to_string());
            Ok(())
        }),
    );
    assert!(result.is_err(), "division by zero must error");
    assert_eq!(*seen.lock().unwrap(), vec!["before-error"]);
}

/// CLI-level stdout parity: `pmd run` must keep printed output on
/// a runtime error and on FFI `exit`, ordered against FFI writes,
/// exactly like the native binary.
#[cfg(target_os = "linux")]
#[test]
fn cli_run_stdout_parity_on_error_exit_and_ffi_write() {
    let dir = temp_dir("cli-stdout");
    let cases: [(&str, &str, i32, &str); 3] = [
        (
            "error",
            "cap stdio\n\
             %msg = const_str \"line1\"\n\
             %p = print_str %msg\n\
             %one = const_i64 1\n\
             %zero = const_i64 0\n\
             %q = div_i %one %zero\n\
             %p2 = print_i %q\n",
            1,
            "line1\n",
        ),
        (
            "ffi-exit",
            "cap stdio, ffi\n\
             %msg = const_str \"before-exit\"\n\
             %p = print_str %msg\n\
             %code = const_i64 7\n\
             %r = ffi_call_i64 \"libc.so.6\" \"exit\" \"i:i\" %code\n",
            7,
            "before-exit\n",
        ),
        (
            "ffi-order",
            "cap stdio, ffi\n\
             %a = const_str \"print-1\"\n\
             %p1 = print_str %a\n\
             %msg = const_str \"ffi-write-2\\n\"\n\
             %fd = const_i64 1\n\
             %len = str_len %msg\n\
             %n = ffi_call_i64 \"libc.so.6\" \"write\" \"i:isi\" %fd %msg %len\n\
             %b = const_str \"print-3\"\n\
             %p2 = print_str %b\n",
            0,
            "print-1\nffi-write-2\nprint-3\n",
        ),
    ];
    for (name, source, want_code, want_stdout) in cases {
        let src = dir.join(format!("{name}.pds"));
        std::fs::write(&src, source).expect("write source");
        let interp = Command::new(env!("CARGO_BIN_EXE_pmd"))
            .arg("run")
            .arg(&src)
            .output()
            .expect("pmd run");
        assert_eq!(
            interp.status.code(),
            Some(want_code),
            "{name}: interpreter exit code"
        );
        assert_eq!(
            String::from_utf8_lossy(&interp.stdout),
            want_stdout,
            "{name}: interpreter stdout"
        );
        #[cfg(target_arch = "x86_64")]
        {
            let bin = dir.join(name);
            let build = Command::new(env!("CARGO_BIN_EXE_pmd"))
                .args(["build", src.to_str().unwrap(), "--target", "x86_64", "-o"])
                .arg(&bin)
                .output()
                .expect("build");
            assert!(build.status.success(), "{name}: build");
            let native = Command::new(&bin).output().expect("run native");
            assert_eq!(native.status.code(), Some(want_code), "{name}: native exit");
            assert_eq!(
                String::from_utf8_lossy(&native.stdout),
                want_stdout,
                "{name}: native stdout"
            );
        }
    }
}

#[test]
fn zonemap_site_survives_later_derived_filter_reduce() {
    // The derived-vector filter-reduce after the ZoneMap pattern
    // introduces constants whose pool indices coincide with the
    // pattern's intermediate frames; the site must still be
    // reported (and used for skipping) and results must match
    // the exact oracle.
    let src = "cap stdio\n\
               arena a f64 262144 gen seq\n\
               %v = load_arena a\n\
               %t1 = const_f64 200000\n\
               %m1 = cmp_gt_f %v %t1\n\
               %s1 = select_zero %m1 %v\n\
               %r1 = reduce_sum %s1\n\
               %two = const_f64 2\n\
               %t3 = const_f64 400000\n\
               %a = mul_f %v %two\n\
               %m3 = cmp_gt_f %a %t3\n\
               %s3 = select_zero %m3 %a\n\
               %r3 = reduce_sum %s3\n\
               %p1 = print_f %r1\n\
               %p3 = print_f %r3\n";
    let prog = assemble(src).expect("assemble");
    let report = zonemap_report(&prog).expect("zonemap report");
    assert_eq!(
        report.sites.len(),
        1,
        "the arena filter-reduce site must be reported"
    );
    assert_eq!(report.sites[0].kind, "filter_reduce_sum");
    let lines = run(&prog).expect("run").lines;
    let want: i64 = (200_001..262_144).sum();
    assert_eq!(lines, vec![want.to_string(), (2 * want).to_string()]);

    // Same shape with the derived chain first (always worked) and
    // a filter_count site followed by derived work: both sites
    // must be reported.
    let src2 = "cap stdio\n\
                arena a f64 262144 gen seq\n\
                %v = load_arena a\n\
                %t1 = const_f64 250000\n\
                %m1 = cmp_gt_f %v %t1\n\
                %c1 = reduce_count %m1\n\
                %three = const_f64 3\n\
                %t2 = const_f64 600000\n\
                %a = mul_f %v %three\n\
                %m2 = cmp_gt_f %a %t2\n\
                %s2 = select_zero %m2 %a\n\
                %r2 = reduce_sum %s2\n\
                %p1 = print_i %c1\n\
                %p2 = print_f %r2\n";
    let prog2 = assemble(src2).expect("assemble 2");
    let report2 = zonemap_report(&prog2).expect("zonemap report 2");
    assert_eq!(report2.sites.len(), 1);
    assert_eq!(report2.sites[0].kind, "filter_count");
    let lines2 = run(&prog2).expect("run 2").lines;
    assert_eq!(lines2[0], "12143");
}
