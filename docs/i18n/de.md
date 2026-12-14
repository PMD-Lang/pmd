# Pmd — Deutsch (summary)

Pmd ist eine binäre Programmiersprache mit festen Frames für KI-Agenten, von Grund auf entworfen und implementiert. Programme sind Graphen aus 16-Byte-Instruktionsframes; ein statischer Verifizierer prüft SSA-Reihenfolge, Grenzen, Typ-Lanes, Funktionssignaturen, Aufruflimits und Capability-Grants vor jeder Ausführung.

## Installation

Aus einem Release-Tarball, einem .deb-Paket oder per Cargo aus dem Quellcode (keine externen Crates).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Funktionen

- 116 Opcodes, Verifizierer, Assembler (.pds), Interpreter, Dekompilierer
- AOT-Nativcompiler für Linux x86_64 und AArch64 (alle 116 Opcodes, SIMD-Vektorcodegen)
- Pmd Web: HTTP/1.1-Server, dessen Handler in Pmd selbst geschrieben ist (Keep-Alive, Chunked, Gzip)
- Paketmanager: Pfad-, Registry-Verzeichnis- und Git-Abhängigkeiten mit Checksum-Lockfile
- MCP-Server (Tools/Resources/Prompts), LSP (Completion/Hover/Definition), Frame-Debugger
- **KI-Agenten-Erweiterungen** — Claude-Code-Plugin + selbst gehosteter Marketplace (`claude plugin marketplace add PMD-Lang/pmd`), Codex-Plugin/Skill, Cursor-Regeln, VS-Code-Erweiterung (`.vsix`, mit LSP-Client und MCP-Provider), Gemini-CLI-Erweiterung, Cline-Regeln und der portable Skill `skills/pmd/`; MCP-Konfiguration immer `command: "pmd"` + `args: ["mcp"]`, Tools mit Annotations, die reine Analyse von Ausführung unterscheiden. Anleitung: `docs/AGENT_EXTENSIONS.md`.
- AWS-Lambda-Custom-Runtime

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks und KI-Unterstützung:** dieselben Workloads in 11 Sprachen gemessen (Pmd Interpreter/nativ, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 inklusive Startzeit, Startzeile best of 20, Ausgaben auf Gleichheit geprüft; Methode, Tabellen und Grenzen vollständig in `benchmarks/RESULTS.md`, reproduzierbar mit `python3 benchmarks/bench.py`). Diese Messung lief auf einem anderen, stärker ausgelasteten geteilten Host (AMD EPYC 9D64) als die Aufzeichnung, daher sind absolute Zahlen zwischen Releases nicht direkt vergleichbar; `benchmarks/RESULTS.md` enthält auch Vorher/Nachher-Messungen derselben Sitzung. (Details: CHANGELOG.md.)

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

**Pmd 1.0.3 — Analyse-Tools für Agenten:** `pmd repair` verwandelt ein defektes Programm in eine strukturierte Diagnose plus maschinenlesbare Patches und wendet sichere Korrekturen (fehlende Capability, eindeutiger Opcode-/Capability-Tippfehler) in einer Schleife an, bis die Verifikation besteht; `pmd audit` meldet deklarierte gegenüber tatsächlich genutzten Capabilities und jede Effektstelle, mit Allow/Deny-Policy-Urteil für CI; `pmd diff` vergleicht zwei Programme per kanonischem SHA-256-Fingerabdruck (Kommentare und SSA-Umbenennungen sind unsichtbar), mit Opcode-/Capability-/Signaturänderungen und Verhaltensrisiko-Flags; `pmd budget` schätzt ausgeführte Frames (konstante Schleifen gefaltet), Aufruftiefe/-anzahl und Arena-Speicher gegen Caller-Budgets. Alle vier sind auch MCP-Tools (12 insgesamt), unterstützen `--json` und CI-Exit-Codes und führen das analysierte Programm nie aus.

**Pmd 1.0.4 — Beweis-Zertifikate und deterministisches Replay:** `pmd certify` stellt für ein verifiziertes Programm ein JSON-Beweis-Zertifikat (`pmd-proof-certificate/1`) aus — semantischer Fingerabdruck, deklarierte/genutzte Capabilities, Effektstellen, Aufrufgrenzen und eine Budget-Zusammenfassung, versiegelt mit einem SHA-256-Digest; `pmd verify-cert` verifiziert das Programm unabhängig erneut und berechnet jedes Feld neu (Exit-Code 1 bei Ungültigkeit), sodass ein Zertifikat kein anderes Programm, keine weiteren Capabilities und keine höheren Grenzen legitimieren kann. Es ist keine kryptografische Signatur: Jeder kann ein Programm zertifizieren, das mit genau diesen Capabilities wirklich verifiziert. (Details: CHANGELOG.md.)

**Pmd 1.0.5 — erweiterte Benchmarks und Performance-Korrekturen:** die Benchmark-Suite wuchs auf 11 Sprachen mit einem HTTP-Vergleich gegen Go `net/http`, und zwei Runden gemessener Optimierungen sind enthalten. Runde 1: Native Datei-I/O liest exakt die `fstat`-Größe und hält den Pfad in einem Stack-Puffer (vorher 64 KiB Reserve mit Verdopplung, ~192 KiB Heap-Wachstum pro kleinem Lesen), Datei 44B schreiben+lesen x2000 nativ 81.1 ms (1.0.2, langsamer als der Interpreter) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` des Interpreters leihen den Slot, statt bei jedem Lesen das ganze Array zu klonen, Array-Scan x100k im Interpreter 2508.5 → 17.2 ms (~146x); Weglassen der Validitätsprüfung für bewiesene Operanden im AOT (x86_64 + AArch64). (Details: CHANGELOG.md.)

**Pmd 1.0.6 — Performance für Vektor, JSON und kleine Arrays:** AVX2-Runtime-Dispatch (CPUID/OSXSAVE/XCR0) mit SSE2-Fallback und eine fusionierte binop/binop/cmp/select_zero/reduce_sum-Kette (eine Schleife, keine Zwischenvektoren; NEON auf AArch64) brachten Vektor nativ in derselben Sitzung von 220.5 auf 7.8 ms, mit 7.5 ms schnellste in der 11-Sprachen-Tabelle. JSON erhielt Zero-Copy-String-Slices, chunked Stringify, einen Integer-Schnellpfad und O(1)-gespeicherte Tiefe in der nativen Runtime sowie Arc-geteilte Werte und Dead-Source-Move im Interpreter (JSON-Interpreter 575.8 → ~290 ms in derselben Sitzung). (Details: CHANGELOG.md.)

**Pmd 1.0.7 — Windows/macOS-Backends, SQLite, WebSocket und TLS:** `pmd build --target windows-x86_64` erzeugt eine PE32+-Konsolenanwendung (kernel32-Importe: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess), `--target macos-arm64` eine Mach-O-arm64-Datei (libSystem `_mmap`/`_write`/`_exit`, Ad-hoc-Signatur). Beide decken in 1.0.7 nur die Inline-Kernmenge von 59 Opcodes ab; Host-Operations-Opcodes (Strings, JSON, Datei-I/O, FFI, SQLite, `print_str`/`print_f`) werden namentlich abgelehnt — das ist noch keine vollständige Windows/macOS-Parität; Linux x86_64/AArch64 bleiben die Ziele mit allen 116 Opcodes. (Details: CHANGELOG.md.)

**Pmd 1.0.12 — native Leistung:** Die x86_64-Codegenerierung zählt das Schrittbudget herunter, cached das vorherige Frame-Ergebnis in rax, faltet const_i64 zu Immediates, füllt kleine Scratch-Arrays per SSE und inlinet const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (Fehlerpfade weiter über die eingebettete Runtime). Gleiche Sitzung, best-of-9 inkl. Start: fib(27) 5,14→3,57 ms, Strings x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, kleine Arrays x200k 7,34→1,75 ms (geteilte VM, Rauschen). Binärformat 1.2, 116 Opcodes, 16 MCP-Tools unverändert.

## Status

Version 1.0.28 (Phase 9). Die vollständige Spezifikation ist SPEC.md (Englisch); diese Seite ist eine Zusammenfassung.

## Bekannte Grenzen

Kein eingebautes TLS (Reverse Proxy verwenden), kein HTTP/2/WebSockets, Closures mit fester Signatur fn(i64) -> i64, Paketversionen exakt gepinnt, Registries sind Verzeichnisse (noch kein gehosteter Dienst).

Vollständige Dokumentation: SPEC.md und README.md im Repository-Root.

Hinweis: maschinell übersetzte Zusammenfassung, noch ohne muttersprachliches Review.

## Positionierung

Pmd zielt auf das Segment AI-native Secure Execution Runtime: Menschen setzen Anforderungen und Grenzen, Agenten erzeugen Programme, der Verifier prüft vor der Ausführung, Capabilities begrenzen Effekte. Ehrlicher Vergleich mit WebAssembly/eBPF/LLVM IR/PCC und Verifier-Grenzen in `docs/POSITIONING.md`. Agenten- und Fair-Benchmark-Harnesses: `benchmarks/agent_harness.py` und `benchmarks/fair_vector.py`; Ergebnisse des simulierten Agenten prüfen nur die Pipeline, keine Modelle.

## Proof Pack

`docs/PROOF_PACK.md` dokumentiert die reproduzierbare End-to-End-Prüfung: Build aus sauberem Quellcode, Website von Pmd serviert, Pmd + SQLite API (`examples/proof_pack/`) und echter HTTP-Lasttest (`benchmarks/proof_pack.py`, 2000 Anfragen, Parallelität 16, null Fehler am 2026-12-12 auf einer Shared VM).

## Windows-Fixes, `.well-known` und Performance (1.0.14)

Der Windows-PE-Writer emittiert jetzt das SIB-Byte für `[rsp+disp]`-Lokale in seinem `write_all`-Helper (ohne es wurde das Displacement als falsches SIB dekodiert), der Fakultätstest der Kernmenge definiert `%one` vor dem Sprung und prüft die Interpreter-Ausgabe auf jedem Host, und der Interpreter lädt SQLite unter Windows per `LoadLibraryA` (`winsqlite3.dll`, dann `sqlite3.dll`; eine fehlende Bibliothek bleibt der benannte Fehler `libsqlite3 not found`). `pmd serve` liefert ein erstes Pfadsegment, das exakt `.well-known` ist (z. B. `/.well-known/mcp.json`); alle anderen Punktsegmente bleiben 403. Der Interpreter allokiert nicht mehr pro Aufruf Segmentname/Call-Stack-Eintrag oder Slot-Puffer, indiziert seinen Dead-Source-Cache nach Segment und peekt String-/JSON-/Vektor-Operanden statt sie zu klonen; nativer x86_64-Code überspringt die Materialisierung von `const_i64`-Werten, deren Verwendungen alle zu Immediates falten, und cacht Argumentlisten-Zeiger in rax über `arg`/`arg_push`/`call`. Binärformat 1.2, 116 Opcodes, 16 MCP-Tools unverändert. Native Windows-Ausführung muss weiterhin der windows-2025-CI-Job bestätigen.

## Fixes aus dem technischen Review

Repair fügt standardmäßig keine Capability hinzu: genehmigen Sie mit `--allow-capability-escalation` oder `--allow a,b` (`--deny` gewinnt immer); jede Capability-Entscheidung steht im Audit-Trail. Repair-Patches sind typbewusst und werden vor der Rückgabe durch erneutes Assemblieren verifiziert (`add_i` bei i64+str schlägt kein `add_f` mehr vor); undefinierte Variablen werden nur bei einem eindeutigen verifizierten Kandidaten automatisch korrigiert. Der Verifier lehnt nun statisch beweisbar ungültige Array-Indizes ab (konstanter Index + bekannte Länge, negativer Index, leeres Array); dynamische Indizes behalten die Laufzeitprüfung. Proof Certificates betten ihren Geltungsbereich/TCB ein und lehnen alte Versionen, geänderte Bytes, geänderte Capabilities, unbekannte Felder und nicht übereinstimmende Programme ab. SQLite-Ladefehler nennen jeden versuchten Kandidaten, den OS-Loader-Fehler und fehlende `sqlite3_*`-Symbole (`PMD_SQLITE_LIBRARY` fixiert eine Bibliothek). Geseedete Differential-/Fuzz-Tests vergleichen Interpreter, Oracle und Native. Ehrliche Grenzen (ausführliche Syntax, große Programme, unbewiesene Token-Einsparung, natives HTTP, Absichtsverständnis von Repair) stehen in `docs/LIMITATIONS.md`; es wird keine Token-Einsparungszahl behauptet. Binärformat 1.2, 116 Opcodes, 16 MCP-Tools unverändert.

## Differential Testing, Bounds-Evidenz, Telemetrie

Differential-Testing-Engine (`pmd difftest`, 10.000 geseedete Programme gegen Oracle + natives Subset), statische Bounds-Evidenz in Proof-Zertifikaten (Konstanten- + Intervallanalyse), opt-in Telemetrie pro Instruktion (`pmd telemetry`); MCP wächst auf 18 Tools.

## Schedule-Hints und automatisches Tuning

Hardware-Schedule-Hints (`schedule`-Direktive, `pmd run/build --schedule`, `PMD_SCHEDULE`) beraten zu Vektorbreite, Chunk-Größe, Worker-Zahl, Alignment, Lokalität und Fusion; Ergebnisse sind für jedes Schedule bitidentisch und das Binärformat 1.2 bleibt unverändert. `pmd autotune` misst Kandidaten in einem Zeitbudget, verifiziert jeden gegen ein skalares Oracle und cached den Gewinner pro CPU + Compiler-Version + Workload-Größe; MCP wächst auf 19 Tools.

## Versionierte Memory Ownership

Versionierte Memory Ownership für eigene `vec<f64>`-Puffer im Main-Code: `own NAME vec_f64 COUNT gen KIND [PARAM]` deklariert einen Puffer, `%s = own_snapshot NAME` nimmt einen unveränderlichen Snapshot plus Generation-Token, und `%n = own_mutate %token %vec` verbraucht das lebende Token, installiert den neuen Vektor und gibt die nächste Generation zurück. Der Verifizierer verfolgt das lebende Token pro Puffer und lehnt veraltete Tokens, Alias-Konflikte, doppelte Mutation, Snapshots nach Mutation, Mutation in gezählten Schleifen, bedingte Mutation mit weiterer Mutation und Ownership in Funktionen ab; ältere Snapshots bleiben als gewöhnliche Vektoren lesbar. Die Laufzeit-Generationsprüfung wird nie deaktiviert. Keine neuen Opcodes (weiter 116), Binärformat 1.2 unverändert (eigene Puffer nutzen Arena-Deskriptor kind=1, den ältere Verifizierer fail-closed ablehnen, plus Flags-Byte im `load_arena`-Frame). `pmd ownership <file> [--json]` und das MCP-Tool `ownership` melden die Evidenz; MCP wächst auf 20 Tools.

## Erweiterte SIMD-Operatorfusion

Native fusionierte Vektorketten auf x86_64 umfassen jetzt bis zu drei verkettete f64-Binops mit optionalem cmp/select_zero-Filter, endend in reduce_sum oder einem gespeicherten Vektor, plus Filter-Reduce ohne Binop und Map-Reduce mit einem Binop. Eigenständige vec cmp/select/select_zero emittieren AVX2, während der SSE2-/Skalar-Fallback unverändert bleibt, der Width-Cap weiterhin SSE2 erzwingt und fusion=off die Kettenfusion mit identischen Ergebnissen deaktiviert. Keine neuen Opcodes (116), Binärformat 1.2 unverändert, MCP weiterhin 20 Tools und 246 Tests. AArch64-NEON-Emission und Interpreter sind unverändert, und gepacktes reduce_sum reassoziert weiterhin wie bisher.

## Lineare Registerallokation

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
