[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Een 128-bits binaire programmeertaal voor AI-agenten

**Pmd is een binaire programmeertaal die AI-agenten schrijven, verifiëren en uitvoeren.** Programma's zijn grafen van vaste instructieframes van 16 bytes. Een statische verificator controleert vóór uitvoering de structuur, grenzen, typen, aanroeplimieten en capaciteitsrechten, en de symbolische assemblervorm (`.pds`) houdt programma's leesbaar voor mensen en agenten.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.2](https://img.shields.io/badge/Version-1.0.2-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Functies

- 112 opcodes, één vast frameformaat (`.pd` v1.2), verificatie vóór uitvoering
- Native AOT-compiler met volledige dekking voor Linux x86_64 en AArch64, SIMD-vectorcode
- Pmd Web: HTTP/1.1-server waarvan de handlers in Pmd zelf worden geschreven
- AWS Lambda custom runtime, pakketbeheerder, MCP- en LSP-servers, formatter en frame-debugger
- Geen externe crates; bouwen kan met alleen Cargo

**Pmd 1.0.2 — benchmarks en AI-ondersteuning:** gemeten vergelijking native vs interpreter (beste van 5 runs, inclusief opstarttijd; volledige methode en beperkingen in `benchmarks/RESULTS.md`, reproduceerbaar met `python3 benchmarks/bench.py`): fib(27) **22,4x**, strings **10,7x**, JSON **2,1x**, vectoren **1,8x**, en native **verliest** bij bestands-I/O (**0,4x**); Pmd Web serveerde `/api/hello` met **2.948 req/s** en de verifier controleerde een programma van 100k frames in **246 ms**. De MCP-server biedt nu **8 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`) met gestructureerde diagnostiek (stabiele foutcode, frame-/regelpositie, hersteltip), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` en uitvoerbare `examples/agent/`-programma's voor AI-agents.

## Installatie

Download Pmd 1.0.2 van [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): tarballs voor Linux x86_64 en AArch64 of het Debian-pakket, te verifiëren met `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

De huidige stabiele versie is 1.0.2. De volledige specificatie staat in [SPEC.md](SPEC.md) (Engels); deze pagina is een samenvatting.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
