# Changelog

All notable changes to Pmd Language are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html)
for the toolchain. The `.pd` binary format is versioned separately; see
`SPEC.md`.

## [Unreleased]

## [1.0.4] - 2026-12-12

Proof certificates and deterministic replay: two ways to hand someone
evidence about a program instead of asking them to trust the issuer —
a certificate that a program verifies with exactly these capabilities
and limits, checked by recomputation rather than by signature, and a
hash-chained recording of a run that replays deterministically
without touching the outside world. Both are CLI subcommands and MCP
tools (the MCP server grows from 12 to 16 tools). The `.pd` format
(v1.2), the 112-opcode instruction set, and the verifier rules are
unchanged from 1.0.3.

### Added

- **Proof certificate** (`pmd certify <file> [--out FILE] [--json]`,
  MCP `certify`): issues a JSON certificate
  (`pmd-proof-certificate/1`, default `<file>.cert.json`) for a
  program that verifies, and refuses programs that do not. The
  certificate binds the semantic SHA-256 fingerprint, the `.pd`
  digest and size (`pdSha256`/`pdBytes`), frame counts, function
  signatures (name/params/returns/captures/frames), globals and
  arenas, capabilities declared/used/unused, every effect site
  (frame/op/capability/detail), FFI libraries, `maxCallDepth` and
  `callBudget`, a budget summary (estimated executed frames/calls,
  arena bytes, unknowns), `formatVersion` 1.2,
  `pmdVersion`/`verifierVersion`, and a `claim`, sealed with a
  SHA-256 `digest` over the canonical JSON.
- **Certificate checking** (`pmd verify-cert <file> <cert.json>
  [--json]`, MCP `verify_cert`): trusts nothing from the issuer — it
  re-verifies the program and recomputes every field independently,
  exiting 1 if the certificate is invalid. Edited fields, forged
  capabilities, a certificate for a different program, and raised
  limits are all detected. Honest limit: this is **not a
  cryptographic signature** (there is no key and no issuer identity),
  so anyone can certify a program that truly verifies with exactly
  those capabilities — but no certificate can be made to validate
  for a different program, wider capabilities, higher limits, or a
  program the verifier rejects.
- **Deterministic replay** (`pmd record <file> [--out FILE] [--json]
  [--call FN --arg S ...]`, `pmd replay <file> <recording.json>
  [--json]`, MCP `record`/`replay`): `record` executes in the
  interpreter and records every capability effect in order — clock,
  random (seed/next/range/f64), file read/write/append/exists, FFI,
  and print — as a `pmd-replay-recording/1` JSON recording with the
  program fingerprint, the entry (main, or a call with arguments, so
  web/Lambda handler invocations record via `--call`), hash-chained
  events (seq/frame/op/input/output/chain), `finalChain`, printed
  `lines`, `last`, `error`, and a digest seal. `replay` re-runs the
  program feeding back the recorded outputs: it never reads the
  clock or RNG, never touches the filesystem (writes are matched and
  counted, not performed), and never calls FFI, exiting 1 on any
  divergence — a different effect or input, extra/missing/reordered
  events, different output, result, or error, or an edited recording
  (digest and hash chain). A failing run records and replays its
  error faithfully. Honest limits: interpreter-only (native AOT
  binaries do not record or replay), and a recording contains the
  data effects returned (file contents, FFI results), so it is as
  sensitive as the data the program touched.
- **Documentation updated in all 12 languages:** README and
  `docs/i18n/` summaries describe proof certificates and
  deterministic replay and the 16-tool MCP server in each language;
  `SPEC.md` gains §17 (proof certificates and deterministic replay),
  and `AGENTS.md`, `llms.txt`, and `llms-full.txt` teach agents when
  to reach for each tool. Benchmark figures are unchanged and still
  attributed to the recorded 1.0.2 run in `benchmarks/RESULTS.md`.

### Changed

- Test suite grown to 169 tests, including `tests/proof_replay.rs`
  (13 tests: certificate issue/check, tamper and forgery detection,
  record/replay round-trips, divergence detection, MCP tools, CLI
  exit codes).
- Release packaging rebuilt for 1.0.4: musl-static x86_64 and
  AArch64 tarballs, the amd64 `.deb`, and `SHA256SUMS`, via
  `scripts/package-release.sh`; `install.sh` pins 1.0.4 by default.

## [1.0.3] - 2026-12-12

Agent analysis tools: four machine-readable answers about a program —
repair, audit, diff, budget — as CLI subcommands and MCP tools (the
MCP server grows from 8 to 12 tools). None of them executes the
program it analyzes. The `.pd` format (v1.2), the 112-opcode
instruction set, and the verifier rules are unchanged from 1.0.2.

### Added

- **Repair loop** (`pmd repair <file> [--json] [--max-rounds N]
  [--write] [--out FILE]`, MCP `repair`): feed it a broken program
  and get, per round, the structured diagnostic plus concrete
  machine-readable patches (`kind`, `description`, `line`,
  `before`/`after`, `applied`). Safe, unambiguous fixes are applied
  automatically and re-checked until the program verifies (default
  8 rounds, max 32): `add_capability` (declare a required
  capability), `fix_opcode` / `fix_capability_name` (unique closest
  name within edit distance 2 — `prnt_i` → `print_i`, while
  ambiguous `add` is only suggested, never applied). Everything
  else is a suggestion patch for the agent: `swap_lane_opcode`
  (`add_f` → `add_i`), `insert_conversion`, `fix_value_name`,
  `clamp_limit`, `manual`. `--write`/`--out` save only a verifying
  result; exit code 1 when the program was not repaired. A `.pd`
  input is decompiled first.
- **Capability audit** (`pmd audit <file> [--json] [--allow a,b]
  [--deny a,b] [--fail-on-unused]`, MCP `audit`): declared vs
  actually used capabilities, unused declarations, used-but-
  undeclared (never-verified `.pd` only), and every effect site —
  frame, opcode, capability, literal file path or FFI
  `library:symbol` when statically known (`net` counts as used for
  an HTTP `handle`). Policy verdict for CI with exit code 1 on
  violation; unknown capability names in a policy are an error,
  never a silent pass.
- **Semantic diff / fingerprint** (`pmd diff <a> <b> [--json]
  [--fail-on-diff]`, MCP `diff`): canonical SHA-256 fingerprint of
  the frame graph — per-frame hashes cover opcode, segment
  signature, operand frame hashes (Merkle-style through the SSA
  graph), and resolved immediates, so comments, source lines, SSA
  names, and pool ordering are invisible while value/operand/effect
  changes propagate downstream. The diff reports opcode-mix delta,
  capability/function/signature/global/limit changes, frames
  added/removed, and behavior-risk flags (capability widened,
  signature removed/changed, new effect sites, limits raised).
  SHA-256 is implemented in-tree (no external crates) and checked
  against the standard test vectors.
- **Budget estimate** (`pmd budget <file> [--json] [--max-frames N]
  [--max-executed-frames N] [--max-arena-bytes N]
  [--max-call-depth N] [--max-call-budget N] [--strict-unknown]`,
  MCP `budget`): frame counts, estimated executed frames (constant
  loop counts folded, including nesting and constant arithmetic;
  non-recursive calls expanded; an upper bound when jumps skip
  frames), estimated calls, static call depth, recursive functions,
  loop bounds, and arena/string/frame memory, with a verdict
  against caller-supplied budgets (exit 1 over budget). Runtime
  loop counts, recursion, and closure calls are reported as
  unknown with reasons, never as zero.
- **Documentation updated in all 12 languages:** README and
  `docs/i18n/` summaries describe the four analysis tools and the
  12-tool MCP server in each language; `SPEC.md` gains §16 (agent
  analysis tools), and `AGENTS.md`, `llms.txt`, and `llms-full.txt`
  teach agents when to reach for each tool. Benchmark figures are
  unchanged and still attributed to the recorded 1.0.2 run in
  `benchmarks/RESULTS.md`.

### Changed

- Test suite grown to 156 tests, including `tests/agent_tools.rs`
  (repair-to-pass simulation, audit policy, fingerprint/diff,
  budget verdicts, MCP tools, CLI exit codes).
- Release packaging rebuilt for 1.0.3: musl-static x86_64 and
  AArch64 tarballs, the amd64 `.deb`, and `SHA256SUMS`, via
  `scripts/package-release.sh`; `install.sh` pins 1.0.3 by default.

## [1.0.2] - 2026-12-12

Benchmarks and first-class AI-agent support: a reproducible benchmark
suite with published results, an expanded MCP server, structured
diagnostics, and agent-facing documentation. The `.pd` format (v1.2),
the 112-opcode instruction set, and the verifier rules are unchanged
from 1.0.1.

### Added

- **Benchmark suite** (`benchmarks/bench.py`): one script that measures
  the interpreter against AOT native code (recursion, strings, JSON,
  vectors, arrays, file I/O, startup), the same workloads against
  Rust (`rustc -O`), Node, and Python, Pmd Web HTTP throughput/latency,
  verifier scaling (1k/10k/100k frames), compile time, and binary
  size. Every implementation of a workload must produce identical
  output or the run aborts. Go is reported as not measured when no
  `go` binary is present.
- **Published results** (`benchmarks/RESULTS.md`): the recorded
  2026-12-12 run on a shared AMD EPYC VM (best of 5, process startup
  included), with method and limitations stated plainly. Headlines:
  native vs interpreter — fib(27) 22.4x, strings 10.7x, small-array
  churn 7.4x, JSON 2.1x, vectors 1.8x, startup 0.2 ms, and native
  loses file I/O (0.4x); Pmd Web `/api/hello` at 2,948 req/s (single
  keep-alive connection, Python client); the verifier checked a
  generated 100k-frame program in 246 ms; `pmd build` compiles a
  small program to a static native binary in ~2 ms (8.2-98 KB).
  README (English and Vietnamese) and the website carry the same
  numbers, including where Pmd loses.
- **MCP server expanded to 8 tools** (`pmd mcp`): `check`, `run`,
  `inspect`, `fmt`, and `decompile` are joined by `new` (scaffold a
  hello/web/lambda project, returning the files or writing them to an
  explicit path), `benchmark` (time interpreter vs native, with
  output-match checking), and `explain` (explain a program's
  structure, or an error's code, position, and fix). Resources now
  also include `pmd://llms`, `pmd://llms-full`, `pmd://agents`, and
  `pmd://examples/agent/*`; the `write-program`, `review-program`,
  `explain-program`, and `fix-program` prompts point at them.
- **Structured diagnostics:** assembler, verifier, and runtime errors
  are classified into a `Diagnostic` with a stable machine-readable
  code (`PMD_CAPABILITY`, `PMD_SSA_ORDER`, `PMD_LANE_MISMATCH`,
  `PMD_UNKNOWN_OPCODE`, and more), the frame and/or source-line
  position when known, and a concrete fix hint when one can be
  derived. MCP tool failures return this as `structuredContent`
  (`ok: false`, `error`, `code`, `frame`/`line`, `hint`); plain-text
  CLI errors carry the same information as `(source line N)` plus a
  `; hint: ...` suffix, and the LSP publishes the same diagnostics.
- **Agent-facing documentation:** `llms.txt` (summary) and
  `llms-full.txt` (full reference: all 112 opcodes, lanes, CLI,
  web/Lambda contracts, examples) at the repository root, and
  `AGENTS.md` — the short operating manual for writing correct
  `.pds` (core syntax, capabilities, the check/run/build workflow,
  common errors and fixes). All three are embedded as MCP resources.
- **Agent examples** (`examples/agent/`): small complete `.pds`
  programs written the way an agent should write Pmd — `hello.pds`,
  `web_handler.pds`, `json_api.pds`, and `file_io.pds` — each also
  served as an MCP resource.
- **Documentation updated in all 12 languages:** README and
  `docs/i18n/` summaries carry the 1.0.2 benchmark figures and the
  AI-support summary in each language; version references bumped
  across install guides, `CITATION.cff`, `.zenodo.json`, and the
  AWS/NVIDIA application drafts.

### Changed

- Test suite grown to 136 tests, including MCP agent-tool coverage
  (`tests/mcp_agent.rs`).
- Release packaging rebuilt for 1.0.2: musl-static x86_64 and
  AArch64 tarballs, the amd64 `.deb`, and `SHA256SUMS`, via
  `scripts/package-release.sh`; `install.sh` pins 1.0.2 by default.

## [1.0.1] - 2026-12-12

First public release of Pmd Language, by Pham Van Thuong
(&lt;thuong@pmdlang.com&gt;). Website: <https://pmdlang.com>.
Repository: <https://github.com/PMD-Lang/pmd>.

### Added

- **Language and format.** The `.pd` binary format (version 1.2): programs
  are graphs of fixed 16-byte instruction frames, with a symbolic `.pds`
  assembler form that assembles to `.pd` and decompiles back. A static
  verifier checks SSA order, bounds, type lanes, function signatures,
  recursion and call-budget limits, and capability grants before anything
  executes.
- **112 opcodes** covering arithmetic, control flow, functions with
  bounded recursion, closures with captures, module globals and constants,
  `result_i64` with error propagation, strings, bytes, arrays, and JSON.
- **Capability-gated effects.** Console, file read/write, clock, random,
  TCP networking, and C-ABI FFI are each behind an explicit capability
  grant declared in the program header and enforced by the verifier.
- **Interpreter** in the single `pmd` binary (`pmd run`, `pmd check`,
  `pmd inspect`, `pmd decompile`).
- **Native AOT compiler** (`pmd build --target x86_64` / `--target
  aarch64`) covering all 112 opcodes on both Linux targets, emitting
  static, self-contained executables, with SIMD vector code generation
  (SSE2 on x86_64, NEON on AArch64) and a huge-page-backed heap.
- **Pmd Web** (`pmd new --web`, `pmd serve`): an HTTP/1.1 server with
  keep-alive, chunked request and response bodies, custom handler
  headers, gzip, static files, and JSON APIs, with handlers written in
  Pmd. TLS is terminated by a reverse proxy; samples are included.
- **AWS Lambda** custom runtime scaffolding (`pmd new --lambda`) and a
  local runtime-API runner (`pmd lambda-run`).
- **Package manager** (`pmd install`, `pmd publish`) with path, registry,
  and git dependencies, exact version pins, immutable published versions,
  and a checksum lockfile (`pmd.lock`, verified with `--locked`).
- **Agent and editor tooling:** an MCP server over stdio (`pmd mcp`) with
  tools, resources, and prompts; an LSP server (`pmd lsp`) with
  diagnostics, formatting, completion, hover, and go-to-definition; a
  `.pds` formatter (`pmd fmt`); and a frame-level debugger and tracer
  (`pmd debug`, `pmd trace`).
- **Project scaffolding** (`pmd new`) for plain, web, and Lambda projects.
- **Release packaging:** Linux tarballs for x86_64 and AArch64, an amd64
  `.deb` package, `SHA256SUMS` for verification, and `install.sh`.
  Building from source needs only Cargo; the toolchain has no external
  crate dependencies.
- **Documentation** in 12 languages, plus `SPEC.md` as the normative
  description of the format, opcodes, and verifier rules.

### Licensing

- Dual-licensed under **MIT OR Apache-2.0**; see `LICENSE-MIT`,
  `LICENSE-APACHE`, and `NOTICE`. The Pmd name and logo are covered by
  `TRADEMARK.md`.

[Unreleased]: https://github.com/PMD-Lang/pmd/compare/v1.0.4...HEAD
[1.0.4]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.4
[1.0.3]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.3
[1.0.2]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.2
[1.0.1]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.1
