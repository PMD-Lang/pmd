# Pmd for AI coding agents — extensions and install guide

Pmd is designed for AI agents to write software in, so the agent
integration is a first-class surface: a portable **skill**
(workflow instructions), the **`pmd mcp`** server (22 tools, 18
resources, 4 prompts, with per-tool annotations), `AGENTS.md`,
and per-platform packaging for the major coding agents. Every
form below needs the `pmd` binary on PATH first
(https://pmdlang.com/install/); none of the packages bundle the
binary.

The one config rule that matters everywhere: an MCP stdio server
is an executable plus arguments —

```json
{ "mcpServers": { "pmd": { "command": "pmd", "args": ["mcp"] } } }
```

`"command": "pmd mcp"` does not work; MCP clients exec the
command directly, without a shell. Sample configs for each
client live in `agents/configs/` and are validated by
`scripts/check-agent-pack.py`.

## What ships in this repository

| Path | What it is |
| --- | --- |
| `skills/pmd/SKILL.md` (+ `references/`, `examples/`) | Portable agent skill: workflow, repair/verify, safety |
| `.claude/skills/pmd/`, `.agents/skills/pmd/` | Same skill where Claude Code / Codex discover project skills |
| `.claude-plugin/plugin.json`, `.claude-plugin/marketplace.json`, `.mcp.json` | Claude Code plugin + self-hosted marketplace (repo root is the plugin) |
| `.codex-plugin/plugin.json` (+ `skills/`, `.mcp.json`) | Codex plugin |
| `.cursor/rules/pmd.mdc`, `.cursor/mcp.json` | Cursor rule (globs `**/*.pds`) + MCP config |
| `.vscode/mcp.json`, `editors/vscode/` | VS Code workspace MCP config + full extension (grammar, LSP client, commands, MCP provider) |
| `gemini-extension.json`, `GEMINI.md` | Gemini CLI extension (repo root) |
| `.muserules/pmd.md` | Cline rules |
| `AGENTS.md`, `llms.txt`, `llms-full.txt` | Agent manual + LLM references (also MCP resources) |
| `agents/configs/` | Copy-paste MCP config per client |

`pmd new` scaffolds (hello/web/lambda) also generate `AGENTS.md`
+ `.mcp.json` in the new project, so an agent opening a fresh
project is grounded without fetching anything.

## Claude Code

Plugin from the self-hosted marketplace (no directory approval
needed):

```sh
claude plugin marketplace add PMD-Lang/pmd
claude plugin install pmd@pmd-lang
```

That installs the `pmd` skill (invoked as `/pmd:pmd` or
auto-loaded when relevant) and registers the `pmd` MCP server.
Alternatives: copy `skills/pmd/` to `~/.claude/skills/pmd/` for a
user-level skill, or add `.mcp.json` (repo root) to your project
for MCP only. Test a local checkout with
`claude --plugin-dir /path/to/pmd` and validate with
`claude plugin validate /path/to/pmd`.

## Codex

Codex reads `AGENTS.md` automatically and discovers the project
skill at `.agents/skills/pmd/SKILL.md`. For MCP, add to
`~/.codex/config.toml` (or `.codex/config.toml` in a trusted
project) — sample in `agents/configs/codex.config.toml`:

```toml
[mcp_servers.pmd]
command = "pmd"
args = ["mcp"]
```

The repository root is also a Codex plugin
(`.codex-plugin/plugin.json` + `skills/` + `.mcp.json`) for
plugin-aware Codex surfaces. Listing in OpenAI's plugin
directory requires submission/review by the project owner; the
in-repo plugin and skill work without it.

## Cursor / Grok Build

Open the repository (or copy `.cursor/` into your project):
`.cursor/rules/pmd.mdc` applies to `**/*.pds` files and
`.cursor/mcp.json` registers the MCP server. Sample:
`agents/configs/cursor.mcp.json`.

## VS Code

Install the extension from the release `.vsix`:

```sh
code --install-extension pmd-<version>.vsix
```

It provides `.pds`/`.pd` highlighting (all 116 opcodes),
diagnostics/formatting/completion/hover/definition via
`pmd lsp`, check/run/repair/audit commands, snippets, and an MCP
server definition provider so agent mode can use `pmd mcp`.
Set `pmd.path` if the binary is not on PATH. For MCP without the
extension, copy `agents/configs/vscode.mcp.json` to
`.vscode/mcp.json` (VS Code uses the `servers` key, not
`mcpServers`). Marketplace publication needs a Microsoft
publisher account owned by the project; until then the `.vsix`
in each GitHub release is the supported install path.

## Gemini CLI

```sh
gemini extensions install https://github.com/PMD-Lang/pmd
```

`gemini-extension.json` registers the MCP server and loads
`GEMINI.md` as context. Or add the server to
`~/.gemini/settings.json` (sample:
`agents/configs/gemini.settings.json`).

## Cline, Devin, and other agents

- **Cline:** `.muserules/pmd.md` in the project; MCP sample in
  `agents/configs/cline_mcp_settings.json`.
- **Devin / generic AGENTS.md agents:** `AGENTS.md` at the
  project root (scaffolds generate one) plus the portable skill
  in `skills/pmd/`.
- **Any MCP client:** the root `.mcp.json` shape above; the
  server manifest is also published at
  https://pmdlang.com/.well-known/mcp.json.

## Safety model (all platforms)

Tool annotations tell clients which tools are read-only analysis
(`check`, `inspect`, `fmt`, `decompile`, `explain`, `repair`,
`audit`, `diff`, `budget`, `certify`, `verify_cert`,
`ownership`, `formal`, `columnar`, `replay`) and which execute
the program with its declared capabilities (`run`, `benchmark`,
`record`, `telemetry` — destructive + open-world hints; `new`
and `autotune` write files/cache). Annotations are approval-UX
hints, not a security boundary: capability declarations in the
program are the gate, `repair` never adds a capability without
explicit approval (deny wins), and untrusted source should be
treated like native code. A proof certificate is a digest seal,
not a cryptographic signature.

## Maintainer checks

```sh
python3 scripts/check-agent-pack.py   # manifests, configs, skill copies
python3 scripts/package-vsix.py       # dist/pmd-<version>.vsix
python3 scripts/audit-versions.py     # one version everywhere
```

The skill exists in three places (`skills/`, `.claude/skills/`,
`.agents/skills/`) because each platform discovers it there;
`check-agent-pack.py` fails if the copies drift. The MCP
Registry `server.json` is intentionally not shipped yet: the
registry requires a package in a supported registry (npm, PyPI,
NuGet, Cargo, OCI, or an MCPB bundle), and Pmd is distributed as
GitHub release binaries today — publishing there is a separate
step once a registry package exists.
