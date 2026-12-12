[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Eine 128-Bit-Binärprogrammiersprache für KI-Agenten

**Pmd ist eine binäre Programmiersprache, die KI-Agenten schreiben, verifizieren und ausführen.** Programme sind Graphen aus festen 16-Byte-Befehlsrahmen. Ein statischer Verifizierer prüft vor jeder Ausführung Struktur, Grenzen, Typen, Aufruflimits und Fähigkeitsrechte, und die symbolische Assemblerform (`.pds`) hält Programme für Menschen und Agenten gleichermaßen lesbar.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.4](https://img.shields.io/badge/Version-1.0.4-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Funktionen

- 112 Opcodes, ein einheitliches festes Rahmenformat (`.pd` v1.2), Verifizierung vor der Ausführung
- Nativer AOT-Compiler mit vollständiger Abdeckung für Linux x86_64 und AArch64, SIMD-Vektorcode
- Pmd Web: HTTP/1.1-Server, dessen Handler in Pmd selbst geschrieben werden
- AWS-Lambda-Custom-Runtime, Paketmanager, MCP- und LSP-Server, Formatierer und Rahmen-Debugger
- Keine externen Crates; zum Bauen genügt Cargo

**Benchmarks und KI-Unterstützung:** gemessener Vergleich nativ vs. Interpreter (best of 5, inklusive Startzeit; Methode und Grenzen vollständig in `benchmarks/RESULTS.md`, reproduzierbar mit `python3 benchmarks/bench.py`): fib(27) **22,4x**, Strings **10,7x**, JSON **2,1x**, Vektoren **1,8x**, und nativ **verliert** bei Datei-I/O (**0,4x**); Pmd Web lieferte `/api/hello` mit **2.948 req/s**, und der Verifier prüfte ein Programm mit 100k Frames in **246 ms**. Der MCP-Server bietet jetzt **16 Tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) mit strukturierter Diagnose (stabiler Fehlercode, Frame-/Zeilenposition, Korrekturhinweis) plus `llms.txt`, `llms-full.txt`, `AGENTS.md` und lauffähigen `examples/agent/`-Programmen für KI-Agenten.

**Pmd 1.0.3 — Analyse-Tools für Agenten:** `pmd repair` verwandelt ein defektes Programm in eine strukturierte Diagnose plus maschinenlesbare Patches und wendet sichere Korrekturen (fehlende Capability, eindeutiger Opcode-/Capability-Tippfehler) in einer Schleife an, bis die Verifikation besteht; `pmd audit` meldet deklarierte gegenüber tatsächlich genutzten Capabilities und jede Effektstelle, mit Allow/Deny-Policy-Urteil für CI; `pmd diff` vergleicht zwei Programme per kanonischem SHA-256-Fingerabdruck (Kommentare und SSA-Umbenennungen sind unsichtbar), mit Opcode-/Capability-/Signaturänderungen und Verhaltensrisiko-Flags; `pmd budget` schätzt ausgeführte Frames (konstante Schleifen gefaltet), Aufruftiefe/-anzahl und Arena-Speicher gegen Caller-Budgets. Alle vier sind auch MCP-Tools (12 insgesamt), unterstützen `--json` und CI-Exit-Codes und führen das analysierte Programm nie aus.

**Pmd 1.0.4 — Beweis-Zertifikate und deterministisches Replay:** `pmd certify` stellt für ein verifiziertes Programm ein JSON-Beweis-Zertifikat (`pmd-proof-certificate/1`) aus — semantischer Fingerabdruck, deklarierte/genutzte Capabilities, Effektstellen, Aufrufgrenzen und eine Budget-Zusammenfassung, versiegelt mit einem SHA-256-Digest; `pmd verify-cert` verifiziert das Programm unabhängig erneut und berechnet jedes Feld neu (Exit-Code 1 bei Ungültigkeit), sodass ein Zertifikat kein anderes Programm, keine weiteren Capabilities und keine höheren Grenzen legitimieren kann. Es ist keine kryptografische Signatur: Jeder kann ein Programm zertifizieren, das mit genau diesen Capabilities wirklich verifiziert. `pmd record` führt ein Programm im Interpreter aus und zeichnet jeden Capability-Effekt (Uhr, Zufall, Dateien, FFI, Ausgabe) der Reihe nach mit Hash-Kette auf; `pmd replay` führt es erneut aus und speist die aufgezeichneten Ausgaben zurück, ohne Uhr oder Zufallsgenerator zu lesen, Dateien anzufassen oder FFI aufzurufen, und endet bei jeder Abweichung mit Exit-Code 1. Eine Aufzeichnung enthält die von Effekten zurückgegebenen Daten und ist daher als sensibel zu behandeln. Alle vier sind auch MCP-Tools (`certify`, `verify_cert`, `record`, `replay`; insgesamt 16).

## Installation

Laden Sie Pmd 1.0.4 von den [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) herunter: Tarballs für Linux x86_64 und AArch64 oder das Debian-Paket, prüfbar über `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

Die aktuelle stabile Version ist 1.0.4. Die vollständige Spezifikation steht in [SPEC.md](SPEC.md) (Englisch); diese Seite ist eine Zusammenfassung.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
