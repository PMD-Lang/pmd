//! 1.0.19: expanded SIMD operator fusion. Native x86_64 fused
//! chains (1-3 binops, optional cmp/select_zero filter, ending in
//! reduce_sum or a stored vector; bare filter-reduce) and
//! standalone AVX2 cmp/select/select_zero must produce identical
//! output to the interpreter, with fusion on, fusion off, and
//! the SSE2 width cap. AArch64 compiles (NEON paths unchanged).

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use std::path::PathBuf;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use std::process::Command;

use pmd::{assemble, compile_aot, run, AotTarget, Program, ScheduleHint};

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "pmd_review119_{}_{}_{}",
        std::process::id(),
        name,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn run_native(name: &str, prog: &Program, variant: &str) -> String {
    let bytes = compile_aot(prog, AotTarget::X86_64).expect("compile x86_64");
    assert!(!bytes.is_empty());
    let arm = compile_aot(prog, AotTarget::AArch64).expect("compile aarch64");
    assert!(!arm.is_empty());
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let dir = temp_dir(name);
        let path = dir.join(format!("prog_{variant}"));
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
            "{name}/{variant}: native failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    {
        let _ = (name, variant);
        String::new()
    }
}

/// Interpreter output must equal native output under fusion on
/// (default), fusion off, and the SSE2 width cap.
fn check(name: &str, src: &str) {
    let prog = assemble(src).unwrap_or_else(|e| panic!("{name}: assemble: {e}"));
    let expected = run(&prog)
        .unwrap_or_else(|e| panic!("{name}: interpreter: {e}"))
        .lines
        .join("\n")
        + "\n";
    for (variant, spec) in [
        ("on", None),
        ("off", Some("fusion=off")),
        ("sse2", Some("width=2")),
    ] {
        let mut variant_prog = prog.clone();
        if let Some(spec) = spec {
            variant_prog.schedule = ScheduleHint::parse(spec).unwrap();
        }
        let got = run_native(name, &variant_prog, variant);
        if !got.is_empty() || expected == "\n" {
            assert_eq!(got, expected, "{name}/{variant}: output differs");
        }
    }
}

const LENS: [usize; 12] = [0, 1, 2, 3, 4, 5, 7, 8, 15, 16, 17, 41];

#[test]
fn map_reduce_and_longer_chains() {
    for len in LENS {
        // One binop + reduce_sum (map-reduce).
        check(
            &format!("map_reduce_{len}"),
            &format!(
                "cap stdio\narena a f64 {len} gen seq_mod 7\n%v = load_arena a\n\
                 %c = const_f64 1.5\n%t = mul_f %v %c\n%s = reduce_sum %t\n%p = print_f %s\n"
            ),
        );
        // Three binops + reduce, external operand on the left of
        // a subtraction (order matters).
        check(
            &format!("chain3_reduce_{len}"),
            &format!(
                "cap stdio\narena a f64 {len} gen seq_mod 7\n%v = load_arena a\n\
                 %c = const_f64 2.0\n%t1 = mul_f %v %c\n%t2 = sub_f %c %t1\n\
                 %t3 = add_f %t2 %v\n%s = reduce_sum %t3\n%p = print_f %s\n"
            ),
        );
        // Two binops, vector result (assert_finite consumes it,
        // so the chain cannot end in reduce_sum).
        check(
            &format!("chain2_vec_{len}"),
            &format!(
                "cap stdio\narena a f64 {len} gen seq_mod 9\n%v = load_arena a\n\
                 %c = const_f64 2.0\n%t1 = mul_f %v %c\n%t2 = sub_f %c %t1\n\
                 %ok = assert_finite %t2\n%s = reduce_sum %ok\n%p = print_f %s\n"
            ),
        );
    }
}

#[test]
fn filter_chains_all_cmps_and_sides() {
    for len in LENS {
        for cmp in ["cmp_gt_f", "cmp_lt_f", "cmp_eq_f"] {
            // Bare filter-reduce: cmp/select_zero/reduce_sum on
            // an external vector (no binop).
            check(
                &format!("filter_reduce_{len}_{cmp}"),
                &format!(
                    "cap stdio\narena a f64 {len} gen seq_mod 7\n%v = load_arena a\n\
                     %k = const_f64 3.0\n%m = {cmp} %v %k\n%kept = select_zero %m %v\n\
                     %s = reduce_sum %kept\n%p = print_f %s\n"
                ),
            );
            // One binop + filter-reduce, scalar on the left of
            // the compare.
            check(
                &format!("map_filter_reduce_{len}_{cmp}"),
                &format!(
                    "cap stdio\narena a f64 {len} gen seq_mod 7\n%v = load_arena a\n\
                     %c = const_f64 1.5\n%t = mul_f %v %c\n%k = const_f64 4.0\n\
                     %m = {cmp} %k %t\n%kept = select_zero %m %t\n\
                     %s = reduce_sum %kept\n%p = print_f %s\n"
                ),
            );
            // Two binops + filter, vector result.
            check(
                &format!("filter_vec_{len}_{cmp}"),
                &format!(
                    "cap stdio\narena a f64 {len} gen seq_mod 7\n%v = load_arena a\n\
                     %c = const_f64 2.0\n%t1 = add_f %v %c\n%t2 = mul_f %t1 %t1\n\
                     %k = const_f64 20.0\n%m = {cmp} %t2 %k\n%kept = select_zero %m %t2\n\
                     %ok = assert_finite %kept\n%s = reduce_sum %ok\n%p = print_f %s\n"
                ),
            );
        }
    }
}

#[test]
fn standalone_avx2_cmp_select() {
    for len in LENS {
        // Mask reused three times, so nothing fuses: standalone
        // cmp / select / select_zero emission.
        check(
            &format!("standalone_{len}"),
            &format!(
                "cap stdio\narena a f64 {len} gen seq_mod 11\narena b f64 {len} gen seq_mod 6\n\
                 %v = load_arena a\n%w = load_arena b\n%c = const_f64 5.0\n\
                 %m = cmp_gt_f %v %c\n%n = reduce_count %m\n%p = print_i %n\n\
                 %sel = select %m %v %w\n%s = reduce_sum %sel\n%p2 = print_f %s\n\
                 %kept = select_zero %m %w\n%s2 = reduce_sum %kept\n%p3 = print_f %s2\n\
                 %m2 = cmp_lt_f %c %v\n%n2 = reduce_count %m2\n%p4 = print_i %n2\n\
                 %m3 = cmp_eq_f %v %w\n%n3 = reduce_count %m3\n%p5 = print_i %n3\n"
            ),
        );
    }
}

#[test]
fn nan_inf_and_neg_zero_lanes() {
    // 0/0 = NaN (dropped by every filter compare), x/0 = +Inf
    // for x > 0, 0/-1 = -0.0. Sums stay finite by construction:
    // the filter keeps only lanes below 10.
    for cmp in ["cmp_gt_f", "cmp_lt_f", "cmp_eq_f"] {
        check(
            &format!("nan_filter_{cmp}"),
            &format!(
                "cap stdio\narena a f64 37 gen seq_mod 3\n%v = load_arena a\n\
                 %zero = const_f64 0.0\n%ratio = div_f %v %v\n%plus = add_f %ratio %zero\n\
                 %k = const_f64 10.0\n%m = {cmp} %plus %k\n%kept = select_zero %m %plus\n\
                 %s = reduce_sum %kept\n%p = print_f %s\n"
            ),
        );
    }
    // Standalone select_zero over NaN lanes, then count of the
    // mask (sum would be NaN; count is exact).
    check(
        "nan_standalone",
        "cap stdio\narena a f64 37 gen seq_mod 3\n%v = load_arena a\n\
         %ratio = div_f %v %v\n%zero = const_f64 0.0\n%m = cmp_gt_f %ratio %zero\n\
         %n = reduce_count %m\n%p = print_i %n\n\
         %kept = select_zero %m %v\n%s = reduce_sum %kept\n%p2 = print_f %s\n",
    );
    // All -0.0 lanes: sum keeps the -0 identity.
    check(
        "neg_zero_sum",
        "cap stdio\narena a f64 20 gen seq_mod 3\n%v = load_arena a\n\
         %neg = const_f64 -1.0\n%zero = const_f64 0.0\n%t = div_f %zero %neg\n\
         %u = mul_f %t %v\n%s = reduce_sum %u\n%p = print_f %s\n",
    );
}

#[test]
fn chain_in_function_and_loop() {
    // Fused chain inside a function segment and inside a counted
    // loop body (intermediates must not leak across iterations).
    check(
        "chain_fn_loop",
        "cap stdio\n\
         fn total(vec_f64) -> f64 {\n\
         %v = param 0\n%c = const_f64 2.0\n%t1 = mul_f %v %c\n%t2 = add_f %t1 %v\n\
         %s = reduce_sum %t2\n%r = return %s\n}\n\
         arena a f64 29 gen seq_mod 7\n%v = load_arena a\n\
         %n = const_i64 3\nloop %n {\n%s = call total %v\n%p = print_f %s\n}\n",
    );
}
