# Repair loop — measured behaviour and limits (1.0.26)

`pmd repair <file.pds> [--json] [--max-rounds N] [--write]
[--allow-capability-escalation] [--allow a,b] [--deny a,b]` and
the MCP `repair` tool run the same engine: assemble + verify,
derive concrete machine-readable patches from the diagnostic,
apply at most one *safe* patch per round, re-check, and return
every step plus a capability audit trail. Repair never executes
the program and never writes files unless `--write` is given
(and then only when the result verifies).

## Measured corpus

`examples/apps/repair_lab/corpus.py` is the acceptance corpus:
48 deliberately broken programs (lane/type errors, unknown
values, opcode typos, missing capabilities under every policy
combination, static/dynamic bounds, call/return/jump errors,
limit errors, wrong business logic that verifies, JSON/SQLite/
HTTP handler shapes, multi-error programs) plus 6 MCP parity
checks over real stdio JSON-RPC. A case passes only against its
declared class:

- **auto** — repair reaches `ok=true` and the repaired
  program's stdout matches an independent oracle exactly.
  Verify-pass alone is never accepted.
- **suggest** — repair must not auto-apply (ambiguous intent
  or capability policy); concrete patches are offered.
- **manual** — repair must not auto-apply; diagnostic
  guidance only. No values, declarations, or logic invented.
- **unchanged** — the program already verifies (wrong logic
  or a dynamic runtime error); repair returns it byte-for-byte
  unchanged.

Result at 1.0.26: **54/54 pass** (48 CLI + 6 MCP). Before the
1.0.26 rules below, the same corpus measured 38/48: lane fixes
were never applied, clear opcode typos with a distant second
candidate were blocked, and function/label typos had no patch.

## Auto-apply rules (what "safe" means)

- **Value/function/label/global/arena name typo**: unique
  closest declared name, edit distance ≤ 2, patched source
  verifies past the error. Ties are suggested, never chosen.
- **Opcode typo**: closest verified candidate at edit distance
  ≤ 2 that beats every other verified candidate by a margin
  of at least 2 (`addd_i` → `add_i` at 1 vs `div_i` at 3).
  Tied candidates (`add` → `add_f`/`add_i`) are suggested.
- **Lane mismatch**: applied only when exactly one candidate
  (lane-sibling swap or inserted conversion) makes the whole
  program verify *and* it is total — a swap, or a conversion
  that cannot fail (`i64_to_f64`, `i64_to_str`, `f64_to_str`,
  `str_to_bytes`). Downstream lanes disambiguate intent:
  `add_f` on i64s feeding `print_i` swaps to `add_i`; feeding
  `print_f` inserts conversions. When both verify, neither
  fully verifies, or the only full fix is a partial conversion
  (`str_to_i64`, `f64_to_i64`, `bytes_to_str` — all can fail
  at run time), patches are suggested, never applied.
- **Capability addition**: never by default. Applied only
  with `--allow-capability-escalation` or `--allow <cap>`;
  `--deny` always wins, including over an allow entry. A
  program that already declares a denied/non-allowed
  capability fails the policy check even when it verifies.
  Every decision (applied/blocked/suggested/violation) is in
  the audit trail.
- **Everything else** (bounds, call signature, return lane
  with partial conversion, limits, unknown names with no
  close declaration): diagnostic + manual guidance. Repair
  does not clamp indices, change constants, or otherwise
  alter business logic.

## Honest limits

- Repair fixes form, not logic. A program with the wrong
  operator or constant that verifies is returned unchanged;
  only an oracle/acceptance test catches that.
- Dynamic failures (runtime bounds, division by zero, JSON
  type errors at run time, SQL constraint errors) verify
  statically and are out of repair's scope.
- Two errors on one line can mask each other: `prnt_i %totl`
  suggests `print_i`/`print_f` (margin < 2 while the value
  name is also wrong) instead of guessing.
- A lane fix is not auto-applied when a second, unrelated
  error later in the program prevents full verification;
  fix or apply the suggestion manually, then re-run.
- `verified` on a suggested patch means the patched source
  re-assembles past the original diagnostic; it does not mean
  the patch matches intent. Judge suggestions against an
  oracle, as the corpus does.

## Correctness rules (1.0.26)

- Declared capabilities for the repair policy come from
  the assembled program, so `cap` spelled with tabs,
  vertical tabs, form feeds, or without commas cannot
  bypass `--deny`; deny wins and `--write` is blocked on
  a policy violation.
- A number-to-string lane conversion for a file path
  (`file_read_str`/`file_write_str`/`file_append_str`/
  `file_exists`) or SQL text (`sqlite_open`/`sqlite_exec`/
  `sqlite_query`) changes the semantic domain and is
  suggested, never auto-applied.
- Typo patches replace the opcode/operand token, never an
  identically spelled left-hand side.
