# Pmd rules

Pmd (`.pd`) is a binary programming language designed for AI
agents to write software in. Humans and agents write the symbolic
text form (`.pds`): flat SSA, one `%name = opcode operands` per
line, a fresh name per value, operands defined by earlier lines
of the same function/main segment. No variables to mutate, no
`if`/`while` keywords, no method calls, no implicit conversions.
Never invent opcodes or syntax from other languages — if an
opcode is not in the table (`pmd://opcodes` MCP resource, or
`llms-full.txt` in the Pmd repository), it does not exist.

Workflow:

1. Declare capabilities first, least privilege: printing →
   `stdio`, reading files → `fs_read`, writing → `fs_write`,
   web handler → `net`, clock → `clock`, random → `random`,
   native calls → `ffi`, SQLite → `db`.
2. Check after every edit: `pmd check <file.pds>` (or the `pmd`
   MCP `check` tool from `.cursor/mcp.json`). Fix errors from
   the frame/line position and the `; hint:` suffix. A program
   that fails verification never runs.
3. Run: `pmd run <file.pds>` and compare output with intent.
4. Format: `pmd fmt <file.pds>` (idempotent).
5. Broken program: `pmd repair <file.pds>` returns verified,
   machine-readable patches and applies safe fixes. It never
   adds a capability by default — that needs explicit approval
   (`--allow-capability-escalation` / `--allow`; `--deny` always
   wins). Do not approve capabilities the user did not ask for.
6. Before shipping: `pmd audit <file.pds> --deny ffi,fs_write`
   (least-privilege gate), optionally `pmd certify` /
   `pmd verify-cert` (digest seal, not a cryptographic
   signature).
7. Build: `pmd build <file.pds> -o <file.pd>`, or
   `--target x86_64` / `--target aarch64` for native Linux
   (all 116 opcodes); Windows/macOS targets cover the
   59-opcode inline core subset only — say so honestly.

Safety: MCP/CLI `run`, `benchmark`, `record`, `telemetry`
execute the program with its declared capabilities (file I/O,
FFI included) — treat untrusted source like native code.
Analysis tools (`check`, `repair`, `audit`, `diff`, `budget`,
`certify`, `verify_cert`, `ownership`, `formal`, `columnar`)
never execute it. Verify after every edit and run before
claiming a program works; report measured numbers only.

Full manual: `AGENTS.md` in the project / Pmd repository,
https://pmdlang.com/llms.txt, MCP resources `pmd://agents` and
`pmd://opcodes`.
