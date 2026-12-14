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
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Características

- 116 opcodes, un único formato de marco fijo (`.pd`, formato binario versión 1.2), verificación antes de ejecutar
- Compilador AOT nativo con cobertura completa para Linux x86_64 y AArch64, generación de código vectorial SIMD
- Pmd Web: servidor HTTP/1.1 cuyos manejadores se escriben en el propio Pmd
- Runtime personalizado de AWS Lambda, gestor de paquetes, servidores MCP y LSP, formateador y depurador por marcos
- **Extensiones para agentes de IA** — plugin de Claude Code + marketplace autoalojado (`claude plugin marketplace add PMD-Lang/pmd`), plugin/skill de Codex, reglas de Cursor, extensión de VS Code (`.vsix`, con cliente LSP y proveedor MCP), extensión de Gemini CLI, reglas de Cline y el skill portable `skills/pmd/`; configuración MCP siempre `command: "pmd"` + `args: ["mcp"]`, herramientas con annotations que distinguen análisis de solo lectura y ejecución. Guía: `docs/AGENT_EXTENSIONS.md`.
- Sin crates externos; para compilar basta Cargo
- **Fusión de operadores SIMD ampliada** — las cadenas vectoriales fusionadas nativas x86_64 ahora cubren hasta tres binops f64 encadenados con un filtro cmp/select_zero opcional, terminando en reduce_sum o un vector almacenado, además de filter-reduce simple y map-reduce de un binop; los vec cmp/select/select_zero independientes emiten AVX2 (respaldo SSE2/escalar sin cambios, el width cap sigue forzando SSE2, fusion=off desactiva la fusión de cadenas con resultados idénticos). Sin opcodes nuevos (116), formato binario 1.2 sin cambios, MCP sigue con 20 herramientas, 246 pruebas. La emisión AArch64 NEON y el intérprete no cambian; el reduce_sum empaquetado sigue reasociando como antes.
- **Asignación de registros por barrido lineal** — el AOT nativo x86_64 asigna valores escalares i64/bool/f64 a r8..r11 mediante barrido lineal de intervalos vivos SSA; la ranura de frame sigue siendo el spill home, los intervalos terminan en llamadas/fusiones/bucles, `PMD_REGALLOC=off` restaura la emisión frame-slot pura. AArch64 e intérprete sin cambios. Sin opcodes nuevos (116), formato binario 1.2 sin cambios, MCP sigue con 20 herramientas, 251 pruebas.
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **Verificación formal de solidez** — un fragmento central de 21 opcodes i64/bool lleva un objeto de prueba de derivación de tipos que un verificador independiente vuelve a derivar desde el programa; las pruebas falsificadas, editadas, reselladas o de otro programa se rechazan. Teorema `core-soundness/1`: la evaluación en la semántica de referencia nunca se atasca — termina normalmente o con un error definido (desbordamiento, división por cero, profundidad de llamada, presupuesto de llamadas) dentro de `(call_budget + 1) * frames` pasos. Se exige definición/dominancia; los otros 95 opcodes, la generación de código AOT nativa y la seguridad de memoria del host quedan explícitamente fuera (`docs/FORMAL.md`). Mediante `pmd formal`, la herramienta MCP `formal` y `formalEvidence` en los certificados. Sin opcodes nuevos (116), formato binario 1.2 sin cambios, MCP crece a 22 herramientas, 273 pruebas.
- **Ejecución columnar** — un motor de columnas tipadas en el host convierte datos por filas (array JSON de objetos, la forma de `sqlite_query`, o buffers arena/owned de un programa) en columnas f64/i64/bool/cadenas con diccionario, con bitmaps de validez y metadatos zone-map por bloque; un filtro de comparación más un agregado `count`/`sum`/`min`/`max`/`avg` se ejecuta en lotes de 1024 filas con salto de bloques, vía `pmd columnar` y la herramienta MCP `columnar`. Los nulos nunca coinciden con un filtro y los agregados los saltan; sumas bit-idénticas al escaneo por filas; `PMD_COLUMNAR=off` es ese fallback por filas. La conversión cuesta tiempo real: con 1M de filas una sola consulta sobre datos nuevos pierde frente al escaneo por filas (ratio de primera consulta ~0,19x) y la tabla se amortiza tras unas 5 consultas repetidas. Sin opcodes nuevos (116), formato binario 1.2 sin cambios, MCP crece a 21 herramientas, 265 pruebas.
- **Salto de bloques ZoneMap** — el intérprete cachea metadatos min/max por bloque para buffers arena/owned `vec<f64>` (por generación de propiedad) y salta bloques que no pueden coincidir con el patrón cmp+select_zero+reduce_sum o cmp+reduce_count; resultados bit-idénticos, `PMD_ZONEMAP=off` lo desactiva, `pmd zonemap` informa los metadatos. También una compilación Linux glibc dinámica junto a la musl estática (musl no puede dlopen, SQLite/FFI/TLS del intérprete necesita glibc/.deb) y corrección de un panic del compilador nativo con main vacío. Sin opcodes nuevos (116), formato binario 1.2 sin cambios, MCP sigue con 20 herramientas, 258 pruebas.

**Benchmarks y soporte de IA:** las mismas cargas medidas en 11 lenguajes (Pmd intérprete/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; mejor de 5 incluyendo arranque, fila de arranque mejor de 20, salidas comprobadas iguales; método, tablas y límites completos en `benchmarks/RESULTS.md`, reproducible con `python3 benchmarks/bench.py`). Esta medición corrió en un host compartido distinto y más ocupado (AMD EPYC 9D64) que el registro, así que las cifras absolutas no son directamente comparables entre versiones; `benchmarks/RESULTS.md` también registra mediciones antes/después de la misma sesión. Las diferencias menores de ~20 % son empates. Pmd nativo es el más rápido en vector (7.5 ms), arranque (0.6 ms) y escaneo de arrays (1.3 ms), y empata con Zig en escritura+lectura de archivo (93.6 frente a 94.0 ms); fib (8.0 ms) pierde contra C/C++/Zig/Rust/Go y gana a Bun/Java/Node/Deno/Python; las cadenas (18.8 ms) pierden contra Go/C/Zig/Bun y ganan a Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) gana a Go/Zig/Java/Node/Deno/Python y pierde contra Bun y los parsers Rust/C/C++ hechos a mano (no comparable — ver RESULTS.md); arrays (7.1 ms) pierden contra Rust/Go/C/Zig. HTTP en una sola conexión keep-alive: Pmd `/api/hello` 4964 req/s frente a Go `net/http` 4893 (`/health` 5790 frente a 4996, `/` 3713 frente a 4649). El verificador comprobó un programa de 100k frames en 171.4 ms. El servidor MCP expone **22 herramientas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`) con diagnósticos estructurados (código de error estable, posición de frame/línea, pista de corrección), más `llms.txt`, `llms-full.txt`, `AGENTS.md` y programas ejecutables `examples/agent/` para agentes de IA.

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

## Historial de versiones

| Versión | Novedades principales |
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
| 1.0.19 | Fusión de operadores SIMD ampliada: cadenas fusionadas nativas x86_64 de hasta tres binops con filtro cmp/select_zero opcional terminando en reduce_sum o un resultado vectorial, filter-reduce simple, map-reduce, cmp/select/select_zero independientes en AVX2; corrección de -0.0 en la cola fusionada; sin opcodes nuevos, formato binario 1.2 sin cambios, MCP 20 herramientas, 246 pruebas. |
| 1.0.18 | Propiedad de memoria versionada para búferes `vec<f64>` propios (`own`/`own_snapshot`/`own_mutate`, tokens de generación verificados estáticamente, comprobación de generación en tiempo de ejecución siempre activa; solo código principal, sin opcodes nuevos, formato binario 1.2 sin cambios, `pmd ownership`); MCP crece a 20 herramientas. |
| 1.0.17 | Sugerencias de planificación de hardware (directiva `schedule`, `--schedule`, `PMD_SCHEDULE`; solo asesoramiento, resultados bit a bit idénticos, formato binario 1.2 sin cambios) y ajuste automático de hardware (`pmd autotune`, candidatos verificados, caché por CPU); MCP crece a 19 herramientas. |
| 1.0.16 | Motor de pruebas diferenciales (`pmd difftest`, 10.000 programas con semilla contra oráculo + subconjunto nativo), evidencia estática de límites en certificados (análisis de constantes e intervalos), telemetría por instrucción opt-in (`pmd telemetry`); MCP crece a 18 herramientas. |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Correcciones de Windows (codificación SIB en PE, SQLite vía winsqlite3.dll), servicio estático `.well-known`, rendimiento del intérprete/nativo. |
| 1.0.13 | Proof pack: compilación desde código limpio, sitio servido por Pmd, API Pmd + SQLite, prueba de carga HTTP registrada; correcciones de CI macOS/Windows. |
| 1.0.12 | Rendimiento nativo: generación x86_64 y operaciones de cadenas/JSON en línea; fib, cadenas, JSON y arreglos pequeños más rápidos en la misma sesión de medición. |
| 1.0.11 | Arnés de benchmark para agentes de IA (50 tareas), benchmark vector justo y documento de posicionamiento. |
| 1.0.10 | Correcciones multiplataforma: biblioteca FFI por plataforma en las pruebas, escape de rutas Windows en el `.pds` generado, etiquetas de versión en la documentación. |
| 1.0.9 | Corrección HTTP en macOS (sockets bloqueantes); FFI en Windows; `bootstrap.cmd` de Lambda para Windows. |
| 1.0.8 | Corrección de CI: clippy limpio en ARM/macOS/Windows (ayudantes de prueba x86_64-Linux tras cfg). |
| 1.0.7 | Backends Windows/macOS (núcleo de 59 opcodes), opcodes SQLite (116 en total), eco WebSocket, terminación TLS. |
| | Rendimiento de vector/JSON/arreglos pequeños: dispatch AVX2 y fusión de bucles, cadenas JSON zero-copy, arreglos en el sitio. |
|  | Benchmarks en 11 lenguajes y comparación HTTP con Go; correcciones de rendimiento de archivos, escaneo de arreglos y fib. |
| 1.0.4 | Certificados de prueba (`certify`/`verify-cert`) y record/replay determinista; MCP crece a 16 herramientas. |
| 1.0.3 | Herramientas de análisis para agentes: `repair`, `audit`, `diff`, `budget` (CLI + MCP). |

Detalles completos de cada versión: [CHANGELOG.md](./CHANGELOG.md).

## Instalación

Descarga Pmd 1.0.28 desde [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): paquetes tar para Linux x86_64 y AArch64 o el paquete Debian, verificables con `SHA256SUMS`.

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


La versión estable actual es 1.0.28. La especificación completa está en [SPEC.md](SPEC.md) (en inglés); esta página es un resumen.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
