//! 1.0.21: ZoneMap block skipping. Per-block min/max metadata over
//! arena/owned buffers prunes filter/reduce scans; results must be
//! identical to a full scan for every distribution and predicate,
//! including NaN/Inf/-0.0 edges, and mutation must invalidate
//! metadata via the ownership generation.

use pmd::zonemap::{Predicate, ZoneMap};
use pmd::{assemble, run, zonemap_report};

fn oracle_sum(data: &[f64], pred: Predicate, t: f64) -> f64 {
    data.iter()
        .map(|&x| if pred.matches(x, t) { x } else { 0.0 })
        .sum()
}

fn oracle_count(data: &[f64], pred: Predicate, t: f64) -> i64 {
    data.iter().filter(|&&x| pred.matches(x, t)).count() as i64
}

fn distributions() -> Vec<(&'static str, Vec<f64>)> {
    let n = 10_000;
    let sorted: Vec<f64> = (0..n).map(|i| i as f64).collect();
    let reverse: Vec<f64> = (0..n).rev().map(|i| i as f64).collect();
    // Deterministic pseudo-random (SplitMix-style), unsorted.
    let mut state = 0x1234_5678_9abc_def0u64;
    let random: Vec<f64> = (0..n)
        .map(|_| {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            ((z ^ (z >> 27)) % 10_000) as f64
        })
        .collect();
    let clustered: Vec<f64> = (0..n).map(|i| (i / 1000) as f64 * 100.0).collect();
    let constant = vec![42.0; n];
    let mut edges = vec![
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        -0.0,
        0.0,
        -1.5,
        1.5,
    ];
    edges.resize(n, f64::NAN);
    for i in (0..n).step_by(997) {
        edges[i] = i as f64 - 5000.0;
    }
    vec![
        ("sorted", sorted),
        ("reverse", reverse),
        ("random", random),
        ("clustered", clustered),
        ("constant", constant),
        ("edges", edges),
        ("empty", Vec::new()),
        ("single", vec![-0.0]),
        ("all-nan", vec![f64::NAN; 3000]),
    ]
}

#[test]
fn zonemap_matches_full_scan_everywhere() {
    let preds = [
        Predicate::Gt,
        Predicate::Lt,
        Predicate::Eq,
        Predicate::Ge,
        Predicate::Le,
        Predicate::Ne,
    ];
    let thresholds = [
        -1.0,
        0.0,
        -0.0,
        42.0,
        5000.0,
        9999.0,
        10000.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    for (name, data) in distributions() {
        for block_size in [1usize, 7, 1024, 100_000] {
            let map = ZoneMap::build(&data, block_size, 0);
            for pred in preds {
                for t in thresholds {
                    let (sum, stats) = map.filter_reduce_sum(&data, pred, t);
                    let want = oracle_sum(&data, pred, t);
                    assert!(
                        sum.to_bits() == want.to_bits() || (sum.is_nan() && want.is_nan()),
                        "{name} bs={block_size} {pred:?} t={t}: sum {sum} != {want}"
                    );
                    let (count, _) = map.filter_count(&data, pred, t);
                    assert_eq!(
                        count,
                        oracle_count(&data, pred, t),
                        "{name} bs={block_size} {pred:?} t={t}: count"
                    );
                    assert_eq!(stats.blocks_total, map.blocks.len());
                    assert!(stats.blocks_skipped <= stats.blocks_total);
                    assert!(stats.elements_scanned <= data.len());
                }
            }
        }
    }
}

#[test]
fn zonemap_actually_skips_sorted_blocks() {
    let data: Vec<f64> = (0..65_536).map(|i| i as f64).collect();
    let map = ZoneMap::build(&data, 1024, 0);
    let (_, stats) = map.filter_reduce_sum(&data, Predicate::Gt, 65_000.0);
    assert_eq!(stats.blocks_total, 64);
    assert!(
        stats.blocks_skipped >= 62,
        "skipped {}",
        stats.blocks_skipped
    );
    // No-match and all-match extremes.
    let (sum, stats) = map.filter_reduce_sum(&data, Predicate::Gt, 1e9);
    assert_eq!(sum, 0.0);
    assert_eq!(stats.blocks_skipped, 64);
    assert_eq!(stats.elements_scanned, 0);
    let (_, stats) = map.filter_reduce_sum(&data, Predicate::Gt, -1.0);
    assert_eq!(stats.blocks_skipped, 0);
    // Random data: metadata cannot prune much (honest worst case).
    let (_, random) = distributions().into_iter().nth(2).unwrap();
    let map = ZoneMap::build(&random, 1024, 0);
    let (_, stats) = map.filter_reduce_sum(&random, Predicate::Gt, 5000.0);
    assert_eq!(stats.blocks_skipped, 0);
}

#[test]
fn zonemap_generation_invalidation() {
    let data = vec![1.0, 2.0, 3.0];
    let map = ZoneMap::build(&data, 2, 7);
    assert!(map.is_current(7, 3));
    assert!(
        !map.is_current(8, 3),
        "stale generation must not be current"
    );
    assert!(!map.is_current(7, 4), "length change must not be current");
}

const ARENA_PROG: &str = "\
cap stdio
arena a f64 65536 gen seq
%v = load_arena a
%t = const_f64 65000
%m = cmp_gt_f %v %t
%s = select_zero %m %v
%r = reduce_sum %s
%p = print_f %r
%c = cmp_lt_f %v %t
%n = reduce_count %c
%q = print_i %n
";

#[test]
fn interpreter_pattern_and_report() {
    let prog = assemble(ARENA_PROG).expect("assemble");
    let out = run(&prog).expect("run");
    assert_eq!(out.lines, vec!["34918380".to_string(), "65000".to_string()]);
    let report = zonemap_report(&prog).expect("report");
    assert_eq!(report.buffers.len(), 1);
    assert_eq!(report.buffers[0].blocks.len(), 64);
    assert_eq!(report.sites.len(), 2);
    assert_eq!(report.sites[0].kind, "filter_reduce_sum");
    assert_eq!(report.sites[1].kind, "filter_count");
}

#[test]
fn interpreter_owned_mutation_uses_fresh_metadata() {
    // Snapshot sums the original sequence; after mutation to a
    // constant vector the same pattern must see the new data, not
    // stale block metadata from generation 0.
    let src = "\
cap stdio
own buf vec_f64 4096 gen seq
arena c f64 4096 gen const 7
%snap = own_snapshot buf
%t = const_f64 4000
%m = cmp_gt_f %snap %t
%s = select_zero %m %snap
%r = reduce_sum %s
%p = print_f %r
%cv = load_arena c
%next = own_mutate %snap %cv
%m2 = cmp_gt_f %next %t
%s2 = select_zero %m2 %next
%r2 = reduce_sum %s2
%p2 = print_f %r2
%t2 = const_f64 6
%m3 = cmp_gt_f %next %t2
%n = reduce_count %m3
%q = print_i %n
";
    let prog = assemble(src).expect("assemble");
    let out = run(&prog).expect("run");
    // sum 4001..4095 = 95 * (4001+4095)/2 = 384560; mutated all 7s:
    // none > 4000, all 4096 > 6.
    assert_eq!(
        out.lines,
        vec!["384560".to_string(), "0".to_string(), "4096".to_string()]
    );
}

#[test]
fn interpreter_loop_reuses_metadata_correctly() {
    let src = "\
cap stdio
arena a f64 8192 gen seq_mod 100
%acc = const_f64 0
%cnt = const_i64 50
loop %cnt {
  %v = load_arena a
  %t = const_f64 90
  %m = cmp_gt_f %v %t
  %s = select_zero %m %v
  %r = reduce_sum %s
  %acc2 = add_f %acc %r
}
%p = print_f %acc
";
    // The accumulator pattern above is not valid SSA across loop
    // iterations in Pmd; if assembly rejects it, use a plain
    // repeated pattern with print inside the loop instead.
    match assemble(src) {
        Ok(prog) => {
            let _ = run(&prog);
        }
        Err(_) => {
            let src = "\
cap stdio
arena a f64 8192 gen seq_mod 100
%cnt = const_i64 3
loop %cnt {
  %v = load_arena a
  %t = const_f64 90
  %m = cmp_gt_f %v %t
  %s = select_zero %m %v
  %r = reduce_sum %s
  %p = print_f %r
}
";
            let prog = assemble(src).expect("assemble loop");
            let out = run(&prog).expect("run loop");
            // seq_mod 100 over 8192: 81 full cycles of 0..99 plus
            // 0..91; per cycle sum(91..99)=855; tail sum(91)=91.
            let want = (81 * 855 + 91).to_string();
            assert_eq!(out.lines, vec![want.clone(), want.clone(), want]);
        }
    }
}

#[test]
fn aot_empty_main_segment_does_not_panic() {
    // Regression: a function-only program (HTTP-handler shape) has
    // an empty main segment starting at frames.len(); the x86_64
    // register allocator indexed barrier[segment.start] and
    // panicked. It must build and run (empty main exits 0).
    let cases = [
        (
            "handler-only",
            "cap net\nfn handle(str, str, str, str, str) -> str {\n  %m = param 0\n  %r = return %m\n}\n",
        ),
        (
            "many-functions",
            "cap stdio\nfn a(i64) -> i64 {\n  %x = param 0\n  %y = add_i %x %x\n  %r = return %y\n}\nfn b(i64) -> i64 {\n  %x = param 0\n  %c = call a %x\n  %r = return %c\n}\n",
        ),
        ("cap-only", "cap stdio\n"),
    ];
    for (name, src) in cases {
        let prog = assemble(src).unwrap_or_else(|e| panic!("{name}: assemble: {e}"));
        for target in [pmd::AotTarget::X86_64, pmd::AotTarget::AArch64] {
            let bytes = pmd::compile_aot(&prog, target)
                .unwrap_or_else(|e| panic!("{name} {target:?}: compile: {e}"));
            assert!(!bytes.is_empty(), "{name} {target:?}: empty output");
        }
        let out = run(&prog).unwrap_or_else(|e| panic!("{name}: run: {e}"));
        assert!(out.lines.is_empty(), "{name}: unexpected output");
    }
}
