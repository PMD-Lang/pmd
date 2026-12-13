# repair_lab — deliberately broken programs, oracle-judged repair

`corpus.py` is an acceptance corpus for the agent repair loop
(`pmd repair` CLI and the MCP `repair` tool): 48 deliberately
broken programs across lane/type errors, unknown values
(unique / ambiguous / undefined / cross-segment), opcode typos
(clear / ambiguous / far), missing capabilities (default,
allow-list, escalation, deny-wins, declared-but-denied),
static and dynamic bounds, call/return/jump errors, limit
errors, wrong business logic that verifies, JSON/SQLite/HTTP
handler shapes, and multi-error programs — plus 6 MCP parity
checks over real stdio JSON-RPC.

Every case declares the expected repair class:

- `auto` — repair must reach `ok=true` **and** the repaired
  program's stdout must match an independent oracle exactly.
  Verify-pass alone is never accepted as success.
- `suggest` — repair must not auto-apply (ambiguous intent or
  capability policy); concrete patches must be offered.
- `manual` — repair must not auto-apply; diagnostic guidance
  only (no invented values, declarations, or logic changes).
- `unchanged` — the program already verifies (wrong logic or
  a dynamic runtime error); repair must return it byte-for-byte
  unchanged. Repair fixes form, never business logic silently.

Run it:

```sh
python3 examples/apps/repair_lab/corpus.py            # uses target/release/pmd
PMD_BIN=/path/to/pmd python3 examples/apps/repair_lab/corpus.py
```

Measured behaviour and known limits are documented in
`docs/REPAIR.md`. In short: repair auto-applies only
unambiguous, verified fixes (unique close typo with an
edit-distance margin, the single lane fix that makes the whole
program verify with a total conversion, policy-approved
capability additions); everything else is a suggestion for the
calling agent, with a capability audit trail.
