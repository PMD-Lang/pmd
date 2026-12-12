[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Un lenguaje de programación binario de 128 bits para agentes de IA

**Pmd es un lenguaje de programación binario diseñado para que los agentes de IA lo escriban, lo verifiquen y lo ejecuten.** Los programas son grafos de marcos de instrucciones fijos de 16 bytes. Un verificador estático comprueba la estructura, los límites, los tipos, los límites de llamadas y los permisos de capacidad antes de ejecutar, y la forma de ensamblador simbólico (`.pds`) mantiene los programas legibles para humanos y agentes.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.2](https://img.shields.io/badge/Version-1.0.2-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Características

- 112 opcodes, un único formato de marco fijo (`.pd` v1.2), verificación antes de ejecutar
- Compilador AOT nativo con cobertura completa para Linux x86_64 y AArch64, generación de código vectorial SIMD
- Pmd Web: servidor HTTP/1.1 cuyos manejadores se escriben en el propio Pmd
- Runtime personalizado de AWS Lambda, gestor de paquetes, servidores MCP y LSP, formateador y depurador por marcos
- Sin crates externos; para compilar basta Cargo

**Pmd 1.0.2 — benchmarks y soporte de IA:** comparación medida nativo vs intérprete (mejor de 5 ejecuciones, arranque incluido; método y límites completos en `benchmarks/RESULTS.md`, reproducible con `python3 benchmarks/bench.py`): fib(27) **22,4x**, cadenas **10,7x**, JSON **2,1x**, vectores **1,8x**, y el nativo **pierde** en E/S de archivos (**0,4x**); Pmd Web sirvió `/api/hello` a **2.948 req/s** y el verificador comprobó un programa de 100k frames en **246 ms**. El servidor MCP ahora expone **8 herramientas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`) con diagnósticos estructurados (código de error estable, posición de frame/línea, consejo de corrección), además de `llms.txt`, `llms-full.txt`, `AGENTS.md` y ejemplos ejecutables en `examples/agent/` para agentes de IA.

## Instalación

Descarga Pmd 1.0.2 desde [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): paquetes tar para Linux x86_64 y AArch64 o el paquete Debian, verificables con `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

La versión estable actual es 1.0.2. La especificación completa está en [SPEC.md](SPEC.md) (en inglés); esta página es un resumen.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
