//! Hardware schedule hints + automatic hardware tuning (1.0.17).
//!
//! A schedule hint is *advice only*: it never changes program
//! semantics, never widens capabilities, and every execution path
//! falls back to a correct scalar/SSE2/NEON kernel when the CPU
//! does not support the requested width. Hints come from three
//! places, in increasing precedence: the `schedule` directive in
//! `.pds` source (packed into the four previously-reserved header
//! bytes 60..64 of the `.pd` format — the binary format stays 1.2
//! and older decoders simply ignore those bytes), a host-side
//! override (`pmd run --schedule ...`, `PMD_SCHEDULE`), and the
//! autotuner below, which measures candidate configurations on
//! this machine, verifies each candidate's result against a scalar
//! oracle before accepting it, and caches the winner per CPU +
//! compiler version + workload size class.
//!
//! What a hint controls today:
//! - `width`: f64 lanes per scheduling block in the interpreter's
//!   vector kernels, capped by detected CPU support (AVX-512 8,
//!   AVX2 4, SSE2/NEON 2, scalar 1). In native AOT, `width <= 2`
//!   disables the AVX2 dispatch path (SSE2 pair loop instead).
//! - `chunk`: elements per work chunk in interpreter vector
//!   kernels (cache locality); rounded to a multiple of the width
//!   and of `align / 8` elements.
//! - `workers`: interpreter vector kernels split large inputs
//!   across this many host threads (capped by available
//!   parallelism; small inputs stay single-threaded). Elementwise
//!   results are bit-identical for any worker count; `reduce_sum`
//!   deliberately stays sequential so floating-point summation
//!   order — and therefore the exact result — never changes.
//! - `align`: requested allocation alignment in bytes; used to
//!   round chunk boundaries. Result vectors are ordinary
//!   `Vec<f64>` allocations, so alignment above the element size
//!   is a scheduling hint, not a guaranteed allocation property.
//! - `locality`: `stream` (small chunks, data used once),
//!   `temporal` (large chunks, data reused), `auto` (default).
//!   Picks the default chunk when `chunk` is not given.
//! - `fusion`: `on`/`auto` keep the fused vector chain in native
//!   AOT and the fused strategy in the autotuner; `off` disables
//!   both (frames execute one by one, same results).

use std::time::{Duration, Instant};

use crate::{JsonValue, VERSION};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locality {
    #[default]
    Auto,
    Stream,
    Temporal,
}

impl Locality {
    pub fn name(self) -> &'static str {
        match self {
            Locality::Auto => "auto",
            Locality::Stream => "stream",
            Locality::Temporal => "temporal",
        }
    }
    fn parse(s: &str) -> Option<Locality> {
        match s {
            "auto" => Some(Locality::Auto),
            "stream" => Some(Locality::Stream),
            "temporal" => Some(Locality::Temporal),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fusion {
    #[default]
    Auto,
    On,
    Off,
}

impl Fusion {
    pub fn name(self) -> &'static str {
        match self {
            Fusion::Auto => "auto",
            Fusion::On => "on",
            Fusion::Off => "off",
        }
    }
    fn parse(s: &str) -> Option<Fusion> {
        match s {
            "auto" => Some(Fusion::Auto),
            "on" => Some(Fusion::On),
            "off" => Some(Fusion::Off),
            _ => None,
        }
    }
    pub fn enabled(self) -> bool {
        self != Fusion::Off
    }
}

/// One schedule hint set. `None` fields mean "no advice".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScheduleHint {
    /// f64 lanes per block: 1, 2, 4, or 8.
    pub width: Option<u8>,
    /// Elements per chunk: power of two, 64..=1_048_576.
    pub chunk: Option<usize>,
    /// Host worker threads for large vector kernels: 1..=32.
    pub workers: Option<usize>,
    /// Requested alignment in bytes: power of two, 8..=256.
    pub align: Option<usize>,
    pub locality: Locality,
    pub fusion: Fusion,
}

impl ScheduleHint {
    pub fn is_empty(&self) -> bool {
        *self == ScheduleHint::default()
    }

    /// Parse `width=4,chunk=8192,workers=2,align=32,locality=stream,fusion=on`
    /// (also space-separated `width 4 chunk 8192 ...` for the
    /// `.pds` directive form).
    pub fn parse(spec: &str) -> Result<ScheduleHint, String> {
        let mut hint = ScheduleHint::default();
        let toks: Vec<&str> = spec
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .collect();
        let mut i = 0;
        while i < toks.len() {
            let (key, value) = if let Some((k, v)) = toks[i].split_once('=') {
                i += 1;
                (k, v)
            } else {
                let k = toks[i];
                let v = toks
                    .get(i + 1)
                    .ok_or_else(|| format!("schedule: `{k}` needs a value"))?;
                i += 2;
                (k, *v)
            };
            hint.set(key, value)?;
        }
        Ok(hint)
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        let num = |what: &str| -> Result<usize, String> {
            value
                .parse::<usize>()
                .map_err(|_| format!("schedule: bad {what} value `{value}`"))
        };
        match key {
            "width" => {
                let w = num("width")?;
                if ![1, 2, 4, 8].contains(&w) {
                    return Err(format!("schedule: width must be 1, 2, 4, or 8, got {w}"));
                }
                self.width = Some(w as u8);
            }
            "chunk" => {
                let c = num("chunk")?;
                if !(64..=1_048_576).contains(&c) || !c.is_power_of_two() {
                    return Err(format!(
                        "schedule: chunk must be a power of two in 64..=1048576, got {c}"
                    ));
                }
                self.chunk = Some(c);
            }
            "workers" => {
                let w = num("workers")?;
                if !(1..=32).contains(&w) {
                    return Err(format!("schedule: workers must be in 1..=32, got {w}"));
                }
                self.workers = Some(w);
            }
            "align" => {
                let a = num("align")?;
                if !(8..=256).contains(&a) || !a.is_power_of_two() {
                    return Err(format!(
                        "schedule: align must be a power of two in 8..=256, got {a}"
                    ));
                }
                self.align = Some(a);
            }
            "locality" => {
                self.locality = Locality::parse(value).ok_or_else(|| {
                    format!("schedule: locality must be auto|stream|temporal, got `{value}`")
                })?;
            }
            "fusion" => {
                self.fusion = Fusion::parse(value).ok_or_else(|| {
                    format!("schedule: fusion must be auto|on|off, got `{value}`")
                })?;
            }
            other => return Err(format!("schedule: unknown key `{other}`")),
        }
        Ok(())
    }

    /// Overlay `other` on top of `self` (fields set in `other` win).
    pub fn overlay(&self, other: &ScheduleHint) -> ScheduleHint {
        ScheduleHint {
            width: other.width.or(self.width),
            chunk: other.chunk.or(self.chunk),
            workers: other.workers.or(self.workers),
            align: other.align.or(self.align),
            locality: if other.locality != Locality::Auto {
                other.locality
            } else {
                self.locality
            },
            fusion: if other.fusion != Fusion::Auto {
                other.fusion
            } else {
                self.fusion
            },
        }
    }

    /// Canonical one-line form, as written by the decompiler:
    /// `schedule width 4 chunk 8192 workers 2 align 32 locality stream fusion on`
    /// (only set fields; empty hint renders as an empty string).
    pub fn to_directive(&self) -> String {
        let mut parts = Vec::new();
        if let Some(w) = self.width {
            parts.push(format!("width {w}"));
        }
        if let Some(c) = self.chunk {
            parts.push(format!("chunk {c}"));
        }
        if let Some(w) = self.workers {
            parts.push(format!("workers {w}"));
        }
        if let Some(a) = self.align {
            parts.push(format!("align {a}"));
        }
        if self.locality != Locality::Auto {
            parts.push(format!("locality {}", self.locality.name()));
        }
        if self.fusion != Fusion::Auto {
            parts.push(format!("fusion {}", self.fusion.name()));
        }
        if parts.is_empty() {
            String::new()
        } else {
            format!("schedule {}", parts.join(" "))
        }
    }

    /// Compact `key=value` form for CLI/cache/JSON reporting.
    pub fn to_spec(&self) -> String {
        self.to_directive()
            .strip_prefix("schedule ")
            .unwrap_or("")
            .split_whitespace()
            .collect::<Vec<_>>()
            .chunks(2)
            .map(|p| p.join("="))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Pack into the reserved header word (bytes 60..64). Zero is
    /// the empty hint, which is what every pre-1.0.17 file carries.
    pub fn pack(&self) -> u32 {
        let width_code = match self.width {
            None => 0,
            Some(1) => 1,
            Some(2) => 2,
            Some(4) => 3,
            Some(_) => 4,
        };
        let chunk_code = self.chunk.map(|c| c.trailing_zeros() - 5).unwrap_or(0); // 64 -> 1
        let align_code = self.align.map(|a| a.trailing_zeros() - 2).unwrap_or(0); // 8 -> 1
        let locality_code = match self.locality {
            Locality::Auto => 0,
            Locality::Stream => 1,
            Locality::Temporal => 2,
        };
        let fusion_code = match self.fusion {
            Fusion::Auto => 0,
            Fusion::On => 1,
            Fusion::Off => 2,
        };
        width_code
            | (chunk_code << 3)
            | ((self.workers.unwrap_or(0) as u32) << 8)
            | (align_code << 14)
            | (locality_code << 18)
            | (fusion_code << 20)
    }

    /// Inverse of `pack`. Unknown/reserved bits are ignored so a
    /// future hint field degrades to "no advice", never an error.
    pub fn unpack(word: u32) -> ScheduleHint {
        let width = match word & 0b111 {
            1 => Some(1),
            2 => Some(2),
            3 => Some(4),
            4 => Some(8),
            _ => None,
        };
        let chunk_code = (word >> 3) & 0b1_1111;
        let chunk = if (1..=15).contains(&chunk_code) {
            Some(1usize << (chunk_code + 5))
        } else {
            None
        };
        let workers_raw = ((word >> 8) & 0b11_1111) as usize;
        let workers = if (1..=32).contains(&workers_raw) {
            Some(workers_raw)
        } else {
            None
        };
        let align_code = (word >> 14) & 0b1111;
        let align = if (1..=6).contains(&align_code) {
            Some(1usize << (align_code + 2))
        } else {
            None
        };
        let locality = match (word >> 18) & 0b11 {
            1 => Locality::Stream,
            2 => Locality::Temporal,
            _ => Locality::Auto,
        };
        let fusion = match (word >> 20) & 0b11 {
            1 => Fusion::On,
            2 => Fusion::Off,
            _ => Fusion::Auto,
        };
        ScheduleHint {
            width,
            chunk,
            workers,
            align,
            locality,
            fusion,
        }
    }

    pub fn to_json(&self) -> JsonValue {
        let num = |v: Option<usize>| {
            v.map(|n| JsonValue::Num(n as f64))
                .unwrap_or(JsonValue::Null)
        };
        JsonValue::Obj(vec![
            ("width".into(), num(self.width.map(|w| w as usize))),
            ("chunk".into(), num(self.chunk)),
            ("workers".into(), num(self.workers)),
            ("align".into(), num(self.align)),
            (
                "locality".into(),
                JsonValue::Str(self.locality.name().into()),
            ),
            ("fusion".into(), JsonValue::Str(self.fusion.name().into())),
        ])
    }
}

/// f64 lanes this CPU can process in one SIMD register, detected
/// at runtime. This is the cap a width hint is clamped to.
#[allow(clippy::needless_return)]
pub fn cpu_vector_width() -> u8 {
    #[cfg(target_arch = "x86_64")]
    {
        if std::is_x86_feature_detected!("avx512f") {
            return 8;
        }
        if std::is_x86_feature_detected!("avx2") {
            return 4;
        }
        return 2; // SSE2 is part of the x86_64 baseline
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("neon") {
            return 2;
        }
        return 1;
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    return 1;
}

/// Short CPU identity for autotune cache keys and reports.
#[allow(clippy::needless_return)]
pub fn cpu_id() -> String {
    #[cfg(target_arch = "x86_64")]
    {
        let feats = [
            ("avx512f", std::is_x86_feature_detected!("avx512f")),
            ("avx2", std::is_x86_feature_detected!("avx2")),
            ("avx", std::is_x86_feature_detected!("avx")),
            ("sse4.2", std::is_x86_feature_detected!("sse4.2")),
        ];
        let on: Vec<&str> = feats.iter().filter(|(_, v)| *v).map(|(n, _)| *n).collect();
        return format!(
            "x86_64:{}",
            if on.is_empty() {
                "sse2".into()
            } else {
                on.join("+")
            }
        );
    }
    #[cfg(target_arch = "aarch64")]
    {
        let neon = std::arch::is_aarch64_feature_detected!("neon");
        return format!("aarch64:{}", if neon { "neon" } else { "scalar" });
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    return format!("{}:scalar", std::env::consts::ARCH);
}

/// A hint resolved against this machine: every field concrete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectiveSchedule {
    pub width: u8,
    pub chunk: usize,
    pub workers: usize,
    pub align: usize,
    pub locality: Locality,
    pub fusion: Fusion,
}

impl ScheduleHint {
    pub fn effective(&self) -> EffectiveSchedule {
        let cpu_w = cpu_vector_width();
        let width = self.width.unwrap_or(cpu_w).min(cpu_w).max(1);
        let align = self.align.unwrap_or(32);
        let base_chunk = self.chunk.unwrap_or(match self.locality {
            Locality::Stream => 4_096,
            Locality::Temporal => 65_536,
            Locality::Auto => 16_384,
        });
        // Round the chunk up to a whole number of width blocks and
        // alignment units so chunk boundaries stay aligned.
        let unit = (width as usize).max(align / 8).max(1);
        let chunk = base_chunk.div_ceil(unit) * unit;
        let parallel = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let workers = self.workers.unwrap_or(1).min(parallel).max(1);
        EffectiveSchedule {
            width,
            chunk,
            workers,
            align,
            locality: self.locality,
            fusion: self.fusion,
        }
    }
}

impl EffectiveSchedule {
    /// The pre-1.0.17 behaviour: one worker, default chunking.
    pub fn baseline() -> EffectiveSchedule {
        ScheduleHint::default().effective()
    }

    fn parallel(&self, len: usize) -> bool {
        self.workers > 1 && len >= 65_536
    }

    /// Elementwise f64 map under this schedule. The result is
    /// bit-identical for every schedule: each output element is a
    /// pure function of the corresponding input element(s).
    pub fn map_f64(&self, xs: &[f64], f: impl Fn(f64) -> f64 + Sync) -> Vec<f64> {
        if !self.parallel(xs.len()) {
            // Iterator collect: one allocation, one write pass,
            // auto-vectorized — the pre-1.0.17 kernel shape.
            return xs.iter().map(|&x| f(x)).collect();
        }
        let mut out = vec![0.0; xs.len()];
        self.fill(
            &mut out,
            |dst, src| {
                for (d, &x) in dst.iter_mut().zip(src) {
                    *d = f(x);
                }
            },
            xs,
        );
        out
    }

    pub fn map2_f64(&self, xs: &[f64], ys: &[f64], f: impl Fn(f64, f64) -> f64 + Sync) -> Vec<f64> {
        debug_assert_eq!(xs.len(), ys.len());
        if !self.parallel(xs.len()) {
            return xs.iter().zip(ys).map(|(&x, &y)| f(x, y)).collect();
        }
        let mut out = vec![0.0; xs.len()];
        let chunk = self.chunk.max(xs.len().div_ceil(self.workers));
        std::thread::scope(|scope| {
            for ((dst, a), b) in out
                .chunks_mut(chunk)
                .zip(xs.chunks(chunk))
                .zip(ys.chunks(chunk))
            {
                let f = &f;
                scope.spawn(move || {
                    for ((d, &x), &y) in dst.iter_mut().zip(a).zip(b) {
                        *d = f(x, y);
                    }
                });
            }
        });
        out
    }

    pub fn map_bool(&self, xs: &[f64], f: impl Fn(f64) -> bool + Sync) -> Vec<bool> {
        if !self.parallel(xs.len()) {
            return xs.iter().map(|&x| f(x)).collect();
        }
        let mut out = vec![false; xs.len()];
        if self.parallel(xs.len()) {
            let chunk = self.chunk.max(xs.len().div_ceil(self.workers));
            std::thread::scope(|scope| {
                for (dst, src) in out.chunks_mut(chunk).zip(xs.chunks(chunk)) {
                    let f = &f;
                    scope.spawn(move || {
                        for (d, &x) in dst.iter_mut().zip(src) {
                            *d = f(x);
                        }
                    });
                }
            });
        } else {
            for (d, &x) in out.iter_mut().zip(xs) {
                *d = f(x);
            }
        }
        out
    }

    pub fn map2_bool(
        &self,
        xs: &[f64],
        ys: &[f64],
        f: impl Fn(f64, f64) -> bool + Sync,
    ) -> Vec<bool> {
        debug_assert_eq!(xs.len(), ys.len());
        if !self.parallel(xs.len()) {
            return xs.iter().zip(ys).map(|(&x, &y)| f(x, y)).collect();
        }
        let mut out = vec![false; xs.len()];
        if self.parallel(xs.len()) {
            let chunk = self.chunk.max(xs.len().div_ceil(self.workers));
            std::thread::scope(|scope| {
                for ((dst, a), b) in out
                    .chunks_mut(chunk)
                    .zip(xs.chunks(chunk))
                    .zip(ys.chunks(chunk))
                {
                    let f = &f;
                    scope.spawn(move || {
                        for ((d, &x), &y) in dst.iter_mut().zip(a).zip(b) {
                            *d = f(x, y);
                        }
                    });
                }
            });
        } else {
            for ((d, &x), &y) in out.iter_mut().zip(xs).zip(ys) {
                *d = f(x, y);
            }
        }
        out
    }

    pub fn select_f64(&self, ms: &[bool], xs: &[f64], ys: &[f64]) -> Vec<f64> {
        debug_assert_eq!(ms.len(), xs.len());
        debug_assert_eq!(xs.len(), ys.len());
        let mut out = vec![0.0; xs.len()];
        if self.parallel(xs.len()) {
            let chunk = self.chunk.max(xs.len().div_ceil(self.workers));
            std::thread::scope(|scope| {
                for (((dst, m), x), y) in out
                    .chunks_mut(chunk)
                    .zip(ms.chunks(chunk))
                    .zip(xs.chunks(chunk))
                    .zip(ys.chunks(chunk))
                {
                    scope.spawn(move || {
                        for (((d, &mm), &xx), &yy) in dst.iter_mut().zip(m).zip(x).zip(y) {
                            *d = if mm { xx } else { yy };
                        }
                    });
                }
            });
        } else {
            for (((d, &m), &x), &y) in out.iter_mut().zip(ms).zip(xs).zip(ys) {
                *d = if m { x } else { y };
            }
        }
        out
    }

    pub fn select_zero_f64(&self, ms: &[bool], xs: &[f64]) -> Vec<f64> {
        debug_assert_eq!(ms.len(), xs.len());
        let mut out = vec![0.0; xs.len()];
        if self.parallel(xs.len()) {
            let chunk = self.chunk.max(xs.len().div_ceil(self.workers));
            std::thread::scope(|scope| {
                for ((dst, m), x) in out
                    .chunks_mut(chunk)
                    .zip(ms.chunks(chunk))
                    .zip(xs.chunks(chunk))
                {
                    scope.spawn(move || {
                        for ((d, &mm), &xx) in dst.iter_mut().zip(m).zip(x) {
                            *d = if mm { xx } else { 0.0 };
                        }
                    });
                }
            });
        } else {
            for ((d, &m), &x) in out.iter_mut().zip(ms).zip(xs) {
                *d = if m { x } else { 0.0 };
            }
        }
        out
    }

    fn fill<T: Send>(&self, out: &mut [T], kernel: impl Fn(&mut [T], &[f64]) + Sync, xs: &[f64]) {
        if self.parallel(xs.len()) {
            let chunk = self.chunk.max(xs.len().div_ceil(self.workers));
            std::thread::scope(|scope| {
                for (dst, src) in out.chunks_mut(chunk).zip(xs.chunks(chunk)) {
                    let kernel = &kernel;
                    scope.spawn(move || kernel(dst, src));
                }
            });
        } else {
            // Single worker: one whole-slice pass so the host
            // compiler auto-vectorizes the kernel; chunking a
            // single-threaded pass measurably slowed the vector
            // workload (~5% at 1M elements). Chunk size governs
            // parallel granularity and the autotune kernel.
            kernel(out, xs);
        }
    }

    pub fn to_json(&self) -> JsonValue {
        JsonValue::Obj(vec![
            ("width".into(), JsonValue::Num(self.width as f64)),
            ("chunk".into(), JsonValue::Num(self.chunk as f64)),
            ("workers".into(), JsonValue::Num(self.workers as f64)),
            ("align".into(), JsonValue::Num(self.align as f64)),
            (
                "locality".into(),
                JsonValue::Str(self.locality.name().into()),
            ),
            ("fusion".into(), JsonValue::Str(self.fusion.name().into())),
        ])
    }
}

// ---------------------------------------------------------------------
// Autotuner
// ---------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct AutotuneConfig {
    /// Hard wall-clock budget for the whole tuning run.
    pub budget: Duration,
    /// Workload sizes (elements) to tune for.
    pub sizes: Vec<usize>,
    /// Deterministic mode: fixed candidate order, fixed repetition
    /// count, no cache reads/writes. (Timings still vary; the
    /// *procedure* is reproducible and the winner is verified.)
    pub deterministic: bool,
    /// Tuning disabled: report the baseline schedule only.
    pub off: bool,
    /// Cache directory; `None` disables the on-disk cache.
    pub cache_dir: Option<std::path::PathBuf>,
}

impl Default for AutotuneConfig {
    fn default() -> Self {
        AutotuneConfig {
            budget: Duration::from_millis(2_000),
            sizes: vec![4_096, 65_536, 1_000_000],
            deterministic: false,
            off: false,
            cache_dir: default_cache_dir(),
        }
    }
}

pub fn default_cache_dir() -> Option<std::path::PathBuf> {
    if let Ok(d) = std::env::var("PMD_AUTOTUNE_CACHE") {
        if d.is_empty() || d == "off" {
            return None;
        }
        return Some(std::path::PathBuf::from(d));
    }
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".cache")))?;
    Some(base.join("pmd").join("autotune"))
}

#[derive(Clone, Debug)]
pub struct AutotuneCandidate {
    pub hint: ScheduleHint,
    pub median_ms: f64,
    pub min_ms: f64,
    pub spread_ms: f64,
    pub verified: bool,
}

#[derive(Clone, Debug)]
pub struct AutotuneSizeReport {
    pub size: usize,
    pub baseline_median_ms: f64,
    pub best: Option<AutotuneCandidate>,
    pub candidates: Vec<AutotuneCandidate>,
    pub from_cache: bool,
}

#[derive(Clone, Debug)]
pub struct AutotuneReport {
    pub cpu: String,
    pub cpu_width: u8,
    pub version: &'static str,
    pub budget_ms: u64,
    pub tuning_ms: f64,
    pub deterministic: bool,
    pub off: bool,
    pub sizes: Vec<AutotuneSizeReport>,
}

impl AutotuneReport {
    pub fn to_json(&self) -> JsonValue {
        let cand = |c: &AutotuneCandidate| {
            JsonValue::Obj(vec![
                ("schedule".into(), JsonValue::Str(c.hint.to_spec())),
                ("hint".into(), c.hint.to_json()),
                ("medianMs".into(), JsonValue::Num(c.median_ms)),
                ("minMs".into(), JsonValue::Num(c.min_ms)),
                ("spreadMs".into(), JsonValue::Num(c.spread_ms)),
                ("verified".into(), JsonValue::Bool(c.verified)),
            ])
        };
        JsonValue::Obj(vec![
            ("cpu".into(), JsonValue::Str(self.cpu.clone())),
            ("cpuWidth".into(), JsonValue::Num(self.cpu_width as f64)),
            ("version".into(), JsonValue::Str(self.version.into())),
            ("budgetMs".into(), JsonValue::Num(self.budget_ms as f64)),
            ("tuningMs".into(), JsonValue::Num(self.tuning_ms)),
            ("deterministic".into(), JsonValue::Bool(self.deterministic)),
            ("off".into(), JsonValue::Bool(self.off)),
            (
                "sizes".into(),
                JsonValue::Arr(
                    self.sizes
                        .iter()
                        .map(|s| {
                            let speedup = s
                                .best
                                .as_ref()
                                .map(|b| s.baseline_median_ms / b.median_ms)
                                .unwrap_or(1.0);
                            // Runs of the tuned kernel needed for the
                            // tuning cost to pay for itself at this
                            // size (None when tuned is not faster).
                            let break_even = s.best.as_ref().and_then(|b| {
                                let saved = s.baseline_median_ms - b.median_ms;
                                if saved > 0.0 {
                                    Some((self.tuning_ms / saved).ceil())
                                } else {
                                    None
                                }
                            });
                            JsonValue::Obj(vec![
                                ("size".into(), JsonValue::Num(s.size as f64)),
                                (
                                    "baselineMedianMs".into(),
                                    JsonValue::Num(s.baseline_median_ms),
                                ),
                                (
                                    "best".into(),
                                    s.best.as_ref().map(cand).unwrap_or(JsonValue::Null),
                                ),
                                ("speedupVsBaseline".into(), JsonValue::Num(speedup)),
                                (
                                    "breakEvenRuns".into(),
                                    break_even.map(JsonValue::Num).unwrap_or(JsonValue::Null),
                                ),
                                ("fromCache".into(), JsonValue::Bool(s.from_cache)),
                                (
                                    "candidates".into(),
                                    JsonValue::Arr(s.candidates.iter().map(cand).collect()),
                                ),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }
}

/// The tuning workload: the fused vector chain shape Pmd programs
/// actually run (`t = a*x + y; mask = t > c; sum(select_zero)`),
/// over exact binary fractions so the oracle comparison is exact.
/// Returns the reduce_sum result.
fn kernel_fused(xs: &[f64], ys: &[f64], sched: &EffectiveSchedule) -> f64 {
    // One pass, no intermediate vectors (fusion strategy).
    let mut partials: Vec<f64> = Vec::new();
    let chunk = sched.chunk.max(1);
    let run_chunk = |a: &[f64], b: &[f64]| -> f64 {
        let mut acc = 0.0f64;
        for (&x, &y) in a.iter().zip(b) {
            let t = x * 1.5 + y;
            if t > 0.25 {
                acc += t;
            }
        }
        acc
    };
    if sched.workers > 1 && xs.len() >= 65_536 {
        let wchunk = chunk.max(xs.len().div_ceil(sched.workers));
        let parts: Vec<f64> = std::thread::scope(|scope| {
            let handles: Vec<_> = xs
                .chunks(wchunk)
                .zip(ys.chunks(wchunk))
                .map(|(a, b)| scope.spawn(move || run_chunk(a, b)))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        partials = parts;
    } else {
        for (a, b) in xs.chunks(chunk).zip(ys.chunks(chunk)) {
            partials.push(run_chunk(a, b));
        }
    }
    // Chunk partials combined in order. With exact binary
    // fractions at these magnitudes every partial sum is exact,
    // so the total equals the scalar oracle bit for bit.
    partials.iter().sum()
}

fn kernel_unfused(xs: &[f64], ys: &[f64], sched: &EffectiveSchedule) -> f64 {
    // Frame-by-frame strategy: materialize each intermediate.
    let t = sched.map2_f64(xs, ys, |x, y| x * 1.5 + y);
    let mask = sched.map_bool(&t, |v| v > 0.25);
    let kept: Vec<f64> = mask
        .iter()
        .zip(&t)
        .map(|(&m, &v)| if m { v } else { 0.0 })
        .collect();
    kept.iter().sum()
}

fn oracle(xs: &[f64], ys: &[f64]) -> f64 {
    let mut acc = 0.0f64;
    for (&x, &y) in xs.iter().zip(ys) {
        let t = x * 1.5 + y;
        if t > 0.25 {
            acc += t;
        }
    }
    acc
}

fn workload(size: usize) -> (Vec<f64>, Vec<f64>) {
    // Exact binary fractions in [-1, 1): sums stay exact.
    let xs: Vec<f64> = (0..size)
        .map(|i| ((i * 37 % 256) as f64 - 128.0) / 128.0)
        .collect();
    let ys: Vec<f64> = (0..size)
        .map(|i| ((i * 91 % 256) as f64 - 128.0) / 256.0)
        .collect();
    (xs, ys)
}

fn candidate_hints() -> Vec<ScheduleHint> {
    let mut out = vec![ScheduleHint::default()];
    let cpu_w = cpu_vector_width();
    for width in [1u8, 2, 4, 8] {
        if width <= cpu_w {
            out.push(ScheduleHint {
                width: Some(width),
                ..Default::default()
            });
        }
    }
    for chunk in [1_024usize, 4_096, 16_384, 65_536, 262_144] {
        out.push(ScheduleHint {
            chunk: Some(chunk),
            ..Default::default()
        });
    }
    let parallel = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    for workers in [2usize, 4] {
        if workers <= parallel {
            out.push(ScheduleHint {
                workers: Some(workers),
                ..Default::default()
            });
            out.push(ScheduleHint {
                workers: Some(workers),
                chunk: Some(16_384),
                ..Default::default()
            });
        }
    }
    out.push(ScheduleHint {
        locality: Locality::Stream,
        ..Default::default()
    });
    out.push(ScheduleHint {
        locality: Locality::Temporal,
        ..Default::default()
    });
    out.push(ScheduleHint {
        fusion: Fusion::Off,
        ..Default::default()
    });
    out.dedup();
    out
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

fn cache_key(size: usize) -> String {
    format!("{}-{}-{}", cpu_id().replace([':', '+'], "_"), VERSION, size)
}

fn cache_read(dir: &std::path::Path, size: usize) -> Option<ScheduleHint> {
    let text = std::fs::read_to_string(dir.join(format!("{}.txt", cache_key(size)))).ok()?;
    ScheduleHint::parse(text.trim()).ok()
}

fn cache_write(dir: &std::path::Path, size: usize, hint: &ScheduleHint) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(
        dir.join(format!("{}.txt", cache_key(size))),
        format!("{}\n", hint.to_spec()),
    );
}

/// Run the autotuner. Every candidate is verified against the
/// scalar oracle before its timing is even recorded; a candidate
/// with a wrong result is reported `verified: false` and can
/// never win, however fast it is.
pub fn run_autotune(config: &AutotuneConfig) -> AutotuneReport {
    let started = Instant::now();
    let deadline = started + config.budget;
    let mut size_reports = Vec::new();
    for &size in &config.sizes {
        let (xs, ys) = workload(size);
        let expected = oracle(&xs, &ys);
        // Baseline first (also the `off` answer).
        let baseline = EffectiveSchedule::baseline();
        let reps = if size >= 1_000_000 { 5 } else { 9 };
        let mut base_times = Vec::new();
        for _ in 0..reps {
            let t = Instant::now();
            let got = kernel_fused(&xs, &ys, &baseline);
            base_times.push(t.elapsed().as_secs_f64() * 1000.0);
            debug_assert_eq!(got, expected);
        }
        let baseline_median = median(base_times);
        if config.off {
            size_reports.push(AutotuneSizeReport {
                size,
                baseline_median_ms: baseline_median,
                best: None,
                candidates: Vec::new(),
                from_cache: false,
            });
            continue;
        }
        if !config.deterministic {
            if let Some(dir) = &config.cache_dir {
                if let Some(hint) = cache_read(dir, size) {
                    let sched = hint.effective();
                    let got = if sched.fusion.enabled() {
                        kernel_fused(&xs, &ys, &sched)
                    } else {
                        kernel_unfused(&xs, &ys, &sched)
                    };
                    if got == expected {
                        let mut times = Vec::new();
                        for _ in 0..reps {
                            let t = Instant::now();
                            let _ = if sched.fusion.enabled() {
                                kernel_fused(&xs, &ys, &sched)
                            } else {
                                kernel_unfused(&xs, &ys, &sched)
                            };
                            times.push(t.elapsed().as_secs_f64() * 1000.0);
                        }
                        let cand = AutotuneCandidate {
                            hint,
                            median_ms: median(times.clone()),
                            min_ms: times.iter().cloned().fold(f64::INFINITY, f64::min),
                            spread_ms: times.iter().cloned().fold(0.0, f64::max)
                                - times.iter().cloned().fold(f64::INFINITY, f64::min),
                            verified: true,
                        };
                        size_reports.push(AutotuneSizeReport {
                            size,
                            baseline_median_ms: baseline_median,
                            best: Some(cand.clone()),
                            candidates: vec![cand],
                            from_cache: true,
                        });
                        continue;
                    }
                }
            }
        }
        let mut candidates = Vec::new();
        for hint in candidate_hints() {
            if Instant::now() >= deadline && !candidates.is_empty() {
                break;
            }
            let sched = hint.effective();
            let run_once = |sched: &EffectiveSchedule| {
                if sched.fusion.enabled() {
                    kernel_fused(&xs, &ys, sched)
                } else {
                    kernel_unfused(&xs, &ys, sched)
                }
            };
            let got = run_once(&sched);
            let verified = got == expected;
            let mut times = Vec::new();
            if verified {
                for _ in 0..reps {
                    let t = Instant::now();
                    let _ = run_once(&sched);
                    times.push(t.elapsed().as_secs_f64() * 1000.0);
                }
            }
            candidates.push(AutotuneCandidate {
                hint,
                median_ms: if times.is_empty() {
                    f64::INFINITY
                } else {
                    median(times.clone())
                },
                min_ms: times.iter().cloned().fold(f64::INFINITY, f64::min),
                spread_ms: if times.is_empty() {
                    0.0
                } else {
                    times.iter().cloned().fold(0.0, f64::max)
                        - times.iter().cloned().fold(f64::INFINITY, f64::min)
                },
                verified,
            });
        }
        let best = candidates
            .iter()
            .filter(|c| c.verified)
            .min_by(|a, b| a.median_ms.partial_cmp(&b.median_ms).unwrap())
            .cloned();
        if !config.deterministic {
            if let (Some(dir), Some(best)) = (&config.cache_dir, &best) {
                cache_write(dir, size, &best.hint);
            }
        }
        size_reports.push(AutotuneSizeReport {
            size,
            baseline_median_ms: baseline_median,
            best,
            candidates,
            from_cache: false,
        });
    }
    AutotuneReport {
        cpu: cpu_id(),
        cpu_width: cpu_vector_width(),
        version: VERSION,
        budget_ms: config.budget.as_millis() as u64,
        tuning_ms: started.elapsed().as_secs_f64() * 1000.0,
        deterministic: config.deterministic,
        off: config.off,
        sizes: size_reports,
    }
}
