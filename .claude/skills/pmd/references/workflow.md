# Pmd workflow reference

Condensed from `AGENTS.md` in the Pmd repository
(https://github.com/PMD-Lang/pmd) — that file and `llms-full.txt`
remain the full reference; the MCP resources `pmd://agents` and
`pmd://opcodes` carry the same material inside a session.

## Program shape

```pds
cap stdio
limit call_depth 64
limit call_budget 10000

fn greet(str) -> str {
  %name = param 0
  %prefix = const_str "hello, "
  %msg = str_concat %prefix %name
  %out = return %msg
}

%who = const_str "agent"
%msg = call greet %who
%printed = print_str %msg
```

- Directives first: `cap <list>`, optional `limit call_depth N`,
  `limit call_budget N`, `arena a0 f64 COUNT gen KIND [PARAM]`,
  `schedule ...` hints, `use <package>` imports.
- Functions: `fn name(lane, ...) -> lane { ... }`, `%x = param N`,
  `%out = return %x`. Every function ends in `return`.
- Main segment: top-level frames after the functions.
- Lanes (types): `i64`, `f64`, `bool`, `str`, `vec<f64>`, `json`,
  plus array/bytes/object lanes per the opcode table. Opcode
  suffixes name the lane: `add_i` (i64), `add_f` (f64),
  `print_str`, `print_i`, `print_f`, `print_bool`. A lane
  mismatch is a verifier error, not a coercion — insert an
  explicit conversion (`i64_to_f64`, `i64_to_str`, …).
- Control flow: `label name:`, `%j = jump_if_false %cond label`,
  counted `loop %count { %i = loop_index ... }`, `select
  %cond %a %b`. Bounded recursion via `limit call_depth` /
  `call_budget`; the verifier enforces definedness/dominance —
  operands must be defined by earlier lines on every path.

## Capabilities

| Effect | Capability |
| --- | --- |
| print | `stdio` |
| read files | `fs_read` |
| write files | `fs_write` |
| web handler / sockets | `net` |
| clock | `clock` |
| random | `random` |
| native library calls | `ffi` |
| SQLite | `db` |

Declare the minimum. `pmd audit` reports declared vs used and
every effect site; unused declarations are warnings (or failures
with `--fail-on-unused`).

## The check → explain → run loop

1. `pmd check file.pds` — assemble + verify. Errors carry a
   stable code (e.g. `PMD_CAPABILITY`, `PMD_SSA_ORDER`), a
   frame/line position, and a `; hint:` fix suggestion.
2. Apply the hint, or run `pmd repair file.pds` for
   machine-readable patches. Safe fixes (single verified
   candidate) auto-apply; ambiguous ones (`add` → `add_f` or
   `add_i`?) are suggestions. Capability additions are never
   automatic (see SKILL.md).
3. `pmd run file.pds` — compare output with intent.
4. `pmd fmt file.pds`, then `pmd build` when shipping.

Common errors:

- **Undefined / out-of-order SSA name** — define before use, in
  the same segment; repair only auto-fixes a unique close
  candidate.
- **Lane mismatch** — wrong opcode suffix for the operand lane;
  convert explicitly, never assume coercion.
- **Missing capability** — declare it only if the program really
  needs the effect; check with `audit` afterwards.
- **Call depth/budget exceeded** — raise the declared limit
  deliberately or restructure; limits are part of the program's
  contract and of its proof certificate.

## Web and Lambda

- Web: `pmd new --web <dir>`, edit `src/main.pds`
  (`fn handle(method, path, query, body, headers) -> str`
  returning `"<status>\n<content-type>\n<body>"`, status `0`
  passes to static files), `pmd serve <dir>` (loopback by
  default; `/health` + `/metrics` built in; `/ws` is a
  WebSocket echo endpoint, not pub/sub; TLS needs system
  OpenSSL via `--tls-cert/--tls-key`).
- Lambda: `pmd new --lambda <dir>`, edit `src/handler.pds`
  (`fn handle(event, context) -> str`, JSON text in/out).

## Shipping checklist

- `check` clean, `run` output verified, `fmt` applied.
- `audit` policy passes (least privilege); `budget` within
  limits; `diff` reviewed for capability widening.
- `certify` issued for the exact shipped source when a third
  party must verify it; `verify-cert` passes.
- Native target support stated honestly (Linux x86_64/AArch64:
  116 opcodes; Windows/macOS: 59-opcode core subset).
