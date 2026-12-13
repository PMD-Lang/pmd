//! 1.0.20: linear-scan register allocation (x86_64). Scalar
//! values live in r8..r11 between definition and last use inside
//! a barrier-free region; the frame slot stays the spill home.
//! Native output must equal interpreter output under register
//! pressure (spilling), branches, loops, calls crossing live
//! values, and f64 bit patterns. AArch64 compiles unchanged.

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use std::path::PathBuf;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use std::process::Command;

use pmd::{assemble, compile_aot, regalloc_stats, run, AotTarget, Program};

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "pmd_review120_{}_{}_{}",
        std::process::id(),
        name,
        n
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn run_native(name: &str, prog: &Program) -> String {
    let bytes = compile_aot(prog, AotTarget::X86_64).expect("compile x86_64");
    assert!(!bytes.is_empty());
    let arm = compile_aot(prog, AotTarget::AArch64).expect("compile aarch64");
    assert!(!arm.is_empty());
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let dir = temp_dir(name);
        let path = dir.join("prog");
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
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    {
        let _ = name;
        String::new()
    }
}

fn check(name: &str, src: &str) -> Program {
    let prog = assemble(src).unwrap_or_else(|e| panic!("{name}: assemble: {e}"));
    let expected = run(&prog)
        .unwrap_or_else(|e| panic!("{name}: interpreter: {e}"))
        .lines
        .join("\n")
        + "\n";
    let native = run_native(name, &prog);
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    assert_eq!(native, expected, "{name}: native != interpreter");
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    let _ = (&native, &expected);
    prog
}

/// Eight simultaneously live scalars exceed the 4-register pool:
/// some intervals must spill to their frame slots.
#[test]
fn register_pressure_spills() {
    let prog = check(
        "pressure",
        "cap stdio\n\
         %a = const_i64 11\n%b = const_i64 22\n%c = const_i64 33\n%d = const_i64 44\n\
         %e = const_i64 55\n%f = const_i64 66\n%g = const_i64 77\n%h = const_i64 88\n\
         %s1 = add_i %a %b\n%s2 = add_i %c %d\n%s3 = add_i %e %f\n%s4 = add_i %g %h\n\
         %t1 = add_i %s1 %s2\n%t2 = add_i %s3 %s4\n%u = add_i %t1 %t2\n\
         %v = add_i %u %a\n%w = add_i %v %h\n%p = print_i %w\n",
    );
    let stats = regalloc_stats(&prog).expect("stats");
    assert!(stats.allocated > 0, "expected allocations: {stats:?}");
    assert!(stats.spilled > 0, "expected spills: {stats:?}");
    assert!(stats.loads_saved > 0, "expected saved loads: {stats:?}");
}

/// A value used after a call reloads its slot (call clobbers the
/// pool); values used twice before the call may sit in registers.
#[test]
fn call_crossing_reloads_slot() {
    check(
        "call_cross",
        "cap stdio\nlimit call_depth 16\nlimit call_budget 1000\n\
         fn dbl(i64) -> i64 {\n  %n = param 0\n  %r = add_i %n %n\n  %o = return %r\n}\n\
         %x = const_i64 21\n%y = add_i %x %x\n%z = add_i %y %x\n\
         %c = call dbl %z\n%w = add_i %c %x\n%v = add_i %w %y\n%p = print_i %v\n",
    );
}

/// Branches and loops are barriers: values defined before them and
/// used inside/after must come from slots, results stay exact.
#[test]
fn branch_and_loop_barriers() {
    check(
        "branch_loop",
        "cap stdio\n\
         %a = const_i64 7\n%b = add_i %a %a\n%c = add_i %b %a\n\
         %yes = cmp_gt_i %c %b\n%j = jump_if_false %yes skip\n\
         %d = add_i %c %a\n%p1 = print_i %d\nlabel skip:\n\
         %n = const_i64 5\nloop %n {\n  %i = loop_index\n  %q = add_i %i %a\n  %p2 = print_i %q\n}\n\
         %e = add_i %c %b\n%p3 = print_i %e\n",
    );
}

/// f64 values ride the pool as bits; scalar float ops read them
/// back with movq.
#[test]
fn float_values_in_registers() {
    check(
        "floats",
        "cap stdio\n\
         %a = const_f64 1.5\n%b = const_f64 2.25\n\
         %s = add_f %a %b\n%t = mul_f %s %a\n%u = sub_f %t %b\n\
         %v = add_f %u %s\n%p = print_f %v\n",
    );
}

/// Recursion: each activation has its own frame slots; allocated
/// registers never leak across activations.
#[test]
fn recursion_exact() {
    check(
        "recursion",
        "cap stdio\nlimit call_depth 64\nlimit call_budget 100000\n\
         fn fib(i64) -> i64 {\n  %n = param 0\n  %two = const_i64 2\n\
           %base = cmp_lt_i %n %two\n  %j = jump_if_false %base rec\n\
           %r = return %n\n  label rec:\n  %one = const_i64 1\n\
           %n1 = sub_i %n %one\n  %a = call fib %n1\n\
           %n2 = sub_i %n %two\n  %b = call fib %n2\n\
           %s = add_i %a %b\n  %o = return %s\n}\n\
         %n = const_i64 20\n%f = call fib %n\n%p = print_i %f\n",
    );
}
