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

## Status

Versie 1.0.1 (fase 9). De volledige specificatie is SPEC.md (Engels); deze pagina is een samenvatting.

## Bekende grenzen

Geen ingebouwde TLS (gebruik een reverse proxy), geen HTTP/2/WebSockets, closures met vaste signatuur fn(i64) -> i64, pakketversies exact vastgepind, registries zijn mappen (nog geen gehoste dienst).

Volledige documentatie: SPEC.md en README.md in de repository-root.

Opmerking: machinaal vertaalde samenvatting, nog geen native review.
