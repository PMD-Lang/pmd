# Pmd — Deutsch

![Pmd](assets/pmd-mark.svg)

Pmd ist eine binäre Programmiersprache mit festen Frames für KI-Agenten, von Grund auf entworfen und implementiert. Programme sind Graphen aus 16-Byte-Instruktionsframes; ein statischer Verifizierer prüft SSA-Reihenfolge, Grenzen, Typ-Lanes, Funktionssignaturen, Aufruflimits und Capability-Grants vor jeder Ausführung.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Installation

Aus einem Release-Tarball, einem .deb-Paket oder per Cargo aus dem Quellcode (keine externen Crates).

```sh
# release tarball / .deb: see GitHub Releases (PMD-Lang/pmd)
./install.sh            # from an unpacked tarball (default prefix ~/.local)
cargo build --release   # or build from source
```

## Schnellstart

```sh
./target/release/pmd new myapp
./target/release/pmd run examples/functions.pds
./target/release/pmd build examples/functions.pds --target x86_64 -o functions
./functions
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/
./target/release/pmd mcp                # MCP server over stdio
cargo test
```

## Funktionen

- 112 Opcodes, Verifizierer, Assembler (.pds), Interpreter, Dekompilierer
- AOT-Nativcompiler für Linux x86_64 und AArch64 (alle 112 Opcodes, SIMD-Vektorcodegen)
- Pmd Web: HTTP/1.1-Server, dessen Handler in Pmd selbst geschrieben ist (Keep-Alive, Chunked, Gzip)
- Paketmanager: Pfad-, Registry-Verzeichnis- und Git-Abhängigkeiten mit Checksum-Lockfile
- MCP-Server (Tools/Resources/Prompts), LSP (Completion/Hover/Definition), Frame-Debugger
- AWS-Lambda-Custom-Runtime

## Status

Version 0.9.0 (Phase 9). Die vollständige Spezifikation ist SPEC.md (Englisch); diese Seite ist eine Zusammenfassung.

## Bekannte Grenzen

Kein eingebautes TLS (Reverse Proxy verwenden), kein HTTP/2/WebSockets, Closures mit fester Signatur fn(i64) -> i64, Paketversionen exakt gepinnt, Registries sind Verzeichnisse (noch kein gehosteter Dienst).

Vollständige Dokumentation: SPEC.md und README.md im Repository-Root.

Hinweis: maschinell übersetzte Zusammenfassung, noch ohne muttersprachliches Review.
