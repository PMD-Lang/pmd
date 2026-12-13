---
name: pmd
description: Write, check, run, repair, audit, and build Pmd (.pds/.pd) programs — the binary programming language designed for AI agents to write software in. Use whenever the user asks to create or edit a .pds file, scaffold a Pmd project (hello/web/lambda), debug a Pmd verifier error, or ship agent-written Pmd code safely.
---

# Pmd — writing programs as an AI agent

Pmd programs are fixed 16-byte (128-bit) binary instruction frames
(`.pd`) written in symbolic text form (`.pds`): flat SSA, one
`%name = opcode operands` per line, a fresh name per value, operands
defined by earlier lines of the same function/main segment. There
are no variables to mutate, no `if`/`while` keywords, no method
calls, and no implicit conversions. If an opcode is not in the
table, it does not exist — never invent opcodes or syntax from
other languages.

Prerequisite: the `pmd` binary on PATH (`pmd --version`). Install
from https://pmdlang.com/install/ or the GitHub release assets.
This skill does not bundle the binary.

## Ground first

- If the Pmd MCP server is connected (server name `pmd`, tools
  `check`/`run`/`repair`/…), read the `pmd://agents` and
  `pmd://opcodes` resources before writing code, and prefer the
  MCP tools over shelling out: failures return `structuredContent`
  with a stable error `code`, `frame`/`line`, and a fix `hint`.
- Otherwise read `AGENTS.md` in the project (scaffolds ship one)
  or https://pmdlang.com/llms.txt; the full reference is
  `llms-full.txt` in the Pmd repository.
- Deeper material in this skill: `references/workflow.md`
  (capabilities, lanes, control flow, common errors),
  `references/mcp-tools.md` (all 22 tools, annotations, safety),
  `examples/hello.pds` (runnable).

## Workflow

1. **Scaffold or start small.** `pmd new <dir>` /
   `pmd new --web <dir>` / `pmd new --lambda <dir>` (MCP `new`).
   Scaffolds include `AGENTS.md` + `.mcp.json`. For a single
   program, one `.pds` file is enough.
2. **Declare capabilities first.** Printing → `stdio`, reading
   files → `fs_read`, writing → `fs_write`, web handler → `net`,
   clock → `clock`, random → `random`, native calls → `ffi`,
   SQLite → `db`. Least privilege: declare only what the program
   uses; the verifier rejects effects without a grant.
3. **Write flat SSA.** Thread JSON/array updates through fresh
   names. Keep programs small and composable.
4. **Check after every edit.** `pmd check file.pds` (MCP
   `check`). Fix errors from the frame/line position and the
   `; hint:` suffix; do not retry blindly. A program that fails
   verification never runs — this loop is your type checker.
5. **Run and compare.** `pmd run file.pds` (MCP `run`). Small
   print-based probes while developing; remove them before
   shipping unless they are part of the output contract.
6. **Format.** `pmd fmt file.pds` (MCP `fmt`) — idempotent,
   preserves comments and string literals.
7. **Build when shipping.** `pmd build file.pds -o file.pd`
   (bytecode), `--target x86_64` / `--target aarch64` for a
   standalone native Linux executable (all 116 opcodes), or
   `--target windows-x86_64` / `--target macos-arm64` for the
   59-opcode inline core subset (host-operation opcodes are
   rejected by name — say so, do not claim parity).

## Repair and verify (broken or untrusted code)

- **Broken program:** `pmd repair file.pds` (MCP `repair`)
  returns a structured diagnostic plus concrete, type-aware,
  verified patches and applies safe fixes (unambiguous verified
  typo) until the program verifies. Ambiguous fixes are
  suggestions only. **Repair never adds a capability by
  default** — that widens what the program may do and needs
  explicit approval (`--allow-capability-escalation` or
  `--allow stdio`; `--deny` always wins; every decision is in
  the audit trail). Never approve a capability the user did not
  ask for.
- **Before shipping:** `pmd audit file.pds --deny ffi,fs_write`
  (declared vs used capabilities, every effect site, policy
  verdict — CI gate), `pmd budget` for static cost, `pmd diff`
  to review what an edit changed semantically.
- **Evidence for a third party:** `pmd certify` +
  `pmd verify-cert`. A certificate is a digest seal, **not a
  cryptographic signature** — it proves "this exact program
  verifies with exactly these capabilities and limits", not
  "a trusted party approved it". Re-certify after any edit.
- **Reproduce a run:** `pmd record` / `pmd replay`
  (interpreter-only; recordings contain effect data — treat as
  sensitive).

## Safety rules

- MCP/CLI execution tools (`run`, `benchmark`, `record`,
  `telemetry`) execute the program with its declared
  capabilities, including file I/O and FFI. Treat untrusted
  source like native code. Analysis tools (`check`, `inspect`,
  `fmt`, `decompile`, `explain`, `repair`, `audit`, `diff`,
  `budget`, `certify`, `verify_cert`, `ownership`, `formal`,
  `columnar`) and `replay` never execute it / touch nothing
  outside. Tool annotations (`readOnlyHint`,
  `destructiveHint`, `openWorldHint`) state this per tool.
- Verify after every edit and run before claiming a program
  works. Report measured numbers only; do not invent benchmark
  results, opcodes, or platform support.
- Honest limits: musl static builds cannot `dlopen`, so
  interpreter FFI/TLS need a glibc build or the `.deb` (SQLite
  is statically linked, `cap db` works everywhere). Formal
  soundness covers a 21-opcode core fragment only. JSON numbers
  are f64 (`json_from_i64` exact only for `|v| <= 2^53`).
