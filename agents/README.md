# Pmd agent packaging

Everything an AI coding agent needs to write correct Pmd:
the portable skill, per-platform plugins/rules, MCP configs,
and the VS Code extension. Full install guide per platform:
[docs/AGENT_EXTENSIONS.md](../docs/AGENT_EXTENSIONS.md).

- Skill (canonical): `skills/pmd/SKILL.md` — copies in
  `.claude/skills/pmd/` and `.agents/skills/pmd/` must stay
  byte-identical (`scripts/check-agent-pack.py` gates this).
- MCP configs per client: `agents/configs/` — always
  `command: "pmd"`, `args: ["mcp"]` (never `"pmd mcp"`).
- Plugins: `.claude-plugin/` (Claude Code + self-hosted
  marketplace), `.codex-plugin/` (Codex), `gemini-extension.json`
  (Gemini CLI), `.cursor/` (Cursor), `.muserules/` (Cline),
  `editors/vscode/` (VS Code extension, `.vsix` per release).
- Requires the `pmd` binary on PATH; packages do not bundle it.
