<p align="center">
  <img src="assets/pmd-banner-dark.png" alt="Pmd Language" width="100%">
</p>

# Pmd (`.pd`) — A 128-Bit Binary Programming Language for AI Agents

**Pmd is a binary programming language designed for AI agents to write,
verify, and run.** Programs are graphs of fixed 16-byte instruction frames.
A static verifier checks structure, bounds, types, call limits, and
capability grants before anything executes, and a symbolic assembler
(`.pds`) keeps every program readable for humans and agents alike.

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE-MIT)
[![Version: 1.0.1](https://img.shields.io/badge/Version-1.0.1-informational.svg)](https://github.com/PMD-Lang/pmd/releases)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Pmd at a Glance

| | |
| --- | --- |
| **Format** | `.pd` v1.2 — fixed 16-byte (128-bit) instruction frames |
| **Opcodes** | 112, fully covered by the native compiler |
| **Verification** | Single-pass static verifier: SSA order, bounds, type lanes, signatures, recursion limits, capabilities |
| **Execution** | Interpreter plus AOT native compiler for Linux x86_64 and AArch64 |
| **Vector code** | SIMD code generation (SSE2 on x86_64, NEON on AArch64) |
| **Web** | Pmd Web HTTP/1.1 server with handlers written in Pmd |
| **Cloud** | AWS Lambda custom runtime (`pmd new --lambda`) |
| **Tooling** | Package manager, MCP server, LSP server, formatter, frame debugger |
| **Dependencies** | No external crates; building needs only Cargo |
| **License** | MIT |

## Why Pmd?

AI agents generate code at machine speed, but the languages they write were
designed for human typing: free-form text, implicit effects, and errors that
only surface at runtime. Pmd takes the opposite approach.

- **Fixed frames, no parsing ambiguity.** Every instruction is exactly
  16 bytes. There is one canonical encoding, so agents and tools always agree
  on what a program says.
- **Verified before it runs.** Bounds, types, call depth, and capability
  grants are proven statically. A program that passes verification cannot
  read out of bounds, call beyond its budget, or touch a resource it was not
  granted.
- **Capabilities are explicit.** File, network, FFI, and console access are
  declared in the program and enforced by the verifier — an agent-written
  program carries its own permission manifest.
- **Readable when it matters.** The `.pds` symbolic form assembles to `.pd`
  and decompiles back, so humans can audit exactly what an agent produced.
- **Native speed.** The AOT compiler emits static Linux executables for
  x86_64 and AArch64, with SIMD vector code where the program is vector-shaped.

## Features

- **112 opcodes** in one fixed frame format: arithmetic, control flow,
  functions and bounded recursion, closures, module globals and constants,
  result types with error propagation, strings, arrays, and JSON.
- **Native AOT compiler** covering all 112 opcodes on both targets, with
  SIMD vector code generation and static, self-contained executables.
- **Capability-gated I/O**: console, files, time, randomness, TCP networking,
  and C-ABI FFI, each behind an explicit grant.
- **Pmd Web**: HTTP/1.1 server with keep-alive, chunked bodies, custom
  handler headers, gzip, static files, and JSON APIs.
- **AWS Lambda** custom runtime scaffolding and a local runtime-API runner.
- **Package manager** with path, registry, and git dependencies, immutable
  published versions, and a checksum lockfile.
- **Agent tooling**: MCP server with tools, resources, and prompts; LSP
  server with diagnostics, formatting, completion, hover, and definition;
  a formatter; and a frame-level debugger with tracing.
- **Measured performance** (native vs interpreter, best of five runs,
  startup included): recursion 29.0x, strings 10.7x, vectors 3.2x, JSON 2.8x.

## Installation

Pmd 1.0.1 is available from
[GitHub Releases](https://github.com/PMD-Lang/pmd/releases) with `SHA256SUMS`
for verification.

### Ubuntu / Debian (`.deb` package)

```sh
sudo dpkg -i pmd_1.0.1_amd64.deb
pmd --version
```

### Linux tarball

```sh
tar -xzf pmd-1.0.1-linux-x86_64.tar.gz   # or pmd-1.0.1-linux-aarch64.tar.gz
cd pmd-1.0.1-linux-x86_64
./install.sh                            # installs to ~/.local by default
pmd --version
```

### From source (Cargo)

```sh
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
./target/release/pmd --version
```

## Quickstart

```sh
pmd new myapp
pmd run examples/functions.pds
pmd check examples/hello.pds
pmd build examples/functions.pds --target x86_64 -o functions
./functions
```

A first program (`examples/hello.pds`) sums the squares of arena values
above 100 and prints the result — the same program runs identically under
the interpreter and as a native executable on both architectures.

### Web quickstart (Pmd Web)

```sh
pmd new --web myweb
pmd serve myweb              # http://127.0.0.1:8080/
```

## Pmd Web: Server and Framework

`pmd new --web` scaffolds a project whose request handler is written in Pmd
itself, next to a static site directory. The server speaks HTTP/1.1 with
keep-alive connections, chunked request and response bodies, custom handler
headers, and gzip compression. Routes match exactly or by prefix; static
files are served with correct content types; path traversal, dotfiles, and
symlink escapes are blocked. Health and metrics endpoints are built in.
For TLS, put a reverse proxy in front — templates for Nginx, Caddy, and
LiteSpeed ship in `examples/tls-proxy/`.

## Command-Line Interface

| Command | Purpose |
| --- | --- |
| `pmd new <dir>` | Create a project (`--web` and `--lambda` variants) |
| `pmd check <file>` | Verify a `.pds` or `.pd` program |
| `pmd run <file>` | Verify and run |
| `pmd build <file> --target pd\|x86_64\|aarch64` | Build bytecode or a native executable |
| `pmd serve [dir]` / `pmd dev [dir]` | Run the Pmd Web HTTP server |
| `pmd install [--locked]` | Resolve dependencies, write `pmd.lock` |
| `pmd publish --registry <dir>` | Publish an immutable package version |
| `pmd fmt [--check]` | Format `.pds` source |
| `pmd debug <file>` / `pmd trace <file>` | Frame debugger and tracer |
| `pmd mcp` / `pmd lsp` | MCP and LSP servers over stdio |
| `pmd inspect <file>` / `pmd decompile <file.pd>` | Inspect and list programs |
| `pmd --version` | Print the toolchain version |

## Architecture

### Binary format

A `.pd` file is a header, a constant pool, arena descriptors, and a sequence
of 16-byte frames. Each frame names an opcode, its operands, and its result
lane. Format v1.2 is current; v1.0 and v1.1 files still decode and run.
The complete layout is specified in [SPEC.md](SPEC.md).

### Verifier

Verification is a single forward pass. It proves SSA ordering, operand
bounds, type-lane consistency, function signatures, call depth and budget
limits, loop structure, and that every effect is covered by a declared
capability. Programs that fail verification never execute.

### Execution and AOT backends

The interpreter is the reference semantics. The AOT compiler translates the
same verified frames to static Linux executables for x86_64 and AArch64,
covering all 112 opcodes, including strings, JSON, file and network access,
and web handlers. Vector operations compile to SSE2 or NEON instructions.

### Standard library

Programs draw on built-in operations for strings, arrays, JSON, files, time,
randomness, and networking, plus the example projects in `examples/` —
web server, Lambda, packages, registry, FFI, and more.

### MCP server

`pmd mcp` exposes the toolchain to AI agents over the Model Context
Protocol: tools to check, run, inspect, and format programs, plus resources
and prompts that describe the language. `pmd lsp` serves editors with
diagnostics, formatting, completion, hover, and go-to-definition.

## Documentation and Languages

The full specification is [SPEC.md](SPEC.md) (English). Summaries are
available in twelve languages under `docs/i18n/`:
[English](docs/i18n/en.md) · [Tiếng Việt](docs/i18n/vi.md) ·
[中文](docs/i18n/zh.md) · [日本語](docs/i18n/ja.md) ·
[한국어](docs/i18n/ko.md) · [Русский](docs/i18n/ru.md) ·
[Deutsch](docs/i18n/de.md) · [Français](docs/i18n/fr.md) ·
[Español](docs/i18n/es.md) · [Português](docs/i18n/pt.md) ·
[Italiano](docs/i18n/it.md) · [Nederlands](docs/i18n/nl.md).
The project website is [pmdlang.com](https://pmdlang.com).

## Pmd Cloud

`pmd new --lambda` generates an AWS Lambda custom runtime project: a
bootstrap speaking the Lambda Runtime API and a handler written in Pmd that
receives the event as JSON. The same native binaries run on Graviton
(AArch64) and x86_64, and Pmd Web serves directly behind a reverse proxy
for container and VM deployments. See
[pmdlang.com/cloud](https://pmdlang.com/cloud/).

## Project Status and Roadmap

Pmd 1.0.1 is the current stable release: language, verifier, native
compiler, web server, package manager, and developer tools are complete
and tested (127 tests, CI on every push). Known limits are documented
honestly in [SPEC.md](SPEC.md).

Roadmap:

- Generic closure and result signatures
- AVX2 dispatch and a freeing AOT allocator
- Hosted package registry and version ranges
- Built-in TLS, HTTP/2, and WebSockets
- LSP rename, references, and incremental sync

## Contributing

Issues and pull requests are welcome. Please run `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, and `cargo test` before
submitting; CI runs the same checks on Ubuntu, plus an AArch64 build check.

## License and Contact

MIT. Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com>.
See [LICENSE-MIT](LICENSE-MIT) and [NOTICE](NOTICE).
Website: [pmdlang.com](https://pmdlang.com).
