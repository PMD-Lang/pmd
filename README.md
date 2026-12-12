[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — A 128-Bit Binary Programming Language for AI Agents

**Pmd** is a general-purpose systems programming language designed for software
written by AI agents. Instead of emitting thousands of lines of text that a
compiler then has to parse, infer, and optimize, an AI agent emits compact
**128-bit (16-byte) binary instructions** that already carry the operation,
its operands, its result type, and the evidence a verifier needs to prove the
program safe. Pmd verifies a program in a single linear pass and compiles it
to a small standalone native binary — without LLVM and without an external
linker.

- Website: <https://pmdlang.com>
- Source repository: <https://github.com/PMD-Lang/pmd>
- Contact: <thuong@pmdlang.com>
- Current release: **Pmd 1.0.5**
- License: **MIT OR Apache-2.0**

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.5](https://img.shields.io/badge/Version-1.0.5-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)

## Pmd at a Glance

| Item | Value |
| :--- | :--- |
| Language | Pmd |
| Binary format | `.pd`, binary format version 1.2 — fixed 16-byte (128-bit) instruction frames, magic `PMDC` |
| Text format | `.pds` — human-readable symbolic listing, losslessly convertible to/from `.pd` |
| Instruction set | 112 opcodes |
| Verifier | Single-pass static verification (SSA order, bounds, type lanes, signatures, call limits, capabilities) |
| Native backends | 2 zero-LLVM AOT backends: Linux `x86_64` and Linux `AArch64`, covering all 112 opcodes |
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
   `random`, `ffi`). A program with no network capability cannot open a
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

- **128-bit binary IR** — 112 opcodes covering scalar and vector dataflow,
  structured control flow, functions and bounded recursion, closures with
  captures, module globals and constants, result types with error
  propagation, strings and bytes, copy-on-write arrays, JSON, and
  capability-gated I/O (console, files, clock, randomness, TCP networking,
  C-ABI FFI).
- **Single-pass verifier** — SSA order, bounds, type lanes, function
  signatures, call depth/budget, loop structure, and capability grants are
  all proven statically before anything executes.
- **Full native AOT compiler** — every one of the 112 opcodes compiles on
  both Linux `x86_64` and `AArch64`, including strings, JSON, file and
  network access, closures, and web handlers. Output is a static ELF64
  executable with direct syscalls; FFI programs link dynamically through
  `dlopen`/`dlsym` instead.
- **SIMD vector code** — vector arithmetic and reductions compile to SSE2
  (x86_64) or NEON (AArch64) instructions with scalar tails.
- **Measured performance (1.0.5)** — the same workloads across
  11 languages (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig,
  Node, Deno, Bun, Python; best of five runs, process startup
  included, shared AMD EPYC VM; full tables, method, and caveats in
  [`benchmarks/RESULTS.md`](./benchmarks/RESULTS.md), summarized in
  [Benchmarks](#benchmarks) below). The shared VM is noisy:
  differences under ~20% are ties, and the vector/strings numbers
  move between runs with shared memory-bandwidth/CPU contention.
  Pmd native is fastest at startup (0.2 ms) and array scan
  (1.0 ms); file write+read (30.2 ms) is just behind Zig (28.7)
  and ahead of Rust/C/C++/Go; fib (4.9 ms) loses to
  C/C++/Zig/Rust/Go and beats Bun/Java/Node/Deno/Python; strings
  (20.9 ms) beat Java/Node/Deno/Python (Rust 22.5 is a tie) and
  lose to Go/C/Zig/C++/Bun; JSON (202.7 ms) beats
  Go/Zig/Java/Node/Python and loses to Bun/Deno and the hand-rolled
  Rust/C/C++ parsers; vector (90.7 ms) and arrays (11.7 ms) still
  trail the native group. Native vs interpreter: fib **92.4x**,
  array scan **17.1x**, startup **7.1x**, arrays **5.3x**, strings
  **5.2x**, JSON **2.4x**, vector **1.6x**, file I/O **1.3x**. Pmd
  Web served `/api/hello` at **9564 req/s** against Go `net/http`
  at **10531 req/s** (single keep-alive connection, close;
  `/health` 10201 vs 11064, `/` 7991 vs 11139), and the verifier
  checked a generated 100k-frame program in **133.7 ms**.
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
  Model Context Protocol with **16 tools** (`check`, `run`, `inspect`,
  `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`,
  `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`),
  resources, and prompts; failed calls return
  structured diagnostics (stable error code, frame/line position, fix
  hint). `llms.txt`, `llms-full.txt`, `AGENTS.md`, and `examples/agent/`
  ground AI agents before they write code. `pmd lsp` serves editors with
  diagnostics, formatting, completion, hover, and go-to-definition,
  `pmd fmt` formats `.pds` source, and `pmd debug` is a frame-level
  debugger.
- **Agent analysis tools (1.0.3)** — four machine-readable answers about
  a program, as CLI subcommands and MCP tools, none of which executes
  the program: `pmd repair` returns a structured diagnostic plus
  concrete patches for a broken program and applies the safe ones
  (missing capability, unambiguous opcode/capability typo) in a loop
  until it verifies; `pmd audit` reports declared vs used capabilities
  and every effect site (file/clock/random/FFI) with an allow/deny
  policy verdict for CI; `pmd diff` compares two programs by canonical
  SHA-256 fingerprint — comments, source lines, and SSA renames are
  invisible, value/operand/effect changes are not — with
  opcode/capability/signature deltas and behavior-risk flags;
  `pmd budget` estimates executed frames (constant loops folded),
  call depth/calls, and arena memory against caller-supplied budgets.
  All four support `--json` and CI exit codes.
- **Proof certificates and deterministic replay (1.0.4)** — two ways to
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
- **No external dependencies** — the toolchain builds with Cargo alone; the
  embedded native runtime is compiled from `runtime/pmd_rt.rs` and shipped
  in-tree.

## Benchmarks

Recorded 2026-12-12 for Pmd 1.0.5 on a shared AMD EPYC 9D25 VM
(4 vCPU, 7.8 GiB, Ubuntu 24.04.5): best of 5 runs including process
startup (startup row best of 20), outputs cross-checked equal
across implementations, differences under ~20% are ties, and the vector/strings
numbers move between runs with shared memory-bandwidth/CPU
contention on this shared VM. Versions:
rustc 1.100.1 (`-O`), Go 1.27.5, gcc/g++ 13.3.0 (`-O2`), OpenJDK
25.0.5.1, Zig 0.17.1 (ReleaseFast), Node v24.22.1, Deno 2.9.9,
Bun 1.4.4, Python 3.12.3. Full method, HTTP/verifier/compile
tables, and limitations: [`benchmarks/RESULTS.md`](./benchmarks/RESULTS.md).
Reproduce with `python3 benchmarks/bench.py`.

Milliseconds, lower is better:

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) | 457.0 | 4.9 | 2.1 | 4.2 | 1.3 | 1.5 | 36.2 | 1.9 | 87.1 | 26.6 | 9.8 | 59.6 |
| strings x200k | 109.8 | 20.9 | 22.5 | 8.2 | 6.9 | 13.2 | 108.8 | 7.8 | 97.6 | 53.8 | 11.3 | 112.0 |
| json x200k | 490.2 | 202.7 | 61.2 | 1094.6 | 77.8 | 78.7 | 306.5 | 744.5 | 259.5 | 182.0 | 81.3 | 1328.2 |
| vector 1M f64 x10 | 142.7 | 90.7 | 11.3 | 21.7 | 16.7 | 19.1 | 94.9 | 8.8 | 110.5 | 70.9 | 27.8 | 1281.3 |
| arrays create/set/get x200k | 61.9 | 11.7 | 1.9 | 3.4 | 3.4 | 5.7 | 55.2 | 6.4 | 106.4 | 56.7 | 20.4 | 84.7 |
| arrays scan x100k | 17.2 | 1.0 | 1.1 | 2.7 | 1.4 | 2.6 | 36.1 | 1.1 | 87.0 | 41.1 | 10.0 | 39.1 |
| file write+read 44B x2000 | 38.0 | 30.2 | 31.3 | 53.2 | 34.1 | 33.1 | 127.5 | 28.7 | 118.4 | 85.7 | 37.4 | 93.9 |
| startup | 1.5 | 0.2 | 1.2 | 2.0 | 0.8 | 0.8 | 31.7 | 0.6 | 78.3 | 22.2 | 5.1 | 24.2 |

Honest reading: Pmd native is fastest at startup (0.2 ms) and
array scan (1.0 ms). File write+read (30.2 ms) is just behind Zig
(28.7 ms) and ahead of Rust (31.3), C++ (33.1), C (34.1), Bun
(37.4), and Go (53.2) — the Zig/Rust gaps are within shared-VM
noise. Fib (4.9 ms) loses to C (1.3), C++ (1.5), Zig (1.9), Rust
(2.1), and Go (4.2), and beats Bun (9.8), Deno (26.6), Java
(36.2), Python (59.6), and Node (87.1). Strings (20.9 ms) beat
Java/Node/Deno/Python, tie Rust (22.5), and lose to Go/C/Zig/C++/
Bun. Vector (90.7 ms) and small-array churn (11.7 ms) still trail
the native group (Rust/Go/C/C++/Zig); JSON (202.7 ms) beats
Go/Zig/Java/Node/Python and loses to Bun/Deno — and to Rust/C/C++,
whose JSON entries (like Java's) are hand-rolled minimal parsers
for the fixed document, not a general JSON library, so that row is
not like-for-like; Go/Zig/Node/Deno/Bun/Python/Pmd use real JSON.
Java includes JVM startup and JIT warmup; file I/O ran on tmpfs.
Why vector/JSON/arrays still trail: vector codegen is SSE2 2-wide,
not AVX2, and runs 4 separate passes with no fusion; JSON
allocates per node; arrays copy-on-write on every set.

Two rounds of optimizations landed in 1.0.5, measured against the
recorded 1.0.2 run. Round 1: native file I/O reads exactly the
`fstat` size with a stack path buffer (was 64 KiB reserve plus
doubling, ~192 KiB heap growth per small read), taking file
write+read 44B x2000 native from 81.1 ms (0.4x, slower than the
interpreter) to 30.2 ms. The interpreter's `array_len` /
`array_i64_get` / `array_f64_get` borrow the slot instead of
cloning the whole array per read, taking the 100k array scan
(interpreter) from 2508.5 ms to 17.2 ms (~146x). AOT
validity-check elision for proven operands (x86_64 + AArch64).
Round 2: argument lists are allocated on the stack instead of the
heap on every call — together with validity-check elision, fib(27)
native goes from 20.4 ms (1.0.2) to 4.9 ms. The HTTP handler is
called directly on the connection thread, with no 256 MB-stack
thread spawn and no re-verification per request — `/api/hello`
rises ~2.9x to 9564 req/s and `/` ~2.3x to 7991 req/s, near Go's
10531/11139. Array copy-on-write uses `rep movsb`, and the vector
loop is unrolled 4 SSE2 pairs (8 f64/iteration); no gain is
claimed for those two — shared-VM noise swamps it, and the
vector/strings rows move between runs for the same reason.

HTTP, sequential requests on a single keep-alive connection, best
of 3 × 2000: Pmd `/api/hello` **9564 req/s** (p50 0.094 ms),
`/health` 10201 req/s, `/` 7991 req/s; Go `net/http` serving the
same bodies: `/api/hello` **10531 req/s**, `/health` 11064 req/s,
`/` 11139 req/s — Go is ahead on all three, but `/api/hello` and
`/health` are within ~10% (a tie at this noise level); `/` is
where Go clearly wins. The verifier checked 100k frames in
133.7 ms (747,942 frames/s). `pmd build` compiles fib(27) in
2.4 ms to a 4,104 B binary and hello in 1.9 ms to 98,312 B
(rustc `-O`: 0.12 s, 4,493,088 B; `go build`: 0.09 s,
2,346,618 B; gcc `-O2`: 0.09 s, 16,000 B; Zig ReleaseFast:
24.05 s, 4,138,816 B; javac: 0.85 s, 515 B .class; the `pmd`
toolchain binary is 3,037,344 B; clean toolchain build 33.7 s).

## Installation

> **Status:** Pmd 1.0.5 is the current stable release. Pmd is **not yet in
> the official Ubuntu package archive** — `sudo apt install pmd` does not
> work today. The supported routes are the `.deb` package, the release
> tarball, the install script, or building from source with Cargo. A
> dedicated APT repository and, longer term, inclusion in the official
> Ubuntu archive are on the roadmap. See
> [`INSTALL_UBUNTU.md`](./INSTALL_UBUNTU.md) for the full Ubuntu guide in
> 12 languages.

### Ubuntu / Debian (`.deb` package)

Download `pmd_1.0.5_amd64.deb` from the release page at
<https://github.com/PMD-Lang/pmd/releases> (or from <https://pmdlang.com>),
then install it with APT so dependencies are resolved automatically:

```bash
sudo apt install ./pmd_1.0.5_amd64.deb
pmd --version
```

This installs the `pmd` binary system-wide, ready to use on a workstation
or a VPS.

### Linux tarball

Release tarballs are published for `x86_64` and `AArch64`
(`pmd-1.0.5-linux-x86_64.tar.gz`, `pmd-1.0.5-linux-aarch64.tar.gz`),
together with `SHA256SUMS` for verification. The archive extracts into a
`pmd-1.0.5-linux-x86_64/` subdirectory containing the `pmd` binary, the
license files, and an install script:

```bash
tar -xzf pmd-1.0.5-linux-x86_64.tar.gz
cd pmd-1.0.5-linux-x86_64
./install.sh            # installs to ~/.local by default
pmd --version
```

### Install script

The installer in this repository installs from a local tarball, from a
local build, or downloads the matching release archive from GitHub
Releases:

```bash
./install.sh                          # from this directory / tarball
PMD_DOWNLOAD=1 ./install.sh           # download Pmd 1.0.5 from GitHub
PMD_VERSION=1.0.5 PMD_DOWNLOAD=1 ./install.sh ~/.local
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
# pmd 1.0.5
```

Building Pmd itself needs only Cargo — there are no external crates.
Install the binary anywhere on your `PATH`, for example:

```bash
sudo install -m 0755 target/release/pmd /usr/local/bin/
```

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
path-traversal, dotfile, and symlink-escape attempts are blocked.

**Deploying on a VPS:** copy the project to the server, install Pmd (`.deb`
package or tarball above), and run `pmd serve` under systemd, typically
behind Nginx, Caddy, or LiteSpeed as a reverse proxy — TLS terminates at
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
| `pmd repair <file> [--json] [--max-rounds N] [--write] [--out FILE]` | Repair loop: diagnostic + machine-readable patches; safe fixes applied until it verifies (exit 1 if not repaired) |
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
instruction stream itself: fixed 16-byte frames across **112 opcodes**.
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

All 112 opcodes compile on both targets, in every lane, including function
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

Example projects in [`examples/`](./examples/) exercise each area: hello,
functions, closures, strings, arrays, JSON, file I/O, FFI, packages, a
registry, a web server, TLS proxy samples, and a Lambda function.

### MCP server (`pmd mcp`)

`pmd mcp` is a stdio JSON-RPC 2.0 Model Context Protocol server that lets
an AI agent use the whole toolchain natively. It exposes **16 tools** —
`check`, `run`, `inspect`, `fmt`, `decompile`, `new` (scaffold a
hello/web/lambda project), `benchmark` (time interpreter vs native),
`explain` (explain a program or an error), and the 1.0.3 agent analysis
tools `repair` (diagnostic + machine-readable patches, safe fixes
applied in a loop), `audit` (declared vs used capabilities, effect
sites, allow/deny policy verdict), `diff` (semantic diff by canonical
fingerprint), and `budget` (static executed-frame/call/memory estimate
against caller budgets) — none of the four executes the analyzed
program — and the 1.0.4 proof/replay tools `certify` (issue a JSON
proof certificate), `verify_cert` (recompute and check one
independently), `record` (run, recording every capability effect), and
`replay` (deterministic re-run from a recording, touching nothing
outside); **resources** that ground the
agent before it writes code (`pmd://spec`, `pmd://readme`,
`pmd://opcodes` with all 112 opcodes and their required capabilities,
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
completion, hover, and go-to-definition.

## Documentation and Languages

- [Specification](./SPEC.md) — binary layout, the 112-opcode instruction
  set, verifier rules, HTTP/Lambda contracts, and compatibility guarantees.
- [Changelog](./CHANGELOG.md) and [roadmap](./ROADMAP.md) — what shipped
  and what is planned.
- [Ubuntu install guide](./INSTALL_UBUNTU.md) — `.deb`, tarball, install
  script, and source builds, in 12 languages.
- [Examples](./examples/) — runnable programs for every part of the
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
  112-opcode coverage, and an `aarch64` Linux toolchain tarball is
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

Pmd 1.0.5 is the current stable release: the language, verifier, native
compiler, web framework, Lambda runtime, package manager, MCP/LSP servers,
formatter, and debugger are complete and tested — 169 tests, with CI
running format, clippy, the full test suite, and an AArch64 build check on
every push. Release packages (`.deb`, `x86_64` and `AArch64` tarballs,
`SHA256SUMS`) are published on GitHub Releases, and the official website,
<https://pmdlang.com>, is live. Known limits are documented honestly in
[`SPEC.md`](./SPEC.md).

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
   AWS, built-in TLS, HTTP/2, and WebSockets.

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
