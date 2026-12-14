# AGENTS.md — writing Pmd as an AI agent

Pmd 1.0.28 (https://pmdlang.com, https://github.com/PMD-Lang/pmd) is a
language designed for AI agents to write software in. This file is the short
operating manual for writing correct `.pds` programs. The full
reference is `llms-full.txt`; the specification is `SPEC.md`; runnable
examples are in `examples/agent/`, `examples/`, and complete
applications in `examples/apps/` (REST+SQLite, CLI/FFI, pipeline).

If you have the MCP server (`pmd mcp`), prefer it: read the
`pmd://agents`, `pmd://opcodes`, and `pmd://examples/*` resources
first, then use the `check` / `run` / `explain` tools in a loop
instead of guessing. Failed tool calls return `structuredContent`
with a stable error `code`, `frame`/`line`, and a fix `hint` — apply
the hint, don't retry blindly. When a program is broken, the
`repair` tool (CLI `pmd repair`) returns machine-readable patches
and applies the safe ones itself; before shipping, `audit` checks
capability grants against a policy, `budget` estimates static cost,
and `diff` compares two versions semantically (see "Analysis
tools" below). To hand a third party evidence about a program, use
`certify`/`verify_cert`; to reproduce a run exactly, use
`record`/`replay` (see "Proof certificates and replay" below).

## Workflow

1. **Scaffold or start small.** `pmd new <dir>` (or MCP `new` with
   template `hello` / `web` / `lambda`). For a single program, one
   `.pds` file is enough.
2. **Declare capabilities first.** Decide the effects up front:
   printing → `stdio`, reading files → `fs_read`, writing →
   `fs_write`, web handler → `net`, clock → `clock`, random →
   `random`, native calls → `ffi`, SQLite → `db`. Least privilege: declare only what
   the program uses.
3. **Write flat SSA.** One `%name = opcode operands` per line, fresh
   name per value, operands defined by earlier lines of the same
   function/main segment.
4. **Check.** `pmd check file.pds` (MCP `check`). Fix errors using the
   frame/source-line position and the `; hint:` suffix. Repeat until
   it verifies — a program that fails verification never runs, so
   this loop is your type checker.
5. **Run.** `pmd run file.pds` (MCP `run`) and compare output with
   what you intended. Add small print-based probes while developing;
   remove them before shipping (or keep them behind the program's
   normal output contract).
6. **Format.** `pmd fmt file.pds` (MCP `fmt`) — idempotent, preserves
   comments and string literals.
7. **Build when shipping.** `pmd build file.pds -o file.pd` for
   bytecode, or `--target x86_64` / `--target aarch64` for a
   standalone native Linux executable (all 116 opcodes), or
   `--target windows-x86_64` / `--target macos-arm64` for the
   59-opcode inline core subset (host-operation opcodes are
   rejected by name). Use MCP `benchmark` to compare
   interpreter vs native timing before optimizing anything.
8. **Web:** `pmd new --web <dir>`, edit `src/main.pds`, `pmd serve
   <dir>` (loopback by default). **Lambda:** `pmd new --lambda <dir>`,
   edit `src/handler.pds`.

## Analysis tools

Four tools answer questions about a program without executing it —
CLI subcommands with `--json`, and MCP tools of the same names:

- **`repair`** (`pmd repair file.pds [--write]`) — feed it a broken
  program. It returns each round's diagnostic plus concrete,
  type-aware, verified patches (`add_capability`, `fix_opcode`,
  `swap_lane_opcode`, `insert_conversion`, `fix_value_name`, ...).
  Safe fixes — an unambiguous opcode/value typo with a single
  verified candidate — are applied automatically and re-checked
  until the program verifies; the rest are suggestions with
  `before`/`after` text for you to apply. It never guesses at
  logic: a lane mismatch is suggested, not auto-fixed, an
  ambiguous typo (`add` → `add_f` or `add_i`?) is never applied,
  and a wrong-type patch (`add_f` for `i64 + str`) is filtered
  out. **Repair never adds a capability by default:**
  `add_capability` needs explicit approval
  (`--allow-capability-escalation` or `--allow stdio`; `--deny`
  always wins), and every capability decision is in the report's
  audit trail. Check the result with `audit` when the source is
  untrusted.
- **`audit`** (`pmd audit file.pds --deny ffi,fs_write`) — declared
  vs used capabilities, unused declarations, every effect site
  (frame, opcode, literal path or FFI `library:symbol`), and a
  policy verdict (`--allow`, `--deny`, `--fail-on-unused`; exit 1
  on violation). Use it as a CI gate for least privilege.
- **`diff`** (`pmd diff a.pds b.pds`) — semantic diff by canonical
  SHA-256 fingerprint: comments, line numbers, and SSA renames are
  invisible; value/operand/effect changes show up as frames
  added/removed, plus opcode/capability/signature deltas and
  behavior-risk flags (capability widened, new effect, limits
  raised). Use it to review what an edit actually changed.
- **`budget`** (`pmd budget file.pds --max-executed-frames N`) —
  static estimate: executed frames with constant loops folded
  (upper bound when jumps skip frames), estimated calls, static
  call depth, recursive functions, loop bounds, arena memory.
  Runtime loop counts, recursion, and closure calls are reported
  as unknown, never as zero; `--strict-unknown` fails CI on them.

## Proof certificates and replay

- **`certify` / `verify_cert`** (`pmd certify file.pds [--out FILE]`,
  `pmd verify-cert file.pds file.pds.cert.json`) — use when someone
  else must check what a program is allowed to do without trusting
  you: shipping agent-written code, a CI gate, an audit trail. The
  certificate (`pmd-proof-certificate/1` JSON) binds the semantic
  fingerprint, declared/used capabilities, effect sites, call limits,
  and a budget summary under a SHA-256 digest seal. `verify-cert`
  re-verifies the program and recomputes every field — never parse
  the certificate yourself and trust its claims; run `verify-cert`
  (exit 1 = invalid). It is **not a cryptographic signature**: anyone
  can certify a program that truly verifies, so a valid certificate
  proves "this exact program verifies with exactly these capabilities
  and limits", not "a trusted party approved it". `certify` refuses
  programs that do not verify — fix them first (`repair`).
  Certificates embed their scope/TCB and must match the current
  toolchain version exactly; stale or edited certificates fail
  verification — re-certify, don't trust the old document.
- **`record` / `replay`** (`pmd record file.pds [--call FN --arg S]`,
  `pmd replay file.pds recording.json`) — use to reproduce a run
  exactly: debugging a clock/random/file-dependent failure, pinning a
  web/Lambda handler invocation (`--call handle --arg ...`), or
  regression-testing effects. `record` executes like `run` (same
  capability trust) and writes a hash-chained recording of every
  capability effect; `replay` re-runs feeding back the recorded
  outputs without reading the clock/RNG, touching files, or calling
  FFI (writes are matched and counted, not performed), and exits 1 on
  any divergence. A diverged replay after an edit means the edit
  changed the effect sequence or output — investigate, don't just
  re-record. Recordings contain returned effect data (file contents,
  FFI results): handle them as sensitive, don't commit them blindly.
  Interpreter-only; native AOT binaries do not record/replay.

## Differential testing, bounds evidence, telemetry

- **`difftest`** (`pmd difftest [--seed N] [--count N] [--native N]
  [--json]`, MCP `difftest`): seeded generated programs compared
  interpreter/native against an independent oracle. Use it as a
  regression gate after compiler/verifier changes; on mismatch,
  replay with the reported seed/count and fix or revert before
  shipping. Generated programs are stdio-only with exact binary
  fractions — it does not cover effects, NaN/Inf, or concurrency.
- **Bounds evidence**: proof certificates carry `boundsEvidence`
  (proven_safe vs runtime_checked access sites from constant +
  interval analysis). `verify-cert` recomputes it. Do not present
  it as whole-program memory safety.
- **`telemetry`** (`pmd telemetry <file>`, MCP `telemetry`): opt-in
  exact per-opcode/per-frame execution counts. Counts only, no
  operand values. Default off; keep it off in standard benchmarks.

## Schedule hints and autotuning

- **Schedule hints** are advice only: optional top-level
  `schedule width 4 chunk 8192 workers 2 align 32 locality stream
  fusion on` directive, `pmd run/build --schedule SPEC`,
  `pmd run --no-schedule`, `PMD_SCHEDULE` host override. Results
  are bit-identical for every schedule; width/workers clamp to the
  CPU; hints never grant capabilities. Interpreter vector kernels
  honor chunk/workers/locality (parallel above 65,536 elements);
  native honors `fusion off` and a width cap; `reduce_sum` stays
  sequential; `align` rounds chunk sizes, it is not an allocation
  guarantee. The hint rides in a reserved `.pd` header word —
  binary format stays 1.2 and old programs run unchanged.
- **`autotune`** (`pmd autotune [--budget-ms N] [--sizes a,b,c]
  [--deterministic] [--off] [--json]`, MCP `autotune`): measures
  schedule candidates on this CPU within a budget, verifies each
  against a scalar oracle before accepting it, caches the winner
  per CPU + compiler version + size. Report median/spread,
  speedup, tuning cost, and break-even honestly, including sizes
  where tuning does not help.

## Versioned memory ownership

- Declare an owned `vec<f64>` buffer in main code only:
  `own buf vec_f64 4 gen seq` (same generator kinds as arenas).
  `%snap = own_snapshot buf` gives an immutable snapshot plus its
  generation token; `%next = own_mutate %snap %vec` consumes the
  live token, installs `%vec`, and returns the next generation's
  snapshot/token. Thread the returned token into the next
  mutation — never reuse an older snapshot as a token.
- The verifier tracks the live token per buffer and rejects stale
  tokens, alias conflicts (older snapshot), double mutation,
  `own_snapshot` after a mutation (use the `own_mutate` result),
  mutation inside a counted loop, conditional mutation followed
  by more mutation, and ownership inside functions. Older
  snapshots remain readable as ordinary vectors. The interpreter
  runtime generation check is always on. No new opcodes; binary
  format stays 1.2 (owned buffers use arena descriptor kind=1,
  which older verifiers reject fail-closed).
- `pmd ownership <file> [--json]` (MCP `ownership`, 20 tools
  total) reports owned buffers and snapshot/mutate sites without
  executing the program. Runnable example:
  `examples/ownership.pds`. Scope is `vec<f64>` main-code buffers
  only, not the whole heap.

## Expanded SIMD operator fusion

- Native x86_64 AOT fuses vector chains of up to three chained
  f64 binops with an optional `cmp_*_f`/`select_zero` filter,
  ending in `reduce_sum` or a stored vector, plus bare
  filter-reduce (`cmp`/`select_zero`/`reduce_sum`) and one-binop
  map-reduce. Intermediates must be used only inside the chain;
  write chains as consecutive SSA frames to get fusion.
- Standalone vector `cmp_*_f`/`select`/`select_zero` emit AVX2
  on x86_64; SSE2/scalar fallback is unchanged, a schedule width
  cap (`width <= 2`) still forces the non-AVX2 path, and
  `fusion=off` disables chain fusion with identical results.
- No new opcodes (116), binary format 1.2 unchanged, MCP still
  20 tools. AArch64 NEON emission and the interpreter are
  unchanged. Packed `reduce_sum` reassociates as before, so last
  bits may differ from the interpreter for non-exact inputs;
  NaN compares false, so filter lanes with NaN are dropped
  exactly as unfused.

## Linear-scan register allocation

- Native x86_64 AOT allocates scalar i64/bool/f64 values to
  r8..r11 by linear scan over SSA live intervals; the frame slot
  stays the spill home, intervals end at calls/merges/loop
  boundaries, and `PMD_REGALLOC=off` restores pure frame-slot
  emission. AArch64 and the interpreter are unchanged. No new
  opcodes (116), binary format 1.2 unchanged, MCP still 20 tools.


## ZoneMap block skipping

- The interpreter caches per-block min/max metadata (1024-element
  blocks) for arena and owned `vec<f64>` buffers, keyed by buffer
  and ownership generation. The consecutive pattern
  `cmp_*_f` (buffer vs scalar) + `select_zero` + `reduce_sum`, or
  `cmp_*_f` + `reduce_count`, skips blocks that provably cannot
  match; write the pattern as consecutive SSA frames with the
  vector taken directly from `load_arena`/`own_snapshot`/
  `own_mutate` to get skipping. Results are bit-identical on/off;
  `PMD_ZONEMAP=off` disables it. Unsorted data may skip nothing.
- `pmd zonemap <file> [--json]` shows buffer block metadata and
  prunable sites without running the program. Example:
  `examples/zonemap.pds`. Native AOT is unchanged; no new opcodes
  (116), binary format 1.2, MCP still 20 tools.
- Packaging: SQLite is linked statically in
  release binaries, so `cap db` works in musl builds; the musl
  static tarball still cannot dlopen, so interpreter FFI/TLS fail
  there with "Dynamic loading not supported" — use a `-glibc`
  tarball or the `.deb` for those features.

## Columnar execution

- Host-side typed-column engine over row-shaped data: JSON array
  of objects (the `sqlite_query` shape) or a program's
  arena/owned buffers (f64 columns `a0`, `a1`, ...) convert to
  f64/i64/bool/dictionary-encoded string columns with validity
  bitmaps and per-column zone-map blocks. One comparison filter
  plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in
  1024-row batches with block skipping.
- `pmd columnar <file.json|file.pds> [--where col>value]
  [--agg sum:col] [--json]` and MCP `columnar` (21 tools total)
  execute the query (never the program; a program's schedule
  hint sets batch/workers). Examples: `examples/columnar.json`,
  `examples/columnar.pds`.
- Nulls (missing key or JSON null) never match a filter and are
  skipped by aggregates; mixed-type/nested columns are rejected
  at conversion. Sums accumulate in original row order,
  bit-identical to a row scan; `PMD_COLUMNAR=off` is that row
  fallback. Conversion costs real time — a single query on
  fresh data loses to the row scan; reuse the table. No new
  opcodes (116), binary format 1.2, native AOT unchanged.

## Host effects, stdout, and CLI limits

Host-effect opcodes (`file_*`, `ffi_call_*`, `time_now_ms`,
SQLite, random) may be used inside functions in both the
interpreter and native AOT. Printed lines stream to stdout
as they execute under `pmd run`, in program order against
FFI `write`, and survive a later runtime error or FFI
`exit` — the same stdout behaviour as a native binary.
There is no argv/env/stdin/exit-code/stderr opcode: use a
fixed-name config file for parameters, FFI
`setenv(name, default, 0)` + `getenv` for environment, FFI
`write(2, ...)` + `exit(code)` for stderr/exit codes, and
`file_read_str "/dev/stdin"` (Linux only, UTF-8, 16 MiB
cap) for stdin. See `examples/apps/cli_tools/`.

## Repair hardening and static SQLite (shipped in 1.0.25)

- `pmd repair` / MCP `repair` auto-apply only unambiguous
  verified fixes: unique close name typos (value, function,
  label, global, arena), opcode typos with a clear
  edit-distance margin, lane fixes where exactly one total
  candidate makes the whole program verify, and
  policy-approved capability additions (deny always wins).
  Ambiguous or partial-conversion fixes are suggestions.
  Repair never changes verifying logic; judge suggestions
  against an oracle. Measured corpus:
  `examples/apps/repair_lab/`; rules and limits:
  `docs/REPAIR.md`.
- Release binaries link SQLite statically (vendored
  public-domain amalgamation), so `cap db` works in musl
  builds; FFI/TLS still need dlopen (glibc build). Source
  builds opt in with `PMD_STATIC_SQLITE=1`.

## Formal soundness verification

- The formal core fragment is 21 i64/bool opcodes (`const_i64`,
  `const_bool`, `param`, `arg`, `arg_push`, `call`, `return`,
  `add_i`, `sub_i`, `mul_i`, `div_i`, `cmp_gt_i`, `cmp_lt_i`,
  `cmp_eq_i`, `select`, `not_bool`, `and_bool`, `or_bool`,
  `jump_if_false`, `print_i`, `print_bool`), `stdio` only, no
  arenas/globals/captures, i64/bool signatures, definedness
  (no jump may skip an operand's definition), jumps strictly
  inside their segment, and functions ending in `return`.
- `pmd formal <file> [--json] [--proof-out FILE] [--eval]` and
  MCP `formal` (22 tools total) generate a typing-derivation
  proof object and re-validate it with an independent checker;
  `--check-proof FILE` (MCP `proof` argument) checks a supplied
  proof and rejects forged/edited/resealed/wrong-program proofs.
  The guarantee is scoped: reference-semantics evaluation is
  never stuck — it completes or ends in a defined error
  (overflow, division by zero, call depth, call budget) within
  `(call_budget + 1) * frames` steps. It does not cover the
  other 95 opcodes, native AOT codegen, or host memory safety.
  Outside the fragment returns the precise reason, not a
  verifier failure. Full statement, semantics, typing rules,
  proof sketch, and TCB: `docs/FORMAL.md`; example:
  `examples/formal.pds`.
- Proof certificates carry `formalEvidence` beside
  `boundsEvidence` (`proven_core` or `not_in_core_fragment`
  with the reason), recomputed by `verify-cert`. No new
  opcodes (116), binary format 1.2 unchanged.

## Performance (1.0.6)

Measured 2026-12-12 against 10 other languages on the same
workloads (best of 5 including startup, startup best of 20; full
tables and caveats in `benchmarks/RESULTS.md`). This run was on a
different, busier shared host (AMD EPYC 9D64) than the 1.0.5
record, so absolute numbers are not comparable across releases;
RESULTS.md also records same-session before/after measurements.
Differences under ~20% are ties. Native is fastest at vector
(7.5 ms), startup (0.6 ms) and array scan (1.3 ms), and ties Zig
on file write+read (93.6 vs 94.0 ms); fib (8.0 ms) loses to
C/C++/Zig/Rust/Go and beats Bun/Java/Node/Deno/Python; strings
(18.8 ms) lose to Go/C/Zig/Bun; JSON (201.5 ms) beats
Go/Zig/Java/Node/Deno/Python and loses to Bun; arrays (7.1 ms)
lose to Rust/Go/C/Zig. Native beats the interpreter everywhere
(vector 30.6x, fib 68.7x, array scan 16.9x, arrays 11.2x, strings
5.6x, startup 5.0x, JSON 1.5x, file I/O 1.2x), so build native for
anything performance-sensitive; the interpreter is the
correctness/reference runtime. HTTP handlers run interpreted per
request, called directly on the connection thread (`/api/hello`
4964 req/s on one keep-alive connection vs Go `net/http` 4893;
`/` 3713 vs 4649).

## Core syntax

```text
# comment
cap stdio, random
limit call_depth 64
limit call_budget 10000
arena a0 f64 4096 gen seq_mod 200
global counter i64 10
const greeting str "hi"

fn add(i64, i64) -> i64 {
  %a = param 0
  %b = param 1
  %sum = add_i %a %b
  %out = return %sum
}

%one = const_i64 1
%two = const_i64 2
%three = call add %one %two
%p = print_i %three
```

Layout order is fixed: directives (`cap`, `limit`, `arena`,
`global`, `const`), then `fn` definitions, then main code. Functions
may call functions defined later (mutual recursion). Names and labels
are scoped per function/main — a function cannot reference main's
values or another function's values; pass data as parameters, closure
captures, or globals.

### Lanes (types)

`f64`, `i64`, `bool`, `vec_f64`, `vec_bool`, `str`, `bytes`,
`arr_i64`, `arr_f64`, `json`, `closure`, `result_i64`.
Opcode names carry their lanes: `add_f`/`add_i`, `cmp_lt_f`/
`cmp_lt_i`, `print_f`/`print_i`/`print_str`/`print_bool`.
**No implicit conversion** — `add_f` on two `i64` values is a
verifier error. Convert explicitly: `i64_to_f64`, `f64_to_i64`
(truncating, range-checked), `i64_to_str`, `f64_to_str`,
`str_to_i64`, `str_to_f64`, `str_to_bytes`, `bytes_to_str`,
`json_from_*`, `json_as_*`.

### Control flow (bounded, forward-only)

- Branch: `%j = jump_if_false %cond label` with `label label:` ahead
  of the jump, same segment. There is no backward jump and no while
  loop.
- Repetition: counted loop `loop %count { ... }`, index via
  `%i = loop_index`; or recursion (bounded by `limit call_depth` /
  `limit call_budget`).
- Value choice: `%v = select %cond %a %b` — both branches must have
  the same lane. This is also the safe-fallback pattern (below).
- Early exit from a function is just another `return` on a branch
  path; every path must reach a `return` of the declared lane.

### Strings, JSON, arrays

- `str` is UTF-8; lengths and slices are **byte** indices, slices
  must land on char boundaries. Escapes: `\n \r \t \\ \" \0 \xNN
  \u{HEX}`.
- JSON: `json_parse` / `json_stringify` / `json_get` (missing key →
  null) / `json_at` / `json_len` / `json_type` / `json_valid`.
  `json_as_*` and `json_len` **error** on the wrong type (including
  null) — guard first:

```text
%name_json = json_get %doc %name_key
%name_type = json_type %name_json
%string_type = const_str "string"
%is_string = str_eq %name_type %string_type
%fallback = const_str "world"
%fallback_json = json_from_str %fallback
%safe = select %is_string %name_json %fallback_json
%name = json_as_str %safe
```

- Arrays are copy-on-write values: `array_i64_set` returns a new
  array; the original is unchanged. Indexing is bounds-checked.
- Building objects: start from `json_null`, then `json_set`
  repeatedly (each set returns a new value — thread it through fresh
  names, as in `examples/agent/json_api.pds`).

### Web and Lambda handlers

- Web: `cap net` plus
  `fn handle(str, str, str, str, str) -> str` —
  (method, path, query, body, headers) →
  `"<status>\n<content-type>\n<body>"`; status `0` passes to static
  files. Validate bodies with `json_valid` and answer 400 yourself.
  `main` is only a `pmd run` smoke hint; `pmd serve` never runs it.
- Lambda: `fn handle(str, str) -> str` — (event JSON, context JSON)
  → response JSON. Malformed events should return a JSON error
  response, not crash.

## Capabilities

| Capability | Grants | Needed by |
| --- | --- | --- |
| `stdio` | printing | `print_f`, `print_i`, `print_str`, `print_bool` |
| `fs_read` | read files | `file_read_str`, `file_exists` |
| `fs_write` | write files | `file_write_str`, `file_append_str` |
| `net` | be an HTTP handler | `pmd serve` handler programs |
| `clock` | wall clock | `time_now_ms` |
| `random` | PRNG | `random_seed`, `random_next_i64`, `random_range`, `random_f64` |
| `ffi` | native calls | `ffi_call_i64`, `ffi_call_str` |
| `db` | SQLite database | `sqlite_open`, `sqlite_exec`, `sqlite_query`, `sqlite_close` |

Capabilities are a permission manifest verified before execution —
but not a sandbox: file paths resolve with the host process's
permissions, and `ffi` is full native-code trust. Never add `ffi` or
file capabilities to a program you would not run as native code.

## Common errors and fixes

Error messages name the frame and (for assembled source) the source
line, and end with `; hint: ...`. MCP failures also carry a stable
`code`. The frequent ones:

- `PMD_CAPABILITY` — "print_i requires capability [\"stdio\"]":
  add `cap stdio` (or the named capability) at the top, outside any
  function.
- `PMD_LANE_MISMATCH` — "add_f needs f64 operands, got i64 and i64":
  convert with `i64_to_f64` first, or use the `_i` opcode.
- `PMD_SSA_ORDER` — operand is not an earlier frame of the same
  segment: move the definition above, or pass the value in as a
  parameter/capture/global. Function bodies cannot see main's values.
- `PMD_UNKNOWN_VALUE` — typo, or the value is defined later / in
  another function. Names do not cross function boundaries.
- `PMD_UNKNOWN_OPCODE` — opcode names are exact; the hint suggests
  the closest match. Full table: `llms-full.txt` or MCP
  `pmd://opcodes`.
- `PMD_CALL_SIGNATURE` — argument lanes don't match the callee:
  check count, order, and lanes against the `fn` signature; convert
  arguments before the call.
- `PMD_RETURN` — a function body has no `return`, or returns the
  wrong lane. Every branch path needs a return of the declared lane.
- `PMD_JUMP` / `PMD_LOOP` — jumps are forward-only within a segment
  and cannot land inside a loop; use `loop %count { }` or recursion
  for repetition.
- `PMD_BOUNDS` — index/slice out of bounds at run time: guard with
  `array_len` / `json_len` / `str_len` plus a comparison, or use the
  `json_type` + `select` fallback pattern for JSON.
- `PMD_LIMIT` — call depth/budget exceeded: raise
  `limit call_depth` (max 256) / `limit call_budget` (max 1000000)
  at top level, or make the recursion shallower.
- Layout errors ("function definitions must come before main code",
  "cap directive inside a function"): directives first, then
  functions, then main; `cap`/`limit`/`arena` only at top level.

## Agent extensions (skill, plugins, editor)

This repository packages the workflow above for the major AI
coding agents (full guide: `docs/AGENT_EXTENSIONS.md`):

- Portable skill: `skills/pmd/SKILL.md` (+ references/examples);
  identical copies in `.claude/skills/pmd/` and
  `.agents/skills/pmd/` for project discovery.
- Claude Code plugin + self-hosted marketplace at the repo root
  (`.claude-plugin/`, `.mcp.json`):
  `claude plugin marketplace add PMD-Lang/pmd`, then
  `claude plugin install pmd@pmd-lang`.
- Codex plugin (`.codex-plugin/`), Cursor rule + MCP config
  (`.cursor/`), Cline rules (`.muserules/`), Gemini CLI
  extension (`gemini-extension.json` + `GEMINI.md`), VS Code
  extension (`editors/vscode/`, `.vsix` per release, LSP client
  + MCP provider), per-client MCP samples (`agents/configs/`).
- MCP config is always `"command": "pmd", "args": ["mcp"]` —
  never `"command": "pmd mcp"`. `pmd new` scaffolds generate
  `AGENTS.md` + `.mcp.json`.
- MCP tools carry annotations: analysis tools are
  `readOnlyHint`/`idempotentHint`; `run`/`benchmark`/`record`/
  `telemetry` are `destructiveHint` + `openWorldHint`; `new` /
  `autotune` write files/cache. Hints only — capabilities gate.

## Do / don't

- Do verify after every edit (`check`), and run before claiming a
  program works. Do keep programs small and composable; thread JSON
  and array updates through fresh SSA names.
- Do declare the minimum capabilities, and treat `run`/`benchmark`/
  `record` on untrusted source like executing native code (`replay`
  and `verify_cert` touch nothing outside).
- Don't invent opcodes, lanes, or syntax from other languages —
  there are no variables to mutate, no `if`/`while` keywords, no
  method calls, no implicit conversions. If an opcode isn't in the
  table, it doesn't exist.
- Don't rely on undocumented behavior: JSON numbers are f64, string
  lengths are bytes, globals/RNG reset per HTTP request and per
  `call_function`, and built-in TLS needs system OpenSSL
  (`pmd serve --tls-cert PEM --tls-key PEM`); `/ws` is a WebSocket
  echo endpoint, not a programmable pub/sub bus. SQLite is linked statically in release binaries
  (`examples/sqlite.pds`; source builds use the system
  `libsqlite3` unless `PMD_STATIC_SQLITE=1`; on Windows the
  interpreter loads `winsqlite3.dll`/`sqlite3.dll`). `pmd serve`
  serves a first path segment of exactly `.well-known`
  (e.g. `/.well-known/mcp.json`); other dotfiles stay 403.

## Distribution (1.0.28)

- Release assets cover Linux x86_64/AArch64 (musl + glibc
  tarballs, amd64 .deb), Windows x86_64 zip (`pmd.exe`), and
  macOS arm64/x86_64 tarballs, plus the VS Code `.vsix`.
  Interpreter complete on all three systems; Windows/macOS
  AOT is the 59-opcode core subset.
- Install channels: Homebrew tap
  `brew install PMD-Lang/pmd/pmd`, Scoop bucket
  `PMD-Lang/scoop-pmd`, `install.sh` (Linux/macOS) and
  `install.ps1` (Windows), both checksum-verifying.
  Prepared winget/Chocolatey/AUR/Snap/nixpkgs manifests live
  in `packaging/`; status and pending reviews/accounts are
  in `docs/DISTRIBUTION.md`. Binaries are not yet
  code-signed/notarized; do not claim store listings that
  do not exist.

## Agent extensions (1.0.28)

- Skill + plugins/rules/extension for Claude Code, Codex,
  Cursor, VS Code, Gemini CLI, and Cline ship in this
  repository (see "Agent extensions" above and
  `docs/AGENT_EXTENSIONS.md`); skill copies must stay
  byte-identical (`scripts/check-agent-pack.py` gates this in
  CI, together with manifest/config validity and version
  sync).
- MCP tools carry annotations (read-only analysis vs
  destructive/open-world execution); `pmd new` scaffolds
  `AGENTS.md` + `.mcp.json`; MCP config is always
  `"command": "pmd", "args": ["mcp"]`.
- Release assets include `pmd-<version>.vsix`; tarballs ship
  the agent pack. Marketplace/directory listings needing
  owner accounts are not claimed.
- MCP still 22 tools, 301 tests, 116 opcodes, binary
  format 1.2.
