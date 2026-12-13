# Pmd — Gemini CLI context

Pmd (`.pd`) is a binary programming language designed for AI
agents to write software in. Humans and agents write the symbolic
text form (`.pds`): flat SSA, one `%name = opcode operands` per
line, a fresh name per value, operands defined by earlier lines
of the same function/main segment. No variables to mutate, no
`if`/`while` keywords, no method calls, no implicit conversions.
Never invent opcodes or syntax from other languages.

This extension registers the Pmd MCP server (`pmd mcp`, stdio;
requires the `pmd` binary on PATH). Prefer it: read the
`pmd://agents` and `pmd://opcodes` resources first, then loop
`check` → `explain`/`repair` → `run`. Failures return a stable
error `code`, `frame`/`line`, and a fix `hint` — apply the hint,
do not retry blindly.

Workflow without MCP: declare capabilities first (least
privilege: `stdio`, `fs_read`, `fs_write`, `net`, `clock`,
`random`, `ffi`, `db`), write flat SSA, `pmd check <file.pds>`
after every edit, `pmd run <file.pds>` to compare output,
`pmd fmt <file.pds>`, then `pmd build` when shipping
(`--target x86_64`/`aarch64` = all 116 opcodes on Linux;
Windows/macOS = 59-opcode core subset, say so honestly).

Repair: `pmd repair <file.pds>` returns verified patches and
applies safe fixes; it never adds a capability by default
(approval: `--allow-capability-escalation`/`--allow`, `--deny`
always wins). Before shipping agent-written code run
`pmd audit <file.pds> --deny ffi,fs_write`.

Safety: `run`/`benchmark`/`record`/`telemetry` execute the
program with its declared capabilities — treat untrusted source
like native code. Analysis tools never execute it; tool
annotations (`readOnlyHint` etc.) say which is which.

Full manual: `AGENTS.md` and `llms-full.txt` in the Pmd
repository, https://pmdlang.com/llms.txt.
