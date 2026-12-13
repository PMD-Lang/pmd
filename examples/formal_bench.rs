//! Formal verification cost benchmark (1.0.23): prove, check, and
//! assess core-fragment programs of increasing size against the
//! general verifier, same session, median of repetitions.
//! Run: `cargo run --release --example formal_bench`
//! Results are recorded in benchmarks/RESULTS.md.

use std::hint::black_box;
use std::time::Instant;

use pmd::formal::{assess, check_progress_lemmas, check_proof, eval_core, prove};
use pmd::{assemble, verify, Program};

fn median_ms(reps: usize, mut f: impl FnMut()) -> f64 {
    let mut samples: Vec<f64> = (0..reps)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    samples[samples.len() / 2]
}

/// Straight-line core chain: const, then repeated add of the
/// previous value and the constant, ending in a print.
fn chain(frames: usize) -> Program {
    let mut src = String::from("cap stdio\n%one = const_i64 1\n%v0 = const_i64 0\n");
    let adds = frames.saturating_sub(3);
    for i in 1..=adds {
        src.push_str(&format!("%v{i} = add_i %v{} %one\n", i - 1));
    }
    src.push_str(&format!("%p = print_i %v{adds}\n"));
    assemble(&src).expect("assemble chain")
}

/// Jump-heavy core program: a dominated jump over a print every
/// few frames, so the dominance premise has many jump edges.
fn jump_heavy(blocks: usize) -> Program {
    let mut src =
        String::from("cap stdio\n%one = const_i64 1\n%c = const_bool true\n%v0 = const_i64 0\n");
    for i in 1..=blocks {
        src.push_str(&format!("%v{i} = add_i %v{} %one\n", i - 1));
        src.push_str(&format!("%j{i} = jump_if_false %c L{i}\n"));
        src.push_str(&format!("%s{i} = print_i %v{i}\n"));
        src.push_str(&format!("label L{i}:\n"));
    }
    src.push_str(&format!("%p = print_i %v{blocks}\n"));
    assemble(&src).expect("assemble jump-heavy")
}

fn bench_case(label: &str, prog: &Program) {
    let frames = prog.frames.len();
    let reps = if frames >= 50_000 { 15 } else { 51 };
    let proof = prove(prog).expect("prove");
    let verify_ms = median_ms(reps, || {
        black_box(verify(prog).expect("verify").len());
    });
    let prove_ms = median_ms(reps, || {
        black_box(prove(prog).expect("prove").steps.len());
    });
    let check_ms = median_ms(reps, || {
        black_box(check_proof(prog, &proof).expect("check").frames);
    });
    let assess_ms = median_ms(reps, || {
        black_box(assess(prog).eligible);
    });
    let eval_ms = median_ms(reps, || {
        black_box(eval_core(prog).expect("eval").steps);
    });
    println!(
        "{label}: {frames} frames | verify {verify_ms:.3} ms | prove {prove_ms:.3} ms | check {check_ms:.3} ms | assess {assess_ms:.3} ms | eval {eval_ms:.3} ms"
    );
}

fn main() {
    // First call in the process pays the 358 progress cases;
    // later assessments reuse the cached result.
    let start = Instant::now();
    let cases = check_progress_lemmas().expect("progress cases");
    println!(
        "progress lemmas: {cases} cases, first call {:.3} ms (cached afterwards)",
        start.elapsed().as_secs_f64() * 1000.0
    );
    bench_case("chain small", &chain(100));
    bench_case("chain medium", &chain(10_000));
    bench_case("chain large", &chain(100_000));
    bench_case("jump-heavy medium", &jump_heavy(3_333));
    bench_case("jump-heavy large", &jump_heavy(33_333));
}
