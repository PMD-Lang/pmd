# Pmd Roadmap

This roadmap describes where Pmd Language is today (version 1.0.28,
released 2026-12-14) and what is planned next. It follows section 18 of
[`SPEC.md`](SPEC.md), which remains the normative description of the
format, opcodes, and verifier rules. Items below are intentions, not
release commitments; ordering may change as the design settles.

## Where Pmd is now

Pmd 1.0.28 is a working language and toolchain core:

- **Format and language.** The `.pd` binary format (version 1.2) with
  fixed 16-byte instruction frames, a symbolic `.pds` assembler form, and
  a single-pass static verifier covering SSA order, bounds, type lanes,
  function signatures, recursion and call-budget limits, and capability
  grants. The instruction set has **116 opcodes**, including closures
  with captures, module globals and constants, `result_i64` with
  `result_try`, strings, bytes, arrays, and JSON.
- **Native compilation.** The AOT compiler covers all 116 opcodes on
  Linux x86_64 and AArch64, emitting static executables (dynamic only
  for programs using FFI or SQLite). Windows PE (`windows-x86_64`)
  and macOS Mach-O (`macos-arm64`) backends cover the 59-opcode
  inline core subset; host-operation opcodes are rejected by name. Vector code uses
  SIMD (SSE2 2-wide `f64` on x86_64, NEON 2-wide on AArch64, with scalar
  tails), and the AOT heap is a 1 GiB bump allocator over a best-effort
  huge-page mapping.
- **Web and cloud.** Pmd Web serves HTTP/1.1 with keep-alive, custom
  handler headers, chunked bodies in both directions, and gzip, with
  built-in TLS via system OpenSSL
  (`--tls-cert`/`--tls-key`) or a reverse proxy, and an RFC 6455
  WebSocket echo endpoint at `/ws`. SQLite stdlib opcodes
  (`cap db`) use statically linked SQLite in release binaries
  (vendored public-domain amalgamation; system `libsqlite3` in
  source builds without `PMD_STATIC_SQLITE=1`). An AWS Lambda custom runtime is
  scaffolded by `pmd new --lambda`.
- **Tooling.** One `pmd` binary provides the interpreter, AOT compiler,
  package manager (path, registry, and git dependencies with a checksum
  lockfile), MCP server (`pmd mcp`, stdio, with tools, resources, and
  prompts; 22 tools including the differential testing
  engine, per-instruction telemetry, the autotuner, the
  ownership evidence tool, the columnar
  execution tool, and the formal soundness tool; every tool
  carries MCP annotations), LSP
  server (diagnostics, formatting, completion, hover,
  definition), formatter, a frame-level debugger/tracer, proof
  certificates with static bounds evidence and formal
  core-fragment evidence, and deterministic replay. Building
  Pmd itself needs only Cargo; there are no external crate dependencies.
- **Agent extensions.** A portable skill plus Claude Code
  plugin + self-hosted marketplace, Codex plugin/skill, Cursor
  rules, VS Code extension, Gemini CLI extension, and Cline
  rules ship in the repository (`docs/AGENT_EXTENSIONS.md`);
  `pmd new` scaffolds `AGENTS.md` + `.mcp.json`.
- **Releases.** Musl tarballs for x86_64 and AArch64, glibc dynamic
  tarballs for x86_64 and AArch64, an amd64 `.deb`, a VS Code
  `.vsix`,
  and `SHA256SUMS`, built by `scripts/package-release.sh`; `install.sh`
  installs from a tarball or from GitHub Releases
  (<https://github.com/PMD-Lang/pmd>). Documentation is available in
  12 languages at <https://pmdlang.com>.

### Known limits today

These are documented honestly so users can plan around them:

- Closures have the fixed signature `fn(i64) -> i64` (captures
  themselves are fully typed); globals are `i64`/`f64`/`bool`/`str` with
  literal initializers and reset per run or request; `result_i64` is the
  only result type.
- FFI takes integer/pointer-sized arguments and returns only (no floats,
  structs, or callbacks), is a full native-code trust boundary behind
  the `ffi` capability, and makes AOT output dynamic. AArch64 FFI
  binaries are compile-checked in the current environment; non-FFI
  AArch64 binaries are exercised under qemu-aarch64 when present, not
  yet on physical ARM hardware.
- Packed `reduce_sum` reassociates, so last bits may differ from the
  interpreter for non-exact inputs. The AOT heap never frees.
- Web serving, MCP, packages, the debugger, and Lambda run on the
  interpreter/host runtime; their Pmd programs compile natively, but the
  host loops are not AOT-compiled.
- HTTP has no HTTP/2 or range requests, `/ws` is echo-only (not
  programmable), TLS needs system OpenSSL on a Unix-like
  platform, and handler bodies are UTF-8 text. Windows/macOS
  AOT is core-subset only, not host-runtime parity.
- Packages pin exact versions only, registries are directories (no
  hosted service or authentication), and functions share one namespace.
- MCP is stdio-only. The LSP has no rename, references, or incremental
  sync, and caches package info per session. The debugger is frame-level
  and interpreter-only. Lambda payloads are JSON text up to 6 MiB and
  have been verified against a mock runtime API.
- There is no argv/env/stdin/exit-code/stderr opcode (116
  opcodes): CLI-style tools use a fixed-name config file for
  parameters, FFI `setenv`/`getenv` for environment, and FFI
  `write(2, ...)`/`exit(code)` for stderr and exit codes;
  `file_read_str "/dev/stdin"` works on Linux only (UTF-8,
  16 MiB cap). See `examples/apps/cli_tools/` and
  `docs/LIMITATIONS.md`.
- Formal soundness verification covers only a
  21-opcode i64/bool core fragment with definedness/dominance
  required: a machine-checked typing derivation and an
  independent checker guarantee reference-semantics evaluation
  is never stuck (defined errors only) within a stated step
  bound. The other 95 opcodes, native AOT code generation, and
  host memory safety are outside the theorem, and the induction
  argument is a documented proof sketch, not a proof-assistant
  development (see `docs/FORMAL.md`).
- There is no mutable aliasing (arrays and JSON are copy-on-write,
  captures are copies); versioned ownership covers owned
  `vec<f64>` buffers in main code only, not the whole heap, and
  mutation in loops/conditions is rejected. Capability-gated file
  access is not sandboxed to a directory.

Pmd today is a language and toolchain core to build on, not yet a full
replacement for a mature toolchain.

## Planned next

- **Compiler evidence and tuning:** hardware
  schedule hints and automatic hardware tuning shipped
  (advice-only hints, verified autotune candidates), and
  versioned memory ownership shipped (owned `vec<f64>`
  buffers in main code, generation tokens checked statically and
  at runtime; see `docs/LIMITATIONS.md` for the honest scope),
  and expanded SIMD operator fusion shipped (native
  x86_64 fused chains up to three binops with optional
  cmp/select_zero filter ending in reduce_sum or a vector
  result, bare filter-reduce, map-reduce, standalone AVX2
  cmp/select/select_zero), and linear-scan register allocation
 shipped (native x86_64 scalar values in r8..r11,
  frame slot as spill home, PMD_REGALLOC=off fallback; adopted
  after same-session measurement, see benchmarks/RESULTS.md).
  ZoneMap block skipping shipped (interpreter
  min/max metadata over arena/owned buffers, generation-keyed
  cache, full-scan fallback), and columnar execution shipped in
  columnar execution (host/CLI/MCP typed-column engine over JSON/SQLite rows
  and arena buffers, batch filter+aggregate with zone-map
  skipping, row-wise fallback; conversion cost and break-even
  measured in benchmarks/RESULTS.md), and formal soundness
  verification shipped (21-opcode i64/bool core
  fragment, typing-derivation proof objects re-validated by an
  independent checker, never-stuck theorem with a step bound,
  explicit trusted computing base; see `docs/FORMAL.md`). That
  completes the compiler-evidence sequence as planned:
  linear-scan register allocation, ZoneMap block
  skipping, columnar execution, formal
  soundness verification. Application-hardening
  fixes and complete example applications shipped
  (native host-effect opcodes inside functions, streaming
  interpreter stdout, ZoneMap site detection;
  `examples/apps/`), and repair-loop hardening with statically
  linked SQLite shipped in 1.0.28 (oracle-judged repair corpus,
  lane/opcode/name auto-apply rules, `cap db` in musl builds,
  AArch64 glibc asset, version-audit gate). Widening the formal fragment
  beyond the core, or a proof-assistant development of the
  induction, would be new work gated by the same difftest and
  benchmark discipline; neither exists today.

- **Richer types:** generic closure signatures and generic result types,
  beyond today's fixed `fn(i64) -> i64` closures and `result_i64`.
- **Native performance:** a freeing allocator for AOT programs.
- **Windows/macOS parity:** host-operation runtime for the PE and
  Mach-O backends beyond the 59-opcode core subset.
- **AOT-compiled web serving**, so the Pmd Web host loop itself runs as
  native code rather than on the interpreter runtime.
- **Packages:** version ranges instead of exact pins only, and a hosted
  registry with authentication alongside today's directory registries.
- **Editor support:** LSP rename and find-references, building on the
  current diagnostics, formatting, completion, hover, and definition.
- **MCP over HTTP**, in addition to today's stdio transport, so agents
  can reach the Pmd MCP server over the network.
- **Lambda:** streaming and binary payloads, and verification against
  real AWS rather than only a mock runtime API.
- **HTTP:** HTTP/2 and programmable WebSocket handlers for Pmd Web,
  complementing the current HTTP/1.1 server and `/ws` echo endpoint.

## How to influence the roadmap

Open an issue at <https://github.com/PMD-Lang/pmd/issues> describing the
problem you want solved, or see [CONTRIBUTING.md](CONTRIBUTING.md) for
how to propose a change. Anything that would alter the binary format,
the opcode set, or the verifier rules needs a design discussion and a
matching `SPEC.md` update before code.
