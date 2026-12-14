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
- **AI agent extensions** — Claude Code plugin + self-hosted marketplace (`claude plugin marketplace add PMD-Lang/pmd`), Codex plugin/skill, Cursor rules, VS Code extension (`.vsix`, with LSP client and MCP provider), Gemini CLI extension, Cline rules, and the portable skill `skills/pmd/`; MCP config is always `command: "pmd"` + `args: ["mcp"]`, and tools carry annotations distinguishing read-only analysis from execution. Guide: `docs/AGENT_EXTENSIONS.md`.
- AWS Lambda custom runtime

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks and AI support:** the same workloads measured across 11 languages (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 including startup, startup row best of 20, outputs cross-checked equal; full method, tables and caveats in `benchmarks/RESULTS.md`, reproduce with `python3 benchmarks/bench.py`). This run was on a different, busier shared host (AMD EPYC 9D64) than the record, so absolute numbers are not comparable across releases; `benchmarks/RESULTS.md` also records same-session before/after measurements. (Details: CHANGELOG.md.)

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

**Pmd 1.0.4 — proof certificates and deterministic replay:** `pmd certify` issues a JSON proof certificate (`pmd-proof-certificate/1`) for a program that verifies — semantic fingerprint, declared/used capabilities, effect sites, call limits, and a budget summary, sealed with a SHA-256 digest; `pmd verify-cert` re-verifies the program and recomputes every field independently (exit 1 if invalid), so a certificate cannot validate a different program, wider capabilities, or higher limits. It is not a cryptographic signature: anyone can certify a program that truly verifies with exactly those capabilities. (Details: CHANGELOG.md.)

**Pmd 1.0.5 — expanded benchmarks and performance fixes:** the benchmark suite grew to 11 languages with a Go `net/http` HTTP comparison, and two rounds of measured optimizations landed. Round 1: native file I/O reads exactly the `fstat` size with a stack path buffer (before: 64 KiB reserve plus doubling, ~192 KiB heap growth per small read), file write+read 44B x2000 native 81.1 ms (1.0.2, slower than the interpreter) → 30.2 ms; the interpreter's `array_len`/`array_i64_get`/`array_f64_get` borrow the slot instead of cloning the whole array per read, array scan x100k interpreter 2508.5 → 17.2 ms (~146x); AOT validity-check elision for proven operands (x86_64 + AArch64). (Details: CHANGELOG.md.)

**Pmd 1.0.6 — vector, JSON and small-array performance:** AVX2 runtime dispatch (CPUID/OSXSAVE/XCR0) with SSE2 fallback and a fused binop/binop/cmp/select_zero/reduce_sum chain (one loop, no intermediate vectors; NEON on AArch64) took vector native 220.5 → 7.8 ms same-session, fastest in the 11-language table at 7.5 ms. JSON got zero-copy string slices, chunked stringify, an integer fast path and O(1) stored depth in the native runtime, plus Arc-shared values and dead-source move in the interpreter (JSON interpreter 575.8 → ~290 ms same-session). Arrays set in place when the source is provably dead and small non-escaping arrays use a 128-byte stack scratch (arrays native 12.2 → 7.1 ms same-session). Standalone AVX2 cmp/select_zero are not separately emitted. The `.pd` binary format version 1.2, the 112 opcodes and the 16 MCP tools are unchanged.

**Pmd 1.0.7 — Windows/macOS backends, SQLite, WebSocket and TLS:** `pmd build --target windows-x86_64` emits a PE32+ console executable (kernel32 imports: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) and `--target macos-arm64` emits a Mach-O arm64 executable (libSystem `_mmap`/`_write`/`_exit`, ad-hoc code signature). Both cover the 59-opcode inline core subset only in 1.0.7; host-operation opcodes (strings, JSON, file I/O, FFI, SQLite, `print_str`/`print_f`) are rejected by name, so this is not yet full Windows/macOS parity — Linux x86_64/AArch64 remain the full 116-opcode targets. (Details: CHANGELOG.md.)

**Pmd 1.0.12 — native performance:** x86_64 codegen now counts the step budget down (one dec+branch per frame), caches the previous frame result in rax, folds const_i64 operands into immediates, fills small scratch arrays with SSE stores, and inlines const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (error paths still use the embedded runtime, so messages are unchanged). Same-session best-of-9 including startup: fib(27) 5.14→3.57 ms, strings x200k 10.41→6.32 ms, JSON x200k 130.03→74.24 ms, small arrays x200k 7.34→1.75 ms (shared VM, noisy; see benchmarks/RESULTS.md). Binary format 1.2, 116 opcodes, 16 MCP tools unchanged.

## Status

Version 1.0.28 (Phase 9). The full specification is SPEC.md (English); this page is a summary.

## Known limits

Built-in TLS via system OpenSSL and a WebSocket echo endpoint at `/ws` (no HTTP/2, no programmable WebSocket handlers yet); Windows/macOS AOT is a 59-opcode core subset; closures have a fixed fn(i64) -> i64 signature, package versions are exact pins, registries are directories (no hosted service yet).

Full documentation: SPEC.md and README.md in the repository root.

## Positioning

Pmd targets the AI-native secure execution runtime segment: humans set requirements and limits, agents emit programs, the verifier checks before execution, capabilities bound effects. See `docs/POSITIONING.md` for the honest WebAssembly/eBPF/LLVM IR/PCC comparison and verifier limits. Agent and fair-benchmark harnesses live in `benchmarks/agent_harness.py` and `benchmarks/fair_vector.py`; simulated-agent results are pipeline checks, not model evidence.

## Proof pack

`docs/PROOF_PACK.md` records the reproducible end-to-end check: clean-source build, website served by Pmd, a Pmd + SQLite API (`examples/proof_pack/`), and a real HTTP load test (`benchmarks/proof_pack.py`, 2000 requests at concurrency 16, zero errors recorded 2026-12-12 on a shared VM).

## Windows fixes, `.well-known`, and performance (1.0.14)

The Windows PE writer now emits the SIB byte for `[rsp+disp]` locals in its `write_all` helper (without it the displacement decoded as a bogus SIB), the core-subset factorial test defines `%one` before the jump and asserts interpreter output on every host, and the interpreter loads SQLite on Windows via `LoadLibraryA` (`winsqlite3.dll`, then `sqlite3.dll`; a missing library is still the named `libsqlite3 not found` error). `pmd serve` serves a first path segment of exactly `.well-known` (e.g. `/.well-known/mcp.json`); all other dot-segments stay 403. The interpreter no longer allocates a segment name/call-stack entry or slot buffer per call, indexes its dead-source cache by segment, and peeks string/JSON/vector operands instead of cloning them; x86_64 native code skips materializing `const_i64` values whose uses all fold into immediates and caches argument-list pointers in rax through `arg`/`arg_push`/`call`. Binary format 1.2, 116 opcodes, 16 MCP tools unchanged. Native Windows execution still needs the windows-2025 CI job to confirm.

## Technical-review fixes

Repair never adds a capability by default: approve escalation with `--allow-capability-escalation` or `--allow a,b` (`--deny` always wins), and every capability decision is in the audit trail. Repair patches are type-aware and verified by re-assembling before they are returned (`add_i` on i64+str no longer suggests `add_f`); undefined variables are auto-fixed only for a unique verified candidate. The verifier now rejects statically proven out-of-bounds array indices (constant index + known length, negative index, empty array); dynamic indices keep the runtime check. Proof certificates embed their scope/TCB and reject stale versions, edited bytes, changed capabilities, unknown fields, and mismatched programs. SQLite loader failures name every candidate tried, the OS loader error, and any missing `sqlite3_*` symbol (`PMD_SQLITE_LIBRARY` pins a library). Seeded differential/fuzz tests compare interpreter, oracle, and native. Honest limits (syntax verbosity, large programs, unproven token savings, native HTTP, repair intent) are documented in `docs/LIMITATIONS.md` — no token-saving figure is claimed. Binary format 1.2, 116 opcodes, 16 MCP tools unchanged.

## Differential testing, bounds evidence, telemetry

Differential testing engine (`pmd difftest`, 10,000 seeded programs vs oracle + native subset), static bounds evidence in proof certificates (constant + interval analysis), opt-in per-instruction telemetry (`pmd telemetry`); MCP grows to 18 tools.

## Schedule hints and automatic tuning

Hardware schedule hints (`schedule` directive, `pmd run/build --schedule`, `PMD_SCHEDULE`) advise vector width, chunk size, worker count, alignment, locality, and fusion; results are bit-identical for every schedule and binary format 1.2 is unchanged. `pmd autotune` measures candidates within a time budget, verifies each against a scalar oracle, and caches the winner per CPU + compiler version + workload size; MCP grows to 19 tools.

## Versioned memory ownership

Versioned memory ownership for owned `vec<f64>` buffers in main code: `own NAME vec_f64 COUNT gen KIND [PARAM]` declares a buffer, `%s = own_snapshot NAME` takes an immutable snapshot plus generation token, and `%n = own_mutate %token %vec` consumes the live token, installs the new vector, and returns the next generation. The verifier tracks the live token per buffer and rejects stale tokens, alias conflicts, double mutation, snapshots after mutation, mutation in counted loops, conditional mutation followed by further mutation, and ownership inside functions; older snapshots stay readable as ordinary vectors. The runtime generation check is never disabled. No new opcodes (still 116) and binary format 1.2 is unchanged (owned buffers use arena descriptor kind=1, which older verifiers reject fail-closed, plus a flags byte on the `load_arena` frame). `pmd ownership <file> [--json]` and the MCP `ownership` tool report the evidence; MCP grows to 20 tools.

## Expanded SIMD operator fusion

Native x86_64 fused vector chains now cover up to three chained f64 binops with an optional cmp/select_zero filter, ending in reduce_sum or a stored vector, plus bare filter-reduce and one-binop map-reduce; standalone vec cmp/select/select_zero emit AVX2 (SSE2/scalar fallback unchanged, width cap still forces SSE2, fusion=off disables chain fusion with identical results). No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 246 tests. AArch64 NEON emission and the interpreter are unchanged; packed reduce_sum still reassociates like before.

## Linear-scan register allocation

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
