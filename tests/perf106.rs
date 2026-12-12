//! 1.0.6 performance-path correctness: AVX2 dispatch + fused vector
//! chains, standalone packed binop/reduce, small-array copy-on-write
//! (in-place only when provably dead), and JSON fast paths. Every
//! program must produce identical output interpreted and native.

use std::path::PathBuf;
use std::process::Command;

use pmd::{assemble, compile_aot, run, run_recorded, AotTarget, Value};

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("pmd_perf106_{}_{}_{}", std::process::id(), name, n));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn check(name: &str, src: &str) {
    let prog = assemble(src).unwrap_or_else(|e| panic!("{name}: assemble: {e}"));
    let expected = run(&prog)
        .unwrap_or_else(|e| panic!("{name}: interpreter: {e}"))
        .lines
        .join("\n")
        + "\n";
    let dir = temp_dir(name);
    // x86_64: execute natively on x86_64 hosts (exercises AVX2
    // dispatch when the CPU supports it, SSE2 otherwise).
    let bytes = compile_aot(&prog, AotTarget::X86_64).expect("compile x86_64");
    assert!(!bytes.is_empty());
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let path = dir.join(format!("prog_x86_{name}"));
        std::fs::write(&path, &bytes).expect("write native");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("chmod +x");
        }
        let out = {
            let mut attempt = 0;
            loop {
                match Command::new(&path).output() {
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
            "{name}: native failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            expected,
            "{name}: x86_64 output differs"
        );
    }
    // AArch64: always compile; execute under qemu when available.
    let arm = compile_aot(&prog, AotTarget::AArch64).expect("compile aarch64");
    assert!(!arm.is_empty());
    if let Ok(qemu) = std::env::var("PMD_QEMU_AARCH64") {
        if !qemu.is_empty() {
            let path = dir.join(format!("prog_arm_{name}"));
            std::fs::write(&path, &arm).expect("write arm native");
            let out = Command::new(&qemu).arg(&path).output().expect("run qemu");
            assert!(out.status.success(), "{name}: qemu failed");
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                expected,
                "{name}: AArch64 output differs"
            );
        }
    }
}

/// The fused chain shape (binop, binop, cmp, select_zero,
/// reduce_sum) across every length class, all three comparisons,
/// and scalar/vector operand mixes.
#[test]
fn fused_chain_lengths_and_cmps() {
    for len in [0usize, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 100] {
        for cmp in ["cmp_gt_f", "cmp_lt_f", "cmp_eq_f"] {
            let src = format!(
                "cap stdio\n\
                 arena a0 f64 {len} gen seq_mod 7\n\
                 %data = load_arena a0\n\
                 %one = const_f64 1.0\n\
                 %sq = mul_f %data %data\n\
                 %shifted = add_f %sq %one\n\
                 %limit = const_f64 10.0\n\
                 %mask = {cmp} %shifted %limit\n\
                 %kept = select_zero %mask %shifted\n\
                 %sum = reduce_sum %kept\n\
                 %p = print_f %sum\n"
            );
            check(&format!("fused_{len}_{cmp}"), &src);
        }
    }
    // Scalar-first binop and vector threshold operand.
    check(
        "fused_scalar_first",
        "cap stdio\n\
         arena a0 f64 37 gen seq_mod 5\n\
         %data = load_arena a0\n\
         %two = const_f64 2.0\n\
         %scaled = mul_f %two %data\n\
         %diff = sub_f %scaled %data\n\
         %mask = cmp_gt_f %diff %data\n\
         %kept = select_zero %mask %diff\n\
         %sum = reduce_sum %kept\n\
         %p = print_f %sum\n",
    );
}

/// NaN lanes: gt/lt/eq are all false, so select_zero drops them;
/// -0.0 sums keep their sign identity. 0/0 makes NaN, 0/-1 = -0.0.
#[test]
fn fused_chain_nan_and_neg_zero() {
    for cmp in ["cmp_gt_f", "cmp_lt_f", "cmp_eq_f"] {
        let src = format!(
            "cap stdio\n\
             arena a0 f64 20 gen seq_mod 3\n\
             %data = load_arena a0\n\
             %zero = const_f64 0.0\n\
             %ratio = div_f %zero %data\n\
             %plus = add_f %ratio %zero\n\
             %mask = {cmp} %plus %zero\n\
             %kept = select_zero %mask %plus\n\
             %sum = reduce_sum %kept\n\
             %p = print_f %sum\n"
        );
        check(&format!("fused_nan_{cmp}"), &src);
    }
}

/// Standalone packed binop + reduce (no fusion) across lengths.
#[test]
fn standalone_vec_binop_reduce() {
    for len in [0usize, 1, 3, 4, 5, 16, 17, 33, 100] {
        let src = format!(
            "cap stdio\n\
             arena a0 f64 {len} gen seq_mod 9\n\
             %data = load_arena a0\n\
             %two = const_f64 2.0\n\
             %mul = mul_f %data %two\n\
             %sum = reduce_sum %mul\n\
             %p = print_f %sum\n"
        );
        check(&format!("vec_binop_{len}"), &src);
    }
}

/// Array copy-on-write semantics: the source array is unchanged by
/// set even when the optimizer proves it dead afterwards, and a
/// still-live source is never mutated in place.
#[test]
fn array_cow_semantics() {
    check(
        "array_cow_live_source",
        "cap stdio\n\
         %size = const_i64 16\n\
         %fill = const_i64 3\n\
         %arr = array_i64_new %size %fill\n\
         %idx = const_i64 15\n\
         %seven = const_i64 7\n\
         %arr2 = array_i64_set %arr %idx %seven\n\
         %old = array_i64_get %arr %idx\n\
         %new = array_i64_get %arr2 %idx\n\
         %p1 = print_i %old\n\
         %p2 = print_i %new\n",
    );
    // Chained dead-source sets in a loop (in-place path) plus a
    // large array (heap fallback past the 16-element scratch).
    check(
        "array_chain_and_large",
        "cap stdio\n\
         %size = const_i64 16\n\
         %zero = const_i64 0\n\
         %n = const_i64 1000\n\
         loop %n {\n\
           %i = loop_index\n\
           %arr = array_i64_new %size %i\n\
           %idx = const_i64 15\n\
           %arr2 = array_i64_set %arr %idx %i\n\
           %v = array_i64_get %arr2 %idx\n\
         }\n\
         %p = print_i %v\n\
         %big_size = const_i64 100\n\
         %zero_f = const_f64 0.0
         %big = array_f64_new %big_size %zero_f\n\
         %f = const_f64 2.5\n\
         %big2 = array_f64_set %big %idx %f\n\
         %bv = array_f64_get %big2 %idx\n\
         %p2 = print_f %bv\n",
    );
}

/// JSON fast paths: escapes, unicode, nested containers, integer
/// and float numbers, push/set chains with live and dead sources.
#[test]
fn json_fast_paths() {
    check(
        "json_roundtrip",
        "cap stdio\n\
         %text = const_str \"{\\\"name\\\":\\\"Pmd\\\\u0041\\\",\\\"scores\\\":[10,20,30],\\\"pi\\\":3.5,\\\"ok\\\":true,\\\"none\\\":null}\"\n\
         %doc = json_parse %text\n\
         %out = json_stringify %doc\n\
         %p = print_str %out\n\
         %key = const_str \"scores\"\n\
         %scores = json_get %doc %key\n\
         %len = json_len %scores\n\
         %p2 = print_i %len\n",
    );
    check(
        "json_push_set_chains",
        "cap stdio\n\
         %empty = json_null\n\
         %one = const_i64 1\n\
         %one_j = json_from_i64 %one\n\
         %arr = json_push %empty %one_j\n\
         %two = const_i64 2\n\
         %two_j = json_from_i64 %two\n\
         %arr2 = json_push %arr %two_j\n\
         %arr_len = json_len %arr\n\
         %arr2_len = json_len %arr2\n\
         %p1 = print_i %arr_len\n\
         %p2 = print_i %arr2_len\n\
         %obj0 = json_null\n\
         %k = const_str \"k\"\n\
         %obj = json_set %obj0 %k %one_j\n\
         %obj2 = json_set %obj %k %two_j\n\
         %s1 = json_stringify %obj\n\
         %s2 = json_stringify %obj2\n\
         %p3 = print_str %s1\n\
         %p4 = print_str %s2\n",
    );
}

/// 1.0.14 native paths: dead const_i64 (all uses imm-folded),
/// Arg operand/result rax caching through arg/arg_push/call, and
/// a jump-skipped dead constant still erroring natively.
#[test]
fn dead_const_and_arg_cache() {
    check(
        "dead_const_folded_uses",
        "cap stdio\n\
         fn fact(i64) -> i64 {\n\
           %n = param 0\n\
           %one = const_i64 1\n\
           %two = const_i64 2\n\
           %is_base = cmp_lt_i %n %two\n\
           %j = jump_if_false %is_base recurse\n\
           %r = return %one\n\
           label recurse:\n\
           %n1 = sub_i %n %one\n\
           %rec = call fact %n1\n\
           %res = mul_i %n %rec\n\
           %out = return %res\n\
         }\n\
         %ten = const_i64 10\n\
         %f = call fact %ten\n\
         %p = print_i %f\n",
    );
    // Non-scalar first argument computed immediately before `arg`
    // (word0 from rax cache, len word from the slot), then
    // arg_push -> call (list pointer from rax cache).
    check(
        "arg_cache_string_and_multi",
        "cap stdio\n\
         fn pick(str, i64, i64) -> str {\n\
           %s = param 0\n\
           %out = return %s\n\
         }\n\
         %n = const_i64 7\n\
         %m = const_i64 8\n\
         %a = const_str \"hel\"\n\
         %b = const_str \"lo\"\n\
         %s = str_concat %a %b\n\
         %r = call pick %s %n %m\n\
         %p = print_str %r\n",
    );
    // The folded use must not resurrect a constant a jump
    // skipped: interpreter and native both error.
    let src = "cap stdio\n\
               %t = const_bool false\n\
               %j = jump_if_false %t skip\n\
               %one = const_i64 1\n\
               label skip:\n\
               %x = const_i64 10\n\
               %y = add_i %x %one\n\
               %p = print_i %y\n";
    let prog = assemble(src).unwrap();
    let err = run(&prog).unwrap_err();
    assert!(err.contains("has not been computed"), "{err}");
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let bytes = compile_aot(&prog, AotTarget::X86_64).unwrap();
        let dir = temp_dir("dead_const_skipped");
        let path = dir.join("prog");
        std::fs::write(&path, &bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let out = Command::new(&path).output().unwrap();
        assert!(!out.status.success(), "native must error on skipped const");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("has not been computed"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// 1.0.14 deferred `out.last`: the last completed frame's value
/// is cloned once at segment exit, not per frame — including
/// string/vector results, jump-to-end, and the recorded `last`
/// on an error path.
#[test]
fn deferred_last_value() {
    let prog = assemble(
        "cap stdio\n%a = const_str \"hel\"\n%b = const_str \"lo\"\n%s = str_concat %a %b\n",
    )
    .unwrap();
    assert_eq!(run(&prog).unwrap().last, Some(Value::Str("hello".into())));

    let prog = assemble(
        "cap stdio\n%t = const_bool false\n%j = jump_if_false %t done\n%x = const_i64 1\nlabel done:\n%y = const_i64 2\n",
    )
    .unwrap();
    assert_eq!(run(&prog).unwrap().last, Some(Value::I64(2)));

    let prog = assemble("cap stdio\n%z = const_i64 0\n%a = const_str \"kept\"\n%q = div_i %z %z\n")
        .unwrap();
    let recorded = run_recorded(&prog);
    assert_eq!(recorded.last, Some(Value::Str("kept".into())));
    assert!(
        recorded
            .error
            .as_deref()
            .unwrap_or("")
            .contains("division by zero"),
        "{:?}",
        recorded.error
    );
}
