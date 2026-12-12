<p align="center">
  <img src="assets/pmd-banner-dark.png" alt="Pmd Language" width="100%">
</p>

# Pmd (`.pd`) — Een 128-bits binaire programmeertaal voor AI-agenten

**Pmd is een binaire programmeertaal die AI-agenten schrijven, verifiëren en uitvoeren.** Programma's zijn grafen van vaste instructieframes van 16 bytes. Een statische verificator controleert vóór uitvoering de structuur, grenzen, typen, aanroeplimieten en capaciteitsrechten, en de symbolische assemblervorm (`.pds`) houdt programma's leesbaar voor mensen en agenten.

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE-MIT)
[![Version: 1.0.1](https://img.shields.io/badge/Version-1.0.1-informational.svg)](https://github.com/PMD-Lang/pmd/releases)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Functies

- 112 opcodes, één vast frameformaat (`.pd` v1.2), verificatie vóór uitvoering
- Native AOT-compiler met volledige dekking voor Linux x86_64 en AArch64, SIMD-vectorcode
- Pmd Web: HTTP/1.1-server waarvan de handlers in Pmd zelf worden geschreven
- AWS Lambda custom runtime, pakketbeheerder, MCP- en LSP-servers, formatter en frame-debugger
- Geen externe crates; bouwen kan met alleen Cargo

## Installatie

Download Pmd 1.0.1 van [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): tarballs voor Linux x86_64 en AArch64 of het Debian-pakket, te verifiëren met `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

De huidige stabiele versie is 1.0.1. De volledige specificatie staat in [SPEC.md](SPEC.md) (Engels); deze pagina is een samenvatting.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
