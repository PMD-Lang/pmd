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

- 116 opcodes, verifier, assembler (.pds), interpreter, decompiler
- AOT native compiler for Linux x86_64 and AArch64 (all 116 opcodes, SIMD vector codegen)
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

**Benchmarks and AI support (1.0.6):** the same workloads measured across 11 languages (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 including startup, startup row best of 20, outputs cross-checked equal; full method, tables and caveats in `benchmarks/RESULTS.md`, reproduce with `python3 benchmarks/bench.py`). This run was on a different, busier shared host (AMD EPYC 9D64) than the 1.0.5 record, so absolute numbers are not comparable across releases; `benchmarks/RESULTS.md` also records same-session before/after measurements. Differences under ~20% are ties. Pmd native is fastest at vector (7.5 ms), startup (0.6 ms) and array scan (1.3 ms), and ties Zig on file write+read (93.6 vs 94.0 ms); fib (8.0 ms) loses to C/C++/Zig/Rust/Go and beats Bun/Java/Node/Deno/Python; strings (18.8 ms) lose to Go/C/Zig/Bun and beat Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) beats Go/Zig/Java/Node/Deno/Python and loses to Bun and the hand-rolled Rust/C/C++ parsers (not like-for-like — see RESULTS.md); arrays (7.1 ms) lose to Rust/Go/C/Zig. HTTP on a single keep-alive connection: Pmd `/api/hello` 4964 req/s vs Go `net/http` 4893 (`/health` 5790 vs 4996, `/` 3713 vs 4649). The verifier checked a 100k-frame program in 171.4 ms. The MCP server exposes **20 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`) with structured diagnostics (stable error code, frame/line position, fix hint), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` and runnable `examples/agent/` programs for AI agents.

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

**Pmd 1.0.3 — agent analysis tools:** `pmd repair` turns a broken program into a structured diagnostic plus machine-readable patches, applying safe fixes (missing capability, unambiguous opcode/capability typo) in a loop until it verifies; `pmd audit` reports declared vs used capabilities and every effect site with an allow/deny policy verdict for CI; `pmd diff` compares two programs by canonical SHA-256 fingerprint (comments and SSA renames are invisible) with opcode/capability/signature changes and behavior-risk flags; `pmd budget` estimates executed frames (constant loops folded), call depth/calls, and arena memory against caller budgets. All four are also MCP tools (12 total), support `--json`, use CI exit codes, and never execute the analyzed program.

**Pmd 1.0.4 — proof certificates and deterministic replay:** `pmd certify` issues a JSON proof certificate (`pmd-proof-certificate/1`) for a program that verifies — semantic fingerprint, declared/used capabilities, effect sites, call limits, and a budget summary, sealed with a SHA-256 digest; `pmd verify-cert` re-verifies the program and recomputes every field independently (exit 1 if invalid), so a certificate cannot validate a different program, wider capabilities, or higher limits. It is not a cryptographic signature: anyone can certify a program that truly verifies with exactly those capabilities. `pmd record` runs a program in the interpreter and records every capability effect (clock, random, file I/O, FFI, print) in order, hash-chained; `pmd replay` re-runs it feeding back the recorded outputs without reading the clock or RNG, touching files, or calling FFI, and exits 1 on any divergence. A recording contains the data effects returned, so treat it as sensitive. All four are also MCP tools (`certify`, `verify_cert`, `record`, `replay`; 16 total).

**Pmd 1.0.5 — expanded benchmarks and performance fixes:** the benchmark suite grew to 11 languages with a Go `net/http` HTTP comparison, and two rounds of measured optimizations landed. Round 1: native file I/O reads exactly the `fstat` size with a stack path buffer (before: 64 KiB reserve plus doubling, ~192 KiB heap growth per small read), file write+read 44B x2000 native 81.1 ms (1.0.2, slower than the interpreter) → 30.2 ms; the interpreter's `array_len`/`array_i64_get`/`array_f64_get` borrow the slot instead of cloning the whole array per read, array scan x100k interpreter 2508.5 → 17.2 ms (~146x); AOT validity-check elision for proven operands (x86_64 + AArch64). Round 2: argument lists are allocated on the stack instead of the heap on every call — with validity elision, fib(27) native 20.4 ms (1.0.2) → 4.9 ms; the HTTP handler is called directly on the connection thread, with no 256 MB-stack thread spawn and no re-verification per request — `/api/hello` up ~2.9x to 9564 req/s and `/` up ~2.3x to 7991 req/s, near Go's 10531/11139; array copy-on-write uses `rep movsb`; the vector loop is unrolled 4 SSE2 pairs (8 f64/iteration) — no gain is claimed for the last two, shared-VM noise swamps it. Why vector/JSON/arrays still trail the native group: vector is SSE2 2-wide, not AVX2, with 4 separate passes and no fusion; JSON allocates per node; arrays copy-on-write on every set. The `.pd` binary format version 1.2, the 112 opcodes and the 16 MCP tools are unchanged.

**Pmd 1.0.6 — vector, JSON and small-array performance:** AVX2 runtime dispatch (CPUID/OSXSAVE/XCR0) with SSE2 fallback and a fused binop/binop/cmp/select_zero/reduce_sum chain (one loop, no intermediate vectors; NEON on AArch64) took vector native 220.5 → 7.8 ms same-session, fastest in the 11-language table at 7.5 ms. JSON got zero-copy string slices, chunked stringify, an integer fast path and O(1) stored depth in the native runtime, plus Arc-shared values and dead-source move in the interpreter (JSON interpreter 575.8 → ~290 ms same-session). Arrays set in place when the source is provably dead and small non-escaping arrays use a 128-byte stack scratch (arrays native 12.2 → 7.1 ms same-session). Standalone AVX2 cmp/select_zero are not separately emitted. The `.pd` binary format version 1.2, the 112 opcodes and the 16 MCP tools are unchanged.

**Pmd 1.0.7 — Windows/macOS backends, SQLite, WebSocket and TLS:** `pmd build --target windows-x86_64` emits a PE32+ console executable (kernel32 imports: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) and `--target macos-arm64` emits a Mach-O arm64 executable (libSystem `_mmap`/`_write`/`_exit`, ad-hoc code signature). Both cover the 59-opcode inline core subset only in 1.0.7; host-operation opcodes (strings, JSON, file I/O, FFI, SQLite, `print_str`/`print_f`) are rejected by name, so this is not yet full Windows/macOS parity — Linux x86_64/AArch64 remain the full 116-opcode targets. Four new SQLite opcodes (`sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close`, 0xd3–0xd6, capability `db`) use the system `libsqlite3` via dlopen in the interpreter and Linux native binaries; query results are JSON arrays of objects (100,000-row cap). Pmd Web gains an RFC 6455 WebSocket echo endpoint at `/ws` (text/binary echo, ping→pong, close handshake; not a programmable pub/sub bus) and built-in TLS termination via the system OpenSSL (`pmd serve --tls-cert PEM --tls-key PEM`; missing libssl is a startup error, never a silent plaintext fallback). GitHub Actions now runs a macOS/Windows/Ubuntu (x86_64 + ARM64) matrix that executes the PE/Mach-O/ELF outputs natively. The `.pd` binary format version 1.2 is unchanged; the ISA grows to 116 opcodes and MCP stays at 16 tools.

**Pmd 1.0.12 — native performance:** x86_64 codegen now counts the step budget down (one dec+branch per frame), caches the previous frame result in rax, folds const_i64 operands into immediates, fills small scratch arrays with SSE stores, and inlines const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (error paths still use the embedded runtime, so messages are unchanged). Same-session best-of-9 including startup: fib(27) 5.14→3.57 ms, strings x200k 10.41→6.32 ms, JSON x200k 130.03→74.24 ms, small arrays x200k 7.34→1.75 ms (shared VM, noisy; see benchmarks/RESULTS.md). Binary format 1.2, 116 opcodes, 16 MCP tools unchanged.

## Status

Version 1.0.19 (Phase 9). The full specification is SPEC.md (English); this page is a summary.

## Known limits

Built-in TLS via system OpenSSL and a WebSocket echo endpoint at `/ws` (no HTTP/2, no programmable WebSocket handlers yet); Windows/macOS AOT is a 59-opcode core subset; closures have a fixed fn(i64) -> i64 signature, package versions are exact pins, registries are directories (no hosted service yet).

Full documentation: SPEC.md and README.md in the repository root.

## Positioning (1.0.11)

Pmd targets the AI-native secure execution runtime segment: humans set requirements and limits, agents emit programs, the verifier checks before execution, capabilities bound effects. See `docs/POSITIONING.md` for the honest WebAssembly/eBPF/LLVM IR/PCC comparison and verifier limits. Agent and fair-benchmark harnesses live in `benchmarks/agent_harness.py` and `benchmarks/fair_vector.py`; simulated-agent results are pipeline checks, not model evidence.

## Proof pack (1.0.13)

`docs/PROOF_PACK.md` records the reproducible end-to-end check: clean-source build, website served by Pmd, a Pmd + SQLite API (`examples/proof_pack/`), and a real HTTP load test (`benchmarks/proof_pack.py`, 2000 requests at concurrency 16, zero errors recorded 2026-12-12 on a shared VM).

## Windows fixes, `.well-known`, and performance (1.0.14)

The Windows PE writer now emits the SIB byte for `[rsp+disp]` locals in its `write_all` helper (without it the displacement decoded as a bogus SIB), the core-subset factorial test defines `%one` before the jump and asserts interpreter output on every host, and the interpreter loads SQLite on Windows via `LoadLibraryA` (`winsqlite3.dll`, then `sqlite3.dll`; a missing library is still the named `libsqlite3 not found` error). `pmd serve` serves a first path segment of exactly `.well-known` (e.g. `/.well-known/mcp.json`); all other dot-segments stay 403. The interpreter no longer allocates a segment name/call-stack entry or slot buffer per call, indexes its dead-source cache by segment, and peeks string/JSON/vector operands instead of cloning them; x86_64 native code skips materializing `const_i64` values whose uses all fold into immediates and caches argument-list pointers in rax through `arg`/`arg_push`/`call`. Binary format 1.2, 116 opcodes, 16 MCP tools unchanged. Native Windows execution still needs the windows-2025 CI job to confirm.

## Technical-review fixes (1.0.15)

Repair never adds a capability by default: approve escalation with `--allow-capability-escalation` or `--allow a,b` (`--deny` always wins), and every capability decision is in the audit trail. Repair patches are type-aware and verified by re-assembling before they are returned (`add_i` on i64+str no longer suggests `add_f`); undefined variables are auto-fixed only for a unique verified candidate. The verifier now rejects statically proven out-of-bounds array indices (constant index + known length, negative index, empty array); dynamic indices keep the runtime check. Proof certificates embed their scope/TCB and reject stale versions, edited bytes, changed capabilities, unknown fields, and mismatched programs. SQLite loader failures name every candidate tried, the OS loader error, and any missing `sqlite3_*` symbol (`PMD_SQLITE_LIBRARY` pins a library). Seeded differential/fuzz tests compare interpreter, oracle, and native. Honest limits (syntax verbosity, large programs, unproven token savings, native HTTP, repair intent) are documented in `docs/LIMITATIONS.md` — no token-saving figure is claimed. Binary format 1.2, 116 opcodes, 16 MCP tools unchanged.

## Differential testing, bounds evidence, telemetry (1.0.16)

Differential testing engine (`pmd difftest`, 10,000 seeded programs vs oracle + native subset), static bounds evidence in proof certificates (constant + interval analysis), opt-in per-instruction telemetry (`pmd telemetry`); MCP grows to 18 tools.

## Schedule hints and automatic tuning (1.0.17)

Hardware schedule hints (`schedule` directive, `pmd run/build --schedule`, `PMD_SCHEDULE`) advise vector width, chunk size, worker count, alignment, locality, and fusion; results are bit-identical for every schedule and binary format 1.2 is unchanged. `pmd autotune` measures candidates within a time budget, verifies each against a scalar oracle, and caches the winner per CPU + compiler version + workload size; MCP grows to 19 tools.

## Versioned memory ownership (1.0.18)

Versioned memory ownership for owned `vec<f64>` buffers in main code: `own NAME vec_f64 COUNT gen KIND [PARAM]` declares a buffer, `%s = own_snapshot NAME` takes an immutable snapshot plus generation token, and `%n = own_mutate %token %vec` consumes the live token, installs the new vector, and returns the next generation. The verifier tracks the live token per buffer and rejects stale tokens, alias conflicts, double mutation, snapshots after mutation, mutation in counted loops, conditional mutation followed by further mutation, and ownership inside functions; older snapshots stay readable as ordinary vectors. The runtime generation check is never disabled. No new opcodes (still 116) and binary format 1.2 is unchanged (owned buffers use arena descriptor kind=1, which older verifiers reject fail-closed, plus a flags byte on the `load_arena` frame). `pmd ownership <file> [--json]` and the MCP `ownership` tool report the evidence; MCP grows to 20 tools.

## Expanded SIMD operator fusion (1.0.19)

Native x86_64 fused vector chains now cover up to three chained f64 binops with an optional cmp/select_zero filter, ending in reduce_sum or a stored vector, plus bare filter-reduce and one-binop map-reduce; standalone vec cmp/select/select_zero emit AVX2 (SSE2/scalar fallback unchanged, width cap still forces SSE2, fusion=off disables chain fusion with identical results). No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 246 tests. AArch64 NEON emission and the interpreter are unchanged; packed reduce_sum still reassociates like before.
