#!/usr/bin/env python3
"""Validate the AI-agent packaging layer (skill, plugins, editor
extension, MCP configs) against the canonical version.

Gates, all fail-closed with file:reason:
  - every JSON manifest/config parses; the Codex TOML sample has
    command/args split correctly;
  - every MCP config uses command "pmd" + args ["mcp"] (never
    "command": "pmd mcp", which MCP clients cannot exec);
  - plugin/extension versions equal Cargo.toml;
  - SKILL.md copies (skills/, .claude/skills/, .agents/skills/)
    are byte-identical, with name/description frontmatter;
  - Cursor rule frontmatter has globs for *.pds;
  - VS Code manifest contributes language/grammar/snippets/
    commands/MCP provider and its referenced files exist;
  - marketplace entry points at the repo root plugin.

Usage: scripts/check-agent-pack.py
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
errors = []


def rel(path):
    return os.path.relpath(path, ROOT)


def load_json(path):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except Exception as e:
        errors.append(f"{rel(path)}: invalid JSON: {e}")
        return None


def canonical_version():
    with open(os.path.join(ROOT, "Cargo.toml"), encoding="utf-8") as f:
        return re.search(r'^version = "([^"]+)"', f.read(), re.M).group(1)


def check_mcp_servers(path, servers, key="mcpServers"):
    if not isinstance(servers, dict) or "pmd" not in servers:
        errors.append(f"{rel(path)}: missing {key}.pmd")
        return
    pmd = servers["pmd"]
    if pmd.get("command") != "pmd" or pmd.get("args") != ["mcp"]:
        errors.append(
            f"{rel(path)}: MCP server must be command \"pmd\" + "
            f"args [\"mcp\"], got command={pmd.get('command')!r} "
            f"args={pmd.get('args')!r}")


def main():
    canon = canonical_version()

    json_files = [
        ".mcp.json", ".claude-plugin/plugin.json",
        ".claude-plugin/marketplace.json", ".codex-plugin/plugin.json",
        ".cursor/mcp.json", ".vscode/mcp.json", "gemini-extension.json",
        "agents/configs/claude-code.mcp.json",
        "agents/configs/cursor.mcp.json",
        "agents/configs/vscode.mcp.json",
        "agents/configs/gemini.settings.json",
        "agents/configs/cline_mcp_settings.json",
        "editors/vscode/package.json",
        "editors/vscode/language-configuration.json",
        "editors/vscode/syntaxes/pmd.tmLanguage.json",
        "editors/vscode/snippets/pmd.json",
    ]
    docs = {}
    for name in json_files:
        path = os.path.join(ROOT, name)
        if not os.path.exists(path):
            errors.append(f"{name}: missing")
            continue
        docs[name] = load_json(path)

    for name in (".mcp.json", ".cursor/mcp.json",
                 "agents/configs/claude-code.mcp.json",
                 "agents/configs/cursor.mcp.json",
                 "agents/configs/gemini.settings.json",
                 "agents/configs/cline_mcp_settings.json"):
        if docs.get(name):
            check_mcp_servers(os.path.join(ROOT, name),
                              docs[name].get("mcpServers"))
    for name in (".vscode/mcp.json", "agents/configs/vscode.mcp.json"):
        if docs.get(name):
            check_mcp_servers(os.path.join(ROOT, name),
                              docs[name].get("servers"), key="servers")
    gemini = docs.get("gemini-extension.json")
    if gemini:
        check_mcp_servers(os.path.join(ROOT, "gemini-extension.json"),
                          gemini.get("mcpServers"))
        if gemini.get("name") != "pmd":
            errors.append("gemini-extension.json: name must be \"pmd\"")
        if gemini.get("contextFileName") != "GEMINI.md" or not os.path.exists(
                os.path.join(ROOT, "GEMINI.md")):
            errors.append("gemini-extension.json: contextFileName GEMINI.md missing")

    # Codex TOML sample: command/args split, [mcp_servers.pmd].
    toml_path = os.path.join(ROOT, "agents/configs/codex.config.toml")
    try:
        toml = open(toml_path, encoding="utf-8").read()
        if "[mcp_servers.pmd]" not in toml or 'command = "pmd"' not in toml \
                or 'args = ["mcp"]' not in toml:
            errors.append("agents/configs/codex.config.toml: must contain "
                          "[mcp_servers.pmd] with command = \"pmd\" and "
                          "args = [\"mcp\"]")
        try:
            import tomllib
            parsed = tomllib.loads(toml)
            srv = parsed["mcp_servers"]["pmd"]
            if srv.get("command") != "pmd" or srv.get("args") != ["mcp"]:
                errors.append("agents/configs/codex.config.toml: parsed "
                              "command/args mismatch")
        except ImportError:
            pass
    except OSError as e:
        errors.append(f"agents/configs/codex.config.toml: {e}")

    # Versions must equal the canonical toolchain version.
    for name in (".claude-plugin/plugin.json", ".codex-plugin/plugin.json",
                 "gemini-extension.json", "editors/vscode/package.json"):
        doc = docs.get(name)
        if doc and doc.get("version") != canon:
            errors.append(f"{name}: version {doc.get('version')!r} != "
                          f"canonical {canon}")
    market = docs.get(".claude-plugin/marketplace.json")
    if market:
        plugins = market.get("plugins") or []
        if len(plugins) != 1 or plugins[0].get("name") != "pmd" \
                or plugins[0].get("source") != "./":
            errors.append(".claude-plugin/marketplace.json: expected one "
                          "plugin \"pmd\" with source \"./\"")
        elif plugins[0].get("version") != canon:
            errors.append(".claude-plugin/marketplace.json: plugin version "
                          f"{plugins[0].get('version')!r} != canonical {canon}")
        if not market.get("name") or not market.get("owner"):
            errors.append(".claude-plugin/marketplace.json: name/owner required")
    codex = docs.get(".codex-plugin/plugin.json")
    if codex:
        if codex.get("skills") != "./skills/" \
                or codex.get("mcpServers") != "./.mcp.json":
            errors.append(".codex-plugin/plugin.json: skills/mcpServers "
                          "must point at ./skills/ and ./.mcp.json")

    # Skill copies byte-identical + frontmatter.
    skill_dirs = ["skills/pmd", ".claude/skills/pmd", ".agents/skills/pmd"]
    reference = {}
    for name in ("SKILL.md", "references/workflow.md",
                 "references/mcp-tools.md", "examples/hello.pds"):
        bodies = []
        for d in skill_dirs:
            path = os.path.join(ROOT, d, name)
            if not os.path.exists(path):
                errors.append(f"{d}/{name}: missing")
                bodies.append(None)
            else:
                bodies.append(open(path, "rb").read())
        if len(set(b for b in bodies if b is not None)) > 1:
            errors.append(f"skill copies of {name} differ across "
                          f"{skill_dirs}; keep them byte-identical")
        reference[name] = bodies[0]
    skill = (reference.get("SKILL.md") or b"").decode("utf-8", "replace")
    m = re.match(r"^---\nname: pmd\ndescription: (.+)\n---\n", skill)
    if not m or len(m.group(1)) < 40:
        errors.append("skills/pmd/SKILL.md: frontmatter must start with "
                      "name: pmd and a real description")

    # Cursor rule frontmatter.
    rule_path = os.path.join(ROOT, ".cursor/rules/pmd.mdc")
    try:
        rule = open(rule_path, encoding="utf-8").read()
        if not rule.startswith("---") or "*.pds" not in rule.split("---", 2)[1]:
            errors.append(".cursor/rules/pmd.mdc: frontmatter must glob *.pds")
    except OSError as e:
        errors.append(f".cursor/rules/pmd.mdc: {e}")
    if not os.path.exists(os.path.join(ROOT, ".muserules/pmd.md")):
        errors.append(".muserules/pmd.md: missing")

    # VS Code manifest wiring.
    pkg = docs.get("editors/vscode/package.json")
    if pkg:
        contrib = pkg.get("contributes") or {}
        langs = contrib.get("languages") or []
        if not langs or ".pds" not in (langs[0].get("extensions") or []):
            errors.append("editors/vscode/package.json: language must "
                          "claim .pds")
        providers = contrib.get("mcpServerDefinitionProviders") or []
        if not providers or providers[0].get("id") != "pmd":
            errors.append("editors/vscode/package.json: MCP provider "
                          "id \"pmd\" required")
        for key in ("grammars", "snippets"):
            for item in contrib.get(key) or []:
                p = os.path.join(ROOT, "editors/vscode",
                                 item.get("path", "").lstrip("./"))
                if not os.path.exists(p):
                    errors.append(f"editors/vscode/package.json: {key} "
                                  f"path {item.get('path')} missing")
        if not os.path.exists(os.path.join(ROOT, "editors/vscode",
                                           pkg.get("main", "").lstrip("./"))):
            errors.append("editors/vscode/package.json: main entry missing")
        if not os.path.exists(os.path.join(ROOT, "editors/vscode/icon.png")):
            errors.append("editors/vscode/icon.png: missing")

    if errors:
        print(f"agent pack check FAILED ({len(errors)}):")
        for e in errors:
            print(" ", e)
        return 1
    print(f"agent pack OK: canonical {canon}, skill x3 identical, "
          "Claude/Codex/Cursor/VS Code/Gemini/Cline configs valid, "
          "all MCP configs command=\"pmd\" args=[\"mcp\"]")
    return 0


if __name__ == "__main__":
    sys.exit(main())
