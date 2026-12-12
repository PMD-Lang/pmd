# Pmd 1.0.2 benchmark results

Recorded run: 2026-12-12, one complete run of
[`bench.py`](./bench.py) (`python3 benchmarks/bench.py`, 2m15s wall
including the toolchain rebuild and the clean-build measurement).
The binary measured reported `pmd 1.0.1` because it was built from the
tree immediately before the 1.0.2 version bump; the benchmarked code is
the 1.0.2 release code. Re-running `bench.py` on another machine (or a
quieter one) will produce different absolute numbers.

## Machine and method

- Machine: AMD EPYC 9D25 126-Core Processor (4 vCPU visible to this VM,
  ~1.5 GHz reported), 7.8 GiB RAM, Ubuntu 24.04.5 LTS, x86_64,
  kernel 7.0.0-56-generic. This is a shared VM: other work was running
  concurrently during the recorded run, so absolute times carry noise
  even at best-of-N. Treat small differences (<~20%) as ties.
- Toolchain: pmd 1.0.1 (pre-bump build, see above), rustc 1.100.1
  (`~/.cargo/bin`), Node v24.22.1, Python 3.12.3, gcc 13.3.0 /
  clang 23.1.8 present but not benchmarked. **Go was not measured: no
  `go` binary exists on this machine.**
- Method: wall clock **including process startup**, best of 5 runs
  (startup row: best of 20; compile times: best of 3; HTTP: best of
  3 rounds × 2000 requests). Every implementation of a workload must
  produce identical output (float formatting normalized) or the script
  aborts, so timings are never compared across different results.
- `bench.py` rebuilds the release toolchain first if the binary is
  missing or older than `src/`/`runtime/`/`Cargo.toml`. In the recorded
  run that incremental rebuild took 27.0 s before measuring.
- File I/O ran in a temp directory on tmpfs, not on physical disk.

## Pmd interpreter vs AOT native

Best of 5, ms, startup included (startup row best of 20).

| Workload | Interpreter | Native | Native speedup |
|---|---:|---:|---:|
| fib(27) recursion | 457.0 | 20.4 | 22.4x |
| strings slice/concat/len/index x200k | 105.7 | 9.9 | 10.7x |
| json parse/get/stringify x200k | 501.0 | 234.4 | 2.1x |
| vector arena 1M f64, 10 passes | 154.0 | 84.2 | 1.8x |
| arrays create/set/get x200k (size 16) | 71.0 | 9.6 | 7.4x |
| arrays scan get x100k (size 100k) | 2508.5 | 0.8 | 2978.0x |
| file write+read 44B x2000 | 35.1 | 81.1 | 0.4x |
| startup (print hello) | 1.5 | 0.2 | 6.7x |

Honest readings:

- Native wins big on recursion, strings, and small-array churn, and
  modestly on JSON and vectors.
- **Native loses on file I/O**: 81.1 ms vs the interpreter's 35.1 ms
  for 2000 write+read round-trips of a 44-byte file on tmpfs (0.4x).
  The native runtime's file path is slower per call here; the cause
  was not profiled in this run.
- The array-scan row exposes an interpreter weakness, not a native
  triumph: scanning a 100k-element array with `array_i64_get` takes
  the interpreter 2.5 s (scaling probes are consistent with the array
  value being copied on each get), while native code does the same
  scan in 0.8 ms. Anyone running large-array scans should use native
  builds; the interpreter is ~66x slower than even Python here
  (37.8 ms, startup included).

## Cross-language, same workload

Best of 5, ms, startup included (startup row best of 20). Rust is
`rustc -O`, single file, no crates.

| Workload | Pmd interp | Pmd native | Rust -O | Node | Python |
|---|---:|---:|---:|---:|---:|
| fib(27) recursion | 457.0 | 20.4 | 2.4 | 82.9 | 59.0 |
| strings slice/concat/len/index x200k | 105.7 | 9.9 | 22.7 | 99.1 | 109.4 |
| json parse/get/stringify x200k | 501.0 | 234.4 | 61.1 | 263.7 | 1345.4 |
| vector arena 1M f64, 10 passes | 154.0 | 84.2 | 10.8 | 226.2 | 1478.6 |
| arrays create/set/get x200k (size 16) | 71.0 | 9.6 | 1.9 | 103.3 | 105.1 |
| arrays scan get x100k (size 100k) | 2508.5 | 0.8 | 1.5 | 100.5 | 37.8 |
| startup (print hello) | 1.5 | 0.2 | 1.0 | 77.5 | 24.7 |

Where Pmd loses, stated plainly:

- **Rust beats Pmd native** on fib (2.4 vs 20.4 ms, ~8.5x), vector
  (10.8 vs 84.2 ms, ~7.8x), small-array churn (1.9 vs 9.6 ms, ~5x),
  and JSON (see caveat below). Pmd native beats this Rust code on
  strings (9.9 vs 22.7 ms), array scan (0.8 vs 1.5 ms, within noise
  territory at this scale), and startup (0.2 vs 1.0 ms).
- **Startup dominates the Node and Python columns.** Node startup
  alone is 77.5 ms on this VM, so e.g. Node's fib row (82.9 ms)
  implies only ~5 ms of actual fib work — faster than Pmd native's
  20.4 ms total. Subtracting the startup row is only approximate
  (JIT warmup differs per workload), but do not read the Node/Python
  columns as pure compute speed. The same applies in Pmd's favor on
  rows where the work itself is a few ms.
- Python (pure loops, no NumPy) is far behind on vector and JSON, and
  its fib (59.0 ms including 24.7 ms startup) beats the Pmd
  interpreter (457.0 ms) by a wide margin while losing to Pmd native.
- The Pmd interpreter is the slowest entry in every row except
  startup and strings (where it roughly ties Node/Python totals).
  It is a correctness/reference runtime, not a performance one.
- **Rust JSON caveat:** Rust std has no JSON and no serde was used;
  the Rust entry is a hand-rolled minimal parser/stringifier for this
  one fixed document shape. It does strictly less work than a general
  JSON library, so 61.1 ms is not a like-for-like library comparison.
  Node's `JSON.parse`/`stringify` (263.7 ms total, ~186 ms after
  startup) is the closest general-purpose comparison, and Pmd native
  (234.4 ms) is in the same range; Python's `json` module is much
  slower on this micro-document.
- Go: **not measured** (not installed on this machine).

## Pmd Web HTTP

`pmd serve` on the scaffolded `--web` project (handler written in Pmd,
interpreted per request), Python `http.client`, **single keep-alive
connection, sequential requests**, loopback. Best of 3 rounds × 2000
requests. Server per-request log lines went to /dev/null.

| Path | req/s | p50 (ms) | p99 (ms) | body bytes |
|---|---:|---:|---:|---:|
| GET /api/hello | 2948 | 0.290 | 0.938 | 48 |
| GET /health | 9306 | 0.088 | 0.300 | 34 |
| GET / | 3249 | 0.232 | 1.186 | 769 |

This measures per-request latency through a Python client on one
connection, not maximum server throughput under concurrency: the
client, the single connection, and loopback are all part of the
number. `/health` is served by the host runtime; `/api/hello` runs
the Pmd handler (JSON construction included) on every request.

## Verifier scaling

`pmd check` on generated add-chain programs (`%vN = add_i %vN-1 %one`),
best of 5, process startup and source parsing included.

| Frames | Source bytes | Check (ms) | frames/s |
|---:|---:|---:|---:|
| 1,000 | 24,773 | 2.5 | 403,250 |
| 10,000 | 267,769 | 14.5 | 687,566 |
| 100,000 | 2,877,765 | 246.2 | 406,178 |

Roughly 0.4–0.7M frames/s end-to-end on this VM. The 100k row was
slower per frame than the 10k row in this run; with concurrent load
on the VM we do not claim exact linearity from these three points.

## Compile time and binary size

Compile times best of 3. Pmd native binaries are static ELF64 with no
libc; programs that use the string/JSON/file runtime embed it
(hello = 98,312 B), scalar-only programs do not (fib = 8,200 B).

| Item | Time | Size |
|---|---:|---:|
| `pmd build --target x86_64` fib(27) | 1.8 ms | 8,200 B native binary |
| `pmd build --target x86_64` hello (strings) | 2.5 ms | 98,312 B native binary |
| `rustc -O` fib(27) | 0.12 s | 4,493,088 B binary |
| `rustc -O` hello | 0.09 s | 4,492,336 B binary |
| Rust hello, stripped | - | 337,208 B |
| `pmd` toolchain binary | - | 2,423,240 B |
| Node runtime binary (no per-program binary) | - | 126,879,696 B |
| Python runtime binary (no per-program binary) | - | 8,020,928 B |
| Clean toolchain build (`cargo build --release`, temp copy, no target/) | 41.9 s | - |

`pmd build` compiles a small program to native code in ~2 ms, roughly
50x faster than `rustc -O` on the equivalent single file here, and
the output binary is far smaller than an unstripped Rust binary
(stripped Rust hello is still ~3.4x the Pmd string-runtime binary
and ~41x the scalar-only one). Building the Pmd toolchain itself
from clean takes 41.9 s on this VM.

## Limitations

- One shared, concurrently loaded VM; 4 vCPU visible, CPU quota and
  neighbor noise unknown. Absolute numbers will move on other
  hardware; a `--quick` run earlier the same day differed by up to
  ~2x on some rows (e.g. Node vector, verifier 100k).
- Best-of-N with startup included favors low-variance, fast-starting
  runtimes and hides tail behavior except in the HTTP p99 column.
- Micro-workloads: one small JSON document, one string shape, one
  vector kernel, tiny files on tmpfs. They do not predict large
  documents, real disk I/O, or multi-threaded throughput (all
  workloads here are single-threaded).
- Rust JSON is hand-rolled for the fixed document (see above);
  Python vector is a pure-Python loop (NumPy would change that row
  completely); Node numbers include JIT warmup inside a short process.
- HTTP is single-connection sequential loopback through a Python
  client; no concurrency, TLS, or network latency is measured.
- Go was not measured because it is not installed on this machine.

## Reproduce

```sh
python3 benchmarks/bench.py            # full suite, builds release if stale
python3 benchmarks/bench.py --quick    # best of 3, smaller HTTP sample
```
