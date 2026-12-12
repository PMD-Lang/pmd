# Changelog

All notable changes to Pmd Language are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html)
for the toolchain. The `.pd` binary format is versioned separately; see
`SPEC.md`.

## [Unreleased]

## [1.0.1] - 2026-12-12

First public release of Pmd Language, by Pham Van Thuong
(&lt;thuong@pmdlang.com&gt;). Website: <https://pmdlang.com>.
Repository: <https://github.com/PMD-Lang/pmd>.

### Added

- **Language and format.** The `.pd` binary format (version 1.2): programs
  are graphs of fixed 16-byte instruction frames, with a symbolic `.pds`
  assembler form that assembles to `.pd` and decompiles back. A static
  verifier checks SSA order, bounds, type lanes, function signatures,
  recursion and call-budget limits, and capability grants before anything
  executes.
- **112 opcodes** covering arithmetic, control flow, functions with
  bounded recursion, closures with captures, module globals and constants,
  `result_i64` with error propagation, strings, bytes, arrays, and JSON.
- **Capability-gated effects.** Console, file read/write, clock, random,
  TCP networking, and C-ABI FFI are each behind an explicit capability
  grant declared in the program header and enforced by the verifier.
- **Interpreter** in the single `pmd` binary (`pmd run`, `pmd check`,
  `pmd inspect`, `pmd decompile`).
- **Native AOT compiler** (`pmd build --target x86_64` / `--target
  aarch64`) covering all 112 opcodes on both Linux targets, emitting
  static, self-contained executables, with SIMD vector code generation
  (SSE2 on x86_64, NEON on AArch64) and a huge-page-backed heap.
- **Pmd Web** (`pmd new --web`, `pmd serve`): an HTTP/1.1 server with
  keep-alive, chunked request and response bodies, custom handler
  headers, gzip, static files, and JSON APIs, with handlers written in
  Pmd. TLS is terminated by a reverse proxy; samples are included.
- **AWS Lambda** custom runtime scaffolding (`pmd new --lambda`) and a
  local runtime-API runner (`pmd lambda-run`).
- **Package manager** (`pmd install`, `pmd publish`) with path, registry,
  and git dependencies, exact version pins, immutable published versions,
  and a checksum lockfile (`pmd.lock`, verified with `--locked`).
- **Agent and editor tooling:** an MCP server over stdio (`pmd mcp`) with
  tools, resources, and prompts; an LSP server (`pmd lsp`) with
  diagnostics, formatting, completion, hover, and go-to-definition; a
  `.pds` formatter (`pmd fmt`); and a frame-level debugger and tracer
  (`pmd debug`, `pmd trace`).
- **Project scaffolding** (`pmd new`) for plain, web, and Lambda projects.
- **Release packaging:** Linux tarballs for x86_64 and AArch64, an amd64
  `.deb` package, `SHA256SUMS` for verification, and `install.sh`.
  Building from source needs only Cargo; the toolchain has no external
  crate dependencies.
- **Documentation** in 12 languages, plus `SPEC.md` as the normative
  description of the format, opcodes, and verifier rules.

### Licensing

- Dual-licensed under **MIT OR Apache-2.0**; see `LICENSE-MIT`,
  `LICENSE-APACHE`, and `NOTICE`. The Pmd name and logo are covered by
  `TRADEMARK.md`.

[Unreleased]: https://github.com/PMD-Lang/pmd/compare/v1.0.1...HEAD
[1.0.1]: https://github.com/PMD-Lang/pmd/releases/tag/v1.0.1
