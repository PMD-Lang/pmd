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
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Funzionalità

- 116 opcode, un unico formato di frame fisso (`.pd`, formato binario versione 1.2), verifica prima dell'esecuzione
- Compilatore AOT nativo con copertura completa per Linux x86_64 e AArch64, generazione di codice vettoriale SIMD
- Pmd Web: server HTTP/1.1 i cui handler sono scritti in Pmd stesso
- Runtime personalizzato AWS Lambda, gestore di pacchetti, server MCP e LSP, formattatore e debugger per frame
- **Estensioni per agenti IA** — plugin Claude Code + marketplace self-hosted (`claude plugin marketplace add PMD-Lang/pmd`), plugin/skill Codex, regole Cursor, estensione VS Code (`.vsix`, con client LSP e provider MCP), estensione Gemini CLI, regole Cline e la skill portabile `skills/pmd/`; configurazione MCP sempre `command: "pmd"` + `args: ["mcp"]`, strumenti con annotations che distinguono analisi in sola lettura ed esecuzione. Guida: `docs/AGENT_EXTENSIONS.md`.
- Nessuna crate esterna; per compilare basta Cargo
- **Fusione di operatori SIMD estesa** — le catene vettoriali fuse native x86_64 coprono ora fino a tre binop f64 concatenati con un filtro cmp/select_zero opzionale, terminando in reduce_sum o in un vettore memorizzato, più filter-reduce semplice e map-reduce con un binop; i vec cmp/select/select_zero autonomi emettono AVX2 (fallback SSE2/scalare invariato, il width cap forza ancora SSE2, fusion=off disattiva la fusione delle catene con risultati identici). Nessun nuovo opcode (116), formato binario 1.2 invariato, MCP sempre 20 strumenti, 246 test. Emissione AArch64 NEON e interprete invariati; il reduce_sum impacchettato riassocia ancora come prima.
- **Allocazione dei registri a scansione lineare** — l'AOT nativo x86_64 alloca valori scalari i64/bool/f64 in r8..r11 con scansione lineare degli intervalli vivi SSA; lo slot di frame resta lo spill home, gli intervalli terminano a chiamate/fusioni/cicli, `PMD_REGALLOC=off` ripristina l'emissione frame-slot pura. AArch64 e interprete invariati. Nessun nuovo opcode (116), formato binario 1.2 invariato, MCP sempre 20 strumenti, 251 test.
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **Verifica formale di correttezza** — un frammento centrale di 21 opcode i64/bool porta un oggetto di prova per derivazione dei tipi che un controllore indipendente ri-deriva dal programma; prove falsificate, modificate, risigillate o di un altro programma vengono rifiutate. Teorema `core-soundness/1`: la valutazione nella semantica di riferimento non si blocca mai — termina normalmente o con un errore definito (overflow, divisione per zero, profondità di chiamata, budget di chiamate) entro `(call_budget + 1) * frames` passi. Definizione/dominanza richiesta; gli altri 95 opcode, la generazione di codice AOT nativa e la sicurezza della memoria host sono esplicitamente esclusi (`docs/FORMAL.md`). Tramite `pmd formal`, lo strumento MCP `formal` e `formalEvidence` nei certificati. Nessun nuovo opcode (116), formato binario 1.2 invariato, MCP cresce a 22 strumenti, 273 test.
- **Esecuzione colonnare** — un motore a colonne tipizzate lato host converte dati per righe (array JSON di oggetti, la forma di `sqlite_query`, o buffer arena/owned di un programma) in colonne f64/i64/bool/stringhe con dizionario, con bitmap di validità e metadati zone-map per blocco; un filtro di confronto più un aggregato `count`/`sum`/`min`/`max`/`avg` gira in batch da 1024 righe con salto dei blocchi, tramite `pmd columnar` e lo strumento MCP `columnar`. I null non corrispondono mai a un filtro e sono saltati dagli aggregati; somme bit-identiche alla scansione per righe; `PMD_COLUMNAR=off` è quel fallback per righe. La conversione costa tempo reale: a 1M di righe una singola query su dati nuovi perde contro la scansione per righe (rapporto prima query ~0,19x) e la tabella si ripaga dopo circa 5 query ripetute. Nessun nuovo opcode (116), formato binario 1.2 invariato, MCP sale a 21 strumenti, 265 test.
- **Salto dei blocchi ZoneMap** — l'interprete mette in cache metadati min/max per blocco per buffer arena/owned `vec<f64>` (per generazione di proprietà) e salta i blocchi che non possono corrispondere al pattern cmp+select_zero+reduce_sum o cmp+reduce_count; risultati bit-identici, `PMD_ZONEMAP=off` disattiva, `pmd zonemap` riporta i metadati. Anche una build Linux glibc dinamica accanto alla musl statica (musl non può dlopen, SQLite/FFI/TLS dell'interprete richiede glibc/.deb) e correzione di un panic del compilatore nativo con main vuoto. Nessun nuovo opcode (116), formato binario 1.2 invariato, MCP sempre 20 strumenti, 258 test.

**Benchmark e supporto IA:** gli stessi carichi misurati in 11 linguaggi (Pmd interprete/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; migliore di 5 avvio incluso, riga di avvio migliore di 20, output verificati uguali; metodo, tabelle e limiti completi in `benchmarks/RESULTS.md`, riproducibile con `python3 benchmarks/bench.py`). Questa misura è girata su un host condiviso diverso e più occupato (AMD EPYC 9D64) rispetto alla registrazione, quindi i numeri assoluti non sono direttamente confrontabili tra versioni; `benchmarks/RESULTS.md` registra anche misure prima/dopo della stessa sessione. Differenze sotto ~20 % sono pareggi. Pmd nativo è il più veloce in vector (7.5 ms), all'avvio (0.6 ms) e nella scansione array (1.3 ms), e pareggia con Zig in scrittura+lettura file (93.6 contro 94.0 ms); fib (8.0 ms) perde contro C/C++/Zig/Rust/Go e batte Bun/Java/Node/Deno/Python; le stringhe (18.8 ms) perdono contro Go/C/Zig/Bun e battono Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) batte Go/Zig/Java/Node/Deno/Python e perde contro Bun e i parser Rust/C/C++ scritti a mano (non confrontabile — vedi RESULTS.md); arrays (7.1 ms) perdono contro Rust/Go/C/Zig. HTTP su una singola connessione keep-alive: Pmd `/api/hello` 4964 req/s contro Go `net/http` 4893 (`/health` 5790 contro 4996, `/` 3713 contro 4649). Il verificatore ha controllato un programma da 100k frame in 171.4 ms. Il server MCP espone **22 strumenti** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`) con diagnostica strutturata (codice errore stabile, posizione frame/riga, suggerimento di correzione), più `llms.txt`, `llms-full.txt`, `AGENTS.md` e programmi eseguibili `examples/agent/` per agenti IA.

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

## Cronologia delle versioni

| Versione | Novità principali |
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
| 1.0.19 | Fusione di operatori SIMD estesa: catene fuse native x86_64 fino a tre binop con filtro cmp/select_zero opzionale terminando in reduce_sum o in un risultato vettoriale, filter-reduce semplice, map-reduce, cmp/select/select_zero autonomi in AVX2; correzione -0.0 nella coda fusa; nessun nuovo opcode, formato binario 1.2 invariato, MCP 20 strumenti, 246 test. |
| 1.0.18 | Proprietà della memoria versionata per buffer `vec<f64>` posseduti (`own`/`own_snapshot`/`own_mutate`, token di generazione verificati staticamente, controllo di generazione a runtime sempre attivo; solo codice principale, nessun nuovo opcode, formato binario 1.2 invariato, `pmd ownership`); MCP sale a 20 strumenti. |
| 1.0.17 | Suggerimenti di scheduling hardware (direttiva `schedule`, `--schedule`, `PMD_SCHEDULE`; solo consigli, risultati identici bit a bit, formato binario 1.2 invariato) e tuning hardware automatico (`pmd autotune`, candidati verificati, cache per CPU); MCP sale a 19 strumenti. |
| 1.0.16 | Motore di test differenziale (`pmd difftest`, 10.000 programmi con seed contro oracolo + sottoinsieme nativo), evidenza statica dei limiti nei certificati (analisi di costanti e intervalli), telemetria per istruzione opt-in (`pmd telemetry`); MCP sale a 18 strumenti. |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Correzioni Windows (codifica SIB nel PE, SQLite via winsqlite3.dll), servizio statico `.well-known`, prestazioni interprete/nativo. |
| 1.0.13 | Proof pack: build da sorgenti puliti, sito servito da Pmd, API Pmd + SQLite, test di carico HTTP registrato; correzioni CI macOS/Windows. |
| 1.0.12 | Prestazioni native: generazione x86_64 e operazioni stringhe/JSON inline; fib, stringhe, JSON e piccoli array più veloci nella stessa sessione di misura. |
| 1.0.11 | Harness di benchmark per agenti IA (50 attività), benchmark vector equo e documento di posizionamento. |
| 1.0.10 | Correzioni multipiattaforma: libreria FFI per piattaforma nei test, escape dei percorsi Windows nel `.pds` generato, etichette di versione nella documentazione. |
| 1.0.9 | Correzione HTTP su macOS (socket bloccanti); FFI su Windows; `bootstrap.cmd` Lambda per Windows. |
| 1.0.8 | Correzione CI: clippy pulito su ARM/macOS/Windows (helper di test x86_64-Linux dietro cfg). |
| 1.0.7 | Backend Windows/macOS (core di 59 opcode), opcode SQLite (116 in totale), echo WebSocket, terminazione TLS. |
| | Prestazioni vector/JSON/piccoli array: dispatch AVX2 e fusione dei loop, stringhe JSON zero-copy, array sul posto. |
|  | Benchmark in 11 linguaggi e confronto HTTP con Go; correzioni di prestazioni per file, scansione array e fib. |
| 1.0.4 | Certificati di prova (`certify`/`verify-cert`) e record/replay deterministico; MCP sale a 16 strumenti. |
| 1.0.3 | Strumenti di analisi per agenti: `repair`, `audit`, `diff`, `budget` (CLI + MCP). |

Dettagli completi di ogni versione: [CHANGELOG.md](./CHANGELOG.md).

## Installazione

Scarica Pmd 1.0.28 da [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): archivi tar per Linux x86_64 e AArch64 o pacchetto Debian, verificabili con `SHA256SUMS`.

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


La versione stabile attuale è 1.0.28. La specifica completa è in [SPEC.md](SPEC.md) (in inglese); questa pagina è un riassunto.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
