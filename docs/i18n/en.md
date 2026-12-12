# Pmd — English (summary)

Pmd is a fixed-frame binary programming language for AI agents, designed and implemented from scratch. Programs are graphs of 16-byte instruction frames; a static verifier checks SSA order, bounds, type lanes, function signatures, call limits and capability grants before any execution.

## Install

From a release tarball, a .deb package, or from source with Cargo (no external crates).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Features

- 112 opcodes, verifier, assembler (.pds), interpreter, decompiler
- AOT native compiler for Linux x86_64 and AArch64 (all 112 opcodes, SIMD vector codegen)
- Pmd Web: HTTP/1.1 server whose handler is written in Pmd (keep-alive, chunked, gzip)
- Package manager: path, registry-directory and git dependencies with a checksum lockfile
- MCP server (tools/resources/prompts), LSP (completion/hover/definition), frame debugger
- AWS Lambda custom runtime

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

## Status

Version 0.9.0 (Phase 9). The full specification is SPEC.md (English); this page is a summary.

## Known limits

No built-in TLS (use a reverse proxy), no HTTP/2/WebSockets, closures have a fixed fn(i64) -> i64 signature, package versions are exact pins, registries are directories (no hosted service yet).

Full documentation: SPEC.md and README.md in the repository root.
