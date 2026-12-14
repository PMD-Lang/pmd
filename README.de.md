[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Eine 128-Bit-Binärprogrammiersprache für KI-Agenten

**Pmd ist eine binäre Programmiersprache, die dafür entworfen wurde, dass KI-Agenten in ihr Software schreiben, verifizieren und ausführen.** Programme sind Graphen aus festen 16-Byte-Befehlsrahmen. Ein statischer Verifizierer prüft vor jeder Ausführung Struktur, Grenzen, Typen, Aufruflimits und Fähigkeitsrechte, und die symbolische Assemblerform (`.pds`) hält Programme für Menschen und Agenten gleichermaßen lesbar.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Funktionen

- 116 Opcodes, ein einheitliches festes Rahmenformat (`.pd`, Binärformat Version 1.2), Verifizierung vor der Ausführung
- Nativer AOT-Compiler mit vollständiger Abdeckung für Linux x86_64 und AArch64, SIMD-Vektorcode
- Pmd Web: HTTP/1.1-Server, dessen Handler in Pmd selbst geschrieben werden
- AWS-Lambda-Custom-Runtime, Paketmanager, MCP- und LSP-Server, Formatierer und Rahmen-Debugger
- **KI-Agenten-Erweiterungen** — Claude-Code-Plugin + selbst gehosteter Marketplace (`claude plugin marketplace add PMD-Lang/pmd`), Codex-Plugin/Skill, Cursor-Regeln, VS-Code-Erweiterung (`.vsix`, mit LSP-Client und MCP-Provider), Gemini-CLI-Erweiterung, Cline-Regeln und der portable Skill `skills/pmd/`; MCP-Konfiguration immer `command: "pmd"` + `args: ["mcp"]`, Tools mit Annotations, die reine Analyse von Ausführung unterscheiden. Anleitung: `docs/AGENT_EXTENSIONS.md`.
- Keine externen Crates; zum Bauen genügt Cargo
- **Erweiterte SIMD-Operatorfusion** — native fusionierte Vektorketten auf x86_64 umfassen jetzt bis zu drei verkettete f64-Binops mit optionalem cmp/select_zero-Filter, endend in reduce_sum oder einem gespeicherten Vektor, plus Filter-Reduce ohne Binop und Map-Reduce mit einem Binop; eigenständige vec cmp/select/select_zero emittieren AVX2 (SSE2-/Skalar-Fallback unverändert, Width-Cap erzwingt weiterhin SSE2, fusion=off deaktiviert die Kettenfusion mit identischen Ergebnissen). Keine neuen Opcodes (116), Binärformat 1.2 unverändert, MCP weiterhin 20 Tools, 246 Tests. AArch64-NEON-Emission und Interpreter unverändert; gepacktes reduce_sum reassoziert weiterhin wie bisher.
- **Lineare Registerallokation** — natives x86_64-AOT allokiert skalare i64/bool/f64-Werte per Linear Scan über SSA-Live-Intervalle in r8..r11; der Frame-Slot bleibt Spill-Home, Intervalle enden an Calls/Merges/Schleifengrenzen, `PMD_REGALLOC=off` stellt reines Frame-Slot-Verhalten wieder her. AArch64 und Interpreter unverändert. Keine neuen Opcodes (116), Binärformat 1.2 unverändert, MCP weiterhin 20 Tools, 251 Tests.
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **Formale Soundness-Verifikation** — ein Kernfragment aus 21 i64/bool-Opcodes trägt ein Typableitungs-Proof-Objekt, das ein unabhängiger Checker aus dem Programm neu ableitet; gefälschte, geänderte, neu versiegelte oder fremde Proofs werden abgelehnt. Satz `core-soundness/1`: Auswertung in der Referenzsemantik bleibt nie stecken — sie endet normal oder mit einem definierten Fehler (Overflow, Division durch null, Aufruftiefe, Aufrufbudget) innerhalb von `(call_budget + 1) * frames` Schritten. Definiertheit/Dominanz ist erforderlich; die anderen 95 Opcodes, native AOT-Codegenerierung und Host-Speichersicherheit sind ausdrücklich nicht abgedeckt (`docs/FORMAL.md`). Über `pmd formal`, das MCP-Tool `formal` und `formalEvidence` in Proof Certificates. Keine neuen Opcodes (116), Binärformat 1.2 unverändert, MCP wächst auf 22 Tools, 273 Tests.
- **Columnar Execution** — eine hostseitige Typed-Column-Engine wandelt zeilenförmige Daten (JSON-Array von Objekten, die `sqlite_query`-Form, oder Arena-/Owned-Puffer eines Programms) in f64/i64/bool/dictionary-codierte String-Spalten mit Validity-Bitmaps und Zone-Map-Metadaten pro Block; ein Vergleichsfilter plus ein `count`/`sum`/`min`/`max`/`avg`-Aggregat läuft in 1024-Zeilen-Batches mit Block-Skipping, über `pmd columnar` und das MCP-Tool `columnar`. Nulls matchen nie einen Filter und werden von Aggregaten übersprungen; Summen bitidentisch zum Row-Scan; `PMD_COLUMNAR=off` ist dieser Row-Fallback. Konversion kostet echte Zeit: bei 1M Zeilen verliert eine einzelne Query auf frischen Daten gegen den Row-Scan (First-Query-Ratio ca. 0,19x), Break-even nach ca. 5 wiederholten Queries. Keine neuen Opcodes (116), Binärformat 1.2 unverändert, MCP wächst auf 21 Tools, 265 Tests.
- **ZoneMap-Block-Skipping** — der Interpreter cached Min/Max-Metadaten pro Block für Arena-/Owned-`vec<f64>`-Puffer (nach Ownership-Generation) und überspringt Blöcke, die nachweislich nicht zum Muster cmp+select_zero+reduce_sum oder cmp+reduce_count passen können; Ergebnisse bitidentisch, `PMD_ZONEMAP=off` deaktiviert, `pmd zonemap` meldet die Metadaten. Dazu ein glibc-dynamischer Linux-Build neben dem musl-statischen (musl kann nicht dlopen, Interpreter-SQLite/FFI/TLS braucht glibc/.deb) und ein Fix für die Native-Compiler-Panic bei leerem main. Keine neuen Opcodes (116), Binärformat 1.2 unverändert, MCP weiterhin 20 Tools, 258 Tests.

**Benchmarks und KI-Unterstützung:** dieselben Workloads in 11 Sprachen gemessen (Pmd Interpreter/nativ, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 inklusive Startzeit, Startzeile best of 20, Ausgaben auf Gleichheit geprüft; Methode, Tabellen und Grenzen vollständig in `benchmarks/RESULTS.md`, reproduzierbar mit `python3 benchmarks/bench.py`). Diese Messung lief auf einem anderen, stärker ausgelasteten geteilten Host (AMD EPYC 9D64) als die Aufzeichnung, daher sind absolute Zahlen zwischen Releases nicht direkt vergleichbar; `benchmarks/RESULTS.md` enthält auch Vorher/Nachher-Messungen derselben Sitzung. Unterschiede unter ~20% sind Gleichstand. Pmd nativ ist am schnellsten bei Vektor (7.5 ms), Start (0.6 ms) und Array-Scan (1.3 ms) und gleichauf mit Zig bei Datei schreiben+lesen (93.6 gegenüber 94.0 ms); fib (8.0 ms) verliert gegen C/C++/Zig/Rust/Go und schlägt Bun/Java/Node/Deno/Python; Strings (18.8 ms) verlieren gegen Go/C/Zig/Bun und schlagen Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) schlägt Go/Zig/Java/Node/Deno/Python und verliert gegen Bun sowie die handgeschriebenen Rust-/C-/C++-Parser (nicht gleichwertig — siehe RESULTS.md); Arrays (7.1 ms) verlieren gegen Rust/Go/C/Zig. HTTP über eine keep-alive-Verbindung: Pmd `/api/hello` 4964 req/s gegenüber Go `net/http` 4893 (`/health` 5790 gegenüber 4996, `/` 3713 gegenüber 4649). Der Verifier prüfte ein Programm mit 100k Frames in 171.4 ms. Der MCP-Server bietet **22 Tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`) mit strukturierter Diagnose (stabiler Fehlercode, Frame-/Zeilenposition, Korrekturhinweis) plus `llms.txt`, `llms-full.txt`, `AGENTS.md` und lauffähige `examples/agent/`-Programme für KI-Agenten.

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) | 548.4 | 8.0 | 3.1 | 5.4 | 2.1 | 2.1 | 57.0 | 2.2 | 115.9 | 49.5 | 18.3 | 77.4 |
| strings x200k | 105.8 | 18.8 | 31.5 | 10.4 | 8.8 | 19.8 | 127.5 | 10.0 | 133.1 | 52.1 | 17.3 | 138.1 |
| json x200k | 294.1 | 201.5 | 77.9 | 1271.4 | 93.9 | 111.1 | 379.9 | 1197.1 | 351.1 | 211.1 | 115.9 | 1542.1 |
| vector 1M f64 x10 | 229.1 | 7.5 | 14.9 | 28.2 | 23.9 | 28.6 | 119.6 | 13.0 | 148.0 | 71.4 | 37.5 | 1726.2 |
| arrays create/set/get x200k | 79.5 | 7.1 | 2.5 | 5.8 | 5.3 | 9.1 | 79.3 | 3.7 | 139.8 | 61.1 | 31.5 | 108.8 |
| arrays scan x100k | 21.9 | 1.3 | 2.1 | 4.5 | 2.4 | 3.9 | 51.1 | 2.2 | 111.0 | 36.2 | 12.7 | 49.3 |
| file write+read 44B x2000 | 111.5 | 93.6 | 101.2 | 141.3 | 106.5 | 100.6 | 231.1 | 94.0 | 217.3 | 149.3 | 97.6 | 197.0 |
| startup | 2.7 | 0.6 | 2.0 | 3.6 | 1.5 | 1.5 | 47.2 | 1.3 | 110.2 | 30.9 | 9.6 | 33.3 |

## Versionsverlauf

| Version | Wichtigste Änderungen |
|---|---|
| 1.0.28 | Cross-platform distribution: Windows x86_64 zip + macOS arm64/x86_64 tarballs in every release, Homebrew tap, Scoop bucket, install.ps1 with checksum verification, prepared winget/Chocolatey/AUR/Snap/nixpkgs manifests; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.27 | AI agent extensions: portable skill, Claude Code plugin + self-hosted marketplace, Codex plugin/skill, Cursor rules, VS Code extension (.vsix with LSP client + MCP provider), Gemini CLI extension, Cline rules; MCP tool annotations (read-only analysis vs destructive/open-world execution), pmd new scaffolds AGENTS.md + .mcp.json, MCP config samples fixed to command "pmd" + args ["mcp"]; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.26 | Correctness fixes: repair capability policy reads declared caps from the assembled program (cap whitespace variants cannot bypass --deny), native frame stack sized from declared call depth (deep recursion with many locals no longer segfaults), MCP run keeps partial stdout, JSON -0 keeps its sign, arena seq_mod validation, suggest-only number-to-path/SQL conversions, packaged-asset audit with LICENSE-APACHE and 644/755 permissions; 293 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.25 | Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 285 tests. |
| 1.0.24 | Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests. |
| 1.0.23 | Formal soundness verification: 21-opcode i64/bool core fragment with typing-derivation proof objects re-validated by an independent checker (never-stuck theorem, defined errors only, step bound, explicit TCB; pmd formal + MCP formal + certificate formalEvidence); other 95 opcodes/native AOT/host memory safety explicitly not covered; no new opcodes, binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests. |
| 1.0.22 | Columnar execution: host typed-column engine over JSON/SQLite rows and arena buffers (f64/i64/bool/dictionary strings, validity bitmaps, zone-map block skipping, batched filter+aggregate, bit-identical sums, PMD_COLUMNAR=off row fallback; conversion cost and ~5-query break-even at 1M rows measured); no new opcodes, binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests. |
| 1.0.21 | ZoneMap block skipping (interpreter min/max metadata, generation-keyed, bit-identical, PMD_ZONEMAP=off); glibc dynamic Linux build + .deb Depends (musl dlopen limitation documented); empty-main AOT panic fix; no new opcodes, binary format 1.2 unchanged, MCP 20 tools, 258 tests. |
| 1.0.20 | Linear-scan register allocation (native x86_64 scalar values in r8..r11, frame slot spill home, PMD_REGALLOC=off fallback); MCP 20, 251. |
| 1.0.19 | Erweiterte SIMD-Operatorfusion: native fusionierte x86_64-Ketten mit bis zu drei Binops und optionalem cmp/select_zero-Filter, endend in reduce_sum oder einem Vektorergebnis, Filter-Reduce ohne Binop, Map-Reduce, eigenständige AVX2-cmp/select/select_zero; Fix für -0.0 am Ende fusionierter Ketten; keine neuen Opcodes, Binärformat 1.2 unverändert, MCP 20 Tools, 246 Tests. |
| 1.0.18 | Versionierte Memory Ownership für eigene `vec<f64>`-Puffer (`own`/`own_snapshot`/`own_mutate`, statisch verifizierte Generation-Tokens, Laufzeit-Generationsprüfung immer aktiv; nur Main-Code, keine neuen Opcodes, Binärformat 1.2 unverändert, `pmd ownership`); MCP wächst auf 20 Tools. |
| 1.0.17 | Hardware-Schedule-Hints (`schedule`-Direktive, `--schedule`, `PMD_SCHEDULE`; nur Beratung, bitidentische Ergebnisse, Binärformat 1.2 unverändert) und automatisches Hardware-Tuning (`pmd autotune`, verifizierte Kandidaten, Cache pro CPU); MCP wächst auf 19 Tools. |
| 1.0.16 | Differential-Testing-Engine (`pmd difftest`, 10.000 geseedete Programme gegen Oracle + natives Subset), statische Bounds-Evidenz in Proof-Zertifikaten (Konstanten- + Intervallanalyse), opt-in Telemetrie pro Instruktion (`pmd telemetry`); MCP wächst auf 18 Tools. |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Windows-Fixes (SIB-Kodierung im PE, SQLite über winsqlite3.dll), statisches `.well-known`, Interpreter-/Native-Performance. |
| 1.0.13 | Proof Pack: Build aus sauberem Quellcode, Website von Pmd serviert, Pmd + SQLite API, aufgezeichneter HTTP-Lasttest; macOS/Windows-CI-Fixes. |
| 1.0.12 | Native Leistung: x86_64-Codegenerierung und Inline-String-/JSON-Operationen; fib, Strings, JSON und kleine Arrays in derselben Messsitzung schneller. |
| 1.0.11 | Benchmark-Harness für KI-Agenten (50 Aufgaben), fairer Vector-Benchmark und Positionierungspapier. |
| 1.0.10 | Plattformübergreifende Korrekturen: plattformspezifische FFI-Bibliothek in Tests, Escaping von Windows-Pfaden in generiertem `.pds`, Versionsangaben in der Doku. |
| 1.0.9 | macOS-HTTP-Korrektur (blockierende Sockets); FFI unter Windows; `bootstrap.cmd` für Lambda unter Windows. |
| 1.0.8 | CI-Korrektur: Clippy sauber auf ARM/macOS/Windows (x86_64-Linux-Testhelfer per cfg abgeschirmt). |
| 1.0.7 | Windows/macOS-Backends (Kern mit 59 Opcodes), SQLite-Opcodes (insgesamt 116), WebSocket-Echo, TLS-Terminierung. |
| | Leistung für Vector/JSON/kleine Arrays: AVX2-Dispatch und Loop-Fusion, Zero-Copy-JSON-Strings, Arrays an Ort und Stelle. |
|  | Benchmarks in 11 Sprachen und HTTP-Vergleich mit Go; Leistungsfixes für Datei-I/O, Array-Scan und fib. |
| 1.0.4 | Beweis-Zertifikate (`certify`/`verify-cert`) und deterministisches Record/Replay; MCP wächst auf 16 Tools. |
| 1.0.3 | Analyse-Tools für Agenten: `repair`, `audit`, `diff`, `budget` (CLI + MCP). |

Alle Details zu jedem Release: [CHANGELOG.md](./CHANGELOG.md).

## Installation

Laden Sie Pmd 1.0.28 von den [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) herunter: Tarballs für Linux x86_64 und AArch64 oder das Debian-Paket, prüfbar über `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

Windows/macOS: `pmd-1.0.28-windows-x86_64.zip`,
`pmd-1.0.28-macos-arm64.tar.gz`, `pmd-1.0.28-macos-x86_64.tar.gz`;
`brew install PMD-Lang/pmd/pmd` (macOS/Linux),
`scoop bucket add pmd https://github.com/PMD-Lang/scoop-pmd` +
`scoop install pmd` (Windows). Details: docs/DISTRIBUTION.md.


Die aktuelle stabile Version ist 1.0.28. Die vollständige Spezifikation steht in [SPEC.md](SPEC.md) (Englisch); diese Seite ist eine Zusammenfassung.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
