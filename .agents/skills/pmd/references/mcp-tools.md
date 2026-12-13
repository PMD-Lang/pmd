# Pmd MCP server reference

`pmd mcp` is a stdio JSON-RPC 2.0 Model Context Protocol server:
22 tools, 18 resources, 4 prompts. It waits on stdin — configure
it in an MCP client, do not run it bare in a terminal. The client
config is always an executable plus arguments:

```json
{ "mcpServers": { "pmd": { "command": "pmd", "args": ["mcp"] } } }
```

(`"command": "pmd mcp"` with empty args does not work — MCP
clients exec the command directly, without a shell.)

## Resources (read before writing)

- `pmd://agents` — how to write correct `.pds` (AGENTS.md).
- `pmd://opcodes` — all 116 opcodes, byte codes, capabilities.
- `pmd://spec`, `pmd://readme`, `pmd://llms`, `pmd://llms-full`.
- `pmd://examples/*`, `pmd://examples/agent/{hello,web_handler,json_api,file_io}`.

Prompts: `write-program`, `review-program`, `explain-program`,
`fix-program`.

## Tools and annotations

Every tool carries MCP annotations. Analysis tools are
`readOnlyHint: true, idempotentHint: true`; execution tools are
`destructiveHint: true, openWorldHint: true` because the program
runs with its declared capabilities.

| Tool | Executes program? | Notes |
| --- | --- | --- |
| `check` | no | assemble + verify; frames, capabilities, signatures |
| `run` | **yes** | interpreter; partial stdout kept on runtime error |
| `inspect` | no | counts, limits, capabilities, function table |
| `fmt` | no | canonical formatting, idempotent |
| `decompile` | no | re-assemblable `.pds` listing |
| `new` | writes files | scaffold hello/web/lambda; writes only with explicit `path` |
| `benchmark` | **yes, repeatedly** | interpreter vs native timing; side effects repeat |
| `explain` | no | program structure or error code/position/hint |
| `repair` | no | verified patches; capability adds need approval, deny wins |
| `audit` | no | declared vs used, effect sites, allow/deny verdict |
| `diff` | no | semantic diff by canonical fingerprint, risk flags |
| `budget` | no | static executed-frame/call/memory estimate |
| `certify` | no | proof certificate (digest seal, not a signature) |
| `verify_cert` | no | recompute every certificate field independently |
| `record` | **yes** | hash-chained recording of every effect; sensitive |
| `replay` | mocked effects | no clock/RNG/files/FFI; divergence is an error |
| `difftest` | generated only | seeded programs vs oracle; stdio-only, native subset |
| `telemetry` | **yes** | opt-in per-instruction counts; no operand values |
| `autotune` | benchmarks kernels | writes per-CPU cache; oracle-verified candidates |
| `ownership` | no | owned `vec<f64>` buffer evidence (main code only) |
| `columnar` | query only | filter+aggregate over JSON/SQLite rows or arenas |
| `formal` | no | 21-opcode core-fragment proof + independent checker |

Failed calls return `structuredContent` with `ok: false`, a
stable diagnostic `code`, `frame`/`line` when known, and a fix
`hint`. Analysis tools report `ok: false` with `isError: false`
(the report is the result); execution tools set `isError: true`
and keep lines printed before the error.

## Typical loop

```text
1. read pmd://agents + pmd://opcodes   # ground before writing
2. check(source=...)                   # assemble + verify draft
3. explain(error=...) / repair(...)    # hint or verified patches
4. run(source=...)                     # execute, compare output
5. audit(source=..., deny=[...])       # least-privilege gate
6. benchmark(source=...)               # before optimizing anything
7. new(template="web", path=...)       # scaffold when shipping
```
