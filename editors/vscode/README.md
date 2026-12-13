# Pmd Language for VS Code

Language support for **Pmd** (`.pds` / `.pd`) — the binary
programming language designed for AI agents to write software in
(https://pmdlang.com, https://github.com/PMD-Lang/pmd).

## Features

- Syntax highlighting for `.pds` source (all 116 opcodes,
  capabilities, lanes, SSA names, directives).
- Diagnostics, formatting, completion, hover, and go-to-definition
  from the built-in language server (`pmd lsp`) — the same
  verifier as `pmd check`, so errors carry the stable code,
  frame/line position, and fix hint.
- Commands: **Pmd: Check File**, **Pmd: Run File**,
  **Pmd: Repair File** (verified patches; capability additions
  need explicit approval), **Pmd: Audit Capabilities**,
  **Pmd: Restart Language Server**.
- Snippets for programs, functions, web handlers, loops, JSON.
- MCP server definition provider: VS Code agent mode can use the
  Pmd MCP server (`pmd mcp`, 22 tools — check, run, inspect, fmt,
  decompile, new, benchmark, explain, repair, audit, diff,
  budget, certify, verify_cert, record, replay, difftest,
  telemetry, autotune, ownership, columnar, formal) with tool
  annotations distinguishing read-only analysis from execution.

## Requirements

The `pmd` binary on PATH (or set `pmd.path`). Install from
https://pmdlang.com/install/ or the GitHub release assets. This
extension does not bundle the binary.

## Install from .vsix

```sh
code --install-extension pmd-<version>.vsix
```

The `.vsix` ships with each Pmd GitHub release. Marketplace
publication is pending a publisher account; the .vsix is the
supported install path until then.

## Safety

`run`/`benchmark`/`record`/`telemetry` (CLI and MCP) execute the
program with its declared capabilities, including file I/O and
FFI — treat untrusted source like native code. Analysis tools
never execute it.

License: MIT OR Apache-2.0.
