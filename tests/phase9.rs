//! Phase 9: SIMD vector codegen correctness across lengths, fixed-seed
//! fuzzing of the decoder/verifier (no panics, only defined errors),
//! and stable documentation/version invariants.
//!
//! CI lessons applied here: the version is read from Cargo.toml via
//! `env!("CARGO_PKG_VERSION")` (never hardcoded), and documentation
//! checks assert only stable project facts (file existence, language
//! list, license holder), not marketing wording.

use std::path::PathBuf;
use std::process::Command;

use pmd::{assemble, compile_aot, run, verify, AotTarget, Frame, Op, Program};

/// Deterministic xorshift64* PRNG; fixed seed keeps fuzz reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn byte(&mut self) -> u8 {
        (self.next() >> 32) as u8
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

const HELLO: &str = include_str!("../examples/hello.pds");

#[test]
fn fuzz_decoder_random_bytes_never_panics() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for case in 0..4000 {
        let len = rng.below(512);
        let mut bytes: Vec<u8> = (0..len).map(|_| rng.byte()).collect();
        // Half the cases get a valid magic so deeper paths run.
        if case % 2 == 0 && len >= 4 {
            bytes[0..4].copy_from_slice(b"PMDC");
        }
        if let Ok(prog) = Program::decode(&bytes) {
            // Decoded programs must verify or fail with a defined
            // error; either way no panic and no unbounded work.
            let _ = verify(&prog);
            let _ = prog.encode();
        }
    }
}

#[test]
fn fuzz_decoder_mutated_valid_program_never_panics() {
    let valid = assemble(HELLO).expect("assemble hello").encode();
    let mut rng = Rng(0x1234_5678_9abc_def0);
    for _ in 0..4000 {
        let mut bytes = valid.clone();
        for _ in 0..1 + rng.below(8) {
            let pos = rng.below(bytes.len());
            bytes[pos] = rng.byte();
        }
        if rng.below(4) == 0 {
            bytes.truncate(rng.below(bytes.len() + 1));
        }
        if let Ok(prog) = Program::decode(&bytes) {
            let _ = verify(&prog);
        }
    }
}

#[test]
fn fuzz_verifier_random_frames_never_panics() {
    let mut rng = Rng(0x0bad_5eed_0bad_5eed);
    for _ in 0..2000 {
        let mut prog = Program {
            consts: (0..rng.below(8)).map(|_| rng.next()).collect(),
            ..Program::default()
        };
        for _ in 0..rng.below(24) {
            let op = Op::ALL[rng.below(Op::ALL.len())];
            let a = rng.below(28) as i32 - 2;
            let b = rng.below(28) as i32 - 2;
            let imm = rng.below(28) as i32 - 2;
            prog.frames.push(Frame::new(op, a, b, imm));
        }
        let _ = verify(&prog);
    }
}

fn temp_dir(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("pmd_phase9_{}_{}_{}", std::process::id(), name, n));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn vector_program(len: usize) -> String {
    format!(
        "cap stdio\n\
         arena a0 f64 {len} gen seq_mod 7\n\
         %data = load_arena a0\n\
         %two = const_f64 2.0\n\
         %mul = mul_f %data %two\n\
         %add = add_f %mul %data\n\
         %sub = sub_f %add %two\n\
         %div = div_f %sub %two\n\
         %neg = neg_f %div\n\
         %three = const_f64 3.0\n\
         %mask = cmp_gt_f %data %three\n\
         %mask_lt = cmp_lt_f %data %three\n\
         %mask_eq = cmp_eq_f %data %three\n\
         %sel = select %mask %data %neg\n\
         %zeroed = select_zero %mask %data\n\
         %fin = assert_finite %zeroed\n\
         %sum = reduce_sum %sel\n\
         %zsum = reduce_sum %fin\n\
         %cnt = reduce_count %mask\n\
         %cnt_lt = reduce_count %mask_lt\n\
         %cnt_eq = reduce_count %mask_eq\n\
         %p1 = print_f %sum\n\
         %p2 = print_f %zsum\n\
         %p3 = print_i %cnt\n\
         %p4 = print_i %cnt_lt\n\
         %p5 = print_i %cnt_eq\n"
    )
}

/// SIMD pair loops + scalar tails must match the interpreter exactly
/// for every length class (0, odd, even, wide-loop boundaries).
/// Values are small integers, so packed reduce_sum reassociation is
/// exact here; non-exact inputs may differ in last bits (documented).
#[test]
fn simd_vector_lengths_match_interpreter() {
    let dir = temp_dir("simd");
    for len in [
        0usize, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 100, 101, 1000,
    ] {
        let src = vector_program(len);
        let prog = assemble(&src).unwrap_or_else(|e| panic!("len {len}: assemble: {e}"));
        let expected = run(&prog)
            .unwrap_or_else(|e| panic!("len {len}: interpreter: {e}"))
            .lines
            .join("\n")
            + "\n";
        // x86_64: execute natively on x86_64 hosts.
        let bytes = compile_aot(&prog, AotTarget::X86_64).expect("compile x86_64");
        assert!(!bytes.is_empty());
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let path = dir.join(format!("vec_{len}"));
            std::fs::write(&path, &bytes).expect("write native");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                    .expect("chmod +x");
            }
            let out = Command::new(&path).output().expect("run native");
            assert!(
                out.status.success(),
                "len {len}: native failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(
                String::from_utf8_lossy(&out.stdout),
                expected,
                "len {len}: x86_64 SIMD output differs"
            );
        }
        // AArch64: always compile; execute under qemu when available.
        let arm = compile_aot(&prog, AotTarget::AArch64).expect("compile aarch64");
        assert!(!arm.is_empty());
        if let Ok(qemu) = std::env::var("PMD_QEMU_AARCH64") {
            if !qemu.is_empty() {
                let path = dir.join(format!("vec_arm_{len}"));
                std::fs::write(&path, &arm).expect("write arm native");
                let out = Command::new(&qemu).arg(&path).output().expect("run qemu");
                assert!(out.status.success(), "len {len}: qemu failed");
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout),
                    expected,
                    "len {len}: AArch64 NEON output differs"
                );
            }
        }
    }
}

/// assert_finite over a vector must reject non-finite lanes in both
/// the SIMD pair loop and the scalar tail, natively and interpreted.
#[test]
fn simd_assert_finite_rejects_inf() {
    // data = [0,1,2,3,4]; 1/(data-2) has +inf at index 2 (pair lane).
    let src = "cap stdio\n\
               arena a0 f64 5 gen seq\n\
               %data = load_arena a0\n\
               %two = const_f64 2.0\n\
               %shifted = sub_f %data %two\n\
               %one = const_f64 1.0\n\
               %inv = div_f %one %shifted\n\
               %ok = assert_finite %inv\n\
               %sum = reduce_sum %ok\n\
               %p = print_f %sum\n";
    let prog = assemble(src).expect("assemble");
    assert!(run(&prog).is_err(), "interpreter must reject inf");
    let bytes = compile_aot(&prog, AotTarget::X86_64).expect("compile x86_64");
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    let _ = &bytes;
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        let dir = temp_dir("finite");
        let path = dir.join("finite_native");
        std::fs::write(&path, &bytes).expect("write native");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("chmod +x");
        }
        let out = Command::new(&path).output().expect("run native");
        assert!(!out.status.success(), "native must reject inf");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("assert_finite"),
            "stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn version_comes_from_cargo_toml() {
    assert_eq!(pmd::VERSION, env!("CARGO_PKG_VERSION"));
    let cargo = include_str!("../Cargo.toml");
    assert!(
        cargo.contains(&format!("version = \"{}\"", env!("CARGO_PKG_VERSION"))),
        "Cargo.toml version must match the compiled version"
    );
}

/// Stable documentation invariants only: the 12 language files exist
/// and the license names the project author. No marketing wording.
#[test]
fn docs_twelve_languages_exist() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for lang in [
        "en", "vi", "zh", "ja", "ko", "ru", "de", "fr", "es", "pt", "it", "nl",
    ] {
        let doc = root.join(format!("docs/i18n/{lang}.md"));
        assert!(doc.exists(), "missing {}", doc.display());
        if lang != "en" {
            let readme = root.join(format!("README.{lang}.md"));
            assert!(readme.exists(), "missing {}", readme.display());
        }
    }
    let license = std::fs::read_to_string(root.join("LICENSE-MIT")).expect("read LICENSE-MIT");
    assert!(license.contains("Pham Van Thuong"));
}
