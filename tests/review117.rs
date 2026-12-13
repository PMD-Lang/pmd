//! 1.0.17: hardware schedule hints + automatic hardware tuning.
//! Hints are advice only — every schedule must produce
//! bit-identical results, on every execution path.

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use pmd::schedule::{run_autotune, AutotuneConfig};
use pmd::{
    assemble, compile_aot, decompile, run, run_with_schedule, AotTarget, Fusion, Locality, Program,
    ScheduleHint,
};

const VEC_PROG: &str = "\
cap stdio
arena a f64 100000 gen seq_mod 200
%v = load_arena a
%c = const_f64 1.5
%t = mul_f %v %c
%k = const_f64 100.0
%m = cmp_gt_f %t %k
%kept = select_zero %m %t
%s = reduce_sum %kept
%p = print_f %s
%n = reduce_count %m
%q = print_i %n
";

fn hinted(spec: &str) -> Program {
    let mut prog = assemble(VEC_PROG).unwrap();
    prog.schedule = ScheduleHint::parse(spec).unwrap();
    prog
}

#[test]
fn hint_parse_pack_roundtrip() {
    let hint =
        ScheduleHint::parse("width=4,chunk=8192,workers=2,align=32,locality=stream,fusion=off")
            .unwrap();
    assert_eq!(hint.width, Some(4));
    assert_eq!(hint.chunk, Some(8192));
    assert_eq!(hint.workers, Some(2));
    assert_eq!(hint.align, Some(32));
    assert_eq!(hint.locality, Locality::Stream);
    assert_eq!(hint.fusion, Fusion::Off);
    assert_eq!(ScheduleHint::unpack(hint.pack()), hint);
    // Directive form parses the same and renders back.
    let directive =
        ScheduleHint::parse("width 4 chunk 8192 workers 2 align 32 locality stream fusion off")
            .unwrap();
    assert_eq!(directive, hint);
    assert_eq!(
        hint.to_directive(),
        "schedule width 4 chunk 8192 workers 2 align 32 locality stream fusion off"
    );
    assert_eq!(
        hint.to_spec(),
        "width=4,chunk=8192,workers=2,align=32,locality=stream,fusion=off"
    );
    assert_eq!(ScheduleHint::unpack(0), ScheduleHint::default());
    assert_eq!(ScheduleHint::default().pack(), 0);
    // Reserved/unknown bits degrade to no advice, never an error.
    let _ = ScheduleHint::unpack(u32::MAX);
}

#[test]
fn hint_parse_rejects_bad_values() {
    for spec in [
        "width=3",
        "width=16",
        "chunk=1000",
        "chunk=32",
        "workers=0",
        "workers=64",
        "align=24",
        "locality=near",
        "fusion=maybe",
        "bogus=1",
        "width",
    ] {
        assert!(ScheduleHint::parse(spec).is_err(), "spec {spec} must fail");
    }
}

#[test]
fn schedule_directive_roundtrips_through_pd() {
    let src = format!("schedule width 2 chunk 4096 workers 2 fusion off\n{VEC_PROG}");
    let prog = assemble(&src).unwrap();
    assert_eq!(prog.schedule.width, Some(2));
    assert_eq!(prog.schedule.fusion, Fusion::Off);
    let bytes = prog.encode();
    // Hint lives in the reserved header word; format stays 1.2.
    assert_eq!(&bytes[4..6], &1u16.to_le_bytes());
    assert_eq!(&bytes[6..8], &2u16.to_le_bytes());
    assert_ne!(&bytes[60..64], &[0, 0, 0, 0]);
    let back = Program::decode(&bytes).unwrap();
    assert_eq!(back, prog);
    let text = decompile(&back);
    assert!(text.contains("schedule width 2 chunk 4096 workers 2 fusion off"));
    // Re-assembling the decompiled text preserves the hint.
    let again = assemble(&text).unwrap();
    assert_eq!(again.schedule, prog.schedule);
    // A pre-1.0.17 file (zero word) decodes with no hint.
    let mut old = bytes.clone();
    old[60..64].copy_from_slice(&[0, 0, 0, 0]);
    let old_prog = Program::decode(&old).unwrap();
    assert!(old_prog.schedule.is_empty());
    assert_eq!(run(&old_prog).unwrap().lines, run(&prog).unwrap().lines);
}

#[test]
fn schedule_directive_errors_are_diagnosed() {
    let err = assemble("schedule width 3\ncap stdio\n%x = const_i64 1\n").unwrap_err();
    assert!(err.contains("width"), "{err}");
    let err = assemble("fn f() -> i64 {\nschedule width 2\n%x = const_i64 1\n%r = return %x\n}\n")
        .unwrap_err();
    assert!(err.contains("inside a function"), "{err}");
}

#[test]
fn results_identical_for_every_schedule() {
    let baseline = run(&assemble(VEC_PROG).unwrap()).unwrap().lines;
    for spec in [
        "width=1",
        "width=2,chunk=64",
        "width=4,chunk=4096,workers=2",
        "width=8,chunk=262144,workers=4,align=256,locality=temporal",
        "workers=4,locality=stream,fusion=off",
        "fusion=on,align=8",
    ] {
        let prog = hinted(spec);
        assert_eq!(run(&prog).unwrap().lines, baseline, "hint {spec}");
        // Host override and hints-off agree too.
        let over = ScheduleHint::parse("workers=4,chunk=16384").unwrap();
        assert_eq!(
            run_with_schedule(&prog, Some(&over)).unwrap().lines,
            baseline,
            "override on {spec}"
        );
        assert_eq!(
            run_with_schedule(&prog, None).unwrap().lines,
            baseline,
            "hints off on {spec}"
        );
    }
}

#[test]
fn effective_schedule_clamps_to_cpu() {
    let eff = ScheduleHint::parse("width=8,workers=32")
        .unwrap()
        .effective();
    assert!(eff.width <= pmd::schedule::cpu_vector_width());
    let parallel = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    assert!(eff.workers <= parallel);
    assert!(eff.chunk >= 64);
}

fn temp_dir(name: &str) -> PathBuf {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("pmd117-{}-{}-{}", name, std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn native_fusion_off_and_width_cap_execute_identically() {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        return; // native execution is host-target only here
    }
    let baseline = run(&assemble(VEC_PROG).unwrap()).unwrap().lines;
    for spec in [
        "fusion=off",
        "width=2",
        "width=1,fusion=off",
        "width=8,workers=4",
    ] {
        let prog = hinted(spec);
        let bytes = compile_aot(&prog, AotTarget::X86_64).unwrap();
        let dir = temp_dir("native");
        let exe = dir.join("prog");
        std::fs::write(&exe, &bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        // Executing a just-written binary can transiently fail
        // with ETXTBSY under parallel test load; retry spawn.
        let mut out = None;
        for _ in 0..20 {
            match Command::new(&exe).output() {
                Ok(o) => {
                    out = Some(o);
                    break;
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(25)),
            }
        }
        let out = out.expect("native binary should spawn");
        assert!(out.status.success(), "spec {spec}: {:?}", out.status);
        let lines: Vec<String> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        assert_eq!(lines, baseline, "native spec {spec}");
    }
}

#[test]
fn autotune_verifies_candidates_and_reports() {
    let config = AutotuneConfig {
        budget: Duration::from_millis(10_000),
        sizes: vec![4_096, 65_536],
        deterministic: true,
        off: false,
        cache_dir: None,
    };
    let report = run_autotune(&config);
    assert_eq!(report.sizes.len(), 2);
    for size in &report.sizes {
        assert!(size.baseline_median_ms > 0.0);
        assert!(!size.candidates.is_empty());
        assert!(
            size.candidates.iter().all(|c| c.verified),
            "every candidate must verify against the oracle"
        );
        let best = size.best.as_ref().expect("a verified winner");
        assert!(best.verified);
        assert!(best.median_ms > 0.0);
    }
    let json = report.to_json();
    let text = pmd::stringify_json(&json).unwrap();
    assert!(text.contains("\"breakEvenRuns\""));
    assert!(text.contains("\"speedupVsBaseline\""));
}

#[test]
fn autotune_off_and_cache() {
    let off = run_autotune(&AutotuneConfig {
        budget: Duration::from_millis(1_000),
        sizes: vec![4_096],
        deterministic: false,
        off: true,
        cache_dir: None,
    });
    assert!(off.off);
    assert!(off.sizes[0].best.is_none());
    assert!(off.sizes[0].baseline_median_ms > 0.0);

    let dir = temp_dir("cache");
    let config = AutotuneConfig {
        budget: Duration::from_millis(10_000),
        sizes: vec![65_536],
        deterministic: false,
        off: false,
        cache_dir: Some(dir.clone()),
    };
    let first = run_autotune(&config);
    assert!(!first.sizes[0].from_cache);
    assert!(first.sizes[0].best.is_some());
    let second = run_autotune(&config);
    assert!(second.sizes[0].from_cache, "second run must hit the cache");
    assert_eq!(
        second.sizes[0].best.as_ref().unwrap().hint,
        first.sizes[0].best.as_ref().unwrap().hint
    );
    let _ = std::fs::remove_dir_all(&dir);
}
