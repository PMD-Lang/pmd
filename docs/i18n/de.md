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

- 112 Opcodes, Verifizierer, Assembler (.pds), Interpreter, Dekompilierer
- AOT-Nativcompiler für Linux x86_64 und AArch64 (alle 112 Opcodes, SIMD-Vektorcodegen)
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

**Benchmarks und KI-Unterstützung (1.0.5):** dieselben Workloads in 11 Sprachen gemessen (Pmd Interpreter/nativ, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 inklusive Startzeit, Startzeile best of 20, Ausgaben auf Gleichheit geprüft; Methode, Tabellen und Grenzen vollständig in `benchmarks/RESULTS.md`, reproduzierbar mit `python3 benchmarks/bench.py`). Die geteilte VM ist laut: Unterschiede unter ~20% sind Gleichstand, und die Vektor-/String-Werte schwanken zwischen Läufen durch geteilte Speicherbandbreiten-/CPU-Konkurrenz. Pmd nativ ist am schnellsten bei Start (0.2 ms) und Array-Scan (1.0 ms); Datei schreiben+lesen (30.2 ms) liegt knapp hinter Zig (28.7) und vor Rust/C/C++/Go; fib (4.9 ms) verliert gegen C/C++/Zig/Rust/Go und schlägt Bun/Java/Node/Deno/Python; Strings (20.9 ms) schlagen Java/Node/Deno/Python (Rust 22.5 ist Gleichstand) und verlieren gegen Go/C/Zig/C++/Bun; JSON (202.7 ms) schlägt Go/Zig/Java/Node/Python und verliert gegen Bun/Deno sowie die handgeschriebenen Rust-/C-/C++-Parser (nicht gleichwertig — siehe RESULTS.md); Vektoren (90.7 ms) und Arrays (11.7 ms) liegen noch hinter der nativen Gruppe. HTTP über eine keep-alive-Verbindung: Pmd `/api/hello` 9564 req/s gegenüber Go `net/http` 10531 (knapp; `/health` 10201 gegenüber 11064, `/` 7991 gegenüber 11139). Der Verifier prüfte ein Programm mit 100k Frames in 133.7 ms. Der MCP-Server bietet **16 Tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) mit strukturierter Diagnose (stabiler Fehlercode, Frame-/Zeilenposition, Korrekturhinweis) plus `llms.txt`, `llms-full.txt`, `AGENTS.md` und lauffähige `examples/agent/`-Programme für KI-Agenten.

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) | 457.0 | 4.9 | 2.1 | 4.2 | 1.3 | 1.5 | 36.2 | 1.9 | 87.1 | 26.6 | 9.8 | 59.6 |
| strings x200k | 109.8 | 20.9 | 22.5 | 8.2 | 6.9 | 13.2 | 108.8 | 7.8 | 97.6 | 53.8 | 11.3 | 112.0 |
| json x200k | 490.2 | 202.7 | 61.2 | 1094.6 | 77.8 | 78.7 | 306.5 | 744.5 | 259.5 | 182.0 | 81.3 | 1328.2 |
| vector 1M f64 x10 | 142.7 | 90.7 | 11.3 | 21.7 | 16.7 | 19.1 | 94.9 | 8.8 | 110.5 | 70.9 | 27.8 | 1281.3 |
| arrays create/set/get x200k | 61.9 | 11.7 | 1.9 | 3.4 | 3.4 | 5.7 | 55.2 | 6.4 | 106.4 | 56.7 | 20.4 | 84.7 |
| arrays scan x100k | 17.2 | 1.0 | 1.1 | 2.7 | 1.4 | 2.6 | 36.1 | 1.1 | 87.0 | 41.1 | 10.0 | 39.1 |
| file write+read 44B x2000 | 38.0 | 30.2 | 31.3 | 53.2 | 34.1 | 33.1 | 127.5 | 28.7 | 118.4 | 85.7 | 37.4 | 93.9 |
| startup | 1.5 | 0.2 | 1.2 | 2.0 | 0.8 | 0.8 | 31.7 | 0.6 | 78.3 | 22.2 | 5.1 | 24.2 |

**Pmd 1.0.3 — Analyse-Tools für Agenten:** `pmd repair` verwandelt ein defektes Programm in eine strukturierte Diagnose plus maschinenlesbare Patches und wendet sichere Korrekturen (fehlende Capability, eindeutiger Opcode-/Capability-Tippfehler) in einer Schleife an, bis die Verifikation besteht; `pmd audit` meldet deklarierte gegenüber tatsächlich genutzten Capabilities und jede Effektstelle, mit Allow/Deny-Policy-Urteil für CI; `pmd diff` vergleicht zwei Programme per kanonischem SHA-256-Fingerabdruck (Kommentare und SSA-Umbenennungen sind unsichtbar), mit Opcode-/Capability-/Signaturänderungen und Verhaltensrisiko-Flags; `pmd budget` schätzt ausgeführte Frames (konstante Schleifen gefaltet), Aufruftiefe/-anzahl und Arena-Speicher gegen Caller-Budgets. Alle vier sind auch MCP-Tools (12 insgesamt), unterstützen `--json` und CI-Exit-Codes und führen das analysierte Programm nie aus.

**Pmd 1.0.4 — Beweis-Zertifikate und deterministisches Replay:** `pmd certify` stellt für ein verifiziertes Programm ein JSON-Beweis-Zertifikat (`pmd-proof-certificate/1`) aus — semantischer Fingerabdruck, deklarierte/genutzte Capabilities, Effektstellen, Aufrufgrenzen und eine Budget-Zusammenfassung, versiegelt mit einem SHA-256-Digest; `pmd verify-cert` verifiziert das Programm unabhängig erneut und berechnet jedes Feld neu (Exit-Code 1 bei Ungültigkeit), sodass ein Zertifikat kein anderes Programm, keine weiteren Capabilities und keine höheren Grenzen legitimieren kann. Es ist keine kryptografische Signatur: Jeder kann ein Programm zertifizieren, das mit genau diesen Capabilities wirklich verifiziert. `pmd record` führt ein Programm im Interpreter aus und zeichnet jeden Capability-Effekt (Uhr, Zufall, Dateien, FFI, Ausgabe) der Reihe nach mit Hash-Kette auf; `pmd replay` führt es erneut aus und speist die aufgezeichneten Ausgaben zurück, ohne Uhr oder Zufallsgenerator zu lesen, Dateien anzufassen oder FFI aufzurufen, und endet bei jeder Abweichung mit Exit-Code 1. Eine Aufzeichnung enthält die von Effekten zurückgegebenen Daten und ist daher als sensibel zu behandeln. Alle vier sind auch MCP-Tools (`certify`, `verify_cert`, `record`, `replay`; insgesamt 16).

**Pmd 1.0.5 — erweiterte Benchmarks und Performance-Korrekturen:** die Benchmark-Suite wuchs auf 11 Sprachen mit einem HTTP-Vergleich gegen Go `net/http`, und zwei Runden gemessener Optimierungen sind enthalten. Runde 1: Native Datei-I/O liest exakt die `fstat`-Größe und hält den Pfad in einem Stack-Puffer (vorher 64 KiB Reserve mit Verdopplung, ~192 KiB Heap-Wachstum pro kleinem Lesen), Datei 44B schreiben+lesen x2000 nativ 81.1 ms (1.0.2, langsamer als der Interpreter) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` des Interpreters leihen den Slot, statt bei jedem Lesen das ganze Array zu klonen, Array-Scan x100k im Interpreter 2508.5 → 17.2 ms (~146x); Weglassen der Validitätsprüfung für bewiesene Operanden im AOT (x86_64 + AArch64). Runde 2: Argumentlisten werden auf dem Stack statt auf dem Heap bei jedem Aufruf angelegt — zusammen mit dem Weglassen der Validitätsprüfung fib(27) nativ 20.4 ms (1.0.2) → 4.9 ms; der HTTP-Handler wird direkt auf dem Verbindungs-Thread aufgerufen, ohne Thread mit 256 MB Stack zu starten und ohne erneute Verifizierung pro Request — `/api/hello` steigt ~2.9x auf 9564 req/s, `/` ~2.3x auf 7991 req/s, nahe an Go 10531/11139; Array-Copy-on-Write nutzt `rep movsb`; die Vektorschleife ist 4 SSE2-Paare entrollt (8 f64/Iteration) — für die letzten beiden wird kein Gewinn behauptet, das Rauschen der geteilten VM überdeckt ihn. Warum Vektoren/JSON/Arrays noch hinter der nativen Gruppe liegen: Vektoren sind SSE2 2-wide statt AVX2 mit 4 getrennten Durchläufen ohne Fusion; JSON allokiert pro Knoten; Arrays kopieren bei jedem Set (Copy-on-Write). Das `.pd`-Binärformat Version 1.2, die 112 Opcodes und die 16 MCP-Tools sind unverändert.

## Status

Version 1.0.5 (Phase 9). Die vollständige Spezifikation ist SPEC.md (Englisch); diese Seite ist eine Zusammenfassung.

## Bekannte Grenzen

Kein eingebautes TLS (Reverse Proxy verwenden), kein HTTP/2/WebSockets, Closures mit fester Signatur fn(i64) -> i64, Paketversionen exakt gepinnt, Registries sind Verzeichnisse (noch kein gehosteter Dienst).

Vollständige Dokumentation: SPEC.md und README.md im Repository-Root.

Hinweis: maschinell übersetzte Zusammenfassung, noch ohne muttersprachliches Review.
