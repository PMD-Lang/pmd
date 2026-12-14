[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — A 128-Bit Binary Programming Language for AI Agents

**Pmd** is a general-purpose systems programming language designed for AI
agents to write software in. Instead of emitting thousands of lines of text that a
compiler then has to parse, infer, and optimize, an AI agent emits compact
**128-bit (16-byte) binary instructions** that already carry the operation,
its operands, its result type, and the evidence a verifier needs to prove the
program safe. Pmd verifies a program in a single linear pass and compiles it
to a small standalone native binary — without LLVM and without an external
linker.

- Website: <https://pmdlang.com>
- Source repository: <https://github.com/PMD-Lang/pmd>
- Contact: <thuong@pmdlang.com>
- Current release: **Pmd 1.0.28**
- License: **MIT OR Apache-2.0**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)

## Pmd at a Glance

| Item | Value |
| :--- | :--- |
| Language | Pmd |
| Binary format | `.pd`, binary format version 1.2 — fixed 16-byte (128-bit) instruction frames, magic `PMDC` |
| Text format | `.pds` — human-readable symbolic listing, losslessly convertible to/from `.pd` |
| Instruction set | 116 opcodes |
| Verifier | Single-pass static verification (SSA order, bounds, type lanes, signatures, call limits, capabilities) |
| Native backends | Zero-LLVM AOT: Linux `x86_64`/`AArch64` covering all 116 opcodes; Windows PE and macOS Mach-O core subset (59 opcodes) |
| Standard library | Built-in strings, bytes, arrays, JSON, file I/O, time, randomness, and TCP networking |
| AI tooling | `pmd mcp` — Model Context Protocol server (tools, resources, prompts); `pmd lsp` for editors |
| Binaries | `pmd` (single binary: compiler, web server, Lambda runtime, package manager, MCP/LSP, debugger) |
| License | MIT OR Apache-2.0 |

## Why Pmd?

Languages such as C, Go, and Rust were designed for humans typing text. When
an AI agent writes in those languages today, it produces long text files, and
the compiler spends seconds parsing syntax, solving ownership constraints, and
searching for optimizations the author never stated explicitly.

Pmd removes that text layer from the machine-facing side of programming:

1. **No text parsing on the hot path.** An agent emits 16-byte binary
   instructions directly, or assembles a flat `.pds` listing. There is one
   canonical encoding for every program, so agents and tools always agree on
   what a program says — there is no macro expansion, no AST, and no
   syntax-error class of failure.
2. **Safety is proven before execution.** The verifier checks SSA ordering,
   operand bounds, type-lane consistency, function signatures, call depth and
   budget limits, loop structure, and capability grants in one forward pass.
   A program that passes verification cannot read out of bounds, call beyond
   its budget, or touch a resource it was not granted.
3. **Capabilities are declared up front.** The 64-byte file header carries a
   capability mask (`stdio`, `fs_read`, `fs_write`, `net`, `clock`,
   `random`, `ffi`, `db`). A program with no network capability cannot open a
   socket; a program with no filesystem capability cannot touch files. The
   verifier rejects violations before the program ever runs, so an
   agent-written program carries its own permission manifest.
4. **Recursion is bounded by construction.** The header declares a maximum
   call depth and a total call budget. Exceeding either at run time is a
   deterministic error, never a crash or a hang.
5. **Small, fast native output.** Verified programs compile directly to
   standalone static Linux executables for `x86_64` and `AArch64` — no LLVM,
   no external linker, no libc, no runtime dependency — with SIMD vector
   code generation (SSE2 on x86_64, NEON on AArch64) where the program is
   vector-shaped.
6. **Humans can still inspect everything.** `pmd decompile` shows the
   readable `.pds` listing, `pmd inspect` summarizes a module, `pmd trace`
   prints every frame as it executes, and `pmd debug` steps through a program
   frame by frame. Humans define the boundaries — schemas, capabilities,
   assertions — and agents regenerate and re-verify the binary inside those
   boundaries.

## Features

- **128-bit binary IR** — 116 opcodes covering scalar and vector dataflow,
  structured control flow, functions and bounded recursion, closures with
  captures, module globals and constants, result types with error
  propagation, strings and bytes, copy-on-write arrays, JSON, and
  capability-gated I/O (console, files, clock, randomness, TCP networking,
  C-ABI FFI).
- **Single-pass verifier** — SSA order, bounds, type lanes, function
  signatures, call depth/budget, loop structure, and capability grants are
  all proven statically before anything executes.
- **Full native AOT compiler** — every one of the 116 opcodes compiles on
  both Linux `x86_64` and `AArch64`, including strings, JSON, file and
  network access, closures, and web handlers. Output is a static ELF64
  executable with direct syscalls; FFI programs link dynamically through
  `dlopen`/`dlsym` instead.
- **SIMD vector code** — vector arithmetic and reductions compile to AVX2
  (x86_64, runtime CPU dispatch with SSE2 fallback) or NEON (AArch64)
  instructions with scalar tails; the common
  binop/binop/cmp/select_zero/reduce_sum chain fuses into one loop with
  no intermediate vectors.
- **Measured performance** — the same workloads across
  11 languages (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig,
  Node, Deno, Bun, Python; best of five runs, process startup
  included; full tables, method, and caveats in
  [`benchmarks/RESULTS.md`](./benchmarks/RESULTS.md), summarized in
  [Benchmarks](#benchmarks) below). This run was on a different,
  busier shared host (AMD EPYC 9D64) than the record, so
  absolute numbers are not comparable across releases; RESULTS.md
  also records same-session before/after measurements for the
  optimizations. Differences under ~20% are ties. Pmd native
  is fastest at vector (7.5 ms), startup (0.6 ms) and array scan
  (1.3 ms), and ties Zig on file write+read (93.6 vs 94.0 ms);
  fib (8.0 ms) loses to C/C++/Zig/Rust/Go and beats
  Bun/Java/Node/Deno/Python; strings (18.8 ms) lose to Go/C/Zig/Bun
  and beat Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) beats
  Go/Zig/Java/Node/Deno/Python and loses to Bun and the hand-rolled
  Rust/C/C++ parsers; arrays (7.1 ms) lose to Rust/Go/C/Zig.
  Native vs interpreter: vector **30.6x**, array scan **16.9x**,
  arrays **11.2x**, fib **68.7x**, strings **5.6x**, startup
  **5.0x**, JSON **1.5x**, file I/O **1.2x**. Pmd Web served
  `/api/hello` at **4964 req/s** against Go `net/http` at
  **4893 req/s** (single keep-alive connection; `/health` 5790 vs
  4996, `/` 3713 vs 4649), and the verifier checked a generated
  100k-frame program in **171.4 ms**.
  Reproduce with `python3 benchmarks/bench.py`.
- **Pmd Web** — `pmd new --web <dir>` scaffolds a complete website whose
  request handler is written in Pmd itself, and `pmd serve` / `pmd dev` runs
  it: HTTP/1.1 keep-alive, chunked bodies, custom handler headers, gzip,
  static files, JSON APIs, and built-in `/health` + Prometheus `/metrics`.
- **AWS Lambda runtime** — `pmd new --lambda <dir>` scaffolds a Lambda
  custom-runtime project (bootstrap + handler) speaking the Lambda Runtime
  API; the same native binaries run on Graviton (AArch64) and x86_64.
- **Package manager** — path, registry, and git dependencies declared in
  `pmd.toml`, immutable published versions, and a checksum lockfile
  (`pmd.lock`) verified with `pmd install --locked`.
- **Agent and editor tooling** — `pmd mcp` exposes the toolchain over the
  Model Context Protocol with **22 tools** (`check`, `run`, `inspect`,
  `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`,
  `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`,
  `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`),
  resources, and prompts; failed calls return
  structured diagnostics (stable error code, frame/line position, fix
  hint). `llms.txt`, `llms-full.txt`, `AGENTS.md`, and `examples/agent/`
  ground AI agents before they write code. `pmd lsp` serves editors with
  diagnostics, formatting, completion, hover, and go-to-definition,
  `pmd fmt` formats `.pds` source, and `pmd debug` is a frame-level
  debugger.
- **Agent analysis tools** — four machine-readable answers about
  a program, as CLI subcommands and MCP tools, none of which executes
  the program: `pmd repair` returns a structured diagnostic plus
  concrete patches for a broken program and applies the safe ones
  (unambiguous, verified opcode/value typo) in a loop until it
  verifies — repair never adds a capability by default:
  approve escalation with `--allow-capability-escalation` or
  `--allow a,b` (`--deny` always wins), every capability decision
  is in the audit trail, and patches are type-aware and verified
  by re-assembling before they are returned; `pmd audit` reports declared vs used capabilities
  and every effect site (file/clock/random/FFI) with an allow/deny
  policy verdict for CI; `pmd diff` compares two programs by canonical
  SHA-256 fingerprint — comments, source lines, and SSA renames are
  invisible, value/operand/effect changes are not — with
  opcode/capability/signature deltas and behavior-risk flags;
  `pmd budget` estimates executed frames (constant loops folded),
  call depth/calls, and arena memory against caller-supplied budgets.
  All four support `--json` and CI exit codes.
- **Proof certificates and deterministic replay** — two ways to
  hand someone evidence about a program instead of asking them to trust
  you. `pmd certify <file> [--out FILE] [--json]` issues a JSON proof
  certificate (`pmd-proof-certificate/1`, default `<file>.cert.json`) for
  a program that verifies: semantic SHA-256 fingerprint, `.pd` digest and
  size, frame counts, function signatures, globals/arenas, capabilities
  declared/used/unused, every effect site, FFI libraries, call-depth and
  call-budget limits, a budget summary, and a SHA-256 digest seal over
  the canonical JSON. `pmd verify-cert <file> <cert.json> [--json]`
  trusts nothing from the issuer: it re-verifies the program and
  recomputes every field, exiting 1 on any mismatch — an edited field, a
  forged capability, a different program, or raised limits cannot
  validate. Honest limit: a certificate is **not a cryptographic
  signature** (there is no key); anyone can certify a program that truly
  verifies with exactly those capabilities, but nobody can make one
  validate for a different program, wider capabilities, higher limits,
  or a program the verifier rejects, and `certify` refuses programs that
  do not verify. `pmd record <file> [--out FILE] [--json] [--call FN
  --arg S ...]` runs a program in the interpreter and records every
  capability effect in order — clock, random (seed/next/range/f64), file
  read/write/append/exists, FFI, and print — as a hash-chained JSON
  recording (`pmd-replay-recording/1`); `--call` records a web/Lambda
  handler invocation with its arguments. `pmd replay <file>
  <recording.json> [--json]` re-runs the program feeding back the
  recorded outputs: it never reads the clock or RNG, never touches the
  filesystem (writes are matched and counted, not performed), and never
  calls FFI, exiting 1 on any divergence — a different effect or input,
  extra/missing/reordered events, different output, result, or error,
  or an edited recording (digest and hash chain). A failing run records
  and replays its error faithfully. Replay is interpreter-only (native
  AOT binaries do not record or replay), and a recording contains the
  data effects returned (file contents, FFI results), so treat it as
  sensitively as the data the program touched. All four are also MCP
  tools (`certify`, `verify_cert`, `record`, `replay`).
- **Differential testing, bounds evidence, telemetry** —
  `pmd difftest [--seed N] [--count N] [--native N] [--json]` generates
  seeded programs (i64 arithmetic, mixed f64/string/array/JSON, control
  flow, expected-error) and compares interpreter and native AOT against
  an independent oracle, with reproducing source on any mismatch
  (10,000 programs + 200 native verified for this release); proof
  certificates carry `boundsEvidence` from constant + interval analysis
  (proven-safe vs runtime-checked access sites, recomputed by
  `verify-cert`); `pmd telemetry <file>` runs with opt-in exact
  per-opcode/per-frame execution counts. All three are also MCP tools
  (`difftest`, `telemetry`).
- **Hardware schedule hints + automatic tuning** — an
  optional top-level `schedule width 4 chunk 8192 workers 2 align 32
  locality stream fusion on` directive (also `pmd run/build
  --schedule SPEC`, `PMD_SCHEDULE` host override) advises vector
  width, chunk size, worker count, alignment, locality, and fusion
  for the vector kernels. Hints are advice only: results are
  bit-identical with hints on or off, width/workers clamp to the
  CPU, and the hint rides in a reserved `.pd` header word so binary
  format 1.2 and old programs are unchanged. `pmd autotune`
  (MCP `autotune`) measures candidates within a time budget,
  verifies each against a scalar oracle, caches the winner per
  CPU + compiler version + workload size, and reports median,
  spread, speedup, tuning cost, and break-even runs.
- **Versioned memory ownership** — owned `vec<f64>`
  buffers in main code with generation tokens: `own NAME vec_f64
  COUNT gen KIND [PARAM]` declares a buffer, `%s = own_snapshot
  NAME` takes an immutable snapshot plus token, and `%n =
  own_mutate %token %vec` consumes the live token, installs the
  new vector, and returns the next generation. The verifier
  tracks the live token per buffer and rejects stale tokens,
  alias conflicts, double mutation, snapshots after mutation,
  mutation in counted loops, conditional mutation followed by
  further mutation, and ownership inside functions; older
  snapshots stay readable as ordinary vectors and the runtime
  generation check is never disabled. No new opcodes (still 116)
  and binary format 1.2 is unchanged (owned buffers use arena
  descriptor kind=1, rejected fail-closed by older verifiers,
  plus a flags byte on `load_arena`). `pmd ownership <file>
  [--json]` (MCP `ownership`) reports the static evidence;
  `examples/ownership.pds` is runnable. Scope is `vec<f64>`
  main-code buffers only, not the whole heap.
- **Expanded SIMD operator fusion** — native x86_64
  fused vector chains now cover up to three chained f64 binops
  with an optional cmp/select_zero filter, ending in reduce_sum
  or a stored vector, plus bare filter-reduce and one-binop
  map-reduce; standalone vec cmp/select/select_zero emit AVX2
  (SSE2/scalar fallback unchanged, width cap still forces SSE2,
  fusion=off disables chain fusion with identical results). No
  new opcodes (116), binary format 1.2 unchanged, MCP still 20
  tools, 246 tests. AArch64 NEON emission and the interpreter
  are unchanged; packed reduce_sum still reassociates like
  before.
- **1.0.24** — Application hardening + example apps: three
  complete applications in `examples/apps/` (REST API + SQLite
  web app, CLI/JSON/FFI tools, data pipeline; independent
  acceptance suites, 62 + 60 cases/417 checks + 76 checks)
  drove three fixes: native x86_64 host-effect opcodes
  (`file_*`, `ffi_call_*`, `time_now_ms`, SQLite) inside
  functions no longer segfault at even call depths (segment
  stack alignment); `pmd run` streams printed lines as they
  execute, so stdout survives runtime errors and FFI `exit`
  and stays ordered against FFI `write`, matching native;
  ZoneMap detection no longer drops a prunable site when a
  derived-vector filter-reduce follows it. No new opcodes
  (116), binary format 1.2 unchanged, MCP still 22 tools,
  301 tests.
- **Formal soundness verification** — a 21-opcode
  i64/bool core fragment (`const_i64`, `const_bool`, `param`,
  `arg`, `arg_push`, `call`, `return`, `add_i`, `sub_i`, `mul_i`,
  `div_i`, `cmp_gt_i`, `cmp_lt_i`, `cmp_eq_i`, `select`,
  `not_bool`, `and_bool`, `or_bool`, `jump_if_false`, `print_i`,
  `print_bool`; `stdio` only, no arenas/globals/captures,
  definedness/dominance required, functions ending in `return`)
  carries a typing-derivation proof object that an independent
  checker re-derives from the program — forged, edited,
  resealed, stale, or wrong-program proofs are rejected.
  Theorem `core-soundness/1`: reference-semantics evaluation is
  never stuck; it completes or ends in a defined error
  (overflow, division by zero, call depth, call budget) within
  `(call_budget + 1) * frames` steps. Surfaces: `pmd formal
  <file> [--json] [--proof-out FILE] [--check-proof FILE]
  [--eval]`, the MCP `formal` tool, and certificate
  `formalEvidence` beside `boundsEvidence`. The other 95
  opcodes, native AOT codegen, and host memory safety are
  explicitly not covered; see `docs/FORMAL.md`. No new opcodes
  (116), binary format 1.2 unchanged, MCP grows to 22 tools,
  273 tests.
- **Columnar execution** — a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries (see `benchmarks/RESULTS.md`). No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
- **ZoneMap block skipping** — the interpreter caches per-block min/max metadata over arena/owned `vec<f64>` buffers (keyed by ownership generation) and skips blocks that provably cannot match a cmp+select_zero+reduce_sum or cmp+reduce_count pattern; results are bit-identical, `PMD_ZONEMAP=off` disables it, `pmd zonemap` reports the metadata. Also: a glibc dynamic Linux build next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need glibc/.deb) and a native-compiler empty-main panic fix. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.
- **Linear-scan register allocation** — native x86_64
  AOT allocates scalar i64/bool/f64 values to r8..r11 by linear
  scan over SSA live intervals; the frame slot stays the spill
  home, intervals end at calls/merges/loop boundaries, and
  `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64
  and the interpreter are unchanged. No new opcodes (116),
  binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
- **No external dependencies** — the toolchain builds with Cargo alone; the
  embedded native runtime is compiled from `runtime/pmd_rt.rs` and shipped
  in-tree.

## Benchmarks

Recorded 2026-12-12 for Pmd on a shared AMD EPYC 9D64 VM
(4 vCPU, 7.8 GiB, Ubuntu 24.04.5): best of 5 runs including process
startup (startup row best of 20), outputs cross-checked equal
across implementations, differences under ~20% are ties. This host
was different and busier than the  record's (EPYC 9D25), so
absolute numbers are not comparable across releases; the
same-session before/after table in RESULTS.md is the optimization evidence. Versions:
rustc 1.100.1 (`-O`), Go 1.27.5, gcc/g++ 13.3.0 (`-O2`), OpenJDK
25.0.5.1, Zig 0.17.1 (ReleaseFast), Node v24.22.1, Deno 2.9.9,
Bun 1.4.4, Python 3.12.3. Full method, HTTP/verifier/compile
tables, and limitations: [`benchmarks/RESULTS.md`](./benchmarks/RESULTS.md).
Reproduce with `python3 benchmarks/bench.py`.

Milliseconds, lower is better:

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) | 548.4 | 8.0 | 3.1 | 5.4 | 2.1 | 2.1 | 57.0 | 2.2 | 115.9 | 49.5 | 18.3 | 77.4 |
| strings x200k | 105.8 | 18.8 | 31.5 | 10.4 | 8.8 | 19.8 | 127.5 | 10.0 | 133.1 | 52.1 | 17.3 | 138.1 |
| json x200k | 294.1 | 201.5 | 77.9 | 1271.4 | 93.9 | 111.1 | 379.9 | 1197.1 | 351.1 | 211.1 | 115.9 | 1542.1 |
| vector 1M f64 x10 | 229.1 | 7.5 | 14.9 | 28.2 | 23.9 | 28.6 | 119.6 | 13.0 | 148.0 | 71.4 | 37.5 | 1726.2 |
| arrays create/set/get x200k | 79.5 | 7.1 | 2.5 | 5.8 | 5.3 | 9.1 | 79.3 | 3.7 | 139.8 | 61.1 | 31.5 | 108.8 |
| arrays scan x100k | 21.9 | 1.3 | 2.1 | 4.5 | 2.4 | 3.9 | 51.1 | 2.2 | 111.0 | 36.2 | 12.7 | 49.3 |
| file write+read 44B x2000 | 111.5 | 93.6 | 101.2 | 141.3 | 106.5 | 100.6 | 231.1 | 94.0 | 217.3 | 149.3 | 97.6 | 197.0 |
| startup | 2.7 | 0.6 | 2.0 | 3.6 | 1.5 | 1.5 | 47.2 | 1.3 | 110.2 | 30.9 | 9.6 | 33.3 |

Honest reading: Pmd native is fastest at vector (7.5 ms),
startup (0.6 ms) and array scan (1.3 ms), and ties Zig on file
write+read (93.6 vs 94.0 ms, ahead of Rust 101.2, C++ 100.6,
C 106.5, Bun 97.6 and Go 141.3). Fib (8.0 ms) loses to C (2.1),
C++ (2.1), Zig (2.2), Rust (3.1) and Go (5.4), and beats Bun
(18.3), Deno (49.5), Java (57.0), Python (77.4) and Node (115.9).
Strings (18.8 ms) lose to Go (10.4), C (8.8), Zig (10.0) and Bun
(17.3), and beat Rust (31.5), C++ (19.8), Java, Node, Deno and
Python. JSON (201.5 ms) beats Go/Zig/Java/Node/Deno/Python and
loses to Bun (115.9) — and to Rust/C/C++, whose JSON entries (like
Java's) are hand-rolled minimal parsers for the fixed document,
not a general JSON library, so that row is not like-for-like;
Go/Zig/Node/Deno/Bun/Python/Pmd use real JSON. Arrays (7.1 ms)
lose to Rust (2.5), Go (5.8), C (5.3) and Zig (3.7). Java includes
JVM startup and JIT warmup. Why fib/strings/JSON/arrays still
trail parts of the native group: fib is a frame-dispatch call
sequence with no register allocation across calls; native strings
go through the embedded runtime's allocation-per-operation model;
JSON still allocates a node per value (removed string copies
and depth walks, not nodes); arrays still heap-allocate past 16
elements and copy when the source is still live.

optimizations, measured before/after in the same session
(Pmd-only, best of 9, startup best of 20; full table in
RESULTS.md): vector native 220.5 → 7.8 ms (AVX2 runtime dispatch
with SSE2 fallback, fused binop/binop/cmp/select_zero/reduce_sum
chain with no intermediate vectors, 16-wide unroll; NEON on
AArch64), JSON native ~280 → ~117-186 ms depending on load
(zero-copy string slices, chunked stringify, integer fast path,
O(1) stored depth) and interpreter 575.8 → ~290 ms (Arc-shared
values, dead-source move, chunked parser/stringify), arrays
native 12.2 → 7.1 ms (in-place set for provably dead sources,
128-byte stack scratch for small non-escaping arrays) and strings
interpreter 122.4 → ~102 ms. Fib native was unchanged within
noise (8.0 ms both sides of the session).

HTTP, sequential requests on a single keep-alive connection, best
of 3 × 2000: Pmd `/api/hello` **4964 req/s** (p50 0.177 ms),
`/health` 5790 req/s, `/` 3713 req/s; Go `net/http` serving the
same bodies: `/api/hello` **4893 req/s**, `/health` 4996 req/s,
`/` 4649 req/s — Pmd ahead on `/api/hello` and `/health`, Go ahead
on `/`, all within shared-host noise. The verifier checked 100k
frames in 171.4 ms (583,554 frames/s). `pmd build` compiles
fib(27) in 2.9 ms to a 4,104 B binary and hello in 3.3 ms to
98,312 B (rustc `-O`: 0.15 s, 4,493,088 B; `go build`: 0.11 s,
2,346,618 B; gcc `-O2`: 0.13 s, 16,000 B; Zig ReleaseFast:
29.63 s, 4,138,816 B; javac: 1.14 s, 515 B .class; the `pmd`
toolchain binary is 3,131,864 B; a clean toolchain build takes
40.8 s).

## Installation

> **Status:** Pmd 1.0.28 is the current stable release. Pmd is **not yet in
> the official Ubuntu package archive** — `sudo apt install pmd` does not
> work today. The supported routes are the `.deb` package, the release
> tarball, the install script, or building from source with Cargo. A
> dedicated APT repository and, longer term, inclusion in the official
> Ubuntu archive are on the roadmap. See
> [`INSTALL_UBUNTU.md`](./INSTALL_UBUNTU.md) for the full Ubuntu guide in
> 12 languages.

### Ubuntu / Debian (`.deb` package)

Download `pmd_1.0.28_amd64.deb` from the release page at
<https://github.com/PMD-Lang/pmd/releases> (or from <https://pmdlang.com>),
then install it with APT so dependencies are resolved automatically:

```bash
sudo apt install ./pmd_1.0.28_amd64.deb
pmd --version
```

This installs the `pmd` binary system-wide, ready to use on a workstation
or a VPS.

### Linux tarball

Release tarballs are published for `x86_64` and `AArch64`
(`pmd-1.0.28-linux-x86_64.tar.gz`, `pmd-1.0.28-linux-aarch64.tar.gz`),
plus a glibc dynamic x86_64 build
(`pmd-1.0.28-linux-x86_64-glibc.tar.gz`), together with
`SHA256SUMS` for verification. The plain tarballs are musl static
builds: they have no dynamic loader, so interpreter SQLite, FFI,
and TLS fail there with "Dynamic loading not supported" — use the
`-glibc` tarball or the `.deb` for those features (native AOT
output is unaffected). The archive extracts into a
`pmd-1.0.28-linux-x86_64/` subdirectory containing the `pmd` binary, the
license files, and an install script:

```bash
tar -xzf pmd-1.0.28-linux-x86_64.tar.gz
cd pmd-1.0.28-linux-x86_64
./install.sh            # installs to ~/.local by default
pmd --version
```

### Install script

The installer in this repository installs from a local tarball, from a
local build, or downloads the matching release archive from GitHub
Releases:

```bash
./install.sh                          # from this directory / tarball
PMD_DOWNLOAD=1 ./install.sh           # download Pmd 1.0.28 from GitHub
PMD_VERSION=1.0.28 PMD_DOWNLOAD=1 ./install.sh ~/.local
```

The script is [`install.sh`](./install.sh) in this repository; read it
before running it, as with any installer.

### From source (Cargo)

You need a Rust toolchain (`rustc` + `cargo`). Then build from a local
checkout:

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
./target/release/pmd --version
# pmd 1.0.28
```

Building Pmd itself needs only Cargo — there are no external crates.
Install the binary anywhere on your `PATH`, for example:

```bash
sudo install -m 0755 target/release/pmd /usr/local/bin/
```


### Windows and macOS

Every release also ships `pmd-1.0.28-windows-x86_64.zip`
(`pmd.exe`), `pmd-1.0.28-macos-arm64.tar.gz`, and
`pmd-1.0.28-macos-x86_64.tar.gz`. The interpreter is complete
on all three systems; Windows/macOS native AOT covers the
59-opcode core subset. Binaries are not code-signed/notarized
yet, so SmartScreen/Gatekeeper may warn on browser downloads.

```sh
# macOS / Linux (Homebrew tap)
brew install PMD-Lang/pmd/pmd
```

```powershell
# Windows (Scoop bucket)
scoop bucket add pmd https://github.com/PMD-Lang/scoop-pmd
scoop install pmd
# or the checksum-verifying installer from the release zip:
.\install.ps1
```

Channel status (winget, Chocolatey, AUR, Snap, nixpkgs,
Homebrew core, notarization, code signing):
[`docs/DISTRIBUTION.md`](./docs/DISTRIBUTION.md).

## Quickstart

Create, verify, and run your first Pmd project:

```bash
pmd new my-ai-pipeline
cd my-ai-pipeline
pmd check src/main.pds    # single-pass static verification
pmd run src/main.pds      # verify and execute
pmd build src/main.pds --target x86_64 -o my-ai-pipeline
./my-ai-pipeline          # standalone native binary
```

The checked-in example [`examples/hello.pds`](./examples/hello.pds) sums the
squares of arena values above `100.0`:

```text
# Sum of squares of arena values above 100.
cap stdio
arena a0 f64 4096 gen seq_mod 200
%data = load_arena a0
%limit = const_f64 100.0
%mask = cmp_gt %data %limit
%sq = mul_f %data %data
%kept = select_zero %mask %sq
%total = reduce_sum %kept
%ok = assert_finite %total
%out = print_f %ok
```

```bash
pmd check examples/hello.pds
pmd run examples/hello.pds        # prints 46167000
pmd build examples/hello.pds --target x86_64 -o hello && ./hello
pmd build examples/hello.pds --target aarch64 -o hello_arm
pmd trace examples/hello.pds      # every frame, as it executes
```

The same program runs identically under the interpreter and as a native
executable on both architectures. More examples live in
[`examples/`](./examples/): functions and recursion, closures, strings,
arrays, JSON, file I/O, FFI, packages, a web server, and a Lambda function.

### Web quickstart (Pmd Web)

Scaffold and run a complete website with the built-in Pmd Web framework.
`pmd new --web <dir>` creates `src/main.pds` (the request handler, written
in Pmd), `public/index.html`, `public/style.css`, `public/app.js`,
`public/404.html`, `pmd.toml`, and a README:

```bash
pmd new --web my-site
cd my-site
pmd serve            # http://127.0.0.1:8080/  (Ctrl+C to stop)
# pmd dev            # alias for pmd serve
```

Open <http://127.0.0.1:8080/> in a browser, or check the JSON endpoints
with `curl -i http://127.0.0.1:8080/health` and
`curl -i http://127.0.0.1:8080/api/hello`.

## Pmd Web: Web Server and Framework

**Pmd Web** is the built-in web framework: an HTTP/1.1 server whose routing
and handler logic are written in Pmd (`.pds`), scaffolded by
`pmd new --web <dir>` and run with `pmd serve` (alias `pmd dev`). The host
runtime owns sockets, request parsing, and static files; the handler
program owns the routes. A minimal checked-in example lives in
[`examples/web_server/`](./examples/web_server/).

| Route | Result |
| :--- | :--- |
| `GET /` | `200 OK`, `public/index.html` (directory index) |
| `GET /<file>` | `200 OK`, the file from `public/` with the correct `Content-Type` |
| `GET /health` | `200 OK`, JSON health status with uptime |
| `GET /metrics` | `200 OK`, Prometheus metrics (`pmd_http_requests_total`, `pmd_up 1`, …) |
| `GET /api/hello` | `200 OK`, JSON from the Pmd handler |

```bash
pmd new --web my-site
cd my-site
pmd serve --port 8080
curl -i http://127.0.0.1:8080/
curl -i http://127.0.0.1:8080/health
curl -i http://127.0.0.1:8080/api/hello
```

The handler contract is one function —
`fn handle(str, str, str, str, str) -> str` receiving method, path, query,
body, and headers, and returning `"<status>\n<content-type>\n<body>"`.
Returning status `0` passes the request through to static files, then 404.
Handlers can set custom response headers, ask for chunked responses, and
match routes exactly or by prefix. The server speaks HTTP/1.1 with
keep-alive connections, chunked request and response bodies, gzip
compression, and thread-per-connection concurrency. Static files are
served from the document root (`public/` by default, changeable with
`--docroot <path>`) with the correct `Content-Type` per extension; unknown
paths return the scaffolded `404.html` (JSON under `/api/`), `HEAD` returns
headers without a body, unsupported methods return `405`, and
path-traversal, dotfile, and symlink-escape attempts are blocked
  (a first path segment of exactly `.well-known` is served, so
  `/.well-known/mcp.json` works; dotfiles inside it stay blocked).

**Deploying on a VPS:** copy the project to the server, install Pmd (`.deb`
package or tarball above), and run `pmd serve` under systemd, typically
behind Nginx, Caddy, or LiteSpeed as a reverse proxy, or terminate TLS directly with `pmd serve --tls-cert PEM --tls-key PEM` (system OpenSSL); a WebSocket echo endpoint is reserved at `/ws`. TLS can also terminate at
the proxy, with ready-made samples in
[`examples/tls-proxy/`](./examples/tls-proxy/). By default the server binds
loopback only (`127.0.0.1:8080`); pass `--host 0.0.0.0` to expose it
directly. A [`Dockerfile`](./Dockerfile) and
[`docker-compose.yml`](./docker-compose.yml) are included for container
deployments.

## Command-Line Interface

The toolchain is a single binary, `pmd`:

| Command | Description |
| :--- | :--- |
| `pmd new <dir>` | Scaffold a new Pmd project (`pmd.toml`, `src/main.pds`) |
| `pmd new --web <dir>` | Scaffold a Pmd Web project (handler, `public/` static files, `pmd.toml`) |
| `pmd new --lambda <dir>` | Scaffold an AWS Lambda custom-runtime project (`bootstrap`, handler, `event.json`) |
| `pmd check <file>` | Run the single-pass static verifier on a `.pds` or `.pd` program |
| `pmd run <file>` | Verify and execute a program |
| `pmd build <file> [-o out] [--target pd\|x86_64\|aarch64]` | Build `.pd` bytecode (default) or a native Linux executable |
| `pmd serve [dir] [--port N] [--host IP] [--docroot DIR]` | Run the Pmd Web HTTP server (default `127.0.0.1:8080`) |
| `pmd dev [dir] [...]` | Alias for `pmd serve` |
| `pmd install [dir] [--locked]` | Resolve path/registry/git dependencies, write `pmd.lock` |
| `pmd publish [dir] --registry <dir>` | Publish an immutable package version into a registry directory |
| `pmd fmt [file...] [--check]` | Format `.pds` source |
| `pmd repair <file> [--json] [--max-rounds N] [--write] [--out FILE] [--allow-capability-escalation] [--allow a,b] [--deny a,b]` | Repair loop: diagnostic + machine-readable verified patches; safe fixes applied until it verifies; capabilities are never added without explicit approval (exit 1 if not repaired) |
| `pmd audit <file> [--json] [--allow a,b] [--deny a,b] [--fail-on-unused]` | Capability audit: declared vs used, effect sites, policy verdict (exit 1 on violation) |
| `pmd diff <a> <b> [--json] [--fail-on-diff]` | Semantic diff by canonical fingerprint, with behavior-risk flags |
| `pmd budget <file> [--json] [--max-* N] [--strict-unknown]` | Static budget estimate: executed frames, call depth/calls, arena memory (exit 1 over budget) |
| `pmd certify <file> [--out FILE] [--json]` | Issue a JSON proof certificate for a verifying program (default `<file>.cert.json`); refuses programs that do not verify |
| `pmd verify-cert <file> <cert.json> [--json]` | Independently re-verify the program and recompute every certificate field (exit 1 if invalid) |
| `pmd record <file> [--out FILE] [--json] [--call FN --arg S ...]` | Run in the interpreter, recording every capability effect in order (hash-chained JSON) |
| `pmd replay <file> <recording.json> [--json]` | Deterministically replay a recording without clock/RNG/files/FFI (exit 1 on divergence) |
| `pmd debug <file>` | Interactive frame-level debugger |
| `pmd trace <file>` | Run and print every frame as it executes |
| `pmd inspect <file>` | Summarize a module: header, capabilities, functions, frames |
| `pmd decompile <file.pd>` | Show the readable `.pds` listing of a binary `.pd` module |
| `pmd mcp` | Model Context Protocol server over stdio (tools, resources, prompts) |
| `pmd lsp` | Language Server Protocol server over stdio |
| `pmd lambda-run [handler.pds]` | AWS Lambda Runtime API loop |
| `pmd --version` | Print the toolchain version |

## Architecture

### Binary format

A `.pd` file starts with a 64-byte header (magic `PMDC`, format version
1.2, frame/constant/arena counts, capability mask, FNV-1a body checksum,
function table and call-limit fields), followed by a constant pool, arena
descriptors, a string pool, a function table, a globals table, and the
instruction stream itself: fixed 16-byte frames across **116 opcodes**.
Each frame names an opcode, a result type lane (`f64`, `i64`, `bool`,
`vec<f64>`, `str`, `bytes`, arrays, `json`, `closure`, `result_i64`, …),
flags, two source frame indices, and an immediate. The destination slot of
a frame is its own index — the program is in SSA form. The `.pds` text
format is a lossless, human-readable view of the same program: assemble it
with the toolchain, or decompile any `.pd` back to `.pds` for review.
Decoders accept format 1.0, 1.1, and 1.2; there is no breaking change for
earlier programs. The complete layout is specified in
[`SPEC.md`](./SPEC.md).

### Verifier

Verification is a single forward pass. It checks SSA ordering (operands
reference earlier frames of the same segment), operand bounds, type-lane
consistency and scalar broadcast, function signatures and argument lanes,
closure captures, globals, call depth and budget limits, loop structure,
and that every effect — file, network, clock, randomness, FFI, console — is
covered by a capability declared in the header. Programs that fail
verification never execute: `pmd run` always verifies first, and the AOT
compiler only compiles verified frames.

### Execution and AOT backends

The interpreter is the reference semantics. The AOT compiler translates the
same verified frames directly to native code through **two zero-LLVM
backends**:

| Target | Output | Notes |
| :--- | :--- | :--- |
| Linux `x86_64` | Static `ELF64` executable | SSE2 vector code, direct syscalls, no libc |
| Linux `AArch64` | Static `ELF64` executable | NEON vector code, direct syscalls, no libc |

All 116 opcodes compile on both targets, in every lane, including function
signatures with `str`/`bytes`/`json` parameters and returns. Sixty opcodes
use inline code generation; the remaining 52 call an embedded native
runtime (strings, JSON, file/time/random, FFI) that is included only when
a program needs it, so pure numeric binaries stay a few kilobytes.
Programs using FFI are dynamic ELFs instead, resolving `dlopen`/`dlsym` at
run time. Semantics match the interpreter: checked integer arithmetic,
deterministic runtime errors with messages and exit code 1, seeded random
bit-identical to the interpreter, and exact shortest-round-trip `f64`
formatting.

### Standard library

Built-in operations cover the everyday surface, each behind its capability
grant where it touches the outside world:

| Area | Contents |
| :--- | :--- |
| Strings and bytes | Length, concat, compare, slice, search, UTF-8 conversion, number formatting/parsing |
| Arrays | Copy-on-write `arr_i64` / `arr_f64` with bounds-checked access |
| JSON | Parse and stringify objects, arrays, strings, numbers, booleans, null; key order preserved |
| File I/O | Read, write, append, exists (`fs_read` / `fs_write`) |
| Time and randomness | Unix epoch milliseconds (`clock`); seeded SplitMix64 PRNG (`random`) |
| Networking | TCP server runtime behind `net` (Pmd Web) |
| FFI | Capability-gated C-ABI calls (`ffi`) into shared libraries |
| SQLite | `sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close` (`db`), system `libsqlite3` via dlopen (Windows: `winsqlite3.dll`/`sqlite3.dll` via LoadLibraryA) |

Example projects in [`examples/`](./examples/) exercise each area: hello,
functions, closures, strings, arrays, JSON, file I/O, FFI, packages, a
registry, a web server, TLS proxy samples, and a Lambda function.

### MCP server (`pmd mcp`)

`pmd mcp` is a stdio JSON-RPC 2.0 Model Context Protocol server that lets
an AI agent use the whole toolchain natively. It exposes **22 tools** —
`check`, `run`, `inspect`, `fmt`, `decompile`, `new` (scaffold a
hello/web/lambda project), `benchmark` (time interpreter vs native),
`explain` (explain a program or an error), and the agent analysis
tools `repair` (diagnostic + machine-readable patches, safe fixes
applied in a loop), `audit` (declared vs used capabilities, effect
sites, allow/deny policy verdict), `diff` (semantic diff by canonical
fingerprint), and `budget` (static executed-frame/call/memory estimate
against caller budgets) — none of the four executes the analyzed
program — and the proof/replay tools `certify` (issue a JSON
proof certificate), `verify_cert` (recompute and check one
independently), `record` (run, recording every capability effect), and
`replay` (deterministic re-run from a recording, touching nothing
outside), the tools `difftest` (seeded differential
testing against an independent oracle, native subset included) and
`telemetry` (opt-in per-instruction execution counts), and the
the `autotune` tool (automatic hardware tuning: schedule
candidates measured on this CPU, each verified against a scalar
oracle before it can win), and the tool `ownership`
(static versioned-ownership evidence for owned `vec<f64>`
buffers, analysis only), the tool `columnar`
(columnar filter+aggregate over JSON/SQLite rows or arena
buffers, executes the query, never the program), and the tool `formal` (formal soundness verification for the 21-opcode
core fragment, proof generation and independent checking,
never executes the interpreter); **resources** that ground the
agent before it writes code (`pmd://spec`, `pmd://readme`,
`pmd://opcodes` with all 116 opcodes and their required capabilities,
`pmd://llms`, `pmd://llms-full`, `pmd://agents`, and bundled examples
including `pmd://examples/agent/*`); and **prompts** for writing,
reviewing, explaining, and fixing programs. Failed tool calls return
structured diagnostics — a stable error `code`, `frame`/`line` position,
and a fix `hint` — and plain-text assembler/verifier errors carry the
same hint. For agents without MCP, `llms.txt` / `llms-full.txt` and
`AGENTS.md` at the repository root plus the runnable programs in
`examples/agent/` provide the same grounding. Point your MCP client at
the `pmd mcp` command; it waits on stdin, so do not run it bare in a
terminal. `pmd lsp` serves editors with diagnostics, formatting,
completion, hover, and go-to-definition. Every MCP tool carries
annotations (`readOnlyHint` / `destructiveHint` / `idempotentHint` /
`openWorldHint`) so clients can tell read-only analysis tools from
execution tools (`run` / `benchmark` / `record` / `telemetry`) when
gating approvals.

### AI agent extensions

The repository ships ready-to-install packaging for the major AI
coding agents, all driving the same skill + MCP server (the `pmd`
binary must be on PATH; packages do not bundle it):

- **Claude Code** — plugin + self-hosted marketplace:
  `claude plugin marketplace add PMD-Lang/pmd`, then
  `claude plugin install pmd@pmd-lang`.
- **Codex** — `AGENTS.md` + project skill (`.agents/skills/pmd/`),
  MCP via `[mcp_servers.pmd]` in `config.toml`, and a Codex plugin
  (`.codex-plugin/`).
- **Cursor / Grok Build** — `.cursor/rules/pmd.mdc` (globs
  `**/*.pds`) + `.cursor/mcp.json`.
- **VS Code** — extension in `editors/vscode/` (highlighting for
  all 116 opcodes, `pmd lsp` diagnostics/formatting/completion/
  hover/definition, check/run/repair/audit commands, MCP provider
  for agent mode); install the release `.vsix` with
  `code --install-extension pmd-<version>.vsix`.
- **Gemini CLI** — `gemini extensions install
  https://github.com/PMD-Lang/pmd`.
- **Cline / Devin / generic** — `.muserules/pmd.md`, `AGENTS.md`,
  the portable skill in `skills/pmd/`, and per-client MCP config
  samples in `agents/configs/`.

MCP client config is always an executable plus arguments —
`{ "mcpServers": { "pmd": { "command": "pmd", "args": ["mcp"] } } }`
— never `"command": "pmd mcp"`. `pmd new` scaffolds generate
`AGENTS.md` + `.mcp.json` in the new project. Full guide:
[docs/AGENT_EXTENSIONS.md](./docs/AGENT_EXTENSIONS.md).

## Documentation and Languages

- [Specification](./SPEC.md) — binary layout, the 116-opcode instruction
  set, verifier rules, HTTP/Lambda contracts, and compatibility guarantees.
- [Changelog](./CHANGELOG.md) and [roadmap](./ROADMAP.md) — what shipped
  and what is planned.
- [Ubuntu install guide](./INSTALL_UBUNTU.md) — `.deb`, tarball, install
  script, and source builds, in 12 languages.
- [Examples](./examples/) — runnable programs for every part of the
  language, including complete applications in
  [`examples/apps/`](./examples/apps/) (REST+SQLite, CLI/FFI,
  data pipeline), and
  language, including [`examples/web_server/`](./examples/web_server/) and
  [`examples/lambda/`](./examples/lambda/).
- Website: <https://pmdlang.com> — specification, ISA, CLI, MCP, standard
  library, install guide, benchmarks, cloud, and changelog in all
  12 languages.

Documentation summaries are available in the same 12 languages as this
README, under [`docs/i18n/`](./docs/i18n/):
[English](./docs/i18n/en.md), [Tiếng Việt](./docs/i18n/vi.md),
[中文](./docs/i18n/zh.md), [日本語](./docs/i18n/ja.md),
[한국어](./docs/i18n/ko.md), [Русский](./docs/i18n/ru.md),
[Deutsch](./docs/i18n/de.md), [Français](./docs/i18n/fr.md),
[Español](./docs/i18n/es.md), [Português](./docs/i18n/pt.md),
[Italiano](./docs/i18n/it.md), [Nederlands](./docs/i18n/nl.md). Where a
translation and the English text disagree, the English text is
authoritative.

## Pmd Cloud

Pmd ships with the pieces needed to run AI-generated software in the cloud:

- **AWS Lambda custom runtime** — `pmd new --lambda my-fn` scaffolds a
  Lambda function (bootstrap + handler written in Pmd) that speaks the
  Lambda Runtime API, with the event and context delivered as JSON; see
  [`examples/lambda/`](./examples/lambda/).
- **Graviton / ARM64** — programs cross-compile to AArch64 with full
  116-opcode coverage, and an `aarch64` Linux toolchain tarball is
  published alongside the `x86_64` packages, ready for Graviton instances
  and ARM Lambda functions.
- **Containers** — a multi-stage [`Dockerfile`](./Dockerfile) and
  [`docker-compose.yml`](./docker-compose.yml) run the Pmd web server as a
  non-root container with a `/health` healthcheck, ready for ECS Fargate
  or App Runner.
- **Observability** — the web framework serves `GET /health` and
  Prometheus `GET /metrics` out of the box.
- **Program applications** — draft AWS Activate and NVIDIA Inception
  application packs live in [`AWS_ACTIVATE.md`](./AWS_ACTIVATE.md) and
  [`NVIDIA_INCEPTION.md`](./NVIDIA_INCEPTION.md) (with Vietnamese versions).

The cloud guide is on the website at <https://pmdlang.com/cloud/>.

## Project Status and Roadmap

Pmd 1.0.28 is the current stable release: the language, verifier, native
compiler, web framework, Lambda runtime, package manager, MCP/LSP servers,
formatter, and debugger are complete and tested — 301 tests (Linux), with CI
running format, clippy, the full test suite, and an AArch64 build check on
every push. Release packages (`.deb`, `x86_64` musl/glibc and `AArch64` tarballs,
`SHA256SUMS`) are published on GitHub Releases, and the official website,
<https://pmdlang.com>, is live. Known limits are documented honestly in
[`SPEC.md`](./SPEC.md) and [`docs/LIMITATIONS.md`](./docs/LIMITATIONS.md)
(syntax verbosity, large-program evidence, unproven token savings —
no token-saving figure is claimed — native HTTP scope, and what
repair/certificates do not guarantee).

Planned next steps, in broad order:

1. **Publish and package** — a dedicated APT repository
   (`apt.pmdlang.com`), and eventually submission to the official Ubuntu
   archive.
2. **Language completion** — generic closure and result signatures, wider
   FFI types.
3. **Performance** — AVX2 dispatch and a freeing AOT allocator.
4. **Ecosystem** — package version ranges, a hosted registry, MCP HTTP
   transport, LSP rename/references/incremental sync.
5. **Cloud depth** — Lambda streaming/binary payloads verified on real
   AWS, HTTP/2, programmable WebSocket handlers, and full Windows/macOS host-runtime parity.

See [`ROADMAP.md`](./ROADMAP.md) for the detailed technical roadmap.

## Contributing

Contributions are welcome. Please read [`CONTRIBUTING.md`](./CONTRIBUTING.md)
and the [`CODE_OF_CONDUCT.md`](./CODE_OF_CONDUCT.md) first. Security issues
should follow [`SECURITY.md`](./SECURITY.md); general support is described
in [`SUPPORT.md`](./SUPPORT.md). Before submitting, run the same checks CI
runs:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## License and Contact

Pmd is dual-licensed under either the [MIT License](./LICENSE-MIT) or the
[Apache License, Version 2.0](./LICENSE-APACHE), at your option.
Redistributions must preserve the attribution notice in
[`NOTICE`](./NOTICE). The "Pmd" name and logo are governed by
[`TRADEMARK.md`](./TRADEMARK.md); citation metadata is in
[`CITATION.cff`](./CITATION.cff).

- Website: <https://pmdlang.com>
- Repository: <https://github.com/PMD-Lang/pmd>
- Email: <thuong@pmdlang.com>

## Version History

| Version | Highlights |
|---|---|
| 1.0.28 | Cross-platform distribution: Windows x86_64 zip + macOS arm64/x86_64 tarballs in every release, Homebrew tap, Scoop bucket, install.ps1 with checksum verification, prepared winget/Chocolatey/AUR/Snap/nixpkgs manifests; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.27 | AI agent extensions: portable skill, Claude Code plugin + self-hosted marketplace, Codex plugin/skill, Cursor rules, VS Code extension (.vsix with LSP client + MCP provider), Gemini CLI extension, Cline rules; MCP tool annotations (read-only analysis vs destructive/open-world execution), pmd new scaffolds AGENTS.md + .mcp.json, MCP config samples fixed to command "pmd" + args ["mcp"]; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.26 | Correctness fixes: repair capability policy reads declared caps from the assembled program (cap whitespace variants cannot bypass --deny), native frame stack sized from declared call depth (deep recursion with many locals no longer segfaults), MCP run keeps partial stdout, JSON -0 keeps its sign, arena seq_mod validation, suggest-only number-to-path/SQL conversions, packaged-asset audit with LICENSE-APACHE and 644/755 permissions; 293 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.25 | Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 285 tests. |
| 1.0.24 | Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests. |
| 1.0.23 | Formal soundness verification: 21-opcode i64/bool core fragment with typing-derivation proof objects re-validated by an independent checker (never-stuck theorem, defined errors only, step bound, explicit TCB; pmd formal + MCP formal + certificate formalEvidence); other 95 opcodes/native AOT/host memory safety explicitly not covered; no new opcodes, binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests. |
| 1.0.22 | Columnar execution: host typed-column engine over JSON/SQLite rows and arena buffers (f64/i64/bool/dictionary strings, validity bitmaps, zone-map block skipping, batched filter+aggregate, bit-identical sums, PMD_COLUMNAR=off row fallback; conversion cost and ~5-query break-even at 1M rows measured); no new opcodes, binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests. |
| 1.0.21 | ZoneMap block skipping (interpreter min/max metadata, generation-keyed, bit-identical, PMD_ZONEMAP=off); glibc dynamic Linux build + .deb Depends (musl dlopen limitation documented); empty-main AOT panic fix; no new opcodes, binary format 1.2 unchanged, MCP 20 tools, 258 tests. |
| 1.0.20 | Linear-scan register allocation: native x86_64 scalar values in r8..r11, frame slot as spill home, slot-store elision, PMD_REGALLOC=off fallback; AArch64 frame-slot unchanged; no new opcodes, binary format 1.2 unchanged, MCP 20 tools, 251 tests. |
| 1.0.19 | Expanded SIMD operator fusion: native x86_64 fused chains up to three binops with optional cmp/select_zero filter ending in reduce_sum or a vector result, bare filter-reduce, map-reduce, standalone AVX2 cmp/select/select_zero; -0.0 fused-tail fix; no new opcodes, binary format 1.2 unchanged, MCP 20 tools, 246 tests. |
| 1.0.18 | Versioned memory ownership for owned `vec<f64>` buffers (`own`/`own_snapshot`/`own_mutate`, generation tokens verified statically, runtime generation check always on; main code only, no new opcodes, binary format 1.2 unchanged, `pmd ownership`); MCP grows to 20 tools. |
| 1.0.17 | Hardware schedule hints (`schedule` directive, `--schedule`, `PMD_SCHEDULE`; advice only, bit-identical results, binary format 1.2 unchanged) and automatic hardware tuning (`pmd autotune`, verified candidates, per-CPU cache); MCP grows to 19 tools. |
| 1.0.16 | Differential testing engine (`pmd difftest`, 10,000 seeded programs vs oracle + native subset), static bounds evidence in proof certificates (constant + interval analysis), opt-in per-instruction telemetry (`pmd telemetry`); MCP grows to 18 tools. |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc. |
| 1.0.14 | Windows fixes (PE SIB encoding, SQLite via winsqlite3.dll), `.well-known` static serving, interpreter/native performance. |
| 1.0.13 | Proof pack: clean-source build, website served by Pmd, Pmd + SQLite API, recorded HTTP load test; macOS/Windows CI fixes. |
| 1.0.12 | Native performance: x86_64 codegen and inline string/JSON ops; fib, strings, JSON and small arrays all faster in the same measurement session. |
| 1.0.11 | AI-agent benchmark harness (50 tasks), fair vector benchmark, and positioning document. |
| 1.0.10 | Cross-platform fixes: per-platform FFI library in tests, Windows path escaping in generated `.pds`, docs version labels. |
| 1.0.9 | macOS HTTP fix (blocking sockets); FFI on Windows; Windows Lambda `bootstrap.cmd`. |
| 1.0.8 | CI fix: clippy clean on ARM/macOS/Windows (x86_64-Linux test helpers cfg-gated). |
| 1.0.7 | Windows/macOS backends (59-opcode core), SQLite opcodes (116 total), WebSocket echo, TLS termination. |
| | Vector/JSON/small-array performance: AVX2 dispatch and loop fusion, zero-copy JSON strings, in-place arrays. |
|  | 11-language benchmarks and HTTP comparison with Go; file I/O, array scan and fib performance fixes. |
| 1.0.4 | Proof certificates (`certify`/`verify-cert`) and deterministic record/replay; MCP grows to 16 tools. |
| 1.0.3 | Agent analysis tools: `repair`, `audit`, `diff`, `budget` (CLI + MCP). |

Full details for every release: [CHANGELOG.md](./CHANGELOG.md).
