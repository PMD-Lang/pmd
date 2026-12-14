[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Een 128-bits binaire programmeertaal voor AI-agenten

**Pmd is een binaire programmeertaal die is ontworpen zodat AI-agenten er software in schrijven, verifiëren en uitvoeren.** Programma's zijn grafen van vaste instructieframes van 16 bytes. Een statische verificator controleert vóór uitvoering de structuur, grenzen, typen, aanroeplimieten en capaciteitsrechten, en de symbolische assemblervorm (`.pds`) houdt programma's leesbaar voor mensen en agenten.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Functies

- 116 opcodes, één vast frameformaat (`.pd`, binair formaat versie 1.2), verificatie vóór uitvoering
- Native AOT-compiler met volledige dekking voor Linux x86_64 en AArch64, SIMD-vectorcode
- Pmd Web: HTTP/1.1-server waarvan de handlers in Pmd zelf worden geschreven
- AWS Lambda custom runtime, pakketbeheerder, MCP- en LSP-servers, formatter en frame-debugger
- **AI-agent-extensies** — Claude Code-plugin + zelfgehoste marketplace (`claude plugin marketplace add PMD-Lang/pmd`), Codex-plugin/skill, Cursor-regels, VS Code-extensie (`.vsix`, met LSP-client en MCP-provider), Gemini CLI-extensie, Cline-regels en de draagbare skill `skills/pmd/`; MCP-configuratie altijd `command: "pmd"` + `args: ["mcp"]`, tools met annotations die alleen-lezen-analyse van uitvoering onderscheiden. Gids: `docs/AGENT_EXTENSIONS.md`.
- Geen externe crates; bouwen kan met alleen Cargo
- **Uitgebreide SIMD-operatorfusie** — native gefuseerde vectorketens op x86_64 dekken nu tot drie aaneengeschakelde f64-binops met een optioneel cmp/select_zero-filter, eindigend in reduce_sum of een opgeslagen vector, plus kale filter-reduce en map-reduce met één binop; zelfstandige vec cmp/select/select_zero emitteren AVX2 (SSE2-/scalaire fallback ongewijzigd, width cap dwingt nog steeds SSE2 af, fusion=off schakelt ketenfusie uit met identieke resultaten). Geen nieuwe opcodes (116), binair formaat 1.2 ongewijzigd, MCP nog steeds 20 tools, 246 tests. AArch64 NEON-emissie en de interpreter zijn ongewijzigd; packed reduce_sum reassocieert nog steeds zoals voorheen.
- **Lineaire-scan-registerallocatie** — native x86_64-AOT alloceert scalaire i64/bool/f64-waarden in r8..r11 via lineaire scan van SSA-live-intervallen; de frame-slot blijft spill home, intervallen eindigen bij calls/merges/lussen, `PMD_REGALLOC=off` herstelt pure frame-slot-emissie. AArch64 en interpreter ongewijzigd. Geen nieuwe opcodes (116), binair formaat 1.2 ongewijzigd, MCP nog steeds 20 tools, 251 tests.
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **Formele soundness-verificatie** — een kernfragment van 21 i64/bool-opcodes draagt een typederivatie-proofobject dat een onafhankelijke checker opnieuw uit het programma afleidt; vervalste, bewerkte, opnieuw verzegelde of vreemde proofs worden geweigerd. Stelling `core-soundness/1`: evaluatie in de referentiesemantiek loopt nooit vast — ze eindigt normaal of met een gedefinieerde fout (overflow, deling door nul, aanroepdiepte, aanroepbudget) binnen `(call_budget + 1) * frames` stappen. Gedefinieerdheid/dominantie is vereist; de andere 95 opcodes, native AOT-codegeneratie en host-geheugenveiligheid vallen er expliciet buiten (`docs/FORMAL.md`). Via `pmd formal`, de MCP-tool `formal` en `formalEvidence` in certificaten. Geen nieuwe opcodes (116), binair formaat 1.2 ongewijzigd, MCP groeit naar 22 tools, 273 tests.
- **Kolomuitvoering** — een typed-column-engine aan hostzijde zet rijvormige data (JSON-array van objecten, de `sqlite_query`-vorm, of arena/owned-buffers van een programma) om in f64/i64/bool/dictionary-gecodeerde stringkolommen met validity-bitmaps en zone-map-metadata per blok; één vergelijkingsfilter plus één `count`/`sum`/`min`/`max`/`avg`-aggregaat draait in batches van 1024 rijen met blockskipping, via `pmd columnar` en de MCP-tool `columnar`. Nulls matchen nooit een filter en worden door aggregaten overgeslagen; sommen bit-identiek aan een rijscan; `PMD_COLUMNAR=off` is die rij-fallback. Conversie kost echte tijd: bij 1M rijen verliest één query op verse data van de rijscan (first-query-ratio ca. 0,19x) en de tabel breekt even na ca. 5 herhaalde queries. Geen nieuwe opcodes (116), binair formaat 1.2 ongewijzigd, MCP groeit naar 21 tools, 265 tests.
- **ZoneMap-blockskipping** — de interpreter cached min/max-metadata per blok voor arena/owned `vec<f64>`-buffers (per ownership-generatie) en slaat blokken over die aantoonbaar niet kunnen passen bij het patroon cmp+select_zero+reduce_sum of cmp+reduce_count; resultaten bit-identiek, `PMD_ZONEMAP=off` schakelt uit, `pmd zonemap` rapporteert de metadata. Ook een glibc-dynamische Linux-build naast de musl-statische (musl kan niet dlopen, interpreter-SQLite/FFI/TLS vereist glibc/.deb) en een fix voor de native-compiler-panic bij lege main. Geen nieuwe opcodes (116), binair formaat 1.2 ongewijzigd, MCP nog steeds 20 tools, 258 tests.

**Benchmarks en AI-ondersteuning:** dezelfde workloads gemeten in 11 talen (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 inclusief opstart, opstartrij best of 20, outputs op gelijkheid gecontroleerd; methode, tabellen en grenzen volledig in `benchmarks/RESULTS.md`, reproduceerbaar met `python3 benchmarks/bench.py`). Deze meting draaide op een andere, drukkere gedeelde host (AMD EPYC 9D64) dan de registratie, dus absolute cijfers zijn niet direct vergelijkbaar tussen releases; `benchmarks/RESULTS.md` bevat ook voor/na-metingen uit dezelfde sessie. Verschillen onder ~20% zijn gelijkstand. Pmd native is het snelst bij vector (7.5 ms), opstart (0.6 ms) en array-scan (1.3 ms), en gelijk met Zig bij bestand schrijven+lezen (93.6 tegenover 94.0 ms); fib (8.0 ms) verliest van C/C++/Zig/Rust/Go en wint van Bun/Java/Node/Deno/Python; strings (18.8 ms) verliezen van Go/C/Zig/Bun en winnen van Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) wint van Go/Zig/Java/Node/Deno/Python en verliest van Bun en de handgeschreven Rust-/C-/C++-parsers (niet vergelijkbaar — zie RESULTS.md); arrays (7.1 ms) verliezen van Rust/Go/C/Zig. HTTP over één keep-alive-verbinding: Pmd `/api/hello` 4964 req/s tegenover Go `net/http` 4893 (`/health` 5790 tegenover 4996, `/` 3713 tegenover 4649). De verifier controleerde een programma van 100k frames in 171.4 ms. De MCP-server biedt **22 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`) met gestructureerde diagnostiek (stabiele foutcode, frame-/regelpositie, correctiehint), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` en uitvoerbare `examples/agent/`-programma's voor AI-agenten.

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

## Versiegeschiedenis

| Versie | Belangrijkste wijzigingen |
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
| 1.0.19 | Uitgebreide SIMD-operatorfusie: native gefuseerde x86_64-ketens tot drie binops met optioneel cmp/select_zero-filter, eindigend in reduce_sum of een vectorresultaat, kale filter-reduce, map-reduce, zelfstandige AVX2 cmp/select/select_zero; -0.0-fix in gefuseerde staart; geen nieuwe opcodes, binair formaat 1.2 ongewijzigd, MCP 20 tools, 246 tests. |
| 1.0.18 | Geversioneerd geheugeneigendom voor eigen `vec<f64>`-buffers (`own`/`own_snapshot`/`own_mutate`, statisch geverifieerde generatietokens, runtime-generatiecontrole altijd actief; alleen main-code, geen nieuwe opcodes, binair formaat 1.2 ongewijzigd, `pmd ownership`); MCP groeit naar 20 tools. |
| 1.0.17 | Hardware-schedule-hints (`schedule`-directive, `--schedule`, `PMD_SCHEDULE`; alleen advies, bit-identieke resultaten, binair formaat 1.2 ongewijzigd) en automatische hardware-tuning (`pmd autotune`, geverifieerde kandidaten, cache per CPU); MCP groeit naar 19 tools. |
| 1.0.16 | Differentiële testengine (`pmd difftest`, 10.000 programma's met seed tegen oracle + native subset), statisch bounds-bewijs in proof-certificaten (constante- + intervalanalyse), opt-in telemetrie per instructie (`pmd telemetry`); MCP groeit naar 18 tools. |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Windows-fixes (SIB-codering in PE, SQLite via winsqlite3.dll), statische `.well-known`-bediening, interpreter-/native prestaties. |
| 1.0.13 | Proof pack: build uit schone broncode, website geserveerd door Pmd, Pmd + SQLite API, vastgelegde HTTP-loadtest; macOS/Windows CI-fixes. |
| 1.0.12 | Native prestaties: x86_64-codegeneratie en inline string-/JSON-bewerkingen; fib, strings, JSON en kleine arrays sneller in dezelfde meetsessie. |
| 1.0.11 | Benchmarkharnas voor AI-agenten (50 taken), eerlijke vectorbenchmark en positioneringsdocument. |
| 1.0.10 | Platformoverschrijdende fixes: FFI-bibliotheek per platform in tests, escaping van Windows-paden in gegenereerde `.pds`, versielabels in de documentatie. |
| 1.0.9 | macOS-HTTP-fix (blokkerende sockets); FFI op Windows; Lambda-`bootstrap.cmd` voor Windows. |
| 1.0.8 | CI-fix: clippy schoon op ARM/macOS/Windows (x86_64-Linux-testhelpers achter cfg). |
| 1.0.7 | Windows/macOS-backends (kern van 59 opcodes), SQLite-opcodes (116 in totaal), WebSocket-echo, TLS-terminatie. |
| | Prestaties voor vector/JSON/kleine arrays: AVX2-dispatch en loopfusie, zero-copy JSON-strings, arrays ter plaatse. |
|  | Benchmarks in 11 talen en HTTP-vergelijking met Go; prestatiefixes voor bestands-I/O, arrayscan en fib. |
| 1.0.4 | Bewijscertificaten (`certify`/`verify-cert`) en deterministische record/replay; MCP groeit naar 16 tools. |
| 1.0.3 | Analysetools voor agenten: `repair`, `audit`, `diff`, `budget` (CLI + MCP). |

Volledige details van elke release: [CHANGELOG.md](./CHANGELOG.md).

## Installatie

Download Pmd 1.0.28 van [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): tarballs voor Linux x86_64 en AArch64 of het Debian-pakket, te verifiëren met `SHA256SUMS`.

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


De huidige stabiele versie is 1.0.28. De volledige specificatie staat in [SPEC.md](SPEC.md) (Engels); deze pagina is een samenvatting.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
