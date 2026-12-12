[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Un linguaggio di programmazione binario a 128 bit per agenti IA

**Pmd è un linguaggio di programmazione binario progettato perché gli agenti IA lo scrivano, lo verifichino e lo eseguano.** I programmi sono grafi di frame di istruzioni fissi da 16 byte. Un verificatore statico controlla struttura, limiti, tipi, limiti di chiamata e permessi di capacità prima dell'esecuzione, e la forma assembler simbolica (`.pds`) mantiene i programmi leggibili per umani e agenti.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.1](https://img.shields.io/badge/Version-1.0.1-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Funzionalità

- 112 opcode, un unico formato di frame fisso (`.pd` v1.2), verifica prima dell'esecuzione
- Compilatore AOT nativo con copertura completa per Linux x86_64 e AArch64, generazione di codice vettoriale SIMD
- Pmd Web: server HTTP/1.1 i cui handler sono scritti in Pmd stesso
- Runtime personalizzato AWS Lambda, gestore di pacchetti, server MCP e LSP, formattatore e debugger per frame
- Nessuna crate esterna; per compilare basta Cargo

## Installazione

Scarica Pmd 1.0.1 da [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): archivi tar per Linux x86_64 e AArch64 o pacchetto Debian, verificabili con `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

La versione stabile attuale è 1.0.1. La specifica completa è in [SPEC.md](SPEC.md) (in inglese); questa pagina è un riassunto.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
