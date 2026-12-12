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
[![Version: 1.0.5](https://img.shields.io/badge/Version-1.0.5-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Características

- 112 opcodes, un único formato de marco fijo (`.pd`, formato binario versión 1.2), verificación antes de ejecutar
- Compilador AOT nativo con cobertura completa para Linux x86_64 y AArch64, generación de código vectorial SIMD
- Pmd Web: servidor HTTP/1.1 cuyos manejadores se escriben en el propio Pmd
- Runtime personalizado de AWS Lambda, gestor de paquetes, servidores MCP y LSP, formateador y depurador por marcos
- Sin crates externos; para compilar basta Cargo

**Benchmarks y soporte de IA (1.0.5):** las mismas cargas medidas en 11 lenguajes (Pmd intérprete/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; mejor de 5 incluyendo arranque, fila de arranque mejor de 20, salidas comprobadas iguales; método, tablas y límites completos en `benchmarks/RESULTS.md`, reproducible con `python3 benchmarks/bench.py`). La VM compartida es ruidosa: las diferencias menores de ~20 % son empates, y las cifras de vector/strings varían entre ejecuciones por la contención de ancho de banda de memoria/CPU compartida. Pmd nativo es el más rápido en arranque (0.2 ms) y escaneo de arrays (1.0 ms); escritura+lectura de archivo (30.2 ms) queda justo detrás de Zig (28.7) y delante de Rust/C/C++/Go; fib (4.9 ms) pierde contra C/C++/Zig/Rust/Go y gana a Bun/Java/Node/Deno/Python; las cadenas (20.9 ms) ganan a Java/Node/Deno/Python (Rust 22.5 es empate) y pierden contra Go/C/Zig/C++/Bun; JSON (202.7 ms) gana a Go/Zig/Java/Node/Python y pierde contra Bun/Deno y los parsers Rust/C/C++ hechos a mano (no comparable — ver RESULTS.md); vector (90.7 ms) y arrays (11.7 ms) siguen detrás del grupo nativo. HTTP en una sola conexión keep-alive: Pmd `/api/hello` 9564 req/s frente a Go `net/http` 10531 (ajustado; `/health` 10201 frente a 11064, `/` 7991 frente a 11139). El verificador comprobó un programa de 100k frames en 133.7 ms. El servidor MCP expone **16 herramientas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) con diagnósticos estructurados (código de error estable, posición de frame/línea, pista de corrección), más `llms.txt`, `llms-full.txt`, `AGENTS.md` y programas ejecutables `examples/agent/` para agentes de IA.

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

**Pmd 1.0.3 — herramientas de análisis para agentes:** `pmd repair` convierte un programa roto en un diagnóstico estructurado más parches legibles por máquina, aplicando correcciones seguras (capability faltante, error tipográfico inequívoco de opcode/capability) en bucle hasta que verifica; `pmd audit` informa de las capabilities declaradas frente a las realmente usadas y cada sitio de efecto, con un veredicto de política allow/deny para CI; `pmd diff` compara dos programas por huella SHA-256 canónica (comentarios y renombres SSA invisibles), con cambios de opcode/capability/firma y marcas de riesgo de comportamiento; `pmd budget` estima frames ejecutados (bucles constantes plegados), profundidad/número de llamadas y memoria de arena frente a presupuestos del llamante. Las cuatro son también herramientas MCP (12 en total), admiten `--json` y códigos de salida para CI, y nunca ejecutan el programa analizado.

**Pmd 1.0.4 — certificados de prueba y repetición determinista:** `pmd certify` emite un certificado de prueba JSON (`pmd-proof-certificate/1`) para un programa que pasa la verificación: huella semántica, capabilities declaradas/usadas, sitios de efectos, límites de llamada y un resumen de presupuesto, sellados con un resumen SHA-256; `pmd verify-cert` vuelve a verificar el programa y recalcula cada campo de forma independiente (código de salida 1 si no es válido), de modo que un certificado no puede validar otro programa, capabilities más amplias ni límites más altos. No es una firma criptográfica: cualquiera puede certificar un programa que realmente pasa la verificación con exactamente esas capabilities. `pmd record` ejecuta un programa en el intérprete y graba cada efecto de capability (reloj, aleatorio, archivos, FFI, impresión) en orden, encadenado por hash; `pmd replay` lo vuelve a ejecutar alimentándolo con las salidas grabadas, sin leer el reloj ni el generador aleatorio, sin tocar archivos ni llamar a FFI, y sale con código 1 ante cualquier divergencia. Una grabación contiene los datos devueltos por los efectos, así que trátala como sensible. Los cuatro también son herramientas MCP (`certify`, `verify_cert`, `record`, `replay`; 16 en total).

**Pmd 1.0.5 — benchmarks ampliados y correcciones de rendimiento:** la suite creció a 11 lenguajes con una comparación HTTP contra Go `net/http`, e incluye dos rondas de optimizaciones medidas. Ronda 1: la E/S de archivo nativa lee exactamente el tamaño `fstat` con un búfer de ruta en la pila (antes: reserva de 64 KiB con duplicación, ~192 KiB de crecimiento del heap por lectura pequeña), escritura+lectura 44B x2000 nativa 81.1 ms (1.0.2, más lenta que el intérprete) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` del intérprete toman prestado el slot en vez de clonar todo el array en cada lectura, escaneo x100k intérprete 2508.5 → 17.2 ms (~146x); omisión de la comprobación de validez para operandos probados en el AOT (x86_64 + AArch64). Ronda 2: las listas de argumentos se asignan en la pila en vez del heap en cada llamada — junto con la omisión de validez, fib(27) nativo 20.4 ms (1.0.2) → 4.9 ms; el handler HTTP se llama directamente en el hilo de conexión, sin crear un hilo con pila de 256 MB ni reverificar por petición — `/api/hello` sube ~2.9x a 9564 req/s, `/` ~2.3x a 7991 req/s, cerca de los 10531/11139 de Go; el copy-on-write de arrays usa `rep movsb`; el bucle vector se desenrolla 4 pares SSE2 (8 f64/iteración) — no se afirma ganancia en los dos últimos, el ruido de la VM compartida la oculta. Por qué vector/JSON/arrays siguen detrás del grupo nativo: vector es SSE2 2-wide, no AVX2, con 4 pasadas separadas sin fusión; JSON asigna por nodo; los arrays copian en cada set. El formato binario `.pd` versión 1.2, los 112 opcodes y las 16 herramientas MCP no cambian.

## Instalación

Descarga Pmd 1.0.5 desde [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): paquetes tar para Linux x86_64 y AArch64 o el paquete Debian, verificables con `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

La versión estable actual es 1.0.5. La especificación completa está en [SPEC.md](SPEC.md) (en inglés); esta página es un resumen.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
