# Changelog

All notable changes to Pmd Language are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html)
for the toolchain. The `.pd` binary format is versioned separately; see
`SPEC.md`.

## [Unreleased]

## [1.0.28] - 2026-12-14

Cross-platform distribution: Pmd now ships release assets for
Linux, Windows, and macOS, with self-hosted package channels.
No opcode is added (116), binary format 1.2 is unchanged, MCP
stays at 22 tools, 301 tests.

### Added

- **Windows asset** `pmd-1.0.28-windows-x86_64.zip` (`pmd.exe`,
  statically linked SQLite) and **macOS assets**
  `pmd-1.0.28-macos-arm64.tar.gz` /
  `pmd-1.0.28-macos-x86_64.tar.gz`, cross-built with
  cargo-zigbuild in `scripts/package-release.sh` and
  smoke-tested on the native windows-2025 / blacksmith-6vcpu-macos-15 CI legs.
  The interpreter is complete on all three systems; Windows/
  macOS AOT remains the 59-opcode core subset.
- **Homebrew tap formula** (`packaging/homebrew/pmd.rb`,
  mirrored to `PMD-Lang/homebrew-pmd`):
  `brew install PMD-Lang/pmd/pmd` on macOS and Linux.
- **Scoop bucket manifest** (`packaging/scoop/pmd.json`,
  mirrored to `PMD-Lang/scoop-pmd`) and **`install.ps1`**
  Windows installer with SHA256SUMS verification;
  `install.sh` now also downloads macOS assets and verifies
  checksums.
- **Prepared manifests** for winget, Chocolatey, AUR
  (`pmd-bin`), Snap (classic confinement, compiler category),
  and nixpkgs under `packaging/`, regenerated with real asset
  hashes by `scripts/update-packaging.py`. Channel status,
  costs, and pending reviews/accounts: `docs/DISTRIBUTION.md`.
  Windows/macOS binaries are not code-signed/notarized yet.

## [1.0.27] - 2026-12-14

AI agent extensions: the agent workflow is now packaged for the
major AI coding agents. No opcode is added (116), binary format
1.2 is unchanged, and MCP stays at 22 tools; the test suite grows
to 301 tests.

### Added

- **Portable agent skill** (`skills/pmd/SKILL.md` with workflow /
  MCP-tools references and a runnable example), with identical
  copies in `.claude/skills/pmd/` and `.agents/skills/pmd/` for
  Claude Code / Codex project discovery.
- **Claude Code plugin + self-hosted marketplace** at the
  repository root (`.claude-plugin/plugin.json`,
  `.claude-plugin/marketplace.json`, `.mcp.json`):
  `claude plugin marketplace add PMD-Lang/pmd`, then
  `claude plugin install pmd@pmd-lang` — no directory approval
  needed.
- **Codex plugin** (`.codex-plugin/plugin.json` + `skills/` +
  `.mcp.json`), **Cursor rules + MCP config** (`.cursor/`),
  **Gemini CLI extension** (`gemini-extension.json` +
  `GEMINI.md`), **Cline rules** (`.muserules/`), and per-client
  MCP config samples (`agents/configs/`). Install guide:
  `docs/AGENT_EXTENSIONS.md`.
- **VS Code extension** (`editors/vscode/`): `.pds`/`.pd`
  highlighting for all 116 opcodes, snippets, a dependency-free
  `pmd lsp` client (diagnostics, formatting, completion, hover,
  definition), check/run/repair/audit commands, and an MCP
  server definition provider for agent mode. Each release ships
  `pmd-<version>.vsix` (built by `scripts/package-vsix.py`,
  validated with vsce); Marketplace publication still needs a
  Microsoft publisher account owned by the project.
- **MCP tool annotations.** Every tool in `tools/list` carries
  `readOnlyHint` / `destructiveHint` / `idempotentHint` /
  `openWorldHint`: analysis tools and `replay` are read-only,
  `run`/`benchmark`/`record`/`telemetry` are destructive +
  open-world, `new`/`autotune` write files/cache, `difftest`
  executes only generated stdio programs. Hints for approval
  UX; capability declarations remain the gate.
- **Scaffold agent files.** `pmd new` (hello/web/lambda, CLI and
  MCP `new`) now also generates `AGENTS.md` + `.mcp.json` in
  the new project.
- **Agent-pack gate.** `scripts/check-agent-pack.py` validates
  manifests/configs (including the command/args split), skill
  copy identity, and version sync; it runs in CI lint. The
  version audit also inspects `.vsix` assets, and release
  tarballs ship the agent pack.

### Fixed

- **MCP config samples.** Website pages (12 languages),
  `/.well-known/mcp.json`, and generator templates wrote
  `"command": "pmd mcp"` with empty args, which MCP clients
  cannot exec; all now use `"command": "pmd"`,
  `"args": ["mcp"]`.
- **llms sync.** Repository and website `llms.txt` /
  `llms-full.txt` are identical again, including the agent
  extensions section; a stale test count in the 1.0.25 history
  entry is corrected (285, not 293).

Known limits unchanged: musl builds cannot dlopen (FFI/TLS need
a glibc build or the .deb; SQLite is static), formal soundness
covers the 21-opcode core fragment only, Windows/macOS AOT is
the 59-opcode core subset. Directory listings that need owner
accounts/review (VS Code Marketplace, Anthropic/OpenAI plugin
directories, MCP Registry) are not claimed; the in-repo
packages install without them.

## [1.0.26] - 2026-12-13

Correctness fixes from adversarial review of the previous
release. No opcode is added (116), binary format 1.2 is
unchanged, and MCP stays at 22 tools; the test suite grows
to 293 tests.

### Fixed

- **Repair capability-policy bypass.** The repair policy read
  declared capabilities with a text scan that only recognised
  `cap ` followed by comma-separated names, while the
  assembler tokenises `cap` on any whitespace with commas
  optional. A program declaring a denied capability as
  `cap\tstdio ffi` (tab, vertical tab, form feed, or no
  comma) therefore repaired with `ok: true` under
  `--deny ffi`, in both the CLI and MCP, even though `audit`
  caught it. Declared capabilities are now read from the
  assembled program, exactly as audit does (with a
  fail-closed token scan only for source that does not
  assemble yet). Deny still wins over allow/escalation, and
  `--write` never writes a policy-violating program.
- **Native stack overflow on deep recursion with many
  locals.** A function with about 8,000 locals recursing to
  depth 63 (or 2,000 locals at depth 255) segfaulted
  natively while the interpreter ran it correctly, because
  segment frames lived on the default process stack. The
  native entry now reserves a frame stack sized from the
  program's declared call depth and largest frame (plus
  runtime headroom): Linux x86_64/AArch64 switch to an
  `mmap`ed stack, macOS ARM64 does the same around the
  dyld entry, and Windows PE reserves the computed size.
  If the reservation would exceed 64 GiB or cannot be
  allocated, the failure is a deterministic compile/runtime
  error, never a crash. Results are unchanged; the only
  cost is one extra `mmap` at native startup; large
  segment frames also probe each stack page on entry,
  which Windows guard-page stack growth requires.
- **Packaging.** Release assets are rebuilt from the tagged
  tree and the version audit now inspects the packaged
  assets themselves: asset names and the packaged binary
  must carry the canonical version, `install.sh` must pin
  it, docs inside the asset must not contradict the
  release, `LICENSE-APACHE` ships beside `LICENSE-MIT` and
  `NOTICE`, and file permissions are normalised to 644/755
  (docs/examples were group-only 0660/0770). The `.deb` is
  built with gzip data so the audit can read it.
- **MCP `run` partial stdout.** A runtime error after some
  printed lines dropped those lines; `run` now returns the
  lines printed before the error together with the error
  (`isError: true`), matching the CLI, telemetry, and
  record. Analysis tools (`repair`, `audit`, `diff`,
  `budget`, `replay`, `verify_cert`) keep reporting
  `ok: false` with `isError: false`, because the report is
  the successful result.
- **JSON `-0` sign.** Parsing `"-0"` produced `+0` and
  stringifying `-0.0` produced `0`, in the interpreter and
  the native runtime; the IEEE sign is now preserved
  (`-0` round-trips). `json_from_i64` keeps its existing
  semantics by design: JSON numbers are f64, so values are
  exact only up to `|v| <= 2^53` and round to the nearest
  f64 beyond that; this is now documented in SPEC/AGENTS
  instead of changing behaviour.
- **Arena generator validation.** `gen seq_mod 0` and
  negative moduli were silently accepted (generating
  zeros); the assembler now rejects `seq_mod <= 0` and the
  verifier rejects it in hand-crafted `.pd` files. A
  generator parameter outside i32 range (or not a number)
  now says so instead of claiming the parameter is
  missing.
- **Repair suggestions.** A lane conversion that changes
  the semantic domain — an i64/f64 converted to `str` for
  a file path (`file_read_str`, `file_write_str`,
  `file_append_str`, `file_exists`) or SQL text
  (`sqlite_open`, `sqlite_exec`, `sqlite_query`) — is now
  suggested, never auto-applied: digits becoming a filename
  or query is a logic decision. Typo repair now replaces
  the opcode/operand token, not an identically spelled
  left-hand side (`%prnt_i = prnt_i %x` repairs the opcode
  and keeps the name).

### Documentation

- Website `llms.txt` / `llms-full.txt` no longer describe
  repair as applying a missing-capability fix: adding a
  capability needs explicit approval and deny wins.
  `.well-known/mcp.json` has a valid cargo install command
  and lists all 18 resources the server actually serves.
  A mislabelled history paragraph (application hardening
  was tagged with the wrong version/test count) is
  corrected.

## [1.0.25] - 2026-12-13

- **Repair-loop hardening, statically linked SQLite, and two
  more example applications**: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 285 tests.
  Measured: repair corpus 54/54 (48 broken programs + 6 MCP
  parity, oracle-judged; 38/48 before the new rules); musl
  static binary runs `examples/sqlite.pds` and the kv_store
  acceptance suite, FFI still fails there with the documented
  dlopen limitation; binary size grows about 1.4 MB from the
  amalgamation; focused regression gate vs 1.0.24 with no
  workload regressed beyond shared-host noise (a `#[cold]`
  diagnostic classifier restored JSON interpreter parity);
  difftest 10,000/10,000 + 200 native; tests 279 → 285.

## [1.0.24] - 2026-12-13

Application-hardening fixes found by building complete example
applications, plus those applications in `examples/apps/`.
Binary format 1.2 and the 116-opcode set are unchanged: there
is no new opcode and program semantics do not change. MCP
stays at 22 tools.

### Fixed

- **Native x86_64 segfault for host-effect opcodes inside a
  function.** `file_exists`, `file_read_str`, `ffi_call_*`,
  `time_now_ms` (and the other embedded-runtime opcodes) inside
  a `fn` crashed the native binary with SIGSEGV when the call
  depth was even; the interpreter was correct, and one more
  nesting level worked again. Root cause: segment prologues did
  not align the stack, so the embedded runtime (compiled SysV
  code with aligned SSE) was entered on the wrong stack parity
  depending on call depth. The prologue now aligns `rsp` so
  every segment runs at the same parity at any depth
  (recursion included). AArch64 was unaffected (its stack stays
  16-byte aligned). Regression tests cover the host-op matrix
  inside functions at even/odd/recursive depths, interpreter
  vs native, register allocation on and off.
- **Interpreter stdout loss and reordering.** Printed lines
  were collected and only emitted by `pmd run` after a
  successful run, so output was lost when a runtime error or
  an FFI `exit` ended the program and reordered after direct
  FFI `write` output; native binaries print immediately.
  `pmd run` now streams each line (write + flush) as it
  executes — the library exposes `run_streaming` /
  `run_with_schedule_streaming` with an `OutputSink` — so
  stdout survives errors and FFI exit and stays in program
  order, matching native byte-for-byte.
- **ZoneMap site dropped by a later derived-vector
  filter-reduce.** Pattern detection treated every frame's
  `imm` field as a frame reference, so a later constant whose
  pool index numerically equalled an intermediate frame made
  `pmd zonemap` drop the earlier prunable site and its block
  skipping (results stayed correct). Detection now counts
  only fields that actually hold frame indices for each
  opcode (plus jump/loop targets); sites are reported and
  used regardless of pattern order.

### Added

- **Example applications** (`examples/apps/`): `rest_tasks`
  (REST API + SQLite + static web UI, handler in Pmd),
  `cli_tools` (config-file CLI, JSON/file processing, FFI
  env/stderr/exit-code tools), and `pipeline` (SIMD fusion,
  ZoneMap, columnar, autotune, certify/formal, ownership,
  telemetry, difftest). Each has an independent Python
  acceptance suite with an oracle and interpreter/native
  parity checks: 62 checks, 60 cases / 417 checks, and 76
  checks respectively, all passing on 1.0.24.
- Interpreter dead-source (take) analysis now uses a bitmap
  instead of a hash set for its per-frame check.

### Measured

- Focused regression gate against a same-session 1.0.23
  baseline built from source (interleaved, best/median of 15,
  ms; outputs asserted identical): no workload regressed
  beyond shared-host noise. The ZoneMap repro (sorted arena,
  derived filter-reduce after the pattern) now reports its
  site and runs 7.0 ms with skipping vs 8.2 ms with
  `PMD_ZONEMAP=off` (best of 15, whole CLI invocation).
  Verification: difftest seed 20261213 passes 10,000/10,000 +
  200 native; 279 tests. Full table in
  `benchmarks/RESULTS.md`.

## [1.0.23] - 2026-12-13

Formal soundness verification for a core opcode fragment.
Binary format 1.2 and the 116-opcode set are unchanged: there
is no new opcode, native AOT is unchanged, and program semantics
do not change. MCP grows from 21 to 22 tools.

### Added

- **Formal soundness verification**: a 21-opcode `i64`/`bool`
  core fragment (`const_i64`, `const_bool`, `param`, `arg`,
  `arg_push`, `call`, `return`, `add_i`, `sub_i`, `mul_i`,
  `div_i`, `cmp_gt_i`, `cmp_lt_i`, `cmp_eq_i`, `select`,
  `not_bool`, `and_bool`, `or_bool`, `jump_if_false`,
  `print_i`, `print_bool`; `stdio` only, no
  arenas/globals/captures, `i64`/`bool` signatures,
  definedness/dominance required, jumps strictly inside their
  segment, functions ending in `return`) carries a
  typing-derivation proof object (`pmd-formal-proof/1`) that an
  independent checker re-derives from the program without
  calling the prover or the general verifier. Forged, edited,
  resealed, stale-version, or wrong-program proofs are
  rejected; the digest seal is tamper-evidence, not the basis
  of trust. Theorem `core-soundness/1`: with an accepted proof,
  reference-semantics evaluation is never stuck — it completes
  or ends in a defined error (integer overflow, division by
  zero, call depth, call budget) within
  `(call_budget + 1) * frames` steps. 358 progress cases over
  boundary values are machine-checked on every assessment;
  agreement with the interpreter on the fragment is
  differential-tested. The induction argument is a documented
  proof sketch, not a proof-assistant development. Surfaces:
  `pmd formal <file> [--json] [--proof-out FILE]
  [--check-proof FILE] [--eval]`, the MCP `formal` tool (22
  tools total), and certificate `formalEvidence`
  (`proven_core` / `not_in_core_fragment` with the precise
  reason) beside `boundsEvidence`, recomputed by
  `verify-cert`. The other 95 opcodes, native AOT code
  generation, and host memory safety are explicitly not
  covered. Full statement, semantics, typing rules, and
  trusted computing base: `docs/FORMAL.md` and SPEC.md
  section 26. Example: `examples/formal.pds`.

### Measured

- Same-session, shared AMD EPYC VM, host-kernel measurement
  (`cargo run --release --example formal_bench`, median of
  51 repetitions below 50k frames, 15 at 100k): proving and
  checking are single passes plus a dominance sweep. At
  100,000 frames, prove takes about 52.5 ms, independent
  check about 41.3 ms, full assessment (prove + check) about
  92.7 ms for a straight-line chain and about 120.3 ms for a
  jump-heavy shape, against about 3.7-9.3 ms for the general
  verifier on the same programs; the 358 progress cases cost
  about 5.3 ms on first use per process and are cached
  afterwards. There is no run-time cost: nothing is added to
  program execution, native or interpreted. Full table in
  `benchmarks/RESULTS.md`.
- Focused regression gate against a same-session 1.0.22
  baseline: no workload regressed beyond shared-host noise
  (formal verification adds no run-time cost).
  Verification: difftest seed 20261213 passes 10,000/10,000 +
  200 native; 273 tests.

## [1.0.22] - 2026-12-13

Columnar execution. Binary format 1.2 and the 116-opcode set are
unchanged: there is no new opcode and native AOT is unchanged.
MCP grows from 20 to 21 tools.

### Added

- **Columnar execution**: a host-side typed-column engine converts
  row-shaped data — a JSON array of objects (the shape
  `sqlite_query` returns) or a program's arena/owned buffers —
  into `f64`/`i64`/`bool`/dictionary-encoded string columns with a
  validity bitmap per column and per-block zone-map metadata on
  numeric columns. A query is one optional comparison filter
  (`>`, `<`, `==`, `>=`, `<=`, `!=`; `bool` and string columns
  support only `==`/`!=`) plus one aggregate (`count`, `sum`,
  `min`, `max`, `avg`), executed in 1024-row batches; blocks
  whose metadata proves the filter cannot match are skipped.
  Missing keys and JSON `null` are null: a null never satisfies a
  filter (including `!=`) and is skipped by aggregates. A column
  mixing non-null JSON types, or holding nested arrays/objects,
  is rejected at conversion. `sum`/`avg` accumulate matched
  non-null values sequentially in original row order,
  bit-identical to a row scan for every batch size and worker
  count; NaN never matches `>`/`<`/`==`/`>=`/`<=`, always
  matches `!=`, propagates into `sum`/`avg`, and is ignored by
  `min`/`max`; `i64` sums accumulate in `i128` and error past
  the `i64` range. Surfaces: the host Rust API
  (`ColumnTable::from_json_rows`, `from_sqlite_rows`,
  `from_program_arenas`, typed `add_*_column` builders),
  `pmd columnar <file.json|file.pds> [--where col>value]
  [--agg sum:col] [--json]`, and the MCP `columnar` tool
  (21 tools total). A program's schedule hint sets batch size
  and worker cap. `PMD_COLUMNAR=off` selects the row-wise
  fallback with identical results. Examples:
  `examples/columnar.json`, `examples/columnar.pds`. There is no
  interpreter peephole; see SPEC.md section 25.

### Measured

- Same-session, shared AMD EPYC VM, host-kernel measurement,
  median of 15 at 1M four-column JSON rows, outputs identical,
  against the built-in row-wise scan over the same JSON values
  (not an external engine): conversion costs about 156-162 ms,
  so a single query on fresh data loses to the row scan
  (first-query ratio about 0.19x at ~1% selectivity) and the
  table breaks even after roughly 5 repeated queries at 1M rows;
  it never pays at 100 rows. Query-only ratios (conversion
  excluded): sorted 1M at ~1% selectivity 1797x (966/977 blocks
  skipped), ~50% 49x; unsorted 1M 21-27x with 0 blocks skipped;
  dictionary string filter 4.07x. Full table and attribution in
  `benchmarks/RESULTS.md`.
- Focused regression gate against a same-session 1.0.21
  baseline: no workload regressed beyond shared-host noise.
  Verification: difftest seed 20261213 passes 10,000/10,000 +
  200 native; 265 tests.

## [1.0.21] - 2026-12-13

ZoneMap block skipping, packaging fix, and a native-compiler panic
fix. Binary format 1.2 and the 116-opcode set are unchanged: there
is no new opcode. MCP stays at 20 tools.

### Added

- **ZoneMap block skipping** in the interpreter: per-block
  min/max/count/NaN-count metadata (1024-element blocks) over arena
  and owned `vec<f64>` buffers, cached per buffer and ownership
  generation (mutation installs a new generation; stale metadata
  is never reused). The consecutive `cmp_*_f` + `select_zero` +
  `reduce_sum` and `cmp_*_f` + `reduce_count` patterns skip blocks
  whose min/max prove the predicate cannot match; everything else
  falls back to the ordinary full scan, and native AOT is
  unchanged. Results are bit-identical to the unfused frames,
  including NaN (never matches gt/lt/eq), infinities, and the
  -0.0 empty/all-(-0.0) sum. `PMD_ZONEMAP=off` disables skipping.
  `pmd zonemap <file> [--json]` reports buffer block metadata and
  prunable pattern sites without executing the program;
  `examples/zonemap.pds` is runnable.
- **glibc dynamic Linux build**: `pmd-1.0.21-linux-x86_64-glibc.tar.gz`
  joins the musl static tarballs, and the `.deb` now ships the
  glibc binary with `Depends: libc6 (>= 2.34), libsqlite3-0`. The
  musl static-pie build has no dynamic loader, so interpreter
  SQLite, FFI, and TLS fail there with "Dynamic loading not
  supported"; that limitation is now documented in the install
  guides, and `scripts/smoke-release.sh` verifies packaged
  binaries against `examples/sqlite.pds` and `examples/ffi.pds`
  (glibc passes, musl fails with the documented message). No
  aarch64 glibc tarball yet (no cross sysroot in the release
  environment); aarch64 remains musl-only with the same documented
  limitation. `install.sh` downloads the glibc build by default on
  x86_64 (`PMD_LIBC=musl` overrides).

### Fixed

- **Native compiler panic on an empty main segment**: a
  function-only program (for example an HTTP handler with no main
  code) made `pmd build --target x86_64` panic in the register
  allocator, which indexed its barrier table at
  `segment.start == frames.len()`. Empty segments have no frames
  and need no barrier; such programs now build and run (empty main
  exits 0) on x86_64 and AArch64.

### Measured

- Same-session, shared AMD EPYC VM, interpreter, median of 9
  including startup, outputs identical zonemap on/off: sorted 1M
  arena, threshold at 99% selectivity, 200 filter-reduce passes:
  12.6 ms vs 510.3 ms off; 50% selectivity: 149.4 vs 504.1 ms;
  no-skip repeating data (every block spans the threshold):
  295.0 vs 512.5 ms — that gain is the single fused pass, not
  skipping, and is published as such. Host-kernel measurement:
  metadata build about 1.1-2.1 ms per 1M elements; unsorted random
  data skips 0 blocks and the kernel measured about 0.82x a plain
  single-pass scan in one session. Full tables and the focused
  regression gate against 1.0.20 are in `benchmarks/RESULTS.md`;
  no workload regressed beyond shared-host noise.
- Release verification: `pmd difftest --seed 20261213 --count
  10000 --native 200` passes 10,000/10,000 with 200 native x86_64
  executions in 842 ms; 258 tests (251 previous + 7 new in
  `tests/review121.rs`: equivalence across distributions,
  predicates, thresholds and block sizes, NaN/Inf/-0.0 edges,
  generation invalidation, owned-mutation freshness, loop reuse,
  empty-main AOT regression).

## [1.0.20] - 2026-12-13

Linear-scan register allocation release. Binary format 1.2 and the
116-opcode set are unchanged: there is no new opcode. MCP stays
at 20 tools.

### Added

- **Linear-scan register allocation** in native x86_64 AOT
  (Linux and Windows). Scalar `i64`/`bool`/`f64` SSA values are
  allocated to caller-saved `r8`..`r11` by classic linear scan
  over live intervals computed from definition/use positions.
  Intervals truncate at the first frame that may clobber the
  pool — calls, host/vector operations, jumps, loop boundaries,
  control-flow merges, fused chains — and the frame slot remains
  the spill home, so uses past an interval reload the slot
  exactly as before. On register pressure the interval ending
  latest spills. When every use lies inside the interval the
  slot store itself is elided (validity byte still set).
  Calling convention/ABI are unchanged; allocated registers are
  never live across a call. `PMD_REGALLOC=off` restores pure
  frame-slot emission with identical results.
- Honest scope: x86_64 only. AArch64 keeps frame-slot emission
  and the interpreter is unchanged. Only scalar values in
  barrier-free regions are allocated; values live across calls
  or loops still go through frame slots.
- Measured same-session on a shared AMD EPYC VM (native,
  interleaved best/median of 21): a scalar arithmetic kernel
  (3M loop iterations, 10 chained adds with reuse) runs
  10.10/10.25 ms with allocation vs 10.86/11.19 ms on 1.0.19
  (~8% median). A 2,000-frame straight-line program compiles to
  172,040 bytes vs 176,136 (-2.3%) but takes ~0.8 ms longer to
  compile (8.08/8.40 vs 7.27/7.68 ms best/median of 9) — the
  allocator's compile-latency cost, published as-is. Focused
  regression gate vs 1.0.19 (best/median of 15): no workload
  regressed beyond shared-host noise; native fib 2.9/3.0 ->
  2.7/2.8 ms, strings 6.1/6.4 -> 5.9/6.2, JSON 75.7/80.3 ->
  75.4/77.4, vector 7.2/7.4 -> 6.8/7.3.
- **Version-history cleanup**: stale current-version claims and
  duplicated version walls were audited across all three
  repositories; current statements now say 1.0.20 / 251 tests,
  historical entries keep their labeled numbers, and repeated
  wall paragraphs were collapsed into version-history lists.
- Release verification: `pmd difftest --seed 20261213 --count
  10000 --native 400` passes 10,000/10,000 with 400 native
  x86_64 executions; 251 tests (246 previous + 5 new in
  `tests/review120.rs`: register pressure/spilling, call
  crossing, branch/loop barriers, f64 bit patterns, recursion).

## [1.0.19] - 2026-12-13

Expanded SIMD operator fusion release. Binary format 1.2 and the 116-opcode set are
unchanged: there is no new opcode. MCP stays at 20 tools.

### Added

- **Expanded fused vector chains** in native x86_64 AOT. A chain
  is now up to three chained f64 binops (each later binop
  consumes the previous result and one external `vec<f64>` or
  scalar f64 operand on either side), optionally followed by a
  `cmp_gt_f`/`cmp_lt_f`/`cmp_eq_f` filter and `select_zero`,
  ending either in `reduce_sum` or as a stored vector result.
  Two shorter shapes fuse as well: one binop ending in
  `reduce_sum` (map-reduce) and a bare
  cmp/select_zero/reduce_sum filter-reduce on an external
  vector. Before 1.0.19 only the single shape
  binop/binop/cmp/select_zero/reduce_sum fused. Intermediates
  must be used only inside the chain, no jump may land inside
  it, and vector lengths are checked exactly as unfused. The
  schedule `fusion=off` hint disables chain fusion with
  identical results.
- **Standalone AVX2 cmp/select emission** on x86_64: vector
  `cmp_*_f` frames emit `vcmppd`/`vmovmskpd` with mask-bit
  expansion, and vector `select`/`select_zero` expand mask
  bytes with `vpmovzxbd`/`vpmovsxdq`/`vpcmpeqq` and blend
  4-wide, when runtime dispatch allows AVX2 and at least four
  elements remain. The SSE2 pair loop and scalar tail handle
  the rest and the fallback; a schedule width cap
  (`width <= 2`) still forces the non-AVX2 path. Standalone
  AVX2 is width dispatch, not fusion, so `fusion=off` does not
  disable it.
- Honest scope: the expansion is native x86_64 only. AArch64
  NEON emission and the interpreter are unchanged; packed
  `reduce_sum` still reassociates, so last bits may differ from
  the interpreter's sequential sum for non-exact inputs; NaN
  compares false, so NaN lanes are dropped by the filter
  exactly as unfused.
- Measured same-session on a shared AMD EPYC 9D25 VM (native,
  interleaved best/median of 15, outputs identical in every
  variant; full table in `benchmarks/RESULTS.md`): at 65,536
  elements, median map-reduce 2.7 ms fused vs 13.7 ms
  fusion-off vs 13.8 ms 1.0.18; three-binop filter-reduce
  4.6 vs 74.4 vs 16.2 ms; bare filter-reduce 3.2 vs 21.4 vs
  26.2 ms; two-binop vector-result chain 20.5 vs 30.3 vs
  30.7 ms; standalone cmp/select 38.5 vs 38.0 (fusion on/off
  tie, as expected) vs 46.2 ms 1.0.18; the pre-existing
  two-binop filter chain is essentially tied with 1.0.18
  (4.0 vs 4.2 ms). Fusion-off numbers include one vector
  allocation per intermediate in a never-freeing native
  allocator, which is part of what fusion avoids. Focused
  regression gate vs 1.0.18 (fib/strings/JSON/vector/arrays/
  startup, interleaved): no workload regressed beyond
  shared-host noise.

### Fixed

- Fused-chain scalar tail skipped the add for filter-dropped
  lanes, so a short vector whose lanes were all dropped summed
  to -0.0 instead of +0.0 (select_zero's dropped lane is +0.0,
  and -0.0 identity + +0.0 = +0.0). Dropped lanes now add
  +0.0. Found by the new 1.0.19 equivalence tests at length 1.

### Verification

- `pmd difftest --seed 20261213 --count 10000 --native 200`
  passes 10,000/10,000 with 200 native x86_64 executions in
  756 ms; 246 tests (241 previous + 5 new in
  `tests/review119.rs`: every chain shape, all three
  comparisons, both operand sides, lengths 0..41, fusion
  on/off/SSE2-cap native vs interpreter, NaN/Inf/-0.0 lanes,
  chains in functions and loops).

## [1.0.18] - 2026-12-13

Versioned memory ownership release. Binary format 1.2 and the 116-opcode set are unchanged:
there is no new opcode. Owned buffers ride in the existing arena
descriptor with kind=1 (older verifiers reject kind != 0, so an
ownership program fails closed on a pre-1.0.18 verifier instead of
being silently misread) plus a flags byte on the `load_arena`
frame (1 = snapshot, 2 = mutate); older programs decode and run
unchanged. MCP grows from 19 to 20 tools (`ownership`).

### Added

- **Versioned memory ownership** for owned `vec<f64>` buffers in
  main code. `own NAME vec_f64 COUNT gen KIND [PARAM]` declares an
  owned buffer; `%s = own_snapshot NAME` takes an immutable
  snapshot together with its generation token; `%n = own_mutate
  %token %vec` consumes the live token, installs the new vector,
  and returns the snapshot/token of the next generation. The
  static verifier tracks the live token of every buffer and
  rejects a stale token, an alias conflict (mutating through an
  older snapshot), double mutation, a snapshot taken after a
  mutation (use the `own_mutate` result instead), mutation inside
  a counted loop, a conditional mutation followed by further
  mutation (the live token is unknowable after the merge), and
  ownership inside functions (main code only). Older snapshots
  stay readable as ordinary vectors after a mutation. The runtime
  generation check in the interpreter is never removed, so a
  program that somehow reaches execution with a stale token fails
  deterministically instead of aliasing.
- **Native and host semantics**: in native AOT (x86_64/AArch64) a
  snapshot generates the original arena (the verifier only allows
  snapshots before the first mutation) and a mutation aliases the
  installed vector slot, so native mutation does not clone. The
  Rust host API exposes thread-safe `OwnedVec`/`OwnershipToken`:
  mutation checks the generation and installs under one lock, so
  of two threads racing the same token exactly one wins.
- **`pmd ownership <file> [--json]`** (MCP `ownership`): static
  ownership evidence — owned buffers plus every
  `own_snapshot`/`own_mutate` site with its token frame. Analysis
  only; never executes the program. `examples/ownership.pds` is a
  runnable example.
- Honest scope: ownership covers `vec<f64>` buffers in main code
  only, not the whole heap; mutation in loops or under conditions
  is rejected rather than supported, and a snapshot after a
  mutation must come from the `own_mutate` result. Measured cost
  (best/median of 9 including startup, 1000-element f64 buffer,
  outputs identical): `own_snapshot` in a x20,000 loop runs
  29.7/30.4 ms in the interpreter vs 90.5/92.2 ms for a plain
  `load_arena` loop (cloning is cheaper than generating `seq_mod`;
  native is a tie, 88.2/90.8 vs 88.0/90.7 ms). A chain of x2,000
  `own_mutate` runs 38.8/43.1 ms in the interpreter vs 18.0/18.7 ms
  for a plain add chain — interpreter mutation is about 2.1x
  slower because it clones the operand vector on every mutation;
  native is a tie (2.2/2.5 vs 2.4/2.6 ms, slot aliasing, no
  clone).
- Release verification: `pmd difftest --seed 20261213 --count
  10000 --native 200` passes 10,000/10,000 with 200 native x86_64
  executions in 773 ms; 241 tests (229 previous + 12 new in
  `tests/review118.rs`: stale/double/alias/branch/loop/
  concurrent/native/roundtrip); focused same-session regression
  benchmark against a 1.0.17 baseline built from source on the
  same machine/toolchain in `benchmarks/RESULTS.md` (no workload
  regressed beyond shared-host noise).

## [1.0.17] - 2026-12-13

Hardware schedule hints and automatic hardware tuning release.
Binary format 1.2 and 116 opcodes are unchanged: the schedule hint
rides in a previously reserved `.pd` header word that older
decoders ignore, and pre-1.0.17 files decode with no hint. MCP
grows from 18 to 19 tools (`autotune`). Hints are advice only —
results are bit-identical with hints on, off, or overridden, and a
hint never grants a capability.

### Added

- **Hardware schedule hints**: optional top-level directive
  `schedule width 4 chunk 8192 workers 2 align 32 locality stream
  fusion on` (width 1/2/4/8 f64 lanes, chunk a power of two
  64..=1048576, workers 1..=32, align a power of two 8..=256,
  locality auto/stream/temporal, fusion auto/on/off), host override
  via `pmd run/build --schedule SPEC`, `pmd run --no-schedule`,
  the `PMD_SCHEDULE` environment variable, and the
  `run_with_schedule` API. The interpreter's vector kernels
  (elementwise f64 arithmetic, comparisons, select/select_zero)
  honor chunk/worker/locality with parallel execution above 65,536
  elements; `reduce_sum` stays sequential so its result is
  bit-identical for every schedule. Native AOT honors `fusion off`
  (no fused chain emission) and a width cap (`width <= 2` skips the
  AVX2 path via the existing runtime dispatch); width and workers
  always clamp to what the CPU actually supports. `align` is an
  advisory chunk-rounding hint, not an allocation-alignment
  guarantee.
- **Automatic hardware tuning** (`pmd autotune [--budget-ms N]
  [--sizes a,b,c] [--deterministic] [--off] [--no-cache]
  [--cache-dir DIR] [--json]`, MCP `autotune`): measures schedule
  candidates (width/chunk/workers/locality/fusion) on a fused
  vector workload within a fixed time budget, verifies every
  candidate's result against a scalar oracle before its timing is
  accepted (a wrong result can never win), and caches the winner
  per CPU identity + compiler version + workload size
  (`~/.cache/pmd/autotune`, `PMD_AUTOTUNE_CACHE` to move or disable
  it). Deterministic mode fixes candidate order/repetitions and
  skips the cache; `--off` reports the baseline only. The report
  carries median, spread, speedup vs baseline, tuning cost, and
  break-even runs, including sizes where tuning does not help.
- Release verification: `pmd difftest --seed 20261213 --count 10000
  --native 200` passes 10,000/10,000 with 200 native executions;
  229 tests; focused same-session regression benchmark against
  1.0.16 in `benchmarks/RESULTS.md` (no workload regressed beyond
  noise; tuned vector interpreter run measured separately).

## [1.0.16] - 2026-12-12

Differential testing, bounds evidence and telemetry release. Binary format 1.2 and 116
opcodes are unchanged; MCP grows from 16 to 18 tools (`difftest`,
`telemetry`). **Behaviour change:** the verifier's bounds analysis
now also rejects statically proven out-of-bounds `bytes_get`,
`str_slice`/`bytes_slice`, and `json_at` accesses (previously only
array get/set), so a constant-index program that used to fail at
run time may now be rejected at verify time with the same
"out of bounds" error class.

### Added

- **Differential testing engine** (`pmd difftest [--seed N]
  [--count N] [--native N] [--json]`, MCP `difftest`): generates
  deterministic seeded programs in four families (i64 arithmetic
  with division/comparison/select, mixed exact-fraction
  f64/string/array/JSON, control flow with loops/calls/globals,
  expected-error) and compares the interpreter — and native AOT
  for the first `--native` programs, executed in an isolated
  temporary directory — against an independent Rust oracle.
  Generated programs use only the `stdio` capability; floating
  point is restricted to exact binary fractions compared exactly
  (NaN/Inf are not generated). Mismatches report index, program
  seed, family, tier, reproducing source, and expected vs actual
  lines/error as JSON; exit 1 on any mismatch. Release
  verification: 10,000 programs (seed 20261212) plus 200 native
  x86_64 executions, all passing, 575 ms.
- **Static bounds evidence in proof certificates**: constant +
  interval analysis in the verifier (loop-index intervals,
  arithmetic intervals with overflow yielding "unknown", known
  string/bytes/JSON/array lengths) classifies every
  array/bytes/slice/JSON-array access site as `proven_safe` or
  `runtime_checked`. Certificates carry a `boundsEvidence` field
  (totals, per-site frame/op/status/index interval/length,
  method); `verify-cert` recomputes it and rejects edited
  evidence. This is evidence about the listed access sites only,
  not a whole-program memory-safety proof; runtime bounds checks
  always remain enabled.
- **Opt-in per-instruction telemetry** (`pmd telemetry <file>
  [--json|--text]`, MCP `telemetry`): exact execution counts per
  opcode and per frame for one interpreter run, including counts
  up to a runtime error. Counts only — no operand values or
  program data. Normal runs collect nothing. Measured overhead
  (same session, best/median of 9, startup included): fib(27)
  +1.3%/+1.5%, strings x200k +1.3%/+0.7%, JSON x200k within noise
  (-0.4%/-1.1%).
- **Focused regression benchmark** (`benchmarks/focused_compare.py`):
  interleaved before/after comparison of two toolchains on the
  fib/strings/JSON/vector/arrays/startup workloads.

### Performance

Same-session interleaved comparison against the 1.0.15 toolchain
(best of 15, startup included, shared VM; see
`benchmarks/RESULTS.md`): no regression beyond shared-host noise
on fib, strings, JSON, vector, arrays, or startup, in either the
interpreter or native AOT. Interpreter vector improved ~19%
best (98.7 -> 79.9 ms) by matching the operator once outside the
f64 vector element loop so each kernel vectorizes; telemetry is
const-generic, so the normal interpreter contains no counting
branch. No cross-language claim is made from this round.

### Honest scope

Schedule hints, autotuning, versioned memory ownership, expanded
SIMD fusion, linear-scan register allocation, ZoneMap, columnar
execution, and formal soundness verification are **not** in this
release; their status and implementation order are recorded in
`docs/LIMITATIONS.md` and `ROADMAP.md`. Token savings for AI agents remain unproven.

## [1.0.15] - 2026-12-12

Technical-review release: fixes for PMD-001..013 from the v1.0.13
technical review, plus the Windows PE and performance work already
in the tree. Binary format 1.2, 116 opcodes, and 16 MCP tools are
unchanged. **Breaking behaviour change:** `repair` no longer adds
capabilities by default (see PMD-002), the verifier rejects
statically proven out-of-bounds array indices (PMD-003), and proof
certificates must match the current toolchain version exactly
(PMD-013).

### Fixed / Added

- **PMD-002 repair capability policy**: repair never widens
  capabilities by default. `add_capability` and capability-name
  typo fixes apply only with explicit approval
  (`--allow-capability-escalation`, or `--allow a,b` naming the
  capability; MCP `allowCapabilityEscalation`/`allow`/`deny`);
  `--deny a,b` always wins over allow and escalation. The policy
  is checked before/after every applied patch and on the final
  source (a verifying program declaring a denied capability is
  not `ok`), and every capability decision is recorded in the
  report's audit trail (`auditTrail`/`policyViolations` in JSON).
- **PMD-003 static bounds analysis**: constant propagation in the
  verifier (constant i64 values, known array lengths through
  copy-on-write `set`/`select`) rejects array get/set whose index
  is statically proven out of bounds — index == length, index >
  length, negative index (any array), empty array. Dynamic
  indices keep the runtime bounds check in interpreter and native
  code, unchanged.
- **PMD-004 type-aware repair**: lane-sibling patches are
  suggested only when all operands fit the sibling lane
  (`add_i` on i64+str no longer suggests `add_f`); conversion
  patches are concrete inserted frames; opcode-typo candidates
  are type-checked against operand lanes; every patch is verified
  by re-assembling the patched source before it is returned
  (`verified` field), and wrong-type patches are filtered out.
- **PMD-005 undefined-variable repair**: auto-applied only for a
  unique close candidate defined earlier in the same segment
  whose patched source verifies/progresses; ambiguous ties are
  suggested, never applied; no value is invented.
- **PMD-013 certificate scope**: certificates embed a `scope`
  object (guarantees, non-guarantees, trusted computing base,
  assumptions) that verification recomputes exactly. Stale
  certificates from another toolchain version, edited bytes,
  changed capabilities, unknown/extra fields, stripped scope, and
  mismatched programs all fail verification (tamper tests in
  `tests/review115.rs`).
- **PMD-001/009 SQLite loader diagnostics**: failures name every
  candidate library tried, the OS loader error for each
  (`dlerror`/`GetLastError`, native runtime included), and the
  first missing `sqlite3_*` symbol when a library loads but is
  not a complete SQLite. `PMD_SQLITE_LIBRARY` pins an explicit
  name/path; `pmd::sqlite_loader_report()` exposes the report.
  CRUD (create/insert/update/delete/query/close, Unicode) is
  covered by tests.
- **PMD-010 differential/fuzz tests**: seeded generator
  (240 programs vs an independent Rust oracle in the interpreter,
  48 also compiled natively and compared; fixed seeds printed on
  failure) plus parser/decoder fuzzing (600 mutated sources, 300
  random `.pd` inputs, every truncation and single-byte flip of a
  valid `.pd` must fail cleanly, never panic), sized for CI.
- **PMD-006/007/008/011/012 honest limits**: new
  `docs/LIMITATIONS.md` (syntax verbosity with no DSL yet,
  large-program evidence gaps, **unproven token savings — no
  figure claimed**, system-library compatibility scope,
  compiler-evidence scope, interpreter-hosted HTTP scope, repair
  not understanding intent, certificate scope, capabilities not
  being an OS sandbox), linked from README/SPEC and summarised in
  all 12 documentation languages.
- **Windows PE REX.R**: `write_all` stack locals and the PE
  encoding tests from the in-tree fix are kept and covered.
- `db` added to the capability-name lists in repair/audit
  diagnostics (it was missing from `CAPABILITY_NAMES`).

### Performance

- Focused re-measurement (shared VM, AMD EPYC 9D25, best of 9
  including startup, startup best of 20, outputs asserted equal;
  full method and noise notes in `benchmarks/RESULTS.md`):
  interpreter fib(27) 197.7 ms, strings x200k 37.4 ms, JSON x200k
  205.2 ms, arrays x200k 52.6 ms, array scan 10.4 ms, vector
  103.9 ms, startup 1.6 ms; native fib 2.5 ms, strings 6.1 ms,
  JSON 76.6 ms, arrays 1.7 ms, array scan 0.6 ms, vector 6.8 ms,
  startup 0.2 ms. Same-toolchain regression check only; no
  cross-language or token claim.

## [1.0.14] - 2026-12-12

### Fixed

- **Windows PE `[rsp+disp]` encoding**: x86_64 `load_base_disp` /
  `store_base_disp` now emit the SIB byte `0x24` when the base
  register's low bits are `100` (rsp/r12). Without it, the Windows
  `write_all` helper's stack locals decoded their displacement as
  a bogus SIB. A host-independent PE byte regression test pins the
  encodings, and `cargo clippy --target x86_64-pc-windows-gnu`
  passes; native Windows execution still needs the windows-2025
  CI job to confirm.
- **Core-subset test program**: `tests/platform107.rs` `CORE`
  defined `%one` after the jump that skips the base case, so the
  recurse path read an uncomputed slot in the interpreter (native
  slots read as zero and hid it). `%one` now sits before the jump,
  and a new test asserts the interpreter output (`3628800`, `42`,
  `true`) on every host.
- **SQLite on Windows (interpreter)**: the `db` opcodes now load
  `winsqlite3.dll`, then `sqlite3.dll`, via
  `LoadLibraryA`/`GetProcAddress` instead of returning "only
  supported on Unix-like platforms". A missing library is still
  the named `libsqlite3 not found` error. Native Windows AOT
  remains the 59-opcode core subset without SQLite.
- **`pmd serve` `.well-known`**: a first path segment exactly
  equal to `.well-known` is served (e.g. `/.well-known/mcp.json`,
  also via `/static/`); every other dot-segment — including
  dotfiles inside `.well-known/` and symlink escapes through it —
  stays `403`. SPEC and docs updated in all 12 languages.

### Performance

- **Interpreter**: segment name / call-stack entries are only
  built for the debug hook, SSA slot buffers are pooled across
  calls, the dead-source cache is indexed by segment instead of
  hashed per call (and clones no `Arc` for segments with no
  candidates), argument/capture lists are borrowed instead of
  cloned per call, string/bytes/JSON/vector/scalar operands are
  peeked instead of cloned out of their slots, and `out.last` is
  deferred — cloned once at segment exit instead of per frame.
- **Native x86_64**: `const_i64` frames whose every use folds
  into an immediate (add/sub/mul/cmp `b` operand) are no longer
  materialized — step counting and validity bytes are preserved,
  so a jump-skipped constant still errors — and argument-list
  pointers stay cached in rax through `arg`/`arg_push`/`call`
  (including the `arg` operand word0).
- Same-session focused measurement (best of 9 including startup,
  startup best of 20, interleaved old/new, shared VM),
  interpreter before -> after: fib(27) 475.8 -> 195.7 ms,
  strings x200k 79.3 -> 37.9 ms, JSON x200k 251.7 -> 209.6 ms,
  vector 154.2 -> 100.8 ms, small arrays x200k 70.3 -> 49.8 ms,
  array scan x100k 14.4 -> 10.3 ms, file I/O and startup tied;
  native fib 3.9 -> 3.6 ms, other native rows unchanged within
  noise. Absolute numbers are not comparable across
  hosts/sessions; see `benchmarks/RESULTS.md`.

Binary format 1.2, 116 opcodes, and 16 MCP tools are unchanged.

## [1.0.13] - 2026-12-12

### Added

- **Proof pack** (`docs/PROOF_PACK.md`, `examples/proof_pack/`,
  `benchmarks/proof_pack.py`): reproducible end-to-end check —
  clean-source build (41.6 s recorded), website served by Pmd itself
  (`/`, `/vi/`, `/llms.txt`, `/health` all 200 against the real
  pmdlang.com tree), a JSON API written in Pmd backed by SQLite
  (`GET/POST /api/items` with validated inserts), and a real HTTP
  load test. Recorded 2026-12-12 on a shared VM, 2000 requests at
  concurrency 16, zero errors: `/api/items` 1973 req/s
  (p50 3.849 ms, p99 55.827 ms), `/api/hello` 7985 req/s
  (p50 1.632 ms), `/` 6607 req/s (p50 1.762 ms). Loopback,
  single host; re-run the script before quoting.
- **SQLite busy timeout**: connections now set
  `sqlite3_busy_timeout(10000)` on open, so concurrent handlers
  serialize short transactions instead of failing with SQLITE_BUSY
  (found by the proof-pack load test).

### Fixed

- **macOS CI SIGABRT was libcrypto, not the Mach-O binary**: TLS
  dlopened the unversioned `libssl.dylib`, whose initializer aborts
  on modern macOS and killed the whole test binary. Only versioned
  OpenSSL/LibreSSL names are tried now. The Mach-O writer also got
  real fixes: `LC_DYLD_INFO_ONLY` constant `0x80000022` (was legacy
  `0x22`, bind opcodes could be ignored), entry saves/restores
  callee-saved x19-x28, `LC_DYSYMTAB` undefined-symbol count,
  deterministic `LC_UUID`, linker-signed alignment. A structural
  test now decodes bind opcodes and verifies every CodeDirectory
  page hash on any host. No test skipped; native macOS execution
  still needs the macos-15 CI job to confirm.
- **Windows phase8 LSP URI and git `file://` paths**: verbatim
  `\\?\C:\...` paths are normalized to `file:///C:/...` (and UNC
  to `file://server/share/...`) in LSP `path_to_uri`/`uri_to_path`,
  git dependency URLs, and registry locations, with percent-encoding
  and tolerant decoding of the old malformed forms. No test skipped;
  native Windows confirmation still needs the windows-2025 CI job.
- **README version history**: the dense prose block that jumped
  1.0.7 -> 1.0.12 is now a newest-first table (1.0.13 down to
  1.0.3, one line each, link to this changelog) in all 12 languages.

## [1.0.12] - 2026-12-12

### Performance

- **x86_64 native codegen**: the step budget counts down (one
  dec+branch per frame instead of inc+imm32 compare), the previous
  frame's result is cached in rax for the next frame's first operand
  load, const_i64 operands fold into immediates for add/sub/mul/cmp,
  scalar param/call/return skip the unused len word, and small
  scratch arrays fill with SSE stores instead of `rep stosq`.
- **Inline host ops (x86_64 Linux)**: const_str/const_bytes,
  str_len/bytes_len, str_slice/bytes_slice, str_concat/bytes_concat,
  str_index_of, json_get, json_at, and json_len are emitted inline;
  error paths fall back to the embedded runtime so error messages
  are unchanged. Windows/macOS core-subset rejection is unchanged.
- **Embedded runtime**: JSON containers reserve capacity up front,
  string scanning tracks non-ASCII in one pass, integer stringify
  uses a fast decimal formatter, and runtime-call context fields
  that are unread for an opcode are no longer zeroed.
- Same-session best-of-9 including startup on a shared (noisy) VM,
  before -> after: fib(27) 5.14 -> 3.57 ms, strings x200k
  10.41 -> 6.32 ms, JSON x200k 130.03 -> 74.24 ms, small arrays
  x200k 7.34 -> 1.75 ms. See `benchmarks/RESULTS.md`; absolute
  numbers are not comparable across hosts/sessions.

## [1.0.11] - 2026-12-12

### Added

- **AI-agent benchmark harness** (`benchmarks/agent_harness.py`): 50
  deterministic tasks measuring success, wall time, repair rounds,
  and a token proxy, runnable offline with a simulated agent.
  Simulated results validate the pipeline only, not any model.
- **Fair vector benchmark** (`benchmarks/fair_vector.py`): same
  algorithm/data/output, single thread, no ZoneMap, SIMD for Pmd,
  C, and Rust, with conditions printed and outputs checked.
- **Positioning document** (`docs/POSITIONING.md`): AI-native secure
  execution runtime framing, honest WebAssembly/eBPF/LLVM IR/PCC
  comparison, and explicit verifier guarantees and limits; summary
  added to all 12 language docs.

## [1.0.10] - 2026-12-12

### Fixed

- **macOS/Windows FFI error test used the Linux library name**:
  `ffi_errors_are_deterministic` hardcoded `libc.so.6`, so on macOS
  (and Windows) the load failed before the missing-symbol check was
  reached. It now uses the per-platform system library
  (`libSystem.B.dylib` on macOS, `msvcrt.dll` on Windows,
  `libc.so.6` on Linux), like the rest of the phase-7 program; the
  verifier-misuse and audit FFI cases use the same per-platform name,
  and `examples/ffi.pds` documents the per-platform names.
- **Windows paths broke generated `.pds` source (unknown escape
  `\U`)**: the phase-6 stdlib and missing-file programs interpolated
  the host temp path (`C:\Users\...`) raw into a `const_str`
  literal, so the assembler read `\U` as an unknown string escape.
  Host paths are now escaped (backslash and quote) before embedding
  in generated source; the other path-embedding tests already escaped
  (`tests/phase2.rs`) or used Rust debug quoting
  (`tests/proof_replay.rs`), and decompile output already escapes
  string literals. The missing-file error assertion now matches the
  stable `(os error 2)` code instead of the Linux/macOS error text,
  which differs on Windows. No backend or platform test was skipped.
- **Docs version labels**: the Windows/macOS-backends paragraph is
  labelled 1.0.7 and the benchmark paragraph 1.0.6 in all 12
  languages (some translations had been bumped to the then-current
  release); historical changelog entries are unchanged.

## [1.0.9] - 2026-12-12

### Fixed

- **macOS HTTP connections closed immediately**: accepted sockets
  inherit the listener's non-blocking mode on macOS/BSD (unlike
  Linux), so the first read returned WouldBlock and the server
  closed the connection. Connection sockets are now explicitly
  restored to blocking mode with timeouts.
- **FFI system library per platform**: the phase-7 program now loads
  `libSystem.B.dylib` on macOS and `msvcrt.dll` on Windows instead
  of the Linux-only `libc.so.6`. The interpreter FFI itself now works
  on Windows via `LoadLibraryA`/`GetProcAddress` (Unix keeps
  `dlopen`/`dlsym`); load errors name the platform loader.
- **Windows Lambda bootstrap (OS error 193)**: Windows cannot execute
  the POSIX `#!/bin/sh` bootstrap, so scaffolds also ship
  `bootstrap.cmd` for local testing on Windows (deployment still uses
  the POSIX `bootstrap` on Lambda's Linux runtime), and the mock
  Runtime API test runs the platform entry point with a correctly
  joined PATH. No backend or platform test was skipped.

## [1.0.8] - 2026-12-12

### Fixed

- **CI clippy on ARM/macOS/Windows**: cfg-gated the x86_64-Linux-only
  native test helpers in `tests/phase3.rs` (and their `run`/`Output`
  imports) to `all(target_os = "linux", target_arch = "x86_64")`, and
  moved the temp-dir creation in `tests/phase9.rs` inside the same cfg
  block, so `cargo clippy --all-targets -- -D warnings` no longer
  reports dead code / unused variables on AArch64, macOS, or Windows.
  No backend execution test was skipped; the Windows/macOS/ARM CI legs
  still execute their native outputs.

## [1.0.7] - 2026-12-12

### Added

- **Windows x86_64 PE backend** (`pmd build --target windows-x86_64`,
  aliases `windows`/`win64`; default output gets `.exe`): PE32+ console
  executable, NX on, fixed image base, imports only `VirtualAlloc`,
  `GetStdHandle`, `WriteFile`, `ExitProcess` from `kernel32.dll`.
- **macOS ARM64 Mach-O backend** (`--target macos-arm64`, aliases
  `macos`/`darwin-arm64`): Mach-O 64-bit PIE, dyld bind opcodes into
  `__got` for libSystem `_mmap`/`_write`/`_exit`, ad-hoc code signature
  (own SHA-256, CodeDirectory 0x20400).
- Both new backends cover the **59-opcode inline core subset** only in
  1.0.7. Host-operation opcodes (strings, JSON, file I/O, time, random,
  FFI, SQLite, `print_str`, `print_f`) are rejected by name with the
  unsupported list. Linux x86_64/AArch64 remain the full-coverage
  targets. This is not yet full Windows/macOS parity.
- **SQLite stdlib**: `sqlite_open` (0xd3), `sqlite_exec` (0xd4),
  `sqlite_query` (0xd5), `sqlite_close` (0xd6) behind new capability
  `db`; ISA grows 112 → 116 opcodes. System `libsqlite3` via
  dlopen/dlsym, no bundled copy, no external crates. Opaque i64 handles
  (never raw pointers); query returns a JSON array of objects
  (NULL→null, INTEGER/FLOAT→number, TEXT→string, BLOB→`blob:`+hex),
  capped at 100,000 rows. Interpreter (Unix-like platforms) and Linux
  native AOT (dynamic ELF, like FFI) supported; replay returns recorded
  results without touching a database. Example: `examples/sqlite.pds`.
- **WebSocket**: reserved `/ws` RFC 6455 echo endpoint in Pmd Web —
  upgrade validation, text/binary echo, fragmented-message reassembly,
  ping→pong, close handshake, masked-client enforcement (close 1002),
  message cap from `max_body_bytes` (close 1009). Echo/connectivity
  endpoint, not a programmable pub/sub bus.
- **TLS termination**: `pmd serve --tls-cert PEM --tls-key PEM` via the
  system OpenSSL (dlopen, no bundled TLS, no external crates). Both
  flags required together; missing libssl or bad cert/key is a startup
  error, never a silent plaintext fallback. Non-Unix builds report
  clearly and need a reverse proxy.
- **GitHub Actions matrix**: `ubuntu-24.04`, `ubuntu-24.04-arm`,
  `macos-15`, `windows-2025` legs run Clippy, the full test suite and a
  release build; the Windows/macOS legs execute the PE/Mach-O outputs
  natively (`tests/platform107.rs`), the ARM64 leg executes AArch64 ELF
  natively. Formatting stays a single Ubuntu leg; a musl AArch64
  cross-check job is kept.

### Notes / limits

- PE/Mach-O outputs were structurally verified in the Linux build
  environment (`file`, `objdump -p` imports, Mach-O header/load-command
  parse); native execution is proven by the CI matrix legs above, not
  claimed from the Linux host.
- SQLite interpreter support is Unix-like only in this build; Windows
  interpreter SQLite and Windows/macOS host-runtime AOT parity are
  future work. TLS needs a loadable system OpenSSL on a Unix-like
  platform.
- `.pd` binary format version 1.2 unchanged; MCP stays at 16 tools.
  Benchmark record remains the 1.0.6 measurement in
  `benchmarks/RESULTS.md` (no new numbers claimed for 1.0.7).

## [1.0.6] - 2026-12-12

Performance release targeting the three rows that trailed the
native group in the 1.0.5 record — vector, JSON, and small
arrays — measured before/after in the same session and
re-measured across 11 languages. The `.pd` binary format version
1.2, the 112-opcode instruction set, the verifier rules, and the
16-tool MCP server are unchanged from 1.0.5.

### Changed

- **Vector: AVX2 runtime dispatch + loop fusion (x86_64).**
  Native binaries detect AVX2 at startup (CPUID leaf 7, OSXSAVE,
  XCR0 YMM state) and use 4-wide AVX2 with 16-element unrolling
  for packed binops and `reduce_sum`, falling back to the SSE2
  paths on older CPUs; AArch64 keeps NEON. The chain shape
  binop → binop → cmp → select_zero → reduce_sum over one vector
  fuses into a single loop with no intermediate vector
  allocations (AVX2 and SSE2 paths; NaN lanes compare false for
  gt/lt/eq exactly as in the interpreter; the -0.0 sum identity
  is preserved). Standalone AVX2 cmp/select_zero are not
  separately emitted — other shapes use SSE2/NEON. Vector arena
  1M f64 x10, native: **220.5 → 7.8 ms** same-session
  (best of 9), and **7.5 ms, fastest in the 11-language table**
  (Zig 13.0, Rust 14.9) in the recorded run.
- **JSON: zero-copy strings, chunked stringify, O(1) depth.**
  Native runtime: escape-free strings point straight into the
  input text instead of copying, stringify copies plain chunks,
  short integers parse without f64 conversion, container depth
  is stored in the node so depth checks are O(1), and container
  entries append as machine words. Interpreter: array and JSON
  values are Arc-shared (slot clones are O(1)), a cached
  dead-source analysis moves the source out of its slot for
  `json_push`/`json_set`/array set when it is provably never
  read again, and the parser/stringify copy plain chunks. JSON
  x200k same-session: interpreter **575.8 → ~290 ms**, native
  **338.3 → ~117–186 ms** (load-dependent; 201.5 ms in the
  recorded cross-language run, behind only Bun among real-JSON
  entries).
- **Small arrays: in-place set + stack scratch.** AOT analysis
  (x86_64 and AArch64) proves when an array source is dead after
  a set — freshly created, only array uses, set is the last use,
  no loop boundary — and mutates it in place; non-escaping small
  arrays (≤16 elements) live in a 128-byte stack scratch area
  instead of the heap, with heap fallback past that.
  Copy-on-write semantics are unchanged: a still-live source is
  never mutated (tested). Arrays create/set/get x200k, native:
  **12.2 → 7.1 ms** same-session.
- **Strings (interpreter):** chunked JSON string handling and
  allocation-exact `str_concat`; strings x200k interpreter
  **122.4 → ~102 ms** same-session. Native strings and fib are
  unchanged within noise; no gain is claimed for them.
- **Published 1.0.6 results** (`benchmarks/RESULTS.md`): recorded
  2026-12-12 on a shared AMD EPYC 9D64 VM (4 vCPU, 7.8 GiB,
  Ubuntu 24.04.5; best of 5 including startup, startup best of
  20). This host was different and busier than the 1.0.5
  record's (EPYC 9D25), so absolute numbers are not comparable
  across releases — RESULTS.md records the same-session
  before/after table as the optimization evidence and states
  this plainly. Within the recorded run Pmd native is fastest at
  vector (7.5 ms), startup (0.6 ms) and array scan (1.3 ms),
  ties Zig on file write+read (93.6 vs 94.0 ms), and still loses
  fib (8.0 ms) to C/C++/Zig/Rust/Go, strings (18.8 ms) to
  Go/C/Zig/Bun, JSON (201.5 ms) to Bun and the hand-rolled
  Rust/C/C++ parsers, and arrays (7.1 ms) to Rust/Go/C/Zig, with
  causes stated in RESULTS.md. HTTP: Pmd `/api/hello` 4964 req/s
  vs Go `net/http` 4893, `/health` 5790 vs 4996, `/` 3713 vs
  4649 (single keep-alive connection). Verifier: 100k frames in
  171.4 ms. README (all 12 languages), `docs/i18n/`, `AGENTS.md`,
  `llms.txt`/`llms-full.txt`, `SPEC.md` and the website carry the
  same numbers, including where Pmd loses.

### Added

- **Performance-path correctness tests** (`tests/perf106.rs`):
  fused-chain lengths 0–100 across all three comparisons,
  scalar/vector operand mixes, NaN and -0.0 lanes, standalone
  packed binop/reduce, array copy-on-write semantics with live
  and dead sources (including the >16-element heap fallback),
  and JSON escape/unicode/push/set round-trips — each compared
  byte-for-byte between interpreter and native x86_64, with
  AArch64 compile-checked (qemu when available).

## [1.0.5] - 2026-12-12

Expanded benchmarks and measured performance fixes: the benchmark
suite now runs the same workloads across 11 languages with an HTTP
comparison against Go, and the slowest spots it exposed in the
recorded 1.0.2 run are fixed in two measured rounds — native file
I/O, interpreter array reads, and AOT validity checks first, then
stack-allocated argument lists, a direct HTTP handler call,
`rep movsb` array copy, and a vector loop unroll — and
re-measured. The `.pd` binary format version 1.2, the 112-opcode
instruction set, the verifier rules, and the 16-tool MCP server
are unchanged from 1.0.4.

### Added

- **11-language benchmark suite** (`benchmarks/bench.py`): the
  fib/strings/JSON/vector/arrays/file-I/O/startup workloads now run
  in Pmd (interpreter and AOT native), Rust (`rustc -O`), Go 1.27.5
  (stdlib `encoding/json`), C/C++ (gcc/g++ 13.3.0 `-O2`), Java
  (OpenJDK 25.0.5.1), Zig 0.17.1 (ReleaseFast, `std.json`), Node
  v24.22.1, Deno 2.9.9, Bun 1.4.4, and Python 3.12.3, best of 5
  including process startup (startup best of 20), with every
  implementation's output cross-checked equal or the run aborts. A
  language whose toolchain is absent is reported as not measured.
  HTTP now also measures a Go `net/http` server serving the same
  bodies through the same single-keep-alive-connection client.
- **Published 1.0.5 results** (`benchmarks/RESULTS.md`): recorded
  2026-12-12 on a shared AMD EPYC 9D25 VM (4 vCPU, 7.8 GiB, Ubuntu
  24.04.5; best of 5 including startup, startup best of 20;
  differences under ~20% are ties, and the vector/strings numbers
  move between runs with shared memory-bandwidth/CPU contention).
  Headlines: Pmd native is fastest at startup (0.2 ms) and array
  scan (1.0 ms); file write+read (30.2 ms) is just behind Zig
  (28.7) and ahead of Rust/C/C++/Go; fib (4.9 ms) loses to
  C/C++/Zig/Rust/Go and beats Bun/Java/Node/Deno/Python; strings
  (20.9 ms) tie Rust and lose to Go/C/Zig/C++/Bun; JSON (202.7 ms)
  beats Go/Zig/Java/Node/Python and loses to Bun/Deno and the
  hand-rolled Rust/C/C++ parsers (see the honest limits below);
  vector (90.7 ms) and arrays (11.7 ms) still trail the native
  group. Native vs interpreter: fib 92.4x, array scan 17.1x,
  startup 7.1x, arrays 5.3x, strings 5.2x, JSON 2.4x, vector
  1.6x, file I/O 1.3x. HTTP: Pmd `/api/hello` 9564 req/s (p50
  0.094 ms), `/health` 10201, `/` 7991, against Go `net/http`
  10531 / 11064 / 11139 — Go ahead on all three, `/api/hello` and
  `/health` within ~10%. The verifier checked 100k frames in
  133.7 ms (747,942 frames/s); `pmd build` compiles fib in 2.4 ms
  to a 4,104 B binary (hello 1.9 ms, 98,312 B) against rustc `-O`
  0.12 s / 4,493,088 B, `go build` 0.09 s / 2,346,618 B, gcc
  `-O2` 0.09 s / 16,000 B, Zig ReleaseFast 24.05 s / 4,138,816 B,
  and javac 0.85 s / 515 B .class; the toolchain binary is
  3,037,344 B and a clean toolchain build takes 33.7 s. README
  (all 12 languages) and `docs/i18n/` carry the same table and
  numbers, including where Pmd loses.
### Changed

- **Native file I/O reads exactly the file size.** The native
  runtime now sizes the read buffer from `fstat` and keeps the
  path in a stack buffer; before it reserved 64 KiB and doubled
  from there, bloating the heap by ~192 KiB per small read. File
  write+read 44B x2000, native: 81.1 ms in the recorded 1.0.2 run
  (0.4x — slower than the interpreter) → 30.2 ms, now faster than
  the interpreter (38.0 ms) and second in the cross-language
  table, just behind Zig (28.7) and ahead of Rust (31.3), C
  (34.1), and Go (53.2).
- **Interpreter array reads borrow instead of cloning.**
  `array_len`, `array_i64_get`, and `array_f64_get` now peek at
  the value slot instead of cloning the whole array on every
  read. Array scan get x100k over a 100k-element array,
  interpreter: 2508.5 ms (1.0.2) → 17.2 ms (~146x); native scan
  is 1.0 ms.
- **AOT validity-check elision.** The x86_64 and AArch64 backends
  skip the validity check for operands proven already computed,
  and segments whose operands are all proven skip zeroing the
  validity array.
- **Stack-allocated argument lists (round 2).** Call argument
  lists are allocated on the stack instead of the heap on every
  call. Together with validity-check elision, fib(27) native:
  20.4 ms (1.0.2) → 4.9 ms.
- **Direct HTTP handler call (round 2).** The handler is called
  directly on the connection thread; the server no longer spawns
  a 256 MB-stack thread per request and no longer re-verifies the
  handler per request. `/api/hello` rose ~2.9x to 9564 req/s and
  `/` ~2.3x to 7991 req/s, near Go `net/http` at 10531/11139.
- **Array copy via `rep movsb` and vector loop unroll (round
  2).** Array copy-on-write uses `rep movsb`; the vector loop is
  unrolled 4 SSE2 pairs (8 f64/iteration). No gain is claimed
  for either: the shared VM's noise (the vector/strings rows
  move between runs with shared memory-bandwidth/CPU contention)
  swamps any effect measurable here. Vector/JSON/arrays still
  trail the native group because vector codegen is SSE2 2-wide,
  not AVX2, with 4 separate passes and no fusion, JSON allocates
  per node, and arrays copy-on-write on every set.
- **Documentation updated in all 12 languages:** README and
  `docs/i18n/` summaries carry the 11-language benchmark table,
  the Go HTTP comparison, and both optimization rounds with
  before/after numbers in each language; `SPEC.md`, `AGENTS.md`,
  `llms.txt`, and `llms-full.txt` carry the 1.0.5 figures.
- Release packaging rebuilt for 1.0.5: musl-static x86_64 and
  AArch64 tarballs, the amd64 `.deb`, and `SHA256SUMS`, via
  `scripts/package-release.sh`; `install.sh` pins 1.0.5 by default.

Honest limits of the numbers: the Rust/C/C++/Java JSON entries are
hand-rolled minimal parsers for the one fixed document and do less
work than a general JSON library (Go/Zig/Node/Deno/Bun/Python/Pmd
use real JSON), so that row is not like-for-like; Java timings
include JVM startup and JIT warmup; Deno ran `--quiet -A` with its
synchronous file APIs; file I/O ran on tmpfs; everything is one
shared VM, single-threaded micro-workloads, best-of-N including
startup — the vector/strings rows move between runs with shared
memory-bandwidth/CPU contention, and differences under ~20% are
ties — and HTTP is sequential loopback through a Python client
with the Pmd handler interpreted per request, called directly on
the connection thread.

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

[Unreleased]: https://github.com/PMD-Lang/pmd/compare/v1.0.20...HEAD
[1.0.20]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.20
[1.0.19]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.19
[1.0.18]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.18
[1.0.17]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.17
[1.0.16]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.16
[1.0.5]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.5
[1.0.4]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.4
[1.0.3]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.3
[1.0.2]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.2
[1.0.1]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.1
