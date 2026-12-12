use std::path::PathBuf;
use std::process::Command;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use std::process::Output;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use pmd::run;
use pmd::{aot_supported_op, assemble, compile_aot, AotTarget, Op, Program};

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "pmd_phase3_{}_{}_{}_{}",
        std::process::id(),
        name,
        nanos,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Compile to x86_64, write the binary, and run it. Only meaningful on
/// an x86_64 host; the tests using it are cfg-gated.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn run_native_x86(name: &str, src: &str) -> Output {
    let prog = assemble(src).expect("assemble");
    let bytes = compile_aot(&prog, AotTarget::X86_64).expect("compile x86_64");
    let path = temp_dir(name).join("prog");
    std::fs::write(&path, &bytes).expect("write binary");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod +x");
    }
    run_executable(&path)
}

/// Run a just-written executable. Exec can transiently fail with
/// ETXTBSY ("Text file busy") under parallel test load; retry briefly.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn run_executable(path: &std::path::Path) -> Output {
    for attempt in 0..50 {
        match Command::new(path).output() {
            Ok(out) => return out,
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 49 => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Err(e) => panic!("run native binary {}: {e}", path.display()),
        }
    }
    unreachable!()
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn stdout_lines(out: &Output) -> Vec<String> {
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|s| s.to_string())
        .collect()
}

/// The native binary must print exactly what the interpreter prints.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn assert_matches_interpreter(name: &str, src: &str) {
    let prog = assemble(src).expect("assemble");
    let expected = run(&prog).expect("interpreter run").lines;
    let out = run_native_x86(name, src);
    assert!(
        out.status.success(),
        "{name}: native exit {:?}, stderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        stdout_lines(&out),
        expected,
        "{name}: native vs interpreter"
    );
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn assert_native_error(name: &str, src: &str, needle: &str) {
    // The interpreter must reject it too (same deterministic error class).
    let prog = assemble(src).expect("assemble");
    assert!(run(&prog).is_err(), "{name}: interpreter should also fail");
    let out = run_native_x86(name, src);
    assert_eq!(out.status.code(), Some(1), "{name}: native must exit 1");
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(
        stderr.contains(needle),
        "{name}: stderr {stderr:?} should contain {needle:?}"
    );
}

/// Minimal ELF64 validation: static, two PT_LOAD segments, no PT_INTERP.
fn check_elf(bytes: &[u8], machine: u16) {
    assert_eq!(&bytes[0..4], b"\x7fELF", "ELF magic");
    assert_eq!(bytes[4], 2, "ELFCLASS64");
    assert_eq!(bytes[5], 1, "little-endian");
    let rd16 = |o: usize| u16::from_le_bytes(bytes[o..o + 2].try_into().unwrap());
    let rd32 = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let rd64 = |o: usize| u64::from_le_bytes(bytes[o..o + 8].try_into().unwrap());
    assert_eq!(rd16(16), 2, "ET_EXEC");
    assert_eq!(rd16(18), machine, "e_machine");
    let entry = rd64(24);
    let phoff = rd64(32) as usize;
    assert_eq!(rd16(54), 56, "e_phentsize");
    assert_eq!(rd16(56), 2, "two program headers");
    let mut flags = Vec::new();
    for i in 0..2 {
        let b = phoff + i * 56;
        assert_eq!(rd32(b), 1, "PT_LOAD only (no PT_INTERP: fully static)");
        flags.push(rd32(b + 4));
        let offset = rd64(b + 8);
        let vaddr = rd64(b + 16);
        let filesz = rd64(b + 32);
        assert!(offset + filesz <= bytes.len() as u64, "segment inside file");
        if i == 0 {
            assert!(
                entry >= vaddr && entry < vaddr + filesz,
                "entry point inside first LOAD"
            );
        }
    }
    assert_eq!(flags, vec![5, 6], "R+X text segment, R+W data segment");
}

// ---------- supported-opcode surface ----------

#[test]
fn aot_supports_all_116_opcodes() {
    // Phase 7: full coverage on both targets (60 inline-codegen
    // opcodes + 52 embedded-runtime host opcodes).
    assert_eq!(Op::ALL.len(), 116);
    for op in Op::ALL {
        assert!(aot_supported_op(*op), "{} must be AOT-supported", op.name());
    }
}

#[test]
fn host_opcode_programs_compile_for_both_targets() {
    // Programs that Phase 3 rejected (strings/JSON/stdlib/file I/O)
    // now compile to native binaries for both targets. Executing
    // them and comparing with the interpreter is in tests/phase6.rs.
    for (name, src) in [
        ("strings", include_str!("../examples/strings.pds")),
        ("json", include_str!("../examples/json.pds")),
        ("stdlib", include_str!("../examples/stdlib.pds")),
        ("file_io", include_str!("../examples/file_io.pds")),
    ] {
        let prog = assemble(src).expect("assemble");
        for target in [AotTarget::X86_64, AotTarget::AArch64] {
            let bytes = compile_aot(&prog, target)
                .unwrap_or_else(|e| panic!("{name}/{target:?} must compile: {e}"));
            assert_eq!(&bytes[0..4], b"\x7fELF", "{name}/{target:?}");
        }
    }
    // A string-typed function signature compiles too.
    let src = "cap stdio\nfn greet(str) -> str {\n  %n = param 0\n  %r = return %n\n}\n%x = const_i64 1\n%p = print_i %x\n";
    let prog = assemble(src).expect("assemble");
    for target in [AotTarget::X86_64, AotTarget::AArch64] {
        compile_aot(&prog, target).expect("str signature must compile");
    }
}

#[test]
fn aot_compile_is_deterministic() {
    let prog = assemble(include_str!("../examples/functions.pds")).expect("assemble");
    for target in [AotTarget::X86_64, AotTarget::AArch64] {
        let a = compile_aot(&prog, target).expect("compile");
        let b = compile_aot(&prog, target).expect("compile again");
        assert_eq!(a, b, "{target:?} output must be deterministic");
    }
}

#[test]
fn aarch64_elf_is_valid_for_examples() {
    for src in [
        include_str!("../examples/hello.pds"),
        include_str!("../examples/loop.pds"),
        include_str!("../examples/functions.pds"),
        include_str!("../examples/arrays.pds"),
    ] {
        let prog = assemble(src).expect("assemble");
        let bytes = compile_aot(&prog, AotTarget::AArch64).expect("compile aarch64");
        check_elf(&bytes, 183); // EM_AARCH64
    }
}

#[test]
fn x86_64_elf_is_valid_for_examples() {
    let prog = assemble(include_str!("../examples/hello.pds")).expect("assemble");
    let bytes = compile_aot(&prog, AotTarget::X86_64).expect("compile x86_64");
    check_elf(&bytes, 62); // EM_X86_64
                           // hello uses print_f, so the embedded native runtime (~73 KiB)
                           // is included for exact f64 formatting since Phase 6.
    assert!(bytes.len() < 128 * 1024, "hello binary should stay small");
    // A program with no host-operation opcodes and no print_f does
    // not embed the runtime and stays a few KiB.
    let prog = assemble("cap stdio\n%x = const_i64 42\n%p = print_i %x\n").expect("assemble");
    let bytes = compile_aot(&prog, AotTarget::X86_64).expect("compile x86_64");
    check_elf(&bytes, 62);
    assert!(
        bytes.len() < 16 * 1024,
        "pure numeric binary should not embed the runtime ({} bytes)",
        bytes.len()
    );
}

#[test]
fn aot_compiles_from_decoded_pd() {
    let prog = assemble(include_str!("../examples/functions.pds")).expect("assemble");
    let decoded = Program::decode(&prog.encode()).expect("decode .pd");
    let bytes = compile_aot(&decoded, AotTarget::X86_64).expect("compile from .pd");
    check_elf(&bytes, 62);
}

// ---------- native execution vs interpreter (x86_64 host) ----------

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn examples_match_interpreter() {
    assert_matches_interpreter("hello", include_str!("../examples/hello.pds"));
    assert_matches_interpreter("loop", include_str!("../examples/loop.pds"));
    assert_matches_interpreter("functions", include_str!("../examples/functions.pds"));
    assert_matches_interpreter("arrays", include_str!("../examples/arrays.pds"));
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn scalar_arithmetic_and_logic_match() {
    let src = "\
cap stdio
%a = const_f64 1.0
%b = const_f64 3.0
%c = div_f %a %b
%p1 = print_f %c
%d = const_f64 0.1
%p2 = print_f %d
%e = const_f64 2.5
%f = const_f64 4.0
%g = mul_f %e %f
%p3 = print_f %g
%h = neg_f %e
%p4 = print_f %h
%i = const_i64 -9223372036854775808
%p5 = print_i %i
%j = const_i64 7
%k = const_i64 -2
%l = div_i %j %k
%p6 = print_i %l
%m = cmp_gt_f %e %d
%p7 = print_bool %m
%n = select %m %j %k
%p8 = print_i %n
%o = i64_to_f64 %j
%p9 = print_f %o
%q = f64_to_i64 %e
%p10 = print_i %q
%r = const_bool true
%s = not_bool %r
%t = or_bool %r %s
%u = and_bool %r %s
%p11 = print_bool %t
%p12 = print_bool %u
%v = const_f64 0.0
%w = div_f %a %v
%p13 = print_f %w
%x = div_f %v %v
%p14 = print_f %x
%y = const_f64 -0.0
%p15 = print_f %y
%z = cmp_lt_f %x %a
%p16 = print_bool %z
";
    assert_matches_interpreter("scalar", src);
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn vector_dataflow_matches() {
    let src = "\
cap stdio
arena a0 f64 10 gen seq
%data = load_arena a0
%lim = const_f64 5.0
%mask = cmp_gt %data %lim
%cnt = reduce_count %mask
%p1 = print_i %cnt
%two = const_f64 2.0
%dbl = mul_f %data %two
%sel = select %mask %dbl %data
%sum = reduce_sum %sel
%p2 = print_f %sum
%kept = select_zero %mask %data
%sum2 = reduce_sum %kept
%p3 = print_f %sum2
%neg = neg_f %data
%sum3 = reduce_sum %neg
%p4 = print_f %sum3
%ok = assert_finite %data
%sum4 = reduce_sum %ok
%p5 = print_f %sum4
arena a1 f64 4 gen const 3
%consts = load_arena a1
%prod = mul_f %consts %consts
%sum5 = reduce_sum %prod
%p6 = print_f %sum5
";
    assert_matches_interpreter("vector", src);
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn loops_jumps_and_arrays_match() {
    let src = "\
cap stdio
%three = const_i64 3
loop %three {
  %i = loop_index
  %two = const_i64 2
  loop %two {
    %j = loop_index
    %sum = add_i %i %j
    %p = print_i %sum
  }
}
%zero = const_i64 0
loop %zero {
  %never = const_i64 99
  %p9 = print_i %never
}
%five = const_i64 5
%seven = const_i64 7
%arr = array_i64_new %five %seven
%idx = const_i64 2
%answer = const_i64 42
%arr2 = array_i64_set %arr %idx %answer
%got = array_i64_get %arr2 %idx
%p1 = print_i %got
%orig = array_i64_get %arr %idx
%p2 = print_i %orig
%len = array_len %arr2
%p3 = print_i %len
%half = const_f64 0.5
%farr = array_f64_new %three %half
%quarter = const_f64 0.25
%farr2 = array_f64_set %farr %idx %quarter
%fv = array_f64_get %farr2 %idx
%p4 = print_f %fv
%cond = const_bool false
%j = jump_if_false %cond skip
%skipped = const_i64 111
%p5 = print_i %skipped
label skip:
%done = const_i64 222
%p6 = print_i %done
";
    assert_matches_interpreter("loops_arrays", src);
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn recursion_and_multi_arg_calls_match() {
    let src = "\
cap stdio
limit call_depth 64
limit call_budget 10000
fn fib(i64) -> i64 {
  %n = param 0
  %two = const_i64 2
  %base = cmp_lt_i %n %two
  %j = jump_if_false %base recurse
  %r = return %n
  label recurse:
  %one = const_i64 1
  %n1 = sub_i %n %one
  %a = call fib %n1
  %n2 = sub_i %n %two
  %b = call fib %n2
  %sum = add_i %a %b
  %out = return %sum
}
fn poly(i64, i64, i64, i64) -> i64 {
  %a = param 0
  %b = param 1
  %c = param 2
  %d = param 3
  %ab = mul_i %a %b
  %cd = mul_i %c %d
  %sum = add_i %ab %cd
  %out = return %sum
}
%ten = const_i64 15
%f = call fib %ten
%p1 = print_i %f
%one = const_i64 1
%two = const_i64 2
%three = const_i64 3
%four = const_i64 4
%v = call poly %one %two %three %four
%p2 = print_i %v
";
    assert_matches_interpreter("recursion", src);
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn runtime_errors_exit_1_with_message() {
    assert_native_error(
        "overflow",
        "cap stdio\n%a = const_i64 9223372036854775807\n%b = const_i64 1\n%c = add_i %a %b\n%p = print_i %c\n",
        "integer overflow",
    );
    assert_native_error(
        "mul_overflow",
        "cap stdio\n%a = const_i64 3037000500\n%b = mul_i %a %a\n%p = print_i %b\n",
        "integer overflow",
    );
    assert_native_error(
        "div_zero",
        "cap stdio\n%a = const_i64 1\n%b = const_i64 0\n%c = div_i %a %b\n%p = print_i %c\n",
        "integer division by zero",
    );
    assert_native_error(
        "assert_finite",
        "cap stdio\n%a = const_f64 1.0\n%b = const_f64 0.0\n%c = div_f %a %b\n%d = assert_finite %c\n%p = print_f %d\n",
        "assert_finite contract violated",
    );
    // Dynamic index (parsed at run time): the native runtime
    // bounds check still fires. A constant index 10 into a
    // length-3 array is now rejected by the verifier (PMD-003).
    assert_native_error(
        "array_bounds",
        "cap stdio\n%len = const_i64 3\n%fill = const_i64 7\n%arr = array_i64_new %len %fill\n%s = const_str \"10\"\n%idx = str_to_i64 %s\n%v = array_i64_get %arr %idx\n%p = print_i %v\n",
        "array index out of bounds",
    );
    assert_native_error(
        "vec_mismatch",
        "cap stdio\narena a0 f64 4 gen seq\narena a1 f64 5 gen seq\n%x = load_arena a0\n%y = load_arena a1\n%z = add_f %x %y\n%s = reduce_sum %z\n%p = print_f %s\n",
        "vector length mismatch",
    );
    assert_native_error(
        "not_computed",
        "cap stdio\n%f = const_bool false\n%j = jump_if_false %f target\n%x = const_i64 5\nlabel target:\n%p = print_i %x\n",
        "has not been computed",
    );
    assert_native_error(
        "loop_count",
        "cap stdio\n%n = const_i64 -1\nloop %n {\n  %i = loop_index\n  %p = print_i %i\n}\n",
        "loop count out of allowed range",
    );
    assert_native_error(
        "f64_to_i64_range",
        "cap stdio\n%a = const_f64 1.0\n%b = const_f64 0.0\n%c = div_f %a %b\n%d = f64_to_i64 %c\n%p = print_i %d\n",
        "out of i64 range",
    );
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn call_limits_are_enforced_natively() {
    assert_native_error(
        "depth_limit",
        "\
cap stdio
limit call_depth 8
fn boom(i64) -> i64 {
  %n = param 0
  %one = const_i64 1
  %n1 = add_i %n %one
  %r = call boom %n1
  %out = return %r
}
%z = const_i64 0
%r = call boom %z
%p = print_i %r
",
        "call depth limit exceeded",
    );
    assert_native_error(
        "budget_limit",
        "\
cap stdio
limit call_depth 64
limit call_budget 5
fn fact(i64) -> i64 {
  %n = param 0
  %two = const_i64 2
  %base = cmp_lt_i %n %two
  %j = jump_if_false %base recurse
  %one = const_i64 1
  %r = return %one
  label recurse:
  %one2 = const_i64 1
  %n1 = sub_i %n %one2
  %rec = call fact %n1
  %res = mul_i %n %rec
  %out = return %res
}
%ten = const_i64 10
%f = call fact %ten
%p = print_i %f
",
        "call budget exceeded",
    );
}

// ---------- CLI ----------

#[test]
fn cli_build_targets() {
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let hello = manifest.join("examples/hello.pds");
    let dir = temp_dir("cli");

    // Default target stays .pd bytecode.
    let pd = dir.join("hello.pd");
    let out = Command::new(pmd)
        .args(["build", hello.to_str().unwrap(), "-o", pd.to_str().unwrap()])
        .output()
        .expect("run pmd build");
    assert!(
        out.status.success(),
        "pd build: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = std::fs::read(&pd).expect("read .pd");
    assert_eq!(&bytes[0..4], b"PMDC");

    // AArch64 target produces a valid ARM ELF.
    let arm = dir.join("hello_arm");
    let out = Command::new(pmd)
        .args([
            "build",
            hello.to_str().unwrap(),
            "--target",
            "aarch64",
            "-o",
            arm.to_str().unwrap(),
        ])
        .output()
        .expect("run pmd build aarch64");
    assert!(
        out.status.success(),
        "aarch64 build: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    check_elf(&std::fs::read(&arm).expect("read arm binary"), 183);

    // Unknown target is a clear error.
    let out = Command::new(pmd)
        .args(["build", hello.to_str().unwrap(), "--target", "riscv64"])
        .output()
        .expect("run pmd build bad target");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unknown target"));

    // String programs build natively since Phase 6.
    let strings = manifest.join("examples/strings.pds");
    let strings_native = dir.join("strings_native");
    let out = Command::new(pmd)
        .args([
            "build",
            strings.to_str().unwrap(),
            "--target=x86_64",
            "-o",
            strings_native.to_str().unwrap(),
        ])
        .output()
        .expect("run pmd build strings");
    assert!(
        out.status.success(),
        "strings build: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    check_elf(
        &std::fs::read(&strings_native).expect("read strings binary"),
        62,
    );
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn cli_native_binary_runs() {
    let pmd = env!("CARGO_BIN_EXE_pmd");
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let functions = manifest.join("examples/functions.pds");
    let dir = temp_dir("cli_native");
    let prog = dir.join("functions");
    let out = Command::new(pmd)
        .args([
            "build",
            functions.to_str().unwrap(),
            "--target",
            "x86_64",
            "-o",
            prog.to_str().unwrap(),
        ])
        .output()
        .expect("run pmd build x86_64");
    assert!(
        out.status.success(),
        "build: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let run_out = run_executable(&prog);
    assert!(run_out.status.success());
    assert_eq!(stdout_lines(&run_out), vec!["3628800", "true", "6"]);
}
