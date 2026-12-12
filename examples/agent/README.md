# Agent examples

Small, complete `.pds` programs written the way an AI agent should
write Pmd: capabilities declared up front, one SSA value per line,
every program verified before it runs. Each file is also an MCP
resource (`pmd://examples/agent/<name>`).

| File | Shows | Run |
| --- | --- | --- |
| `hello.pds` | function, string building, bounded recursion, counted loop | `pmd run examples/agent/hello.pds` |
| `web_handler.pds` | Pmd Web `handle` contract, routing, JSON responses, pass-through | `pmd serve examples/agent/web_handler.pds` |
| `json_api.pds` | JSON parse/validate, safe field fallbacks, building a response | `pmd run examples/agent/json_api.pds` |
| `file_io.pds` | capability-gated file write/append/read/exists | `pmd run examples/agent/file_io.pds` |

Verify any of them with `pmd check <file>` (or the MCP `check` tool).
`file_io.pds` creates `./pmd_agent_example.txt` in the current
directory. Expected output of `hello.pds`:

```text
hello, agent!
120
0
1
2
```

See `AGENTS.md` at the repository root for the writing rules these
examples follow, and `llms-full.txt` for the full opcode reference.
