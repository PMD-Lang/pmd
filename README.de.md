<p align="center">
  <img src="assets/pmd-banner-dark.png" alt="Pmd Language" width="100%">
</p>

# Pmd (`.pd`) — Eine 128-Bit-Binärprogrammiersprache für KI-Agenten

**Pmd ist eine binäre Programmiersprache, die KI-Agenten schreiben, verifizieren und ausführen.** Programme sind Graphen aus festen 16-Byte-Befehlsrahmen. Ein statischer Verifizierer prüft vor jeder Ausführung Struktur, Grenzen, Typen, Aufruflimits und Fähigkeitsrechte, und die symbolische Assemblerform (`.pds`) hält Programme für Menschen und Agenten gleichermaßen lesbar.

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE-MIT)
[![Version: 1.0.1](https://img.shields.io/badge/Version-1.0.1-informational.svg)](https://github.com/PMD-Lang/pmd/releases)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Funktionen

- 112 Opcodes, ein einheitliches festes Rahmenformat (`.pd` v1.2), Verifizierung vor der Ausführung
- Nativer AOT-Compiler mit vollständiger Abdeckung für Linux x86_64 und AArch64, SIMD-Vektorcode
- Pmd Web: HTTP/1.1-Server, dessen Handler in Pmd selbst geschrieben werden
- AWS-Lambda-Custom-Runtime, Paketmanager, MCP- und LSP-Server, Formatierer und Rahmen-Debugger
- Keine externen Crates; zum Bauen genügt Cargo

## Installation

Laden Sie Pmd 1.0.1 von den [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) herunter: Tarballs für Linux x86_64 und AArch64 oder das Debian-Paket, prüfbar über `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

Die aktuelle stabile Version ist 1.0.1. Die vollständige Spezifikation steht in [SPEC.md](SPEC.md) (Englisch); diese Seite ist eine Zusammenfassung.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
