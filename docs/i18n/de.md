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

**Benchmarks und KI-Unterstützung:** gemessener Vergleich nativ vs. Interpreter (best of 5, inklusive Startzeit; Methode und Grenzen vollständig in `benchmarks/RESULTS.md`, reproduzierbar mit `python3 benchmarks/bench.py`): fib(27) **22,4x**, Strings **10,7x**, JSON **2,1x**, Vektoren **1,8x**, und nativ **verliert** bei Datei-I/O (**0,4x**); Pmd Web lieferte `/api/hello` mit **2.948 req/s**, und der Verifier prüfte ein Programm mit 100k Frames in **246 ms**. Der MCP-Server bietet jetzt **16 Tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) mit strukturierter Diagnose (stabiler Fehlercode, Frame-/Zeilenposition, Korrekturhinweis) plus `llms.txt`, `llms-full.txt`, `AGENTS.md` und lauffähigen `examples/agent/`-Programmen für KI-Agenten.

**Pmd 1.0.3 — Analyse-Tools für Agenten:** `pmd repair` verwandelt ein defektes Programm in eine strukturierte Diagnose plus maschinenlesbare Patches und wendet sichere Korrekturen (fehlende Capability, eindeutiger Opcode-/Capability-Tippfehler) in einer Schleife an, bis die Verifikation besteht; `pmd audit` meldet deklarierte gegenüber tatsächlich genutzten Capabilities und jede Effektstelle, mit Allow/Deny-Policy-Urteil für CI; `pmd diff` vergleicht zwei Programme per kanonischem SHA-256-Fingerabdruck (Kommentare und SSA-Umbenennungen sind unsichtbar), mit Opcode-/Capability-/Signaturänderungen und Verhaltensrisiko-Flags; `pmd budget` schätzt ausgeführte Frames (konstante Schleifen gefaltet), Aufruftiefe/-anzahl und Arena-Speicher gegen Caller-Budgets. Alle vier sind auch MCP-Tools (12 insgesamt), unterstützen `--json` und CI-Exit-Codes und führen das analysierte Programm nie aus.

**Pmd 1.0.4 — Beweis-Zertifikate und deterministisches Replay:** `pmd certify` stellt für ein verifiziertes Programm ein JSON-Beweis-Zertifikat (`pmd-proof-certificate/1`) aus — semantischer Fingerabdruck, deklarierte/genutzte Capabilities, Effektstellen, Aufrufgrenzen und eine Budget-Zusammenfassung, versiegelt mit einem SHA-256-Digest; `pmd verify-cert` verifiziert das Programm unabhängig erneut und berechnet jedes Feld neu (Exit-Code 1 bei Ungültigkeit), sodass ein Zertifikat kein anderes Programm, keine weiteren Capabilities und keine höheren Grenzen legitimieren kann. Es ist keine kryptografische Signatur: Jeder kann ein Programm zertifizieren, das mit genau diesen Capabilities wirklich verifiziert. `pmd record` führt ein Programm im Interpreter aus und zeichnet jeden Capability-Effekt (Uhr, Zufall, Dateien, FFI, Ausgabe) der Reihe nach mit Hash-Kette auf; `pmd replay` führt es erneut aus und speist die aufgezeichneten Ausgaben zurück, ohne Uhr oder Zufallsgenerator zu lesen, Dateien anzufassen oder FFI aufzurufen, und endet bei jeder Abweichung mit Exit-Code 1. Eine Aufzeichnung enthält die von Effekten zurückgegebenen Daten und ist daher als sensibel zu behandeln. Alle vier sind auch MCP-Tools (`certify`, `verify_cert`, `record`, `replay`; insgesamt 16).

## Status

Version 1.0.4 (Phase 9). Die vollständige Spezifikation ist SPEC.md (Englisch); diese Seite ist eine Zusammenfassung.

## Bekannte Grenzen

Kein eingebautes TLS (Reverse Proxy verwenden), kein HTTP/2/WebSockets, Closures mit fester Signatur fn(i64) -> i64, Paketversionen exakt gepinnt, Registries sind Verzeichnisse (noch kein gehosteter Dienst).

Vollständige Dokumentation: SPEC.md und README.md im Repository-Root.

Hinweis: maschinell übersetzte Zusammenfassung, noch ohne muttersprachliches Review.
