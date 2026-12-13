# Pmd 1.0.6 benchmark results

Recorded run: 2026-12-12, one complete run of
[`bench.py`](./bench.py) (`python3 benchmarks/bench.py`) after the
1.0.6 optimizations (AVX2 dispatch + vector loop fusion, JSON
zero-copy/chunked fast paths, small-array in-place/stack-scratch;
see "What changed in 1.0.6" below). The suite measures the same
workloads across 11 languages (Pmd, Rust, Go, C, C++, Java, Zig,
Node, Deno, Bun, Python).

**Read this before comparing with the 1.0.5 record:** this run
executed on a different, busier shared host (AMD EPYC 9D64) than
the 1.0.5 record (AMD EPYC 9D25), under noticeable neighbor load.
Absolute numbers are therefore **not comparable across releases**
— several rows look slower than 1.0.5 for every language, Pmd
included. The optimization evidence for 1.0.6 is the
same-session before/after table below, measured on one host
minutes apart. Within this run, rankings are meaningful;
differences under ~20% are ties.

## Machine and method

- Machine: AMD EPYC 9D64, 4 vCPU visible to this VM, 7.8 GiB RAM,
  Ubuntu 24.04.5 LTS, x86_64, kernel 7.0.0-56-generic. Shared VM:
  absolute times carry neighbor noise even at best-of-N.
- Toolchain versions measured: Pmd 1.0.6 (interpreter and AOT
  native), rustc 1.100.1 (`rustc -O`, single file, no crates),
  Go 1.27.5 (`go build`, stdlib `encoding/json`), gcc/g++ 13.3.0
  (`-O2`), Java OpenJDK 25.0.5.1 (`javac` + `java`), Zig 0.17.1
  (`zig build-exe -O ReleaseFast`, `std.json`), Node v24.22.1,
  Deno 2.9.9 (`--quiet -A`), Bun 1.4.4, Python 3.12.3.
- Method: wall clock **including process startup**, best of 5 runs
  (startup row: best of 20; compile times: best of 3; HTTP: best
  of 3 rounds × 2000 requests). Every implementation of a workload
  must produce identical output (float formatting normalized) or
  the script aborts.
- Java timings include JVM startup and JIT warmup inside the short
  process, as do Node/Deno/Bun. Deno's file workload uses
  `Deno.writeTextFileSync` / `Deno.readTextFileSync`.

## Cross-language, same workload

Best of 5, ms, startup included (startup row best of 20). Lower is
better.

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) recursion | 548.4 | 8.0 | 3.1 | 5.4 | 2.1 | 2.1 | 57.0 | 2.2 | 115.9 | 49.5 | 18.3 | 77.4 |
| strings slice/concat/len/index x200k | 105.8 | 18.8 | 31.5 | 10.4 | 8.8 | 19.8 | 127.5 | 10.0 | 133.1 | 52.1 | 17.3 | 138.1 |
| json parse/get/stringify x200k | 294.1 | 201.5 | 77.9 | 1271.4 | 93.9 | 111.1 | 379.9 | 1197.1 | 351.1 | 211.1 | 115.9 | 1542.1 |
| vector arena 1M f64, 10 passes | 229.1 | 7.5 | 14.9 | 28.2 | 23.9 | 28.6 | 119.6 | 13.0 | 148.0 | 71.4 | 37.5 | 1726.2 |
| arrays create/set/get x200k (size 16) | 79.5 | 7.1 | 2.5 | 5.8 | 5.3 | 9.1 | 79.3 | 3.7 | 139.8 | 61.1 | 31.5 | 108.8 |
| arrays scan get x100k (size 100k) | 21.9 | 1.3 | 2.1 | 4.5 | 2.4 | 3.9 | 51.1 | 2.2 | 111.0 | 36.2 | 12.7 | 49.3 |
| file write+read 44B x2000 | 111.5 | 93.6 | 101.2 | 141.3 | 106.5 | 100.6 | 231.1 | 94.0 | 217.3 | 149.3 | 97.6 | 197.0 |
| startup (print hello) | 2.7 | 0.6 | 2.0 | 3.6 | 1.5 | 1.5 | 47.2 | 1.3 | 110.2 | 30.9 | 9.6 | 33.3 |

Where Pmd native wins and loses, stated plainly:

- **Fastest in the table** on vector (7.5 ms, ahead of Zig 13.0
  and Rust 14.9), startup (0.6 ms) and array scan (1.3 ms).
- **File write+read** (93.6 ms) ties Zig (94.0) at the top, ahead
  of Bun (97.6), C++ (100.6), Rust (101.2), C (106.5) and Go
  (141.3). This row is dominated by host/filesystem noise in this
  run (the 1.0.5 record measured ~30 ms for the whole group).
- **Fib** (8.0 ms): loses to C (2.1), C++ (2.1), Zig (2.2), Rust
  (3.1) and Go (5.4); beats Bun (18.3), Deno (49.5), Java (57.0),
  Python (77.4) and Node (115.9). Cause: frame-dispatch call
  sequence, no register allocation across calls.
- **Strings** (18.8 ms): loses to C (8.8), Zig (10.0), Go (10.4)
  and Bun (17.3); beats C++ (19.8), Rust (31.5), Deno, Java, Node
  and Python. Cause: native strings go through the embedded
  runtime's allocation-per-operation model.
- **JSON** (201.5 ms): beats Deno (211.1), Node (351.1), Java
  (379.9), Zig (1197.1), Go (1271.4) and Python (1542.1); loses
  to Bun (115.9) and to the hand-rolled Rust/C/C++ entries
  (77.9/93.9/111.1) — see the JSON caveat below. Among real-JSON
  entries only Bun is ahead. Cause: a heap node per JSON value
  remains; 1.0.6 removed string copies and depth walks, not
  nodes.
- **Arrays** (7.1 ms): loses to Rust (2.5), Zig (3.7), C (5.3)
  and Go (5.8); beats C++ (9.1) and the rest. Cause: heap
  allocation past 16 elements and copy-on-write when the source
  array is still live.
- **Startup dominates the Node, Deno, Python, and Java columns**,
  as in previous records; do not read those columns as pure
  compute speed. The same effect flatters Pmd on rows where the
  work itself is a few ms.
- The Pmd interpreter remains a correctness/reference runtime:
  its worst relative row is fib (548.4 ms, slowest in the table),
  while JSON (294.1 ms) and strings (105.8 ms) now beat several
  JIT/scripting totals.

### JSON caveat (read before quoting the JSON row)

Rust, C, C++, and Java have no JSON in the standard library as
used here and no external library was added; those four entries
are hand-rolled minimal parsers/stringifiers for this one fixed
document shape. They do strictly less work than a general JSON
library, so their numbers are **not like-for-like** with the
real JSON support used by Go (`encoding/json`), Zig (`std.json`),
Node, Deno, Bun, Python (`json`), and Pmd (`json_parse` /
`json_get` / `json_stringify`). Among the real-JSON entries, Pmd
native (201.5 ms) sits behind Bun (115.9) and ahead of Deno,
Node, Java, Zig, Go, and Python on this micro-document.

## Pmd interpreter vs AOT native

Best of 5, ms, startup included (startup row best of 20). Same
numbers as the first two columns above.

| Workload | Interpreter | Native | Native speedup |
|---|---:|---:|---:|
| fib(27) recursion | 548.4 | 8.0 | 68.7x |
| strings slice/concat/len/index x200k | 105.8 | 18.8 | 5.6x |
| json parse/get/stringify x200k | 294.1 | 201.5 | 1.5x |
| vector arena 1M f64, 10 passes | 229.1 | 7.5 | 30.6x |
| arrays create/set/get x200k (size 16) | 79.5 | 7.1 | 11.2x |
| arrays scan get x100k (size 100k) | 21.9 | 1.3 | 16.9x |
| file write+read 44B x2000 | 111.5 | 93.6 | 1.2x |
| startup (print hello) | 2.7 | 0.6 | 5.0x |

Native wins every row. (Speedups are computed by bench.py from unrounded timings; on
the rounded numbers a ratio may look slightly different.)

## What changed in 1.0.6 (before/after, same session)

Baseline and optimized builds were measured minutes apart on the
same host with the exact `PMD_PROGRAMS` workloads from bench.py,
best of 9 runs (startup best of 20). This is the honest
before/after evidence; the cross-language table above is a
separate, noisier run.

| Workload | Before interp | After interp | Before native | After native |
|---|---:|---:|---:|---:|
| fib(27) recursion | 507.2 | ~530 | 8.0 | 8.0 |
| strings x200k | 122.4 | ~102 | 11.5 | 11.5 |
| json x200k | 575.8 | ~290 | 338.3 | ~117–186 |
| vector 1M x10 | 231.7 | ~228 | 220.5 | 7.8 |
| arrays create/set/get x200k | 76.0 | ~78 | 12.2 | 7.1 |
| arrays scan x100k | 23.3 | ~21 | 1.4 | 1.3 |
| file write+read x2000 | 113.2 | ~112 | 92.9 | ~93 |
| startup | 2.7 | 2.7 | 0.6 | 0.5 |

JSON native is quoted as a range because repeated same-session
measurements moved with host load (117 ms quiet, 186 ms busy);
the cross-language run recorded 201.5 ms under load. Fib and
file I/O show no claimed change.

1. **Vector: AVX2 dispatch + loop fusion.** x86_64 codegen now
   detects AVX2 at startup (CPUID leaf 7 + OSXSAVE + XCR0 YMM
   state) and uses 4-wide AVX2 with 16-element unrolling for
   packed binops and reduce_sum, falling back to the SSE2 paths
   on older CPUs; AArch64 keeps NEON. The chain shape
   binop → binop → cmp → select_zero → reduce_sum over one vector
   fuses into a single loop with no intermediate vector
   allocations (AVX2 and SSE2 paths; NaN compares false exactly
   as in the interpreter; -0.0 sum identity preserved).
   Standalone AVX2 cmp/select_zero are **not** separately
   emitted — other shapes use SSE2/NEON. Vector native:
   **220.5 → 7.8 ms** same-session, fastest in the
   cross-language table.
2. **JSON: fewer copies, O(1) depth.** Native runtime: strings
   without escapes point straight into the input text (zero-copy
   slices), stringify copies plain chunks, short integers parse
   without f64 conversion, container depth is stored in the node
   (depth checks O(1) instead of a tree walk), and container
   entries are appended as machine words. Interpreter: array and
   JSON values are Arc-shared so slot clones are O(1), a
   dead-source analysis moves the source out of its slot for
   json_push/json_set/array set when it is provably never read
   again (cached per segment), and the parser/stringify copy
   plain chunks. JSON interpreter: **575.8 → ~290 ms**;
   native: **338.3 → ~117–186 ms** same-session.
3. **Small arrays: in-place set + stack scratch.** AOT analysis
   proves when an array source is dead after a set (freshly
   created, only array uses, set is last use, no loop boundary)
   and mutates it in place; non-escaping small arrays (≤16
   elements) live in a 128-byte stack scratch area instead of the
   heap, with heap fallback past that. Same analysis on x86_64
   and AArch64. Arrays native: **12.2 → 7.1 ms** same-session.
   Copy-on-write semantics are unchanged and tested: a still-live
   source is never mutated.
4. **Strings (interpreter):** chunked JSON string handling and
   allocation-exact `str_concat` took strings interpreter
   **122.4 → ~102 ms** same-session. Native strings unchanged.

## Pmd Web HTTP vs Go net/http

Sequential requests on a **single keep-alive connection**,
loopback, Python `http.client`, best of 3 rounds × 2000 requests.
The Go entry is a `net/http` server serving the same bodies
through the same client.

| Path | Pmd req/s | Go net/http req/s | Pmd p50 (ms) |
|---|---:|---:|---:|
| GET /api/hello | 4964 | 4893 | 0.177 |
| GET /health | 5790 | 4996 | 0.159 |
| GET / | 3713 | 4649 | 0.234 |

Pmd is ahead on `/api/hello` and `/health`, Go ahead on `/`; all
three are within this run's shared-host noise (absolute req/s
roughly halved versus the 1.0.5 record for both servers). This
measures per-request latency through a Python client on one
connection, not maximum server throughput under concurrency. No
concurrency, TLS, or network latency is measured.

## Verifier scaling

Generated add-chain programs, `pmd check`, best of 5:

| Frames | Source bytes | Check (ms) | frames/s |
|---:|---:|---:|---:|
| 1,000 | 24,773 | 3.9 | 256,340 |
| 10,000 | 267,769 | 17.5 | 569,934 |
| 100,000 | 2,877,765 | 171.4 | 583,554 |

## Compile time and binary size

Best of 3:

| Item | Time | Size |
|---|---:|---:|
| `pmd build --target x86_64` fib(27) | 2.9 ms | 4,104 B native binary |
| `pmd build --target x86_64` hello (strings) | 3.3 ms | 98,312 B native binary |
| `rustc -O` fib(27) | 0.15 s | 4,493,088 B binary |
| `rustc -O` hello | 0.16 s | 4,492,336 B binary |
| `go build` fib(27) | 0.11 s | 2,346,618 B binary |
| `go build` hello | 0.15 s | 2,346,449 B binary |
| `gcc -O2` fib(27) | 0.13 s | 16,000 B binary |
| `gcc -O2` hello | 0.08 s | 15,960 B binary |
| `g++ -O2` fib(27) | 0.16 s | 16,000 B binary |
| `g++ -O2` hello | 0.11 s | 15,960 B binary |
| `zig build-exe -O ReleaseFast` fib(27) | 29.63 s | 4,138,816 B binary |
| `zig build-exe -O ReleaseFast` hello | 30.16 s | 4,135,256 B binary |
| `javac` fib(27) | 1.14 s | 515 B .class (JVM not included) |
| `javac` hello | 1.16 s | 405 B .class (JVM not included) |
| Rust hello, stripped | - | 337,208 B |
| `pmd` toolchain binary | - | 3,131,864 B |
| Node runtime binary (no per-program binary) | - | 126,879,696 B |
| Python runtime binary (no per-program binary) | - | 8,020,928 B |
| Clean toolchain build (`cargo build --release`, temp copy, no target/) | 40.8 s | - |

## Fair vector + agent harness (1.0.11, recorded 2026-12-12)

`benchmarks/fair_vector.py`: same algorithm/data/output, 1M f64,
10 passes, single thread, no ZoneMap/block skipping, SIMD for every
entry (Pmd AVX2 fused; C `-O2 -march=native`; Rust `-O
target-cpu=native`), best-of-5 including startup, shared VM:
Pmd native 7.7 ms, Rust 9.2 ms, C 17.5 ms. One run on a noisy host;
treat small gaps as ties and re-run before quoting.

`benchmarks/agent_harness.py`: 50 deterministic tasks, simulated
template agent (not an LLM): 50/50 success, 20 repair rounds,
6,422 token-proxy (chars/4, not provider tokens), 0.242 s total.
This validates the check/repair/run pipeline only. Real model
claims require a real model under fixed tasks and budgets.

## Native performance round (1.0.12, recorded 2026-12-12)

Same session, shared VM (noisy; medians varied widely between
repeats), best-of-9 including process startup, native x86_64 only,
workloads from `benchmarks/bench.py`, outputs checked:

| Workload | Before (1.0.11) | After (1.0.12) |
|---|---:|---:|
| fib(27) recursion | 5.14 ms | 3.57 ms |
| strings slice/concat/len/index x200k | 10.41 ms | 6.32 ms |
| json parse/get/stringify x200k | 130.03 ms | 74.24 ms |
| arrays create/set/get x200k (size 16) | 7.34 ms | 1.75 ms |

Before numbers are a single best-of-9 run at the start of the
session; after numbers are the best of three best-of-9 runs at the
end. The host was busy (JSON medians ranged 76-180 ms across
repeats), so treat the ratios as indicative, not exact, and do not
compare absolute values with earlier records on other hosts.

## Proof-pack HTTP load (1.0.13, recorded 2026-12-12)

`benchmarks/proof_pack.py --requests 2000 --concurrency 16` against
`pmd serve examples/proof_pack/api.pds` on a shared VM, loopback,
keep-alive, zero errors on every route:

| Route | req/s | p50 | p95 | p99 |
|---|---:|---:|---:|---:|
| `GET /api/items` (SQLite) | 1973.2 | 3.849 ms | 48.059 ms | 55.827 ms |
| `GET /api/hello` | 7984.6 | 1.632 ms | 3.973 ms | 6.443 ms |
| `GET /` (static) | 6606.9 | 1.762 ms | 4.346 ms | 20.586 ms |

Handlers run interpreted per request; the SQLite route opens the
database per request. Single-host loopback numbers on a noisy VM —
re-run before quoting. See `docs/PROOF_PACK.md`.

## Interpreter/native round (1.0.14, recorded 2026-12-12)

Focused same-session measurement on a shared VM: the 1.0.13 and
1.0.14 release toolchains built side by side, workloads from
`benchmarks/bench.py`, wall clock including process startup,
best of 9 runs interleaved old/new (startup: best of 20),
outputs asserted equal. Medians in parentheses. A full
`bench.py --quick --skip-http` run earlier in the session (before
the deferred-`out.last` change) showed a native-strings spike
(19.8 ms) that the interleaved re-measurement below does not
reproduce (6.4 -> 6.9 ms best, 7.5 -> 7.1 ms median) — shared-host
noise, not a code-path change: native strings/JSON/startup code
is unchanged in 1.0.14 apart from dead-`const_i64` elision
outside their loops.

| Workload | Interp 1.0.13 | Interp 1.0.14 | Native 1.0.13 | Native 1.0.14 |
|---|---:|---:|---:|---:|
| fib(27) recursion | 475.8 (489.1) | 195.7 (202.0) | 3.9 (4.1) | 3.6 (4.0) |
| strings slice/concat/len/index x200k | 79.3 (81.5) | 37.9 (38.6) | 6.4 (7.5) | 6.9 (7.1) |
| json parse/get/stringify x200k | 251.7 (258.8) | 209.6 (214.8) | 75.7 (78.1) | 76.3 (89.7) |
| vector arena 1M f64, 10 passes | 154.2 (162.4) | 100.8 (104.2) | 6.9 (7.4) | 6.9 (7.3) |
| arrays create/set/get x200k (size 16) | 70.3 (73.0) | 49.8 (53.4) | 1.9 (2.2) | 1.9 (2.1) |
| arrays scan get x100k (size 100k) | 14.4 (14.7) | 10.3 (10.7) | 0.7 (0.9) | 0.8 (0.9) |
| file write+read 44B x2000 | 36.3 (38.4) | 36.2 (37.1) | 30.5 (30.8) | 30.1 (30.5) |
| startup (print hello) | 1.5 (1.7) | 1.5 (1.7) | 0.2 (0.3) | 0.3 (0.3) |

Interpreter gains come from pooled slot buffers, no per-call
segment-name/call-stack allocation, segment-indexed dead-source
cache, borrowed argument lists, peeked operands, and deferred
`out.last` cloning. Native fib gains from dead-`const_i64`
elision and rax argument-list caching. Do not compare absolute
values with earlier records on other hosts.

## Interpreter/native round (1.0.15, recorded 2026-12-12)

Focused re-measurement for the 1.0.15 technical-review release
(includes the Windows PE REX.R `write_all` fix and the
fib/strings/JSON optimizations already in the tree): workloads
from `benchmarks/bench.py`, wall clock including process startup,
best of 9 runs (startup: best of 20), interpreter vs native
x86_64, outputs asserted equal. Shared VM (AMD EPYC 9D25, 4 vCPU
visible); medians in parentheses. A first identical round minutes
earlier showed a native-strings spike (10.5 ms best) that the
round below does not reproduce (6.1 ms) — shared-host noise, as
in the 1.0.14 record. Absolute values are not comparable with
earlier records on other hosts/sessions; within this round,
native beats the interpreter on every workload (fib ~79x,
arrays ~31x, vector ~15x, array scan ~17x, startup ~8x, strings
~6x, JSON ~2.7x).

| Workload | Interp 1.0.15 | Native 1.0.15 |
|---|---:|---:|
| fib(27) recursion | 197.7 (201.4) | 2.5 (2.6) |
| strings slice/concat/len/index x200k | 37.4 (38.7) | 6.1 (6.3) |
| json parse/get/stringify x200k | 205.2 (211.1) | 76.6 (77.7) |
| arrays create/set/get x200k (size 16) | 52.6 (53.6) | 1.7 (1.9) |
| arrays scan get x100k (size 100k) | 10.4 (10.6) | 0.6 (0.8) |
| vector arena 1M f64, 10 passes | 103.9 (108.3) | 6.8 (7.2) |
| startup (print hello) | 1.6 (1.9) | 0.2 (0.3) |

No cross-language or token/cost claim is made from this round:
it is a same-toolchain regression check. Token savings for AI
agents remain unproven (see `docs/LIMITATIONS.md`, PMD-008).

## Interpreter/native round (1.0.16, recorded 2026-12-12)

Regression gate for the 1.0.16 differential-testing / bounds-
evidence / telemetry release: interleaved before/after comparison
of the released 1.0.15 toolchain against the final 1.0.16
toolchain (`benchmarks/focused_compare.py`, alternating old/new
every repetition, outputs asserted identical), wall clock
including process startup, best of 15 runs (startup: best of 20),
medians in parentheses, shared VM. Absolute values are not
comparable with other sessions; differences under ~3% are noise.

| Workload | Interp 1.0.15 | Interp 1.0.16 | Native 1.0.15 | Native 1.0.16 |
|---|---:|---:|---:|---:|
| fib(27) recursion | 195.0 (200.0) | 191.8 (195.4) | 2.9 (3.0) | 2.6 (2.8) |
| strings slice/concat/len/index x200k | 37.3 (38.3) | 36.7 (37.2) | 6.2 (8.9) | 5.9 (8.4) |
| json parse/get/stringify x200k | 223.9 (226.5) | 200.6 (204.4) | 75.4 (87.8) | 75.3 (77.7) |
| vector arena 1M f64, 10 passes | 98.7 (102.1) | 79.9 (84.3) | 7.1 (7.3) | 6.6 (7.0) |
| arrays create/set/get x200k (size 16) | 51.1 (51.9) | 51.4 (52.5) | 1.8 (1.9) | 1.7 (1.9) |
| arrays scan get x100k (size 100k) | 10.1 (10.3) | 10.2 (10.5) | 0.7 (0.8) | 0.7 (0.8) |
| startup (print hello) | 1.4 (1.5) | 1.5 (1.6) | 0.3 (0.3) | 0.2 (0.3) |

No workload regressed beyond noise. Interpreter vector improved
~19% best (98.7 -> 79.9 ms): the f64 vector arithmetic/comparison
kernels now match the operator once outside the element loop, so
each kernel is a plain arithmetic map the compiler vectorizes.
Telemetry is const-generic: the normal interpreter
monomorphization contains no counting branch, so telemetry costs
nothing when off. Telemetry-on overhead, measured separately in
the same session (best/median of 9, startup included): fib(27)
+1.3%/+1.5%, strings x200k +1.3%/+0.7%, JSON x200k within noise.
Differential testing release verification: 10,000 seeded
programs (seed 20261212) plus 200 native x86_64 executions, all
passing. No cross-language claim is made from this round.

## Schedule hints + autotuning round (1.0.17, recorded 2026-12-13)

Same-session measurements on this shared VM (AMD EPYC 9D25, 4 vCPU
visible, AVX-512F+AVX2), release builds, outputs identical in
every comparison. Absolute numbers carry neighbor noise; small
differences are ties.

Focused regression gate, 1.0.16 vs 1.0.17 interleaved, best
(median) of 15 including startup, via `focused_compare.py`:

| Workload | Interp 1.0.16 | Interp 1.0.17 | Native 1.0.16 | Native 1.0.17 |
|---|---:|---:|---:|---:|
| fib(27) recursion | 193.8 (198.8) | 197.2 (203.1) | 2.8 (3.0) | 2.7 (2.8) |
| strings slice/concat/len/index x200k | 36.7 (37.7) | 37.6 (38.6) | 6.1 (6.4) | 6.2 (6.8) |
| json parse/get/stringify x200k | 204.7 (209.1) | 205.7 (208.3) | 76.3 (83.8) | 75.5 (79.8) |
| vector arena 1M f64, 10 passes | 81.4 (82.7) | 81.3 (85.3) | 7.2 (7.3) | 7.0 (7.2) |
| arrays create/set/get x200k (size 16) | 52.6 (53.6) | 51.5 (53.6) | 1.9 (2.2) | 1.8 (1.9) |
| arrays scan get x100k (size 100k) | 10.5 (13.3) | 10.4 (11.3) | 0.9 (1.1) | 0.7 (0.9) |
| startup (print hello) | 1.5 (1.8) | 1.8 (2.0) | 0.4 (0.5) | 0.3 (0.4) |

No workload regressed beyond noise (an early chunked
single-worker kernel cost ~5% on vector; the shipped kernel keeps
the whole-slice iterator-collect shape when one worker runs).
Default scheduling is unchanged, so this table is the
hints-off baseline.

Autotuner (`pmd autotune --no-cache`, 17 verified candidates per
size, tuning cost 534.7 ms total; median of 9 reps, 5 at 1M):

| Size | Baseline median | Best schedule | Best median | Spread | Speedup | Break-even runs |
|---:|---:|---|---:|---:|---:|---:|
| 4,096 | 0.016 ms | fusion=off | 0.011 ms | 0.000 ms | 1.46x | 108,967 |
| 65,536 | 0.255 ms | chunk=16384,workers=4 | 0.173 ms | 0.138 ms | 1.48x | 6,488 |
| 1,000,000 | 3.924 ms | chunk=16384,workers=4 | 1.241 ms | 4.874 ms | 3.16x | 200 |

Honest reading: at 4,096 elements the win is microseconds and
tuning never pays back for a one-off run (break-even ~109k runs);
the 1M spread is large on this shared host, so the 3.16x median
speedup is a noisy-host figure, not a guarantee. Every candidate
was verified against the scalar oracle before its timing counted.

End-to-end interpreter vector program (arena 1M f64, 10 passes,
best/median of 9 including startup): `--no-schedule` 82.6/87.9 ms,
`--schedule workers=2,chunk=16384` 69.5/74.4 ms,
`--schedule workers=4,chunk=16384` 60.8/80.0 ms — identical
output. Worker parallelism helps this workload; medians move
with neighbor load. Native code does not use worker hints.

## Versioned memory ownership round (1.0.18, recorded 2026-12-13)

Same-session measurements on this shared VM, release builds,
outputs identical in every comparison. Absolute numbers carry
neighbor noise; small differences are ties. Release verification:
`pmd difftest --seed 20261213 --count 10000 --native 200` passed
10,000/10,000 with 200 native x86_64 executions in 773 ms; 241
tests (229 previous + 12 new ownership tests).

Focused regression gate, 1.0.17 baseline built from source on the
same machine/toolchain vs 1.0.18, interleaved, best (median) of 15
including startup:

| Workload | Interp 1.0.17 | Interp 1.0.18 | Native 1.0.17 | Native 1.0.18 |
|---|---:|---:|---:|---:|
| fib(27) | 198.0 (203.5) | 198.5 (202.5) | 2.9 (3.0) | 2.6 (2.8) |
| strings x200k | 36.5 (37.1) | 37.7 (38.3) | 6.1 (6.3) | 6.1 (6.3) |
| json x200k | 209.8 (213.4) | 213.9 (218.6) | 77.1 (99.9) | 77.5 (84.0) |
| vector 1M f64, 10 passes | 80.0 (84.0) | 80.9 (85.1) | 7.3 (7.5) | 6.8 (7.2) |
| arrays create/set/get x200k | 52.4 (53.7) | 47.2 (48.9) | 1.9 (2.1) | 1.7 (2.0) |
| arrays scan x100k | 10.2 (10.5) | 10.3 (10.7) | 0.8 (0.9) | 0.6 (0.9) |
| startup | 1.6 (1.8) | 1.7 (1.9) | 0.3 (0.5) | 0.3 (0.4) |

No workload regressed beyond shared-host noise.

Ownership cost (best/median of 9 including startup, owned buffer
of 1000 f64, outputs identical in every comparison):

| Workload | Interpreter | Native |
|---|---:|---:|
| `own_snapshot` in loop x20,000 | 29.7 / 30.4 ms | 88.2 / 90.8 ms |
| plain `load_arena` loop x20,000 | 90.5 / 92.2 ms | 88.0 / 90.7 ms |
| `own_mutate` chain x2,000 | 38.8 / 43.1 ms | 2.2 / 2.5 ms |
| plain add chain x2,000 | 18.0 / 18.7 ms | 2.4 / 2.6 ms |

Honest reading: interpreter snapshot is cheaper than the plain
`load_arena` loop because cloning beats generating `seq_mod`
again; native snapshot ties. Interpreter mutation is about 2.1x
the plain add chain because every mutation clones the operand
vector — stated plainly, not hidden. Native mutation aliases the
installed vector slot (no clone) and ties the plain chain.

## Expanded SIMD operator fusion round (1.0.19, recorded 2026-12-13)

Same-session measurements on this shared VM (AMD EPYC 9D25,
4 vCPU, AVX2 + AVX-512F), release builds, native x86_64
binaries in a counted loop, interleaved best/median of 15
including startup, outputs identical in every variant.
1.0.18 baseline built from source on the same machine/toolchain.
Absolute numbers carry neighbor noise; small differences are
ties. Release verification: `pmd difftest --seed 20261213
--count 10000 --native 200` passed 10,000/10,000 with 200
native x86_64 executions in 756 ms; 246 tests (241 previous +
5 new fusion equivalence tests).

Median ms per program run (best in parentheses for 1.0.19):

| Pattern | Size (reps) | 1.0.19 fused | fusion=off | 1.0.18 |
|---|---:|---:|---:|---:|
| map-reduce (1 binop + reduce) | 4,096 (x2,000) | 1.8 (1.5) | 8.4 | 8.4 |
| chain3 + filter-reduce | 4,096 (x2,000) | 3.0 (2.8) | 34.6 | 9.4 |
| bare filter-reduce | 4,096 (x2,000) | 2.1 (1.9) | 13.1 | 16.3 |
| chain2 vector result | 4,096 (x2,000) | 13.4 (12.2) | 19.3 | 19.0 |
| standalone cmp/select/select_zero | 4,096 (x2,000) | 22.5 (21.5) | 22.5 | 29.2 |
| old chain2 filter-reduce | 4,096 (x2,000) | 2.4 (2.3) | 29.5 | 2.7 |
| map-reduce | 65,536 (x200) | 2.7 (2.2) | 13.7 | 13.8 |
| chain3 + filter-reduce | 65,536 (x200) | 4.6 (4.4) | 74.4 | 16.2 |
| bare filter-reduce | 65,536 (x200) | 3.2 (3.0) | 21.4 | 26.2 |
| chain2 vector result | 65,536 (x200) | 20.5 (20.1) | 30.3 | 30.7 |
| standalone cmp/select/select_zero | 65,536 (x200) | 38.5 (36.6) | 38.0 | 46.2 |
| old chain2 filter-reduce | 65,536 (x200) | 4.0 (3.8) | 44.8 | 4.2 |
| map-reduce | 1,000,000 (x20) | 13.2 (12.5) | 31.4 | 31.4 |
| chain3 + filter-reduce | 1,000,000 (x20) | 14.6 (14.3) | 122.3 | 35.0 |
| bare filter-reduce | 1,000,000 (x20) | 13.4 (12.4) | 43.7 | 50.0 |
| chain2 vector result | 1,000,000 (x20) | 43.5 (41.9) | 66.3 | 61.3 |
| standalone cmp/select/select_zero | 1,000,000 (x20) | 72.2 (69.5) | 71.9 | 85.9 |
| old chain2 filter-reduce | 1,000,000 (x20) | 14.3 (13.7) | 82.6 | 14.7 |

Honest reading: fusion-off is slow partly because every
intermediate allocates a fresh vector in the never-freeing
native bump allocator — avoiding those allocations and memory
passes is exactly what fusion is for, but the fusion-off
column is not a pure arithmetic comparison. Standalone
cmp/select ties fusion on/off (standalone AVX2 is width
dispatch, not fusion) and beats 1.0.18 by about 1.2-1.3x from
the new AVX2 emission. The pre-existing two-binop filter chain
ties 1.0.18 (already fused). Small sizes (16/64/256 elements,
best/median of 9) show no fusion regression: map-reduce at 16
elements 1.8/2.0 ms fused vs 4.2/4.6 fusion-off vs 4.5/4.9
1.0.18; bare filter-reduce 1.9/2.0 vs 6.7/6.9 vs 10.3/10.9.
AArch64 NEON and the interpreter are unchanged in 1.0.19.

Focused regression gate, 1.0.18 baseline vs 1.0.19,
interleaved, best (median) of 15 including startup:

| Workload | Interp 1.0.18 | Interp 1.0.19 | Native 1.0.18 | Native 1.0.19 |
|---|---:|---:|---:|---:|
| fib(27) | 195.3 (201.4) | 194.7 (202.3) | 2.9 (2.9) | 2.6 (2.8) |
| strings x200k | 36.8 (38.0) | 37.3 (37.9) | 6.1 (6.3) | 5.8 (6.3) |
| json x200k | 204.5 (208.2) | 206.6 (214.0) | 77.4 (81.1) | 76.9 (82.1) |
| vector 1M f64, 10 passes | 83.4 (89.0) | 83.3 (86.4) | 7.2 (7.6) | 7.0 (7.4) |
| arrays create/set/get x200k | 51.4 (52.2) | 52.0 (53.2) | 2.0 (2.1) | 1.7 (1.9) |
| arrays scan x100k | 10.5 (10.7) | 10.5 (10.9) | 0.8 (1.0) | 0.7 (0.9) |
| startup | 1.6 (1.8) | 1.7 (1.9) | 0.4 (0.4) | 0.3 (0.4) |

No workload regressed beyond shared-host noise.
## 1.0.20 linear-scan register allocation (2026-12-13)

Same-session, shared AMD EPYC VM, interleaved runs, outputs
identical. Native x86_64 scalar values allocated to r8..r11;
frame slot is the spill home; `PMD_REGALLOC=off` is the
frame-slot fallback.

Scalar kernel (3M loop iterations, 10 chained adds with reuse,
native, best/median of 21): 1.0.19 10.86/11.19 ms, 1.0.20
allocation off 10.93/11.15 ms, allocation on 10.10/10.25 ms
(~8% median faster). Without slot-store elision allocation was
a tie (11.05/11.24 ms) — the win comes from eliding stores
whose uses all stay in registers, published as measured.

Compile latency / code size (2,000-frame straight-line program,
best/median of 9): 1.0.19 7.28/7.68 ms, 176,136 bytes; 1.0.20
on 8.08/8.40 ms, 172,040 bytes (-2.3% code, ~+0.8 ms compile).

Focused regression gate vs 1.0.19 (best/median of 15, ms):

| Workload | Interp 1.0.19 | Interp 1.0.20 | Native 1.0.19 | Native 1.0.20 |
|---|---:|---:|---:|---:|
| fib(27) recursion | 194.5 (197.8) | 192.5 (200.5) | 2.9 (3.0) | 2.7 (2.8) |
| strings slice/concat/len/index x200k | 37.2 (37.9) | 37.6 (38.8) | 6.1 (6.4) | 5.9 (6.2) |
| json parse/get/stringify x200k | 213.4 (217.3) | 204.3 (207.0) | 75.7 (80.3) | 75.4 (77.4) |
| vector arena 1M f64, 10 passes | 79.9 (83.2) | 79.1 (82.6) | 7.2 (7.4) | 6.8 (7.3) |
| arrays create/set/get x200k (size 16) | 51.2 (51.6) | 51.5 (52.7) | 1.9 (2.0) | 1.7 (1.8) |
| arrays scan get x100k (size 100k) | 10.1 (10.4) | 10.3 (10.5) | 0.7 (0.8) | 0.6 (0.7) |
| startup (print hello) | 1.6 (1.7) | 1.6 (1.7) | 0.3 (0.4) | 0.2 (0.3) |

No workload regressed beyond shared-host noise. Verification:
difftest seed 20261213, 10,000/10,000 + 400 native, 995 ms;
251 tests.

## 1.0.21 ZoneMap block skipping (2026-12-13)

Same-session, shared AMD EPYC VM, outputs identical in every row.
Interpreter end-to-end (median/best of 9 including startup, arena
buffer loaded once, filter-reduce pattern repeated in a loop;
`PMD_ZONEMAP=off` is the unfused cmp/select_zero/reduce_sum path):

| Workload | ZoneMap on | Off | Ratio |
|---|---:|---:|---:|
| sorted 1M, thr 990000 (1% match) x200 | 12.6 (12.3) | 510.3 (497.3) | 40.6x |
| sorted 1M, thr 500000 (50% match) x200 | 149.4 (147.0) | 504.1 (490.5) | 3.4x |
| sorted 1M, thr -1 (100% match) x200 | 291.9 (285.4) | 508.3 (487.9) | 1.7x |
| seq_mod 100 1M, thr 90 (no block skippable) x200 | 295.0 (288.5) | 512.5 (499.3) | 1.7x |
| sorted 65536, thr 65000 x2000 | 6.0 (5.8) | 299.0 (294.5) | 49.9x |
| sorted 1M, thr 990000 x1 (includes metadata build) | 9.4 (9.0) | 15.9 (15.4) | 1.7x |

Attribution, stated plainly: the no-skip rows still gain because
the pattern executes as one fused pass instead of three passes
with two intermediate vector allocations. Skipping itself is what
the 1%-selectivity rows measure. Host-kernel measurement (1M
elements, median of 15): metadata build 1.1-2.1 ms; sorted 1%
selectivity skips 966/977 blocks; unsorted random data skips 0/977
blocks at any threshold and the kernel measured 1.41 ms vs 1.16 ms
for a plain single-pass scan (about 0.82x) in one session — on
random data the metadata does not pay, it only costs the build
plus per-block checks. The interpreter pattern still wins
end-to-end there because of the fused pass, not the metadata.

Focused regression gate vs 1.0.20 (baseline built from source on
the same machine/toolchain, interleaved, best/median of 15, ms):

| Workload | Interp 1.0.20 | Interp 1.0.21 | Native 1.0.20 | Native 1.0.21 |
|---|---:|---:|---:|---:|
| fib(27) recursion | 194.8 (197.8) | 197.1 (201.6) | 2.9 (2.9) | 2.6 (2.7) |
| strings slice/concat/len/index x200k | 36.7 (37.4) | 37.3 (37.8) | 6.1 (6.3) | 5.9 (6.2) |
| json parse/get/stringify x200k | 210.1 (216.2) | 208.9 (211.2) | 75.9 (91.2) | 75.8 (80.6) |
| vector arena 1M f64, 10 passes | 78.3 (84.7) | 77.9 (83.7) | 7.1 (7.4) | 6.7 (7.1) |
| arrays create/set/get x200k (size 16) | 50.8 (52.6) | 47.3 (47.9) | 1.8 (2.0) | 1.7 (1.8) |
| arrays scan get x100k (size 100k) | 10.3 (10.7) | 10.3 (10.5) | 0.7 (0.9) | 0.6 (0.7) |
| startup (print hello) | 1.6 (1.7) | 1.7 (1.8) | 0.3 (0.4) | 0.3 (0.3) |

No workload regressed beyond shared-host noise. Verification:
difftest seed 20261213, 10,000/10,000 + 200 native, 842 ms;
258 tests.

## 1.0.22 Columnar execution (2026-12-13)

Same-session, shared AMD EPYC VM, host-kernel measurement
(`cargo run --release --example columnar_bench`, median of 15
repetitions at 1M rows, 51 below). Rows are four-column JSON
objects (`id`, `x`, `name`, `active`); the row baseline is the
built-in row-wise scan over the same JSON values
(`PMD_COLUMNAR=off` path), not an external engine. Outputs
identical in every row. "Query ratio" excludes conversion;
"first-query ratio" includes it, which is the honest number for
one-shot use:

| Workload | Convert ms | Columnar query ms | Row query ms | Query ratio | First-query ratio (incl. convert) | Blocks skipped |
|---|---:|---:|---:|---:|---:|---:|
| sorted 1M rows, x>990000 sum(x) (~1% match) | 155.968 | 0.017 | 30.039 | 1797.13x | 0.19x | 966/977 |
| sorted 1M rows, x>500000 sum(x) (~50% match) | 157.560 | 0.722 | 35.415 | 49.05x | 0.22x | 488/977 |
| unsorted 1M rows, x>990000 sum(x) (~1% match) | 159.567 | 1.441 | 30.372 | 21.08x | 0.19x | 0/977 |
| unsorted 1M rows, x>500000 sum(x) (~50% match) | 161.937 | 1.430 | 38.944 | 27.24x | 0.24x | 0/977 |
| sorted 65536 rows, x>65000 sum(x) | 9.328 | 0.002 | 1.084 | 672.26x | 0.12x | 63/64 |
| unsorted 100 rows, x>50 sum(x) (small) | 0.028 | 0.000 | 0.001 | 3.74x | 0.03x | 0/1 |
| unsorted 1M rows, name==user42 count | - | 4.503 | 18.321 | 4.07x | - | 0/977 |
| typed i64 sorted 1M, n>990000 sum(n) | - | 0.099 | - | - | - | - |

Attribution, stated plainly: conversion dominates. Building the
table from 1M JSON row objects costs about 156-162 ms, so a
single query on fresh data loses to the row scan by about 5x;
the table breaks even after roughly 5 repeated queries at 1M
rows and never pays at 100 rows. The large query ratios combine
three effects: zone-map block skipping on sorted data
(966/977 blocks at 1% selectivity), the branchless zone-map
kernel reused when filter and sum share a no-null f64 column,
and simply not walking JSON objects per row. Unsorted data
skips nothing and still gains from the latter two. Queries
outside the branchless shape (dictionary string filter above,
4.5 ms) run the generic batched scan and gain less. These are
ratios against Pmd's own row scan over parsed JSON, not against
a dedicated columnar database.

Focused regression gate vs 1.0.21 (baseline built from source on
the same machine/toolchain, interleaved, best/median of 15, ms):

| Workload | Interp 1.0.21 | Interp columnar | Native 1.0.21 | Native columnar |
|---|---:|---:|---:|---:|
| fib(27) recursion | 202.1 (207.9) | 200.2 (207.7) | 2.9 (3.1) | 2.7 (2.8) |
| strings slice/concat/len/index x200k | 38.1 (38.9) | 38.5 (39.2) | 6.3 (6.5) | 6.1 (6.4) |
| json parse/get/stringify x200k | 215.0 (221.1) | 213.0 (216.4) | 75.4 (80.1) | 78.2 (84.3) |
| vector arena 1M f64, 10 passes | 81.8 (84.9) | 83.3 (100.3) | 7.3 (7.6) | 7.0 (7.3) |
| arrays create/set/get x200k (size 16) | 48.0 (49.1) | 47.9 (49.9) | 2.0 (2.1) | 1.7 (1.9) |
| arrays scan get x100k (size 100k) | 10.2 (10.9) | 10.5 (10.8) | 0.9 (0.9) | 0.7 (0.8) |
| startup (print hello) | 1.6 (1.8) | 1.7 (1.9) | 0.3 (0.4) | 0.3 (0.3) |

No workload regressed beyond shared-host noise (the vector
median is one noisy sample; best-of-15 is in line). Verification:
difftest seed 20261213, 10,000/10,000 + 200 native, 864 ms;
265 tests.
## 1.0.23 Formal soundness verification cost (2026-12-13)

Same-session, shared AMD EPYC VM, host-kernel measurement
(`cargo run --release --example formal_bench`, median of 51
repetitions below 50k frames, 15 at 100k frames). Programs are
core-fragment shapes: a straight-line `add_i` chain and a
jump-heavy shape (a dominated jump over a print every three
frames, so the dominance premise has many jump edges).
"Verify" is the general verifier on the same program;
"assess" is prove + independent check, the `pmd formal` /
MCP `formal` / certificate `formalEvidence` path. The 358
progress cases cost about 5.3 ms on first use per process and
are cached afterwards, so they are not in the per-program
numbers below.

| Workload | Verify ms | Prove ms | Check ms | Assess ms | Reference eval ms |
|---|---:|---:|---:|---:|---:|
| chain, 100 frames | 0.004 | 0.065 | 0.055 | 0.195 | 0.007 |
| chain, 10,000 frames | 1.210 | 5.478 | 3.906 | 9.473 | 0.573 |
| chain, 100,000 frames | 9.261 | 52.512 | 41.307 | 92.728 | 5.931 |
| jump-heavy, 10,003 frames | 0.361 | 6.299 | 5.215 | 11.451 | 0.742 |
| jump-heavy, 100,003 frames | 3.686 | 65.704 | 55.069 | 120.307 | 7.472 |

Attribution, stated plainly: formal assessment costs roughly
1 microsecond per frame — about an order of magnitude more
than the general verifier on the same program — because it
builds a per-frame derivation, seals it, and then re-derives
every premise in a separate checker pass. That is a
compile-time/CI cost only: nothing is added to program
execution, native or interpreted, and the certificate path
pays it once per certification. The dominance premise is a
single `O(frames log jumps)` sweep in both prover and checker,
so the jump-heavy shape costs only about 1.3x the chain at the
same frame count rather than growing quadratically.

Focused regression gate vs 1.0.22 (baseline built from source on
the same machine/toolchain, interleaved, best/median of 15, ms;
outputs asserted identical by the harness):

| Workload | Interp 1.0.22 | Interp 1.0.23 | Native 1.0.22 | Native 1.0.23 |
|---|---:|---:|---:|---:|
| fib(27) recursion | 200.3 (204.5) | 200.9 (205.3) | 2.9 (3.0) | 2.7 (2.8) |
| strings slice/concat/len/index x200k | 39.0 (39.9) | 38.3 (39.3) | 6.2 (6.4) | 6.0 (6.5) |
| json parse/get/stringify x200k | 218.1 (221.5) | 210.0 (214.4) | 76.9 (91.3) | 75.1 (77.1) |
| vector arena 1M f64, 10 passes | 80.9 (85.6) | 80.8 (84.9) | 7.2 (7.4) | 7.0 (7.2) |
| arrays create/set/get x200k (size 16) | 47.8 (48.9) | 48.6 (49.4) | 1.9 (2.0) | 1.8 (1.8) |
| arrays scan get x100k (size 100k) | 10.2 (10.8) | 10.3 (10.8) | 0.8 (0.9) | 0.7 (0.8) |
| startup (print hello) | 1.6 (1.7) | 1.7 (1.9) | 0.3 (0.4) | 0.2 (0.3) |

No workload regressed beyond shared-host noise; formal
verification adds no run-time cost to either engine.
Verification: difftest seed 20261213, 10,000/10,000 + 200
native, 759 ms; 273 tests.
## 1.0.24 Application-hardening fixes (2026-12-13)

Three defects found by building the complete applications in
`examples/apps/` (REST+SQLite web app, CLI/JSON/FFI tools,
data pipeline) are fixed: native x86_64 host-effect opcodes
inside functions segfaulted at even call depths (segment
stack alignment), interpreter stdout was lost/reordered
across runtime errors, FFI `exit`, and FFI `write` (now
streamed per line), and ZoneMap site detection dropped
prunable sites after a derived-vector filter-reduce
(constant-pool indices were treated as frame references).

ZoneMap repro (sorted arena 0..262143, ZoneMap
filter-reduce followed by a derived-vector filter-reduce;
whole CLI invocation, best/median of 15, shared VM): the
site is now reported by `pmd zonemap` and skipping runs
7.0 (7.7) ms vs 8.2 (8.5) ms with `PMD_ZONEMAP=off`, with
bit-identical output. Before the fix no site was reported
for this order and on/off timings were equal.

Acceptance suites on 1.0.24 (independent Python oracles,
interpreter + native parity): rest_tasks 62/62 checks,
cli_tools 60 cases / 417 checks, pipeline 76/76 checks.

Focused regression gate vs 1.0.23 (baseline built from
source on the same machine/toolchain, interleaved,
best/median of 15, ms; outputs asserted identical by the
harness). An early 1.0.24 build regressed the interpreter
arrays workload by about 14% (code-layout shift); the
dead-source take check now uses a bitmap instead of a hash
set, which recovered it, and the gate below is the final
build:

| Workload | Interp 1.0.23 | Interp 1.0.24 | Native 1.0.23 | Native 1.0.24 |
|---|---:|---:|---:|---:|
| fib(27) recursion | 197.6 (202.6) | 196.4 (201.8) | 2.8 (2.9) | 2.7 (2.8) |
| strings slice/concat/len/index x200k | 37.5 (38.8) | 37.0 (38.5) | 6.0 (6.3) | 6.0 (6.8) |
| json parse/get/stringify x200k | 208.5 (214.4) | 204.7 (207.8) | 75.6 (78.5) | 76.4 (79.5) |
| vector arena 1M f64, 10 passes | 79.7 (85.3) | 80.1 (85.2) | 7.2 (7.3) | 6.9 (7.2) |
| arrays create/set/get x200k (size 16) | 47.2 (48.3) | 46.6 (47.7) | 1.8 (1.9) | 1.7 (1.8) |
| arrays scan get x100k (size 100k) | 10.2 (10.3) | 10.1 (10.3) | 0.7 (0.8) | 0.6 (0.7) |
| startup (print hello) | 1.6 (1.7) | 1.7 (1.8) | 0.3 (0.4) | 0.2 (0.3) |

No workload regressed beyond shared-host noise.
Verification: difftest seed 20261213, 10,000/10,000 + 200
native, 731 ms; 279 tests.

## 1.0.25 Repair hardening and static SQLite (2026-12-13)

Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity); SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds; AArch64 glibc asset; kv_store and repair_lab example apps; version-consistency audit gate; 285 tests, MCP 22 tools, 116 opcodes. Repair corpus: 54/54 (48 broken programs + 6 MCP
parity, oracle-judged; 38/48 before the new auto-apply rules).
Focused regression gate vs the 1.0.24 glibc release binary
(same machine, interleaved best/median of 15, outputs asserted
identical): fib interp 200.5 (204.4) -> 200.9 (203.8) ms,
strings 37.0 (38.2) -> 36.8 (38.1), JSON 203.7 (206.3) ->
204.3 (206.1), vector 80.4 (83.1) -> 79.4 (82.7), arrays
create 47.2 (48.4) -> 46.9 (48.2), arrays scan 10.1 (10.7) ->
10.3 (10.8), startup 1.6 (1.8) -> 1.7 (1.9); native equal or
faster on every workload. An early build regressed JSON
interpreter about 8% by code-layout shift; marking the
diagnostic classifier `#[cold]` restored parity. Musl static
binary grows about 1.4 MB from the SQLite amalgamation and
runs `examples/sqlite.pds` plus the kv_store acceptance suite;
FFI still fails there with the documented dlopen limitation.
Difftest 10,000/10,000 + 200 native; 285 tests.

## 1.0.26 Correctness fixes (2026-12-13)

Repair capability policy from the assembled program, native
frame stack sized from declared call depth, MCP run partial
stdout, JSON -0 sign, arena seq_mod validation, suggest-only
number-to-path/SQL conversions, packaged-asset audit;
293 tests, MCP 22 tools, 116 opcodes. Focused regression gate
vs the 1.0.25 glibc release binary (same machine, interleaved
best/median of 25, outputs asserted identical; new binary
built with PMD_STATIC_SQLITE=1 like the release assets):

| Workload | Interp 1.0.25 | Interp 1.0.26 | Native 1.0.25 | Native 1.0.26 |
|---|---:|---:|---:|---:|
| fib(27) recursion | 199.0 (205.5) | 199.7 (205.3) | 2.9 (3.1) | 2.7 (2.9) |
| strings slice/concat/len/index x200k | 37.9 (39.0) | 37.5 (38.6) | 6.1 (8.1) | 6.1 (7.6) |
| json parse/get/stringify x200k | 200.8 (205.7) | 204.9 (209.8) | 75.6 (82.2) | 77.0 (80.6) |
| vector arena 1M f64, 10 passes | 81.3 (85.4) | 79.4 (83.3) | 7.2 (7.4) | 6.8 (7.2) |
| arrays create/set/get x200k (size 16) | 47.9 (50.0) | 47.6 (49.0) | 1.9 (2.1) | 1.8 (1.9) |
| arrays scan get x100k (size 100k) | 10.4 (10.8) | 10.5 (10.9) | 0.7 (0.9) | 0.7 (0.8) |
| startup (print hello) | 1.9 (2.1) | 1.9 (2.1) | 0.3 (0.5) | 0.3 (0.4) |

JSON interpreter measured about 2% slower in this gate
(best and median); the baseline itself varied 198-208 ms
across sessions on this shared host, and every other
workload was equal or faster, so this is within shared-host
noise rather than a measured regression. Cold-marking the
new repair/MCP helpers recovered most of an earlier ~5%
JSON code-layout shift. Native startup includes the extra
frame-stack mmap and did not regress. Difftest seed
20261213: 10,000/10,000 + 200 native, 751 ms; 293 tests.

## 1.0.27 AI agent extensions (2026-12-14)

Packaging-only release for the language core (skill/plugins/
editor extension, MCP tool annotations, scaffold agent files);
no opcode or runtime change. Focused regression gate vs the
1.0.26 static release binary (same machine, interleaved
best/median of 9, outputs asserted identical):

| Workload | Interp 1.0.26 | Interp 1.0.27 | Native 1.0.26 | Native 1.0.27 |
|---|---:|---:|---:|---:|
| fib(27) recursion | 205.4 (206.7) | 201.4 (206.1) | 3.0 (3.1) | 2.8 (2.9) |
| strings slice/concat/len/index x200k | 38.2 (38.4) | 38.3 (38.9) | 6.2 (6.7) | 6.1 (6.3) |
| json parse/get/stringify x200k | 208.2 (210.4) | 205.1 (210.4) | 77.7 (106.8) | 77.2 (78.9) |
| vector arena 1M f64, 10 passes | 79.9 (91.2) | 79.6 (81.7) | 7.2 (7.4) | 7.0 (7.1) |
| arrays create/set/get x200k (size 16) | 47.6 (49.0) | 48.0 (48.8) | 1.9 (2.0) | 1.8 (1.8) |
| arrays scan get x100k (size 100k) | 10.4 (10.7) | 10.3 (10.5) | 0.7 (0.9) | 0.7 (0.8) |
| startup (print hello) | 1.8 (1.9) | 1.7 (1.9) | 0.4 (0.4) | 0.3 (0.3) |

No workload regressed beyond shared-host noise. Difftest seed
20261214: 10,000/10,000 + 200 native, 844 ms; 301 tests.
