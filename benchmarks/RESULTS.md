# Pmd 1.0.5 benchmark results

Recorded run: 2026-12-12, one complete run of
[`bench.py`](./bench.py) (`python3 benchmarks/bench.py`), after the
second round of 1.0.5 optimizations (stack-allocated argument
lists, direct HTTP handler call, `rep movsb` array copy, vector
loop unroll; see "What changed in 1.0.5" below). This is the
official 1.0.5 record: the suite measures the same workloads
across 11 languages (Pmd, Rust, Go, C, C++, Java, Zig, Node, Deno,
Bun, Python). Re-running `bench.py` on another machine (or a
quieter one) will produce different absolute numbers.

## Machine and method

- Machine: AMD EPYC 9D25, 4 vCPU visible to this VM, 7.8 GiB RAM,
  Ubuntu 24.04.5 LTS, x86_64, kernel 7.0.0-56-generic. This is a
  shared VM, so absolute times carry neighbor noise even at
  best-of-N. Treat small differences (<~20%) as ties. The
  vector and strings rows in particular move between runs with
  shared memory-bandwidth/CPU contention, so do not quote them to
  more precision than that.
- Toolchain versions measured: Pmd 1.0.5 (interpreter and AOT
  native), rustc 1.100.1 (`rustc -O`, single file, no crates),
  Go 1.27.5 (`go build`, stdlib `encoding/json`), gcc/g++ 13.3.0
  (`-O2`), Java OpenJDK 25.0.5.1 (`javac` + `java`), Zig 0.17.1
  (`zig build-exe -O ReleaseFast`, `std.json`), Node v24.22.1,
  Deno 2.9.9 (`--quiet -A`), Bun 1.4.4, Python 3.12.3.
- Method: wall clock **including process startup**, best of 5 runs
  (startup row: best of 20; compile times: best of 3; HTTP: best of
  3 rounds × 2000 requests). Every implementation of a workload
  must produce identical output (float formatting normalized) or
  the script aborts, so timings are never compared across
  different results.
- File I/O ran in a temp directory on tmpfs, not on physical disk.
  Deno's file workload uses `Deno.writeTextFileSync` /
  `Deno.readTextFileSync`. Java timings include JVM startup and
  JIT warmup inside the short process, as do Node/Deno/Bun.

## Cross-language, same workload

Best of 5, ms, startup included (startup row best of 20). Lower is
better.

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) recursion | 457.0 | 4.9 | 2.1 | 4.2 | 1.3 | 1.5 | 36.2 | 1.9 | 87.1 | 26.6 | 9.8 | 59.6 |
| strings slice/concat/len/index x200k | 109.8 | 20.9 | 22.5 | 8.2 | 6.9 | 13.2 | 108.8 | 7.8 | 97.6 | 53.8 | 11.3 | 112.0 |
| json parse/get/stringify x200k | 490.2 | 202.7 | 61.2 | 1094.6 | 77.8 | 78.7 | 306.5 | 744.5 | 259.5 | 182.0 | 81.3 | 1328.2 |
| vector arena 1M f64, 10 passes | 142.7 | 90.7 | 11.3 | 21.7 | 16.7 | 19.1 | 94.9 | 8.8 | 110.5 | 70.9 | 27.8 | 1281.3 |
| arrays create/set/get x200k (size 16) | 61.9 | 11.7 | 1.9 | 3.4 | 3.4 | 5.7 | 55.2 | 6.4 | 106.4 | 56.7 | 20.4 | 84.7 |
| arrays scan get x100k (size 100k) | 17.2 | 1.0 | 1.1 | 2.7 | 1.4 | 2.6 | 36.1 | 1.1 | 87.0 | 41.1 | 10.0 | 39.1 |
| file write+read 44B x2000 | 38.0 | 30.2 | 31.3 | 53.2 | 34.1 | 33.1 | 127.5 | 28.7 | 118.4 | 85.7 | 37.4 | 93.9 |
| startup (print hello) | 1.5 | 0.2 | 1.2 | 2.0 | 0.8 | 0.8 | 31.7 | 0.6 | 78.3 | 22.2 | 5.1 | 24.2 |

Where Pmd native wins and loses, stated plainly:

- **Fastest in the table** on startup (0.2 ms) and array scan
  (1.0 ms; Rust and Zig at 1.1 ms are within noise).
- **File write+read** (30.2 ms): just behind Zig (28.7), ahead of
  Rust (31.3), C++ (33.1), C (34.1), Bun (37.4), and Go (53.2).
  The Zig/Rust/C++/C gaps are within shared-VM noise; the Go gap
  is not.
- **Fib** (4.9 ms): loses to C (1.3), C++ (1.5), Zig (1.9), Rust
  (2.1), and Go (4.2); beats Bun (9.8), Deno (26.6), Java (36.2),
  Python (59.6), and Node (87.1).
- **Strings** (20.9 ms): beats Java (108.8), Node (97.6), Deno
  (53.8), and Python (112.0), ties Rust (22.5), and loses to
  Go (8.2), C (6.9), Zig (7.8), C++ (13.2), and Bun (11.3). This
  row moves a lot between runs on the shared VM.
- **Vector** (90.7 ms) and **small-array churn** (11.7 ms) still
  trail the native group: vector vs 8.8–27.8 ms for
  Zig/Rust/C/C++/Go/Bun (ahead of Java/Node/Python, behind Deno);
  arrays vs 1.9–6.4 ms for Rust/Go/C/C++/Zig (ahead of
  Bun/Java/Deno/Python/Node). Causes: vector codegen is SSE2
  2-wide, not AVX2, and runs 4 separate passes with no fusion;
  arrays copy-on-write on every set. The vector row also moves
  between runs with shared memory-bandwidth contention.
- **JSON** (202.7 ms): beats Go (1094.6), Zig (744.5), Java
  (306.5), Node (259.5), and Python (1328.2); loses to Bun (81.3)
  and Deno (182.0, within ~20%), and to the hand-rolled Rust/C/C++
  entries (61.2/77.8/78.7) — see the JSON caveat below, those
  three (and Java) do less work than a general JSON library. Pmd
  allocates per JSON node, which is the main cost left.
- **Startup dominates the Node, Deno, Python, and Java columns.**
  Node startup alone is 78.3 ms on this VM, so e.g. Node's fib
  row (87.1 ms) implies only ~9 ms of fib work plus JIT warmup.
  Subtracting the startup row is only approximate; do not read
  those columns as pure compute speed. The same effect flatters
  Pmd on rows where the work itself is a few ms.
- The Pmd interpreter is a correctness/reference runtime, not a
  performance one — but after the 1.0.5 array-peek fix it is no
  longer catastrophic anywhere: its worst relative row is fib
  (457.0 ms, slowest in the table), while array scan (17.2 ms)
  now beats Java, Node, Deno, and Python totals.

### JSON caveat (read before quoting the JSON row)

Rust, C, C++, and Java have no JSON in the standard library as
used here and no external library was added; those four entries
are hand-rolled minimal parsers/stringifiers for this one fixed
document shape. They do strictly less work than a general JSON
library, so their numbers are **not like-for-like** with the
real JSON support used by Go (`encoding/json`), Zig (`std.json`),
Node, Deno, Bun, Python (`json`), and Pmd (`json_parse` /
`json_get` / `json_stringify`). Among the real-JSON entries, Pmd
native (202.7 ms) sits behind Bun (81.3) and Deno (182.0) and
ahead of Node, Go, Zig, and Python on this micro-document.

## Pmd interpreter vs AOT native

Best of 5, ms, startup included (startup row best of 20). Same
numbers as the first two columns above.

| Workload | Interpreter | Native | Native speedup |
|---|---:|---:|---:|
| fib(27) recursion | 457.0 | 4.9 | 92.4x |
| strings slice/concat/len/index x200k | 109.8 | 20.9 | 5.2x |
| json parse/get/stringify x200k | 490.2 | 202.7 | 2.4x |
| vector arena 1M f64, 10 passes | 142.7 | 90.7 | 1.6x |
| arrays create/set/get x200k (size 16) | 61.9 | 11.7 | 5.3x |
| arrays scan get x100k (size 100k) | 17.2 | 1.0 | 17.1x |
| file write+read 44B x2000 | 38.0 | 30.2 | 1.3x |
| startup (print hello) | 1.5 | 0.2 | 7.1x |

Native wins every row. In the recorded 1.0.2 run native lost
file I/O outright (0.4x) and the interpreter needed 2.5 s for the
array scan; both are fixed in 1.0.5 (next section).

## What changed in 1.0.5 (before/after)

Baseline numbers are the recorded 1.0.2 run (same machine class,
same workloads; see git history for the previous RESULTS.md).
Two rounds of optimizations landed; the tables above are from
the run after round 2.

Round 1:

1. **Native file I/O.** The native runtime now reads a file at
   exactly its `fstat` size and keeps the path in a stack buffer.
   Before, it reserved 64 KiB and doubled from there, bloating the
   heap by ~192 KiB per small read. File write+read 44B x2000,
   native: **81.1 ms (1.0.2, 0.4x — slower than the interpreter)
   → 30.2 ms**, now faster than the interpreter (38.0 ms) and
   second in the cross-language table, just behind Zig (28.7)
   and ahead of Rust (31.3), C (34.1), and Go (53.2).
2. **Interpreter array peek.** `array_len`, `array_i64_get`, and
   `array_f64_get` now borrow the value slot instead of cloning
   the whole array on every read. Array scan get x100k over a
   100k-element array, interpreter: **2508.5 ms (1.0.2) →
   17.2 ms** (~146x). Native scan is 1.0 ms.
3. **AOT validity-check elision.** The x86_64 and AArch64 backends
   skip the validity check for operands proven already computed,
   and segments whose operands are all proven skip zeroing the
   validity array.

Round 2:

4. **Stack-allocated argument lists.** Call argument lists are
   allocated on the stack instead of the heap on every call.
   Together with validity-check elision (3), fib(27) native:
   **20.4 ms (1.0.2) → 4.9 ms**.
5. **Direct HTTP handler call.** The handler is called directly
   on the connection thread; the server no longer spawns a
   256 MB-stack thread per request and no longer re-verifies the
   handler per request. `/api/hello` rose ~2.9x to **9564 req/s**
   and `/` ~2.3x to **7991 req/s**, near Go's 10531/11139 (next
   section).
6. **Array copy-on-write via `rep movsb`** and **vector loop
   unroll** (4 SSE2 pairs, 8 f64/iteration). No gain is claimed
   for either: on this shared VM the vector/strings rows move
   between runs by more than these changes could plausibly
   account for, so the honest statement is "landed, effect not
   separable from noise here".

## Pmd Web HTTP vs Go net/http

Sequential requests on a **single keep-alive connection**,
loopback, Python `http.client`, best of 3 rounds × 2000 requests.
The Go entry is a `net/http` server serving the same bodies
through the same client. Pmd's `/health` is served by the host
runtime; `/api/hello` and `/` run the Pmd handler (interpreted
per request, called directly on the connection thread, JSON
construction included for `/api/hello`).

| Path | Pmd req/s | Go net/http req/s | Pmd p50 (ms) |
|---|---:|---:|---:|
| GET /api/hello | 9564 | 10531 | 0.094 |
| GET /health | 10201 | 11064 | - |
| GET / | 7991 | 11139 | - |

Go is ahead on all three, but `/api/hello` (9564 vs 10531) and
`/health` (10201 vs 11064) are within ~10% — ties at this noise
level; `/` (7991 vs 11139) is where Go clearly wins. This
measures per-request latency through a Python client on one
connection, not maximum server throughput under concurrency: the
client, the single connection, and loopback are all part of the
number. No concurrency, TLS, or network latency is measured.

## Verifier scaling

`pmd check` on a generated add-chain program
(`%vN = add_i %vN-1 %one`), best of 5, process startup and source
parsing included.

| Frames | Check (ms) | frames/s |
|---:|---:|---:|
| 100,000 | 133.7 | 747,942 |

## Compile time and binary size

Compile times best of 3. Pmd native binaries are static ELF64
with no libc; programs that use the string/JSON/file runtime
embed it (hello = 98,312 B), scalar-only programs do not
(fib = 4,104 B).

| Item | Time | Size |
|---|---:|---:|
| `pmd build --target x86_64` fib(27) | 2.4 ms | 4,104 B native binary |
| `pmd build --target x86_64` hello (strings) | 1.9 ms | 98,312 B native binary |
| `rustc -O` fib(27) | 0.12 s | 4,493,088 B binary |
| `go build` fib(27) | 0.09 s | 2,346,618 B binary |
| `gcc -O2` fib(27) | 0.09 s | 16,000 B binary |
| `zig build-exe -O ReleaseFast` fib(27) | 24.05 s | 4,138,816 B binary |
| `javac` fib(27) | 0.85 s | 515 B .class (needs a JVM to run) |
| `pmd` toolchain binary | - | 3,037,344 B |
| Clean toolchain build (`cargo build --release`, temp copy, no target/) | 33.7 s | - |

`pmd build` compiles a small program to native code in ~2 ms —
roughly 35–50x faster than `go build` / `gcc -O2` / `rustc -O` on
the equivalent single file here, and far faster than Zig's
ReleaseFast build — and the output binary is far smaller than the
Rust/Go/Zig binaries (gcc's 16,000 B is the closest, still ~4x
the scalar-only Pmd binary). Building the Pmd toolchain itself
from clean takes 33.7 s on this VM.

## Limitations

- One shared VM; 4 vCPU visible, CPU quota and neighbor noise
  unknown. Absolute numbers will move on other hardware; treat
  differences under ~20% as ties. The vector and strings rows
  move between runs on this machine with shared
  memory-bandwidth/CPU contention, so their exact values are the
  least stable in the table.
- Best-of-N with startup included favors low-variance,
  fast-starting runtimes and hides tail behavior.
- Micro-workloads: one small JSON document, one string shape, one
  vector kernel, tiny files on tmpfs. They do not predict large
  documents, real disk I/O, or multi-threaded throughput (all
  workloads here are single-threaded).
- Rust/C/C++/Java JSON is hand-rolled for the fixed document (see
  the JSON caveat); Python vector is a pure-Python loop (NumPy
  would change that row completely); Java/Node/Deno/Bun numbers
  include JIT warmup inside a short process; Deno ran with
  `--quiet -A` and its synchronous file APIs.
- HTTP is single-connection sequential loopback through a Python
  client; no concurrency, TLS, or network latency is measured,
  and the Pmd handler runs interpreted per request (called
  directly on the connection thread).

## Reproduce

```sh
python3 benchmarks/bench.py            # full suite, builds release if stale
python3 benchmarks/bench.py --quick    # best of 3, smaller HTTP sample
```

A language whose toolchain is absent is reported as not measured
rather than estimated.
