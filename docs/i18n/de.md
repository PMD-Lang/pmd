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
- AWS-Lambda-Custom-Runtime

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks und KI-Unterstützung (1.0.6):** dieselben Workloads in 11 Sprachen gemessen (Pmd Interpreter/nativ, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 inklusive Startzeit, Startzeile best of 20, Ausgaben auf Gleichheit geprüft; Methode, Tabellen und Grenzen vollständig in `benchmarks/RESULTS.md`, reproduzierbar mit `python3 benchmarks/bench.py`). Diese Messung lief auf einem anderen, stärker ausgelasteten geteilten Host (AMD EPYC 9D64) als die 1.0.6-Aufzeichnung, daher sind absolute Zahlen zwischen Releases nicht direkt vergleichbar; `benchmarks/RESULTS.md` enthält auch Vorher/Nachher-Messungen derselben Sitzung. Unterschiede unter ~20% sind Gleichstand. Pmd nativ ist am schnellsten bei Vektor (7.5 ms), Start (0.6 ms) und Array-Scan (1.3 ms) und gleichauf mit Zig bei Datei schreiben+lesen (93.6 gegenüber 94.0 ms); fib (8.0 ms) verliert gegen C/C++/Zig/Rust/Go und schlägt Bun/Java/Node/Deno/Python; Strings (18.8 ms) verlieren gegen Go/C/Zig/Bun und schlagen Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) schlägt Go/Zig/Java/Node/Deno/Python und verliert gegen Bun sowie die handgeschriebenen Rust-/C-/C++-Parser (nicht gleichwertig — siehe RESULTS.md); Arrays (7.1 ms) verlieren gegen Rust/Go/C/Zig. HTTP über eine keep-alive-Verbindung: Pmd `/api/hello` 4964 req/s gegenüber Go `net/http` 4893 (`/health` 5790 gegenüber 4996, `/` 3713 gegenüber 4649). Der Verifier prüfte ein Programm mit 100k Frames in 171.4 ms. Der MCP-Server bietet **20 Tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`) mit strukturierter Diagnose (stabiler Fehlercode, Frame-/Zeilenposition, Korrekturhinweis) plus `llms.txt`, `llms-full.txt`, `AGENTS.md` und lauffähige `examples/agent/`-Programme für KI-Agenten.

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

**Pmd 1.0.4 — Beweis-Zertifikate und deterministisches Replay:** `pmd certify` stellt für ein verifiziertes Programm ein JSON-Beweis-Zertifikat (`pmd-proof-certificate/1`) aus — semantischer Fingerabdruck, deklarierte/genutzte Capabilities, Effektstellen, Aufrufgrenzen und eine Budget-Zusammenfassung, versiegelt mit einem SHA-256-Digest; `pmd verify-cert` verifiziert das Programm unabhängig erneut und berechnet jedes Feld neu (Exit-Code 1 bei Ungültigkeit), sodass ein Zertifikat kein anderes Programm, keine weiteren Capabilities und keine höheren Grenzen legitimieren kann. Es ist keine kryptografische Signatur: Jeder kann ein Programm zertifizieren, das mit genau diesen Capabilities wirklich verifiziert. `pmd record` führt ein Programm im Interpreter aus und zeichnet jeden Capability-Effekt (Uhr, Zufall, Dateien, FFI, Ausgabe) der Reihe nach mit Hash-Kette auf; `pmd replay` führt es erneut aus und speist die aufgezeichneten Ausgaben zurück, ohne Uhr oder Zufallsgenerator zu lesen, Dateien anzufassen oder FFI aufzurufen, und endet bei jeder Abweichung mit Exit-Code 1. Eine Aufzeichnung enthält die von Effekten zurückgegebenen Daten und ist daher als sensibel zu behandeln. Alle vier sind auch MCP-Tools (`certify`, `verify_cert`, `record`, `replay`; insgesamt 16).

**Pmd 1.0.5 — erweiterte Benchmarks und Performance-Korrekturen:** die Benchmark-Suite wuchs auf 11 Sprachen mit einem HTTP-Vergleich gegen Go `net/http`, und zwei Runden gemessener Optimierungen sind enthalten. Runde 1: Native Datei-I/O liest exakt die `fstat`-Größe und hält den Pfad in einem Stack-Puffer (vorher 64 KiB Reserve mit Verdopplung, ~192 KiB Heap-Wachstum pro kleinem Lesen), Datei 44B schreiben+lesen x2000 nativ 81.1 ms (1.0.2, langsamer als der Interpreter) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` des Interpreters leihen den Slot, statt bei jedem Lesen das ganze Array zu klonen, Array-Scan x100k im Interpreter 2508.5 → 17.2 ms (~146x); Weglassen der Validitätsprüfung für bewiesene Operanden im AOT (x86_64 + AArch64). Runde 2: Argumentlisten werden auf dem Stack statt auf dem Heap bei jedem Aufruf angelegt — zusammen mit dem Weglassen der Validitätsprüfung fib(27) nativ 20.4 ms (1.0.2) → 4.9 ms; der HTTP-Handler wird direkt auf dem Verbindungs-Thread aufgerufen, ohne Thread mit 256 MB Stack zu starten und ohne erneute Verifizierung pro Request — `/api/hello` steigt ~2.9x auf 9564 req/s, `/` ~2.3x auf 7991 req/s, nahe an Go 10531/11139; Array-Copy-on-Write nutzt `rep movsb`; die Vektorschleife ist 4 SSE2-Paare entrollt (8 f64/Iteration) — für die letzten beiden wird kein Gewinn behauptet, das Rauschen der geteilten VM überdeckt ihn. Warum Vektoren/JSON/Arrays noch hinter der nativen Gruppe liegen: Vektoren sind SSE2 2-wide statt AVX2 mit 4 getrennten Durchläufen ohne Fusion; JSON allokiert pro Knoten; Arrays kopieren bei jedem Set (Copy-on-Write). Das `.pd`-Binärformat Version 1.2, die 112 Opcodes und die 16 MCP-Tools sind unverändert.

**Pmd 1.0.6 — Performance für Vektor, JSON und kleine Arrays:** AVX2-Runtime-Dispatch (CPUID/OSXSAVE/XCR0) mit SSE2-Fallback und eine fusionierte binop/binop/cmp/select_zero/reduce_sum-Kette (eine Schleife, keine Zwischenvektoren; NEON auf AArch64) brachten Vektor nativ in derselben Sitzung von 220.5 auf 7.8 ms, mit 7.5 ms schnellste in der 11-Sprachen-Tabelle. JSON erhielt Zero-Copy-String-Slices, chunked Stringify, einen Integer-Schnellpfad und O(1)-gespeicherte Tiefe in der nativen Runtime sowie Arc-geteilte Werte und Dead-Source-Move im Interpreter (JSON-Interpreter 575.8 → ~290 ms in derselben Sitzung). Arrays werden an Ort und Stelle gesetzt, wenn die Quelle nachweislich tot ist, und kleine nicht entkommende Arrays nutzen einen 128-Byte-Stack-Scratch (Arrays nativ 12.2 → 7.1 ms in derselben Sitzung). Eigenständige AVX2 cmp/select_zero werden noch nicht separat emittiert. Das `.pd`-Binärformat Version 1.2, die 112 Opcodes und die 16 MCP-Tools sind unverändert.

**Pmd 1.0.7 — Windows/macOS-Backends, SQLite, WebSocket und TLS:** `pmd build --target windows-x86_64` erzeugt eine PE32+-Konsolenanwendung (kernel32-Importe: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess), `--target macos-arm64` eine Mach-O-arm64-Datei (libSystem `_mmap`/`_write`/`_exit`, Ad-hoc-Signatur). Beide decken in 1.0.7 nur die Inline-Kernmenge von 59 Opcodes ab; Host-Operations-Opcodes (Strings, JSON, Datei-I/O, FFI, SQLite, `print_str`/`print_f`) werden namentlich abgelehnt — das ist noch keine vollständige Windows/macOS-Parität; Linux x86_64/AArch64 bleiben die Ziele mit allen 116 Opcodes. Vier neue SQLite-Opcodes (`sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close`, 0xd3–0xd6, Capability `db`) nutzen die System-`libsqlite3` per dlopen im Interpreter und in nativen Linux-Binaries; Abfrageergebnisse sind JSON-Arrays von Objekten (Limit 100.000 Zeilen). Pmd Web erhält einen RFC-6455-WebSocket-Echo-Endpunkt `/ws` (Text-/Binär-Echo, Ping→Pong, Close-Handshake; kein programmierbarer Pub/Sub-Bus) und eingebaute TLS-Terminierung über das System-OpenSSL (`pmd serve --tls-cert PEM --tls-key PEM`; fehlendes libssl ist ein Startfehler, niemals ein stiller Klartext-Fallback). GitHub Actions führt jetzt eine macOS/Windows/Ubuntu-Matrix (x86_64 + ARM64) aus, die PE/Mach-O/ELF-Ausgaben nativ ausführt. Das `.pd`-Binärformat Version 1.2 bleibt unverändert; die ISA wächst auf 116 Opcodes, MCP bleibt bei 16 Tools.

**Pmd 1.0.12 — native Leistung:** Die x86_64-Codegenerierung zählt das Schrittbudget herunter, cached das vorherige Frame-Ergebnis in rax, faltet const_i64 zu Immediates, füllt kleine Scratch-Arrays per SSE und inlinet const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (Fehlerpfade weiter über die eingebettete Runtime). Gleiche Sitzung, best-of-9 inkl. Start: fib(27) 5,14→3,57 ms, Strings x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, kleine Arrays x200k 7,34→1,75 ms (geteilte VM, Rauschen). Binärformat 1.2, 116 Opcodes, 16 MCP-Tools unverändert.

## Status

Version 1.0.19 (Phase 9). Die vollständige Spezifikation ist SPEC.md (Englisch); diese Seite ist eine Zusammenfassung.

## Bekannte Grenzen

Kein eingebautes TLS (Reverse Proxy verwenden), kein HTTP/2/WebSockets, Closures mit fester Signatur fn(i64) -> i64, Paketversionen exakt gepinnt, Registries sind Verzeichnisse (noch kein gehosteter Dienst).

Vollständige Dokumentation: SPEC.md und README.md im Repository-Root.

Hinweis: maschinell übersetzte Zusammenfassung, noch ohne muttersprachliches Review.

## Positionierung (1.0.11)

Pmd zielt auf das Segment AI-native Secure Execution Runtime: Menschen setzen Anforderungen und Grenzen, Agenten erzeugen Programme, der Verifier prüft vor der Ausführung, Capabilities begrenzen Effekte. Ehrlicher Vergleich mit WebAssembly/eBPF/LLVM IR/PCC und Verifier-Grenzen in `docs/POSITIONING.md`. Agenten- und Fair-Benchmark-Harnesses: `benchmarks/agent_harness.py` und `benchmarks/fair_vector.py`; Ergebnisse des simulierten Agenten prüfen nur die Pipeline, keine Modelle.

## Proof Pack (1.0.13)

`docs/PROOF_PACK.md` dokumentiert die reproduzierbare End-to-End-Prüfung: Build aus sauberem Quellcode, Website von Pmd serviert, Pmd + SQLite API (`examples/proof_pack/`) und echter HTTP-Lasttest (`benchmarks/proof_pack.py`, 2000 Anfragen, Parallelität 16, null Fehler am 2026-12-12 auf einer Shared VM).

## Windows-Fixes, `.well-known` und Performance (1.0.14)

Der Windows-PE-Writer emittiert jetzt das SIB-Byte für `[rsp+disp]`-Lokale in seinem `write_all`-Helper (ohne es wurde das Displacement als falsches SIB dekodiert), der Fakultätstest der Kernmenge definiert `%one` vor dem Sprung und prüft die Interpreter-Ausgabe auf jedem Host, und der Interpreter lädt SQLite unter Windows per `LoadLibraryA` (`winsqlite3.dll`, dann `sqlite3.dll`; eine fehlende Bibliothek bleibt der benannte Fehler `libsqlite3 not found`). `pmd serve` liefert ein erstes Pfadsegment, das exakt `.well-known` ist (z. B. `/.well-known/mcp.json`); alle anderen Punktsegmente bleiben 403. Der Interpreter allokiert nicht mehr pro Aufruf Segmentname/Call-Stack-Eintrag oder Slot-Puffer, indiziert seinen Dead-Source-Cache nach Segment und peekt String-/JSON-/Vektor-Operanden statt sie zu klonen; nativer x86_64-Code überspringt die Materialisierung von `const_i64`-Werten, deren Verwendungen alle zu Immediates falten, und cacht Argumentlisten-Zeiger in rax über `arg`/`arg_push`/`call`. Binärformat 1.2, 116 Opcodes, 16 MCP-Tools unverändert. Native Windows-Ausführung muss weiterhin der windows-2025-CI-Job bestätigen.

## Fixes aus dem technischen Review (1.0.15)

Repair fügt standardmäßig keine Capability hinzu: genehmigen Sie mit `--allow-capability-escalation` oder `--allow a,b` (`--deny` gewinnt immer); jede Capability-Entscheidung steht im Audit-Trail. Repair-Patches sind typbewusst und werden vor der Rückgabe durch erneutes Assemblieren verifiziert (`add_i` bei i64+str schlägt kein `add_f` mehr vor); undefinierte Variablen werden nur bei einem eindeutigen verifizierten Kandidaten automatisch korrigiert. Der Verifier lehnt nun statisch beweisbar ungültige Array-Indizes ab (konstanter Index + bekannte Länge, negativer Index, leeres Array); dynamische Indizes behalten die Laufzeitprüfung. Proof Certificates betten ihren Geltungsbereich/TCB ein und lehnen alte Versionen, geänderte Bytes, geänderte Capabilities, unbekannte Felder und nicht übereinstimmende Programme ab. SQLite-Ladefehler nennen jeden versuchten Kandidaten, den OS-Loader-Fehler und fehlende `sqlite3_*`-Symbole (`PMD_SQLITE_LIBRARY` fixiert eine Bibliothek). Geseedete Differential-/Fuzz-Tests vergleichen Interpreter, Oracle und Native. Ehrliche Grenzen (ausführliche Syntax, große Programme, unbewiesene Token-Einsparung, natives HTTP, Absichtsverständnis von Repair) stehen in `docs/LIMITATIONS.md`; es wird keine Token-Einsparungszahl behauptet. Binärformat 1.2, 116 Opcodes, 16 MCP-Tools unverändert.

## Differential Testing, Bounds-Evidenz, Telemetrie (1.0.16)

Differential-Testing-Engine (`pmd difftest`, 10.000 geseedete Programme gegen Oracle + natives Subset), statische Bounds-Evidenz in Proof-Zertifikaten (Konstanten- + Intervallanalyse), opt-in Telemetrie pro Instruktion (`pmd telemetry`); MCP wächst auf 18 Tools.

## Schedule-Hints und automatisches Tuning (1.0.17)

Hardware-Schedule-Hints (`schedule`-Direktive, `pmd run/build --schedule`, `PMD_SCHEDULE`) beraten zu Vektorbreite, Chunk-Größe, Worker-Zahl, Alignment, Lokalität und Fusion; Ergebnisse sind für jedes Schedule bitidentisch und das Binärformat 1.2 bleibt unverändert. `pmd autotune` misst Kandidaten in einem Zeitbudget, verifiziert jeden gegen ein skalares Oracle und cached den Gewinner pro CPU + Compiler-Version + Workload-Größe; MCP wächst auf 19 Tools.

## Versionierte Memory Ownership (1.0.18)

Versionierte Memory Ownership für eigene `vec<f64>`-Puffer im Main-Code: `own NAME vec_f64 COUNT gen KIND [PARAM]` deklariert einen Puffer, `%s = own_snapshot NAME` nimmt einen unveränderlichen Snapshot plus Generation-Token, und `%n = own_mutate %token %vec` verbraucht das lebende Token, installiert den neuen Vektor und gibt die nächste Generation zurück. Der Verifizierer verfolgt das lebende Token pro Puffer und lehnt veraltete Tokens, Alias-Konflikte, doppelte Mutation, Snapshots nach Mutation, Mutation in gezählten Schleifen, bedingte Mutation mit weiterer Mutation und Ownership in Funktionen ab; ältere Snapshots bleiben als gewöhnliche Vektoren lesbar. Die Laufzeit-Generationsprüfung wird nie deaktiviert. Keine neuen Opcodes (weiter 116), Binärformat 1.2 unverändert (eigene Puffer nutzen Arena-Deskriptor kind=1, den ältere Verifizierer fail-closed ablehnen, plus Flags-Byte im `load_arena`-Frame). `pmd ownership <file> [--json]` und das MCP-Tool `ownership` melden die Evidenz; MCP wächst auf 20 Tools.

## Erweiterte SIMD-Operatorfusion (1.0.19)

Native fusionierte Vektorketten auf x86_64 umfassen jetzt bis zu drei verkettete f64-Binops mit optionalem cmp/select_zero-Filter, endend in reduce_sum oder einem gespeicherten Vektor, plus Filter-Reduce ohne Binop und Map-Reduce mit einem Binop. Eigenständige vec cmp/select/select_zero emittieren AVX2, während der SSE2-/Skalar-Fallback unverändert bleibt, der Width-Cap weiterhin SSE2 erzwingt und fusion=off die Kettenfusion mit identischen Ergebnissen deaktiviert. Keine neuen Opcodes (116), Binärformat 1.2 unverändert, MCP weiterhin 20 Tools und 246 Tests. AArch64-NEON-Emission und Interpreter sind unverändert, und gepacktes reduce_sum reassoziert weiterhin wie bisher.
