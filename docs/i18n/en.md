# Pmd — English (summary)

Pmd is a fixed-frame binary programming language for AI agents, designed and implemented from scratch. Programs are graphs of 16-byte instruction frames; a static verifier checks SSA order, bounds, type lanes, function signatures, call limits and capability grants before any execution.

## Install

From a release tarball, a .deb package, or from source with Cargo (no external crates).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Features

- 112 opcodes, verifier, assembler (.pds), interpreter, decompiler
- AOT native compiler for Linux x86_64 and AArch64 (all 112 opcodes, SIMD vector codegen)
- Pmd Web: HTTP/1.1 server whose handler is written in Pmd (keep-alive, chunked, gzip)
- Package manager: path, registry-directory and git dependencies with a checksum lockfile
- MCP server (tools/resources/prompts), LSP (completion/hover/definition), frame debugger
- AWS Lambda custom runtime

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks and AI support (1.0.5):** the same workloads measured across 11 languages (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 including startup, startup row best of 20, outputs cross-checked equal; full method, tables and caveats in `benchmarks/RESULTS.md`, reproduce with `python3 benchmarks/bench.py`). The shared VM is noisy: differences under ~20% are ties, and the vector/strings numbers move between runs with shared memory-bandwidth/CPU contention. Pmd native is fastest at startup (0.2 ms) and array scan (1.0 ms); file write+read (30.2 ms) is just behind Zig (28.7) and ahead of Rust/C/C++/Go; fib (4.9 ms) loses to C/C++/Zig/Rust/Go and beats Bun/Java/Node/Deno/Python; strings (20.9 ms) beat Java/Node/Deno/Python (Rust 22.5 is a tie) and lose to Go/C/Zig/C++/Bun; JSON (202.7 ms) beats Go/Zig/Java/Node/Python and loses to Bun/Deno and the hand-rolled Rust/C/C++ parsers (not like-for-like — see RESULTS.md); vector (90.7 ms) and arrays (11.7 ms) still trail the native group. HTTP on a single keep-alive connection: Pmd `/api/hello` 9564 req/s vs Go `net/http` 10531 (close; `/health` 10201 vs 11064, `/` 7991 vs 11139). The verifier checked a 100k-frame program in 133.7 ms. The MCP server exposes **16 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) with structured diagnostics (stable error code, frame/line position, fix hint), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` and runnable `examples/agent/` programs for AI agents.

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

**Pmd 1.0.3 — agent analysis tools:** `pmd repair` turns a broken program into a structured diagnostic plus machine-readable patches, applying safe fixes (missing capability, unambiguous opcode/capability typo) in a loop until it verifies; `pmd audit` reports declared vs used capabilities and every effect site with an allow/deny policy verdict for CI; `pmd diff` compares two programs by canonical SHA-256 fingerprint (comments and SSA renames are invisible) with opcode/capability/signature changes and behavior-risk flags; `pmd budget` estimates executed frames (constant loops folded), call depth/calls, and arena memory against caller budgets. All four are also MCP tools (12 total), support `--json`, use CI exit codes, and never execute the analyzed program.

**Pmd 1.0.4 — proof certificates and deterministic replay:** `pmd certify` issues a JSON proof certificate (`pmd-proof-certificate/1`) for a program that verifies — semantic fingerprint, declared/used capabilities, effect sites, call limits, and a budget summary, sealed with a SHA-256 digest; `pmd verify-cert` re-verifies the program and recomputes every field independently (exit 1 if invalid), so a certificate cannot validate a different program, wider capabilities, or higher limits. It is not a cryptographic signature: anyone can certify a program that truly verifies with exactly those capabilities. `pmd record` runs a program in the interpreter and records every capability effect (clock, random, file I/O, FFI, print) in order, hash-chained; `pmd replay` re-runs it feeding back the recorded outputs without reading the clock or RNG, touching files, or calling FFI, and exits 1 on any divergence. A recording contains the data effects returned, so treat it as sensitive. All four are also MCP tools (`certify`, `verify_cert`, `record`, `replay`; 16 total).

**Pmd 1.0.5 — expanded benchmarks and performance fixes:** the benchmark suite grew to 11 languages with a Go `net/http` HTTP comparison, and two rounds of measured optimizations landed. Round 1: native file I/O reads exactly the `fstat` size with a stack path buffer (before: 64 KiB reserve plus doubling, ~192 KiB heap growth per small read), file write+read 44B x2000 native 81.1 ms (1.0.2, slower than the interpreter) → 30.2 ms; the interpreter's `array_len`/`array_i64_get`/`array_f64_get` borrow the slot instead of cloning the whole array per read, array scan x100k interpreter 2508.5 → 17.2 ms (~146x); AOT validity-check elision for proven operands (x86_64 + AArch64). Round 2: argument lists are allocated on the stack instead of the heap on every call — with validity elision, fib(27) native 20.4 ms (1.0.2) → 4.9 ms; the HTTP handler is called directly on the connection thread, with no 256 MB-stack thread spawn and no re-verification per request — `/api/hello` up ~2.9x to 9564 req/s and `/` up ~2.3x to 7991 req/s, near Go's 10531/11139; array copy-on-write uses `rep movsb`; the vector loop is unrolled 4 SSE2 pairs (8 f64/iteration) — no gain is claimed for the last two, shared-VM noise swamps it. Why vector/JSON/arrays still trail the native group: vector is SSE2 2-wide, not AVX2, with 4 separate passes and no fusion; JSON allocates per node; arrays copy-on-write on every set. The `.pd` binary format version 1.2, the 112 opcodes and the 16 MCP tools are unchanged.

## Status

Version 1.0.5 (Phase 9). The full specification is SPEC.md (English); this page is a summary.

## Known limits

No built-in TLS (use a reverse proxy), no HTTP/2/WebSockets, closures have a fixed fn(i64) -> i64 signature, package versions are exact pins, registries are directories (no hosted service yet).

Full documentation: SPEC.md and README.md in the repository root.
