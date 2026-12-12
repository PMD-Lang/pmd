# Pmd — Nederlands (summary)

Pmd is een binaire programmeertaal met vaste frames voor AI-agenten, vanaf nul ontworpen en geïmplementeerd. Programma's zijn grafen van instructieframes van 16 bytes; een statische verifier controleert SSA-volgorde, grenzen, type-lanes, functiesignaturen, oproeplimieten en toegekende capabilities vóór elke uitvoering.

## Installatie

Vanuit een release-tarball, een .deb-pakket of door de broncode met Cargo te bouwen (geen externe crates).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Functies

- 112 opcodes, verifier, assembler (.pds), interpreter, decompiler
- AOT-native compiler voor Linux x86_64 en AArch64 (alle 112 opcodes, SIMD-vectorcodegen)
- Pmd Web: HTTP/1.1-server waarvan de handler in Pmd zelf is geschreven (keep-alive, chunked, gzip)
- Pakketbeheerder: pad-, registry-map- en git-afhankelijkheden met checksum-lockfile
- MCP-server (tools/resources/prompts), LSP (completion/hover/definition), frame-debugger
- AWS Lambda custom runtime

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Pmd 1.0.2 — benchmarks en AI-ondersteuning:** gemeten vergelijking native vs interpreter (beste van 5 runs, inclusief opstarttijd; volledige methode en beperkingen in `benchmarks/RESULTS.md`, reproduceerbaar met `python3 benchmarks/bench.py`): fib(27) **22,4x**, strings **10,7x**, JSON **2,1x**, vectoren **1,8x**, en native **verliest** bij bestands-I/O (**0,4x**); Pmd Web serveerde `/api/hello` met **2.948 req/s** en de verifier controleerde een programma van 100k frames in **246 ms**. De MCP-server biedt nu **8 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`) met gestructureerde diagnostiek (stabiele foutcode, frame-/regelpositie, hersteltip), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` en uitvoerbare `examples/agent/`-programma's voor AI-agents.

## Status

Versie 1.0.2 (fase 9). De volledige specificatie is SPEC.md (Engels); deze pagina is een samenvatting.

## Bekende grenzen

Geen ingebouwde TLS (gebruik een reverse proxy), geen HTTP/2/WebSockets, closures met vaste signatuur fn(i64) -> i64, pakketversies exact vastgepind, registries zijn mappen (nog geen gehoste dienst).

Volledige documentatie: SPEC.md en README.md in de repository-root.

Opmerking: machinaal vertaalde samenvatting, nog geen native review.
