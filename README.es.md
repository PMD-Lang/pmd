<p align="center">
  <img src="assets/pmd-banner-dark.png" alt="Pmd Language" width="100%">
</p>

# Pmd (`.pd`) — Un lenguaje de programación binario de 128 bits para agentes de IA

**Pmd es un lenguaje de programación binario diseñado para que los agentes de IA lo escriban, lo verifiquen y lo ejecuten.** Los programas son grafos de marcos de instrucciones fijos de 16 bytes. Un verificador estático comprueba la estructura, los límites, los tipos, los límites de llamadas y los permisos de capacidad antes de ejecutar, y la forma de ensamblador simbólico (`.pds`) mantiene los programas legibles para humanos y agentes.

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](./LICENSE-MIT)
[![Version: 1.0.1](https://img.shields.io/badge/Version-1.0.1-informational.svg)](https://github.com/PMD-Lang/pmd/releases)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Características

- 112 opcodes, un único formato de marco fijo (`.pd` v1.2), verificación antes de ejecutar
- Compilador AOT nativo con cobertura completa para Linux x86_64 y AArch64, generación de código vectorial SIMD
- Pmd Web: servidor HTTP/1.1 cuyos manejadores se escriben en el propio Pmd
- Runtime personalizado de AWS Lambda, gestor de paquetes, servidores MCP y LSP, formateador y depurador por marcos
- Sin crates externos; para compilar basta Cargo

## Instalación

Descarga Pmd 1.0.1 desde [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): paquetes tar para Linux x86_64 y AArch64 o el paquete Debian, verificables con `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

La versión estable actual es 1.0.1. La especificación completa está en [SPEC.md](SPEC.md) (en inglés); esta página es un resumen.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
