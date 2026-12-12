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

**Benchmarks and AI support:** measured native vs interpreter (best of 5, startup included; full method and limits in `benchmarks/RESULTS.md`, reproduce with `python3 benchmarks/bench.py`): fib(27) **22.4x**, strings **10.7x**, JSON **2.1x**, vectors **1.8x**, and native **loses** file I/O (**0.4x**); Pmd Web served `/api/hello` at **2,948 req/s** and the verifier checked a 100k-frame program in **246 ms**. The MCP server now exposes **16 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) with structured diagnostics (stable error code, frame/line position, fix hint), plus `llms.txt`, `llms-full.txt`, `AGENTS.md`, and runnable `examples/agent/` programs for AI agents.

**Pmd 1.0.3 — agent analysis tools:** `pmd repair` turns a broken program into a structured diagnostic plus machine-readable patches, applying safe fixes (missing capability, unambiguous opcode/capability typo) in a loop until it verifies; `pmd audit` reports declared vs used capabilities and every effect site with an allow/deny policy verdict for CI; `pmd diff` compares two programs by canonical SHA-256 fingerprint (comments and SSA renames are invisible) with opcode/capability/signature changes and behavior-risk flags; `pmd budget` estimates executed frames (constant loops folded), call depth/calls, and arena memory against caller budgets. All four are also MCP tools (12 total), support `--json`, use CI exit codes, and never execute the analyzed program.

**Pmd 1.0.4 — proof certificates and deterministic replay:** `pmd certify` issues a JSON proof certificate (`pmd-proof-certificate/1`) for a program that verifies — semantic fingerprint, declared/used capabilities, effect sites, call limits, and a budget summary, sealed with a SHA-256 digest; `pmd verify-cert` re-verifies the program and recomputes every field independently (exit 1 if invalid), so a certificate cannot validate a different program, wider capabilities, or higher limits. It is not a cryptographic signature: anyone can certify a program that truly verifies with exactly those capabilities. `pmd record` runs a program in the interpreter and records every capability effect (clock, random, file I/O, FFI, print) in order, hash-chained; `pmd replay` re-runs it feeding back the recorded outputs without reading the clock or RNG, touching files, or calling FFI, and exits 1 on any divergence. A recording contains the data effects returned, so treat it as sensitive. All four are also MCP tools (`certify`, `verify_cert`, `record`, `replay`; 16 total).

## Status

Version 1.0.4 (Phase 9). The full specification is SPEC.md (English); this page is a summary.

## Known limits

No built-in TLS (use a reverse proxy), no HTTP/2/WebSockets, closures have a fixed fn(i64) -> i64 signature, package versions are exact pins, registries are directories (no hosted service yet).

Full documentation: SPEC.md and README.md in the repository root.
