# Pmd — Español

![Pmd](assets/pmd-mark.svg)

Pmd es un lenguaje de programación binario de frames fijos para agentes de IA, diseñado e implementado desde cero. Los programas son grafos de frames de instrucción de 16 bytes; un verificador estático comprueba el orden SSA, los límites, los carriles de tipos, las firmas de funciones, los límites de llamada y las capacidades concedidas antes de ejecutar.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Instalación

Desde un tarball de release, un paquete .deb o compilando el código fuente con Cargo (sin crates externos).

```sh
# release tarball / .deb: see GitHub Releases (PMD-Lang/pmd)
./install.sh            # from an unpacked tarball (default prefix ~/.local)
cargo build --release   # or build from source
```

## Inicio rápido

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

## Características

- 112 opcodes, verificador, ensamblador (.pds), intérprete, descompilador
- Compilador AOT nativo para Linux x86_64 y AArch64 (los 112 opcodes, generación vectorial SIMD)
- Pmd Web: servidor HTTP/1.1 cuyo handler está escrito en el propio Pmd (keep-alive, chunked, gzip)
- Gestor de paquetes: dependencias por ruta, registro-directorio y git, con lockfile de checksums
- Servidor MCP (tools/resources/prompts), LSP (completado/hover/definición), depurador por frames
- Runtime personalizado de AWS Lambda

## Estado

Versión 0.9.0 (fase 9). La especificación completa es SPEC.md (inglés); esta página es un resumen.

## Límites conocidos

Sin TLS integrado (usa un proxy inverso), sin HTTP/2/WebSocket, closures con firma fija fn(i64) -> i64, versiones de paquetes fijadas exactamente, registros como directorios (aún sin servicio alojado).

Documentación completa: SPEC.md y README.md en la raíz del repositorio.

Nota: resumen traducido automáticamente, aún sin revisión nativa.
