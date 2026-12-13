//! Differential testing engine (1.0.16).
//!
//! Generates deterministic programs from a seed, computes the
//! expected output with an independent oracle (plain Rust
//! arithmetic/string/JSON handling written alongside the
//! generator, never by running Pmd), and compares three tiers:
//! oracle vs interpreter, and — for a configurable subset —
//! oracle vs a native AOT binary built for the host target and
//! executed in an isolated temporary directory.
//!
//! Generated programs use only the `stdio` capability: no file,
//! clock, random, FFI, or network effects, so the only side
//! effect compared is printed lines (plus exit status and the
//! error classification for the expected-error family). Floating
//! point is restricted to exact binary fractions whose shortest
//! round-trip formatting is exact, so output comparison is exact
//! string equality; NaN/Inf generation is out of scope and is
//! covered selectively by the phase test suites instead.
//!
//! Every mismatch is reported with the master seed, the program
//! index and its derived seed, the family, the full reproducing
//! source, and the expected/interpreter/native outputs, so a
//! failure can be replayed exactly with
//! `pmd difftest --seed <seed> --count <index+1>`.

use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use crate::aot::aot_core_op;
use crate::{
    assemble, compile_aot, run_verified_direct, verify, AotTarget, JsonValue, Program, VERSION,
};

/// Differential test configuration.
#[derive(Clone, Debug)]
pub struct DifftestConfig {
    /// Master seed; program `i` derives its own seed from it.
    pub seed: u64,
    /// Number of generated programs (interpreter + oracle).
    pub count: usize,
    /// How many of the programs also run through native AOT
    /// (the first `native` programs; capped at `count`).
    pub native: usize,
}

impl Default for DifftestConfig {
    fn default() -> Self {
        DifftestConfig {
            seed: 1,
            count: 1000,
            native: 0,
        }
    }
}

/// One classified mismatch, with everything needed to reproduce it.
#[derive(Clone, Debug)]
pub struct DifftestFailure {
    pub index: usize,
    pub program_seed: u64,
    pub family: &'static str,
    /// Which tiers disagreed: `interpreter`, `native`,
    /// `assemble`, or `verify`.
    pub tier: &'static str,
    pub source: String,
    pub expected_lines: Vec<String>,
    pub expected_error: Option<String>,
    pub actual_lines: Vec<String>,
    pub actual_error: Option<String>,
}

/// Outcome of a differential test run.
#[derive(Clone, Debug)]
pub struct DifftestReport {
    pub seed: u64,
    pub count: usize,
    pub native_requested: usize,
    pub native_run: usize,
    pub native_target: Option<&'static str>,
    pub passed: usize,
    pub failures: Vec<DifftestFailure>,
    pub elapsed_ms: u64,
}

impl DifftestReport {
    pub fn ok(&self) -> bool {
        self.failures.is_empty()
    }

    pub fn to_json(&self) -> JsonValue {
        let failures: Vec<JsonValue> = self
            .failures
            .iter()
            .map(|f| {
                obj(vec![
                    ("index", num(f.index as u64)),
                    ("programSeed", text(f.program_seed.to_string())),
                    ("family", text(f.family)),
                    ("tier", text(f.tier)),
                    ("source", text(f.source.clone())),
                    ("expectedLines", str_arr(&f.expected_lines)),
                    (
                        "expectedError",
                        f.expected_error
                            .clone()
                            .map(text)
                            .unwrap_or(JsonValue::Null),
                    ),
                    ("actualLines", str_arr(&f.actual_lines)),
                    (
                        "actualError",
                        f.actual_error.clone().map(text).unwrap_or(JsonValue::Null),
                    ),
                ])
            })
            .collect();
        obj(vec![
            ("ok", JsonValue::Bool(self.ok())),
            ("pmdVersion", text(VERSION)),
            ("seed", text(self.seed.to_string())),
            ("count", num(self.count as u64)),
            ("passed", num(self.passed as u64)),
            ("failed", num(self.failures.len() as u64)),
            ("nativeRequested", num(self.native_requested as u64)),
            ("nativeRun", num(self.native_run as u64)),
            (
                "nativeTarget",
                self.native_target.map(text).unwrap_or(JsonValue::Null),
            ),
            ("elapsedMs", num(self.elapsed_ms)),
            (
                "families",
                JsonValue::Arr(FAMILIES.iter().map(|f| text(*f)).collect()),
            ),
            (
                "floatingPoint",
                text(
                    "exact binary fractions only; exact string comparison of \
                     shortest round-trip formatting; NaN/Inf not generated",
                ),
            ),
            (
                "sideEffects",
                text(
                    "stdio only (printed lines, exit status, error class); \
                     no file/clock/random/FFI/network effects are generated",
                ),
            ),
            ("failures", JsonValue::Arr(failures)),
        ])
    }

    pub fn to_human(&self) -> String {
        let mut out = format!(
            "difftest: {} ({}/{} programs passed, seed {}, {} native run{}, {} ms)\n",
            if self.ok() { "OK" } else { "FAILED" },
            self.passed,
            self.count,
            self.seed,
            self.native_run,
            match self.native_target {
                Some(target) => format!(" on {target}"),
                None => String::new(),
            },
            self.elapsed_ms,
        );
        for failure in &self.failures {
            out.push_str(&format!(
                "  MISMATCH index {} family {} tier {} programSeed {}\n    expected lines {:?} error {:?}\n    actual   lines {:?} error {:?}\n    source:\n{}\n",
                failure.index,
                failure.family,
                failure.tier,
                failure.program_seed,
                failure.expected_lines,
                failure.expected_error,
                failure.actual_lines,
                failure.actual_error,
                failure.source,
            ));
        }
        out
    }
}

fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn text(s: impl Into<String>) -> JsonValue {
    JsonValue::Str(s.into())
}

fn num(n: u64) -> JsonValue {
    JsonValue::Num(n as f64)
}

fn str_arr(items: &[String]) -> JsonValue {
    JsonValue::Arr(items.iter().cloned().map(text).collect())
}

/// Generated program families, rotated by index.
pub const FAMILIES: [&str; 4] = ["i64-arithmetic", "mixed", "control-flow", "expected-error"];

/// Deterministic xorshift64* PRNG (same construction as the
/// 1.0.15 seeded tests; seeds are printed on failure).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + self.below((hi - lo + 1) as u64) as i64
    }
}

struct Generated {
    family: &'static str,
    source: String,
    expected_lines: Vec<String>,
    /// Substring the runtime error must contain, for the
    /// expected-error family.
    expected_error: Option<&'static str>,
}

/// Straight-line i64 arithmetic with division by a non-zero
/// constant, comparisons and select. Values stay small; the
/// oracle is plain Rust arithmetic.
fn gen_i64(rng: &mut Rng) -> Generated {
    let mut src = String::from("cap stdio\n");
    let mut values: Vec<i64> = Vec::new();
    let n = 6 + rng.below(14) as usize;
    for i in 0..n {
        if i < 2 || rng.below(4) == 0 {
            let v = rng.range(-50, 50);
            src.push_str(&format!("%v{i} = const_i64 {v}\n"));
            values.push(v);
        } else {
            let a = rng.below(i as u64) as usize;
            let b = rng.below(i as u64) as usize;
            let (op, value) = match rng.below(6) {
                0 => ("add_i", values[a] + values[b]),
                1 => ("sub_i", values[a] - values[b]),
                2 if values[a].abs() < 1000 && values[b].abs() < 1000 => {
                    ("mul_i", values[a] * values[b])
                }
                3 => {
                    // Division by a fresh non-zero constant.
                    let d = loop {
                        let d = rng.range(-9, 9);
                        if d != 0 {
                            break d;
                        }
                    };
                    src.push_str(&format!("%d{i} = const_i64 {d}\n"));
                    src.push_str(&format!("%v{i} = div_i %v{a} %d{i}\n"));
                    values.push(values[a] / d);
                    continue;
                }
                4 => {
                    // Comparison + select between two earlier values.
                    src.push_str(&format!("%c{i} = cmp_lt_i %v{a} %v{b}\n"));
                    src.push_str(&format!("%v{i} = select %c{i} %v{a} %v{b}\n"));
                    values.push(if values[a] < values[b] {
                        values[a]
                    } else {
                        values[b]
                    });
                    continue;
                }
                _ => ("add_i", values[a] + values[b]),
            };
            src.push_str(&format!("%v{i} = {op} %v{a} %v{b}\n"));
            values.push(value);
        }
    }
    let mut expected = Vec::new();
    for (i, v) in values.iter().enumerate() {
        src.push_str(&format!("%p{i} = print_i %v{i}\n"));
        expected.push(v.to_string());
    }
    Generated {
        family: FAMILIES[0],
        source: src,
        expected_lines: expected,
        expected_error: None,
    }
}

/// Mixed f64 (exact binary fractions), strings, arrays, JSON.
fn gen_mixed(rng: &mut Rng) -> Generated {
    let a = rng.range(-16, 16) as f64 / 4.0;
    let b = rng.range(-16, 16) as f64 / 2.0;
    let word_len = 1 + rng.below(6) as usize;
    let word: String = (0..word_len)
        .map(|_| (b'a' + rng.below(26) as u8) as char)
        .collect();
    let arr_len = 1 + rng.below(8);
    let fill = rng.range(-9, 9);
    let idx = rng.below(arr_len);
    let set_value = rng.range(-99, 99);
    let json_value = rng.range(-1000, 1000);
    let json_text = format!("\"{{\\\"v\\\":{json_value}}}\"");
    let src = format!(
        "cap stdio\n\
         %a = const_f64 {a}\n\
         %b = const_f64 {b}\n\
         %sum = add_f %a %b\n\
         %pf = print_f %sum\n\
         %w = const_str \"{word}\"\n\
         %bang = const_str \"!\"\n\
         %cat = str_concat %w %bang\n\
         %ps = print_str %cat\n\
         %len = str_len %cat\n\
         %pl = print_i %len\n\
         %n = const_i64 {arr_len}\n\
         %fill = const_i64 {fill}\n\
         %arr = array_i64_new %n %fill\n\
         %idx = const_i64 {idx}\n\
         %setv = const_i64 {set_value}\n\
         %arr2 = array_i64_set %arr %idx %setv\n\
         %got = array_i64_get %arr2 %idx\n\
         %pa = print_i %got\n\
         %orig = array_i64_get %arr %idx\n\
         %po = print_i %orig\n\
         %json_text = const_str {json_text}\n\
         %doc = json_parse %json_text\n\
         %key = const_str \"v\"\n\
         %jv = json_get %doc %key\n\
         %iv = json_as_i64 %jv\n\
         %pj = print_i %iv\n"
    );
    let sum = a + b;
    Generated {
        family: FAMILIES[1],
        source: src,
        expected_lines: vec![
            format!("{sum}"),
            format!("{word}!"),
            (word_len + 1).to_string(),
            set_value.to_string(),
            fill.to_string(),
            json_value.to_string(),
        ],
        expected_error: None,
    }
}

/// Counted loop over an array with loop_index, a function call,
/// and a forward jump. Oracle computed in Rust.
fn gen_control(rng: &mut Rng) -> Generated {
    let len = 2 + rng.below(9) as i64; // 2..=10
    let fill = rng.range(-5, 9);
    let step = rng.range(1, 7);
    let threshold = rng.range(0, 40);
    // Array starts as fill; element i becomes fill + i*step via a
    // helper function, then a second loop sums elements above the
    // threshold. SSA arrays are copy-on-write, so thread %arr.
    let mut src = String::from(
        "cap stdio\n\
         global total i64 0\n\
         fn bump(i64, i64) -> i64 {\n  %x = param 0\n  %s = param 1\n  %r = add_i %x %s\n  %out = return %r\n}\n",
    );
    src.push_str(&format!(
        "%len = const_i64 {len}\n%fill = const_i64 {fill}\n%step = const_i64 {step}\n\
         %thr = const_i64 {threshold}\n%arr0 = array_i64_new %len %fill\n"
    ));
    let mut elements: Vec<i64> = vec![fill; len as usize];
    for i in 0..len {
        let delta = i * step;
        elements[i as usize] = fill + delta;
        src.push_str(&format!(
            "%idx{i} = const_i64 {i}\n%delta{i} = const_i64 {delta}\n\
             %base{i} = array_i64_get %arr{i} %idx{i}\n\
             %val{i} = call bump %base{i} %delta{i}\n\
             %arr{} = array_i64_set %arr{i} %idx{i} %val{i}\n",
            i + 1
        ));
    }
    src.push_str(&format!(
        "loop %len {{\n  %i = loop_index\n  %v = array_i64_get %arr{len} %i\n  \
         %above = cmp_gt_i %v %thr\n  %zero = const_i64 0\n  \
         %add = select %above %v %zero\n  %cur = global_get total\n  \
         %next = add_i %cur %add\n  %set = global_set total %next\n}}\n\
         %total = global_get total\n%p = print_i %total\n\
         %last_idx = const_i64 {}\n%last = array_i64_get %arr{len} %last_idx\n\
         %p2 = print_i %last\n",
        len - 1
    ));
    let total: i64 = elements.iter().filter(|v| **v > threshold).sum();
    Generated {
        family: FAMILIES[2],
        source: src,
        expected_lines: vec![total.to_string(), elements[(len - 1) as usize].to_string()],
        expected_error: None,
    }
}

/// Programs that must fail at run time with a classified error:
/// dynamic out-of-bounds index, division by a computed zero, or
/// integer overflow. The verifier must accept them (the failure
/// is dynamic, not statically proven), the interpreter must
/// error with the named class, and native must exit non-zero.
fn gen_expected_error(rng: &mut Rng) -> Generated {
    let (src, class) = match rng.below(3) {
        0 => {
            let len = 1 + rng.below(8) as i64;
            // Index and array reach the access through function
            // parameters, so neither length nor index is provable
            // statically: the runtime check must fire. (A constant
            // index would now be rejected by the verifier's
            // interval analysis instead.)
            (
                format!(
                    "cap stdio\nfn get(arr_i64, i64) -> i64 {{\n  %a = param 0\n  \
                     %i = param 1\n  %v = array_i64_get %a %i\n  %out = return %v\n}}\n\
                     %len = const_i64 {len}\n%fill = const_i64 7\n\
                     %arr = array_i64_new %len %fill\n%v = call get %arr %len\n\
                     %p = print_i %v\n"
                ),
                "out of bounds",
            )
        }
        1 => {
            let x = rng.range(-100, 100);
            (
                format!(
                    "cap stdio\n%x = const_i64 {x}\n%zero = const_i64 0\n\
                     %one = const_i64 1\n%den = sub_i %one %one\n\
                     %q = div_i %x %den\n%p = print_i %q\n"
                ),
                "integer division by zero",
            )
        }
        _ => {
            // Overflow through repeated multiplication by a
            // computed factor (not constant-foldable as a whole).
            (
                "cap stdio\n%seed = const_i64 3037000500\n%one = const_i64 1\n\
                 %factor = add_i %seed %one\n%big = mul_i %factor %factor\n\
                 %p = print_i %big\n"
                    .to_string(),
                "integer overflow",
            )
        }
    };
    Generated {
        family: FAMILIES[3],
        source: src,
        expected_lines: Vec::new(),
        expected_error: Some(class),
    }
}

fn generate(index: usize, program_seed: u64) -> Generated {
    let mut rng = Rng(program_seed | 1);
    match index % FAMILIES.len() {
        0 => gen_i64(&mut rng),
        1 => gen_mixed(&mut rng),
        2 => gen_control(&mut rng),
        _ => gen_expected_error(&mut rng),
    }
}

/// Host native target, when this platform has one.
fn host_target() -> Option<AotTarget> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Some(AotTarget::X86_64)
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        Some(AotTarget::AArch64)
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        Some(AotTarget::WindowsX86_64)
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        Some(AotTarget::MacosArm64)
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64"),
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64")
    )))]
    {
        None
    }
}

/// Whether the native tier can execute this program on the host
/// target: Linux targets cover all 116 opcodes; Windows/macOS
/// cover only the inline core subset, checked per opcode.
fn native_covers(target: AotTarget, prog: &Program) -> bool {
    match target {
        AotTarget::X86_64 | AotTarget::AArch64 => true,
        // Windows/macOS core subset: only programs whose every
        // opcode is inline-codegen (no host-operation runtime).
        AotTarget::WindowsX86_64 | AotTarget::MacosArm64 => {
            prog.frames.iter().all(|f| aot_core_op(f.op))
        }
    }
}

fn run_native(
    prog: &Program,
    target: AotTarget,
    dir: &std::path::Path,
    index: usize,
) -> Result<(Vec<String>, Option<String>), String> {
    let bytes = compile_aot(prog, target)?;
    let mut path: PathBuf = dir.join(format!("difftest_{index}"));
    if target == AotTarget::WindowsX86_64 {
        path.set_extension("exe");
    }
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    // Retry on ETXTBSY: executing a just-written file can race
    // with the write still being visible to the kernel on some
    // hosts (observed as a flaky native-tier failure on ARM CI).
    let out = {
        let mut attempt = 0;
        loop {
            match Command::new(&path).current_dir(dir).output() {
                Ok(out) => break out,
                Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 49 => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    };
    let lines: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.to_string())
        .collect();
    let error = if out.status.success() {
        None
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Some(if stderr.is_empty() {
            format!("native exit {:?}", out.status.code())
        } else {
            stderr
        })
    };
    Ok((lines, error))
}

/// Run the differential test engine. Mismatches are collected
/// (capped at 20 recorded failures; the run continues so the
/// pass/fail counts cover the full count).
pub fn run_difftest(config: &DifftestConfig) -> DifftestReport {
    let started = Instant::now();
    let target = host_target();
    let native_wanted = config.native.min(config.count);
    let mut native_run = 0usize;
    let mut passed = 0usize;
    let mut failures: Vec<DifftestFailure> = Vec::new();

    let temp_dir = std::env::temp_dir().join(format!(
        "pmd-difftest-{}-{}",
        std::process::id(),
        config.seed
    ));
    let temp_ready = native_wanted == 0 || std::fs::create_dir_all(&temp_dir).is_ok();

    for index in 0..config.count {
        let program_seed = config
            .seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add((index as u64).wrapping_mul(0xD1B5_4A32_D192_ED03))
            | 1;
        let generated = generate(index, program_seed);
        let record = |tier: &'static str,
                      actual_lines: Vec<String>,
                      actual_error: Option<String>,
                      failures: &mut Vec<DifftestFailure>| {
            if failures.len() < 20 {
                failures.push(DifftestFailure {
                    index,
                    program_seed,
                    family: generated.family,
                    tier,
                    source: generated.source.clone(),
                    expected_lines: generated.expected_lines.clone(),
                    expected_error: generated.expected_error.map(|s| s.to_string()),
                    actual_lines,
                    actual_error,
                });
            }
        };

        let prog = match assemble(&generated.source) {
            Ok(prog) => prog,
            Err(e) => {
                record("assemble", Vec::new(), Some(e), &mut failures);
                continue;
            }
        };
        if let Err(e) = verify(&prog) {
            record("verify", Vec::new(), Some(e), &mut failures);
            continue;
        }

        let mut ok = true;
        match run_verified_direct(&prog) {
            Ok(out) => {
                if generated.expected_error.is_some() || out.lines != generated.expected_lines {
                    ok = false;
                    record("interpreter", out.lines, None, &mut failures);
                }
            }
            Err(e) => {
                let class_ok = generated
                    .expected_error
                    .is_some_and(|class| e.contains(class));
                if !class_ok {
                    ok = false;
                    record("interpreter", Vec::new(), Some(e), &mut failures);
                }
            }
        }

        if index < native_wanted {
            if let (Some(target), true) = (target, temp_ready) {
                if native_covers(target, &prog) {
                    native_run += 1;
                    match run_native(&prog, target, &temp_dir, index) {
                        Ok((lines, error)) => {
                            let native_ok = match generated.expected_error {
                                Some(_) => error.is_some(),
                                None => error.is_none() && lines == generated.expected_lines,
                            };
                            if !native_ok {
                                ok = false;
                                record("native", lines, error, &mut failures);
                            }
                        }
                        Err(e) => {
                            ok = false;
                            record("native", Vec::new(), Some(e), &mut failures);
                        }
                    }
                }
            }
        }

        if ok {
            passed += 1;
        }
    }

    if native_wanted > 0 {
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    DifftestReport {
        seed: config.seed,
        count: config.count,
        native_requested: config.native,
        native_run,
        native_target: target.map(|t| t.name()),
        passed,
        failures,
        elapsed_ms: started.elapsed().as_millis() as u64,
    }
}
