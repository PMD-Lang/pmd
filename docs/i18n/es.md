# Pmd — Español (summary)

Pmd es un lenguaje de programación binario de frames fijos para agentes de IA, diseñado e implementado desde cero. Los programas son grafos de frames de instrucción de 16 bytes; un verificador estático comprueba el orden SSA, los límites, los carriles de tipos, las firmas de funciones, los límites de llamada y las capacidades concedidas antes de ejecutar.

## Instalación

Desde un tarball de release, un paquete .deb o compilando el código fuente con Cargo (sin crates externos).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Características

- 116 opcodes, verificador, ensamblador (.pds), intérprete, descompilador
- Compilador AOT nativo para Linux x86_64 y AArch64 (los 116 opcodes, generación vectorial SIMD)
- Pmd Web: servidor HTTP/1.1 cuyo handler está escrito en el propio Pmd (keep-alive, chunked, gzip)
- Gestor de paquetes: dependencias por ruta, registro-directorio y git, con lockfile de checksums
- Servidor MCP (tools/resources/prompts), LSP (completado/hover/definición), depurador por frames
- **Extensiones para agentes de IA** — plugin de Claude Code + marketplace autoalojado (`claude plugin marketplace add PMD-Lang/pmd`), plugin/skill de Codex, reglas de Cursor, extensión de VS Code (`.vsix`, con cliente LSP y proveedor MCP), extensión de Gemini CLI, reglas de Cline y el skill portable `skills/pmd/`; configuración MCP siempre `command: "pmd"` + `args: ["mcp"]`, herramientas con annotations que distinguen análisis de solo lectura y ejecución. Guía: `docs/AGENT_EXTENSIONS.md`.
- Runtime personalizado de AWS Lambda

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks y soporte de IA:** las mismas cargas medidas en 11 lenguajes (Pmd intérprete/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; mejor de 5 incluyendo arranque, fila de arranque mejor de 20, salidas comprobadas iguales; método, tablas y límites completos en `benchmarks/RESULTS.md`, reproducible con `python3 benchmarks/bench.py`). Esta medición corrió en un host compartido distinto y más ocupado (AMD EPYC 9D64) que el registro, así que las cifras absolutas no son directamente comparables entre versiones; `benchmarks/RESULTS.md` también registra mediciones antes/después de la misma sesión. (Details: CHANGELOG.md.)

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

**Pmd 1.0.3 — herramientas de análisis para agentes:** `pmd repair` convierte un programa roto en un diagnóstico estructurado más parches legibles por máquina, aplicando correcciones seguras (capability faltante, error tipográfico inequívoco de opcode/capability) en bucle hasta que verifica; `pmd audit` informa de las capabilities declaradas frente a las realmente usadas y cada sitio de efecto, con un veredicto de política allow/deny para CI; `pmd diff` compara dos programas por huella SHA-256 canónica (comentarios y renombres SSA invisibles), con cambios de opcode/capability/firma y marcas de riesgo de comportamiento; `pmd budget` estima frames ejecutados (bucles constantes plegados), profundidad/número de llamadas y memoria de arena frente a presupuestos del llamante. Las cuatro son también herramientas MCP (12 en total), admiten `--json` y códigos de salida para CI, y nunca ejecutan el programa analizado. (Details: CHANGELOG.md.)

**Pmd 1.0.4 — certificados de prueba y repetición determinista:** `pmd certify` emite un certificado de prueba JSON (`pmd-proof-certificate/1`) para un programa que pasa la verificación: huella semántica, capabilities declaradas/usadas, sitios de efectos, límites de llamada y un resumen de presupuesto, sellados con un resumen SHA-256; `pmd verify-cert` vuelve a verificar el programa y recalcula cada campo de forma independiente (código de salida 1 si no es válido), de modo que un certificado no puede validar otro programa, capabilities más amplias ni límites más altos. No es una firma criptográfica: cualquiera puede certificar un programa que realmente pasa la verificación con exactamente esas capabilities. (Details: CHANGELOG.md.)

**Pmd 1.0.5 — benchmarks ampliados y correcciones de rendimiento:** la suite creció a 11 lenguajes con una comparación HTTP contra Go `net/http`, e incluye dos rondas de optimizaciones medidas. Ronda 1: la E/S de archivo nativa lee exactamente el tamaño `fstat` con un búfer de ruta en la pila (antes: reserva de 64 KiB con duplicación, ~192 KiB de crecimiento del heap por lectura pequeña), escritura+lectura 44B x2000 nativa 81.1 ms (1.0.2, más lenta que el intérprete) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` del intérprete toman prestado el slot en vez de clonar todo el array en cada lectura, escaneo x100k intérprete 2508.5 → 17.2 ms (~146x); omisión de la comprobación de validez para operandos probados en el AOT (x86_64 + AArch64). (Details: CHANGELOG.md.)

**Pmd 1.0.6 — rendimiento de vector, JSON y arrays pequeños:** dispatch AVX2 en tiempo de ejecución (CPUID/OSXSAVE/XCR0) con fallback SSE2 y cadena binop/binop/cmp/select_zero/reduce_sum fusionada (un bucle, sin vectores intermedios; NEON en AArch64): vector nativo 220.5 → 7.8 ms en la misma sesión, el más rápido de la tabla de 11 lenguajes con 7.5 ms. JSON recibió slices de cadenas zero-copy, stringify por chunks, ruta rápida de enteros y profundidad almacenada O(1) en el runtime nativo, más valores compartidos con Arc y movimiento de fuente muerta en el intérprete (JSON intérprete 575.8 → ~290 ms misma sesión). (Details: CHANGELOG.md.)

**Pmd 1.0.7 — backends Windows/macOS, SQLite, WebSocket y TLS:** `pmd build --target windows-x86_64` genera un ejecutable de consola PE32+ (imports de kernel32: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) y `--target macos-arm64` un ejecutable Mach-O arm64 (libSystem `_mmap`/`_write`/`_exit`, firma ad hoc). Ambos cubren en 1.0.7 solo el subconjunto inline de 59 opcodes; los opcodes de operaciones del host (cadenas, JSON, archivos, FFI, SQLite, `print_str`/`print_f`) se rechazan por nombre, así que aún no es paridad completa Windows/macOS: Linux x86_64/AArch64 siguen siendo los destinos completos de 116 opcodes. (Details: CHANGELOG.md.)

**Pmd 1.0.12 — rendimiento nativo:** la generación x86_64 cuenta el presupuesto de pasos hacia abajo, cachea el resultado anterior en rax, pliega const_i64 a inmediatos, rellena arreglos scratch pequeños con SSE e inlinea const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (errores por el runtime embebido). Misma sesión, best-of-9 con arranque: fib(27) 5,14→3,57 ms, strings x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, arreglos pequeños x200k 7,34→1,75 ms (VM compartida, ruido). Formato binario 1.2, 116 opcodes, 16 herramientas MCP sin cambios.

## Estado

Versión 1.0.28 (fase 9). La especificación completa es SPEC.md (inglés); esta página es un resumen.

## Límites conocidos

Sin TLS integrado (usa un proxy inverso), sin HTTP/2/WebSocket, closures con firma fija fn(i64) -> i64, versiones de paquetes fijadas exactamente, registros como directorios (aún sin servicio alojado).

Documentación completa: SPEC.md y README.md en la raíz del repositorio.

Nota: resumen traducido automáticamente, aún sin revisión nativa.

## Posicionamiento

Pmd apunta al segmento AI-native secure execution runtime: las personas fijan requisitos y límites, el agente emite el programa, el verificador comprueba antes de ejecutar y las capabilities limitan los efectos. Comparación honesta con WebAssembly/eBPF/LLVM IR/PCC y límites del verificador en `docs/POSITIONING.md`. Arnés de agente y benchmark justo: `benchmarks/agent_harness.py` y `benchmarks/fair_vector.py`; el agente simulado solo valida el pipeline, no un modelo.

## Proof pack

`docs/PROOF_PACK.md` registra la comprobación reproducible de extremo a extremo: compilación desde código limpio, sitio servido por Pmd, API Pmd + SQLite (`examples/proof_pack/`) y prueba de carga HTTP real (`benchmarks/proof_pack.py`, 2000 solicitudes, concurrencia 16, cero errores el 2026-12-12 en una VM compartida).

## Correcciones de Windows, `.well-known` y rendimiento

El escritor PE de Windows ahora emite el byte SIB para los locales `[rsp+disp]` de su ayudante `write_all` (sin él, el desplazamiento se decodificaba como un SIB falso), la prueba factorial del subconjunto core define `%one` antes del salto y verifica la salida del intérprete en cada host, y el intérprete carga SQLite en Windows vía `LoadLibraryA` (`winsqlite3.dll`, luego `sqlite3.dll`; una biblioteca ausente sigue siendo el error con nombre `libsqlite3 not found`). `pmd serve` sirve un primer segmento de ruta exactamente igual a `.well-known` (p. ej. `/.well-known/mcp.json`); todos los demás segmentos con punto siguen en 403. El intérprete ya no asigna nombre de segmento/entrada de pila de llamadas ni búfer de slots por llamada, indexa su caché dead-source por segmento y hace peek de operandos de cadena/JSON/vector en vez de clonarlos; el código nativo x86_64 omite materializar valores `const_i64` cuyos usos se pliegan todos a inmediatos y cachea el puntero de la lista de argumentos en rax a través de `arg`/`arg_push`/`call`. Formato binario 1.2, 116 opcodes, 16 herramientas MCP sin cambios. La ejecución nativa en Windows aún debe confirmarla el trabajo CI windows-2025.

## Correcciones de la revisión técnica

Repair nunca añade una capability por defecto: apruebe con `--allow-capability-escalation` o `--allow a,b` (`--deny` siempre gana); cada decisión de capability queda en el registro de auditoría. Los parches de repair son conscientes de los tipos y se verifican reensamblando antes de devolverlos (`add_i` con i64+str ya no sugiere `add_f`); las variables no definidas solo se corrigen automáticamente con un candidato único y verificado. El verificador ahora rechaza índices de arreglo estáticamente probados fuera de rango (índice constante + longitud conocida, índice negativo, arreglo vacío); los índices dinámicos conservan la comprobación en tiempo de ejecución. Los certificados de prueba incorporan su alcance/TCB y rechazan versiones antiguas, bytes modificados, capabilities cambiadas, campos desconocidos y programas que no coinciden. Los fallos de carga de SQLite nombran cada candidato probado, el error del cargador del sistema y cualquier símbolo `sqlite3_*` ausente (`PMD_SQLITE_LIBRARY` fija una biblioteca). Pruebas diferenciales/fuzz con semilla comparan intérprete, oracle y nativo. Los límites honestos (sintaxis verbosa, programas grandes, ahorro de tokens no probado, HTTP nativo, comprensión de la intención en repair) están en `docs/LIMITATIONS.md`; no se afirma ninguna cifra de ahorro de tokens. Formato binario 1.2, 116 opcodes, 16 herramientas MCP sin cambios.

## Pruebas diferenciales, evidencia de límites, telemetría

Motor de pruebas diferenciales (`pmd difftest`, 10.000 programas con semilla contra oráculo + subconjunto nativo), evidencia estática de límites en certificados (análisis de constantes e intervalos), telemetría por instrucción opt-in (`pmd telemetry`); MCP crece a 18 herramientas.

## Propiedad de memoria versionada

Propiedad de memoria versionada para búferes `vec<f64>` propios en el código principal: `own NAME vec_f64 COUNT gen KIND [PARAM]` declara un búfer, `%s = own_snapshot NAME` toma una instantánea inmutable con token de generación, y `%n = own_mutate %token %vec` consume el token vivo, instala el vector nuevo y devuelve la siguiente generación. El verificador sigue el token vivo de cada búfer y rechaza tokens obsoletos, conflictos de alias, doble mutación, instantáneas tras mutación, mutación en bucles contados, mutación condicional seguida de otra mutación y propiedad dentro de funciones; las instantáneas antiguas siguen legibles como vectores ordinarios. La comprobación de generación en tiempo de ejecución nunca se desactiva. Sin opcodes nuevos (siguen 116) y formato binario 1.2 sin cambios (los búferes propios usan descriptor de arena kind=1, que los verificadores antiguos rechazan fail-closed, más un byte de flags en el frame `load_arena`). `pmd ownership <file> [--json]` y la herramienta MCP `ownership` informan la evidencia; MCP crece a 20 herramientas.

## Fusión de operadores SIMD ampliada

Las cadenas vectoriales fusionadas nativas x86_64 ahora cubren hasta tres binops f64 encadenados con un filtro cmp/select_zero opcional, terminando en reduce_sum o un vector almacenado, además de filter-reduce simple y map-reduce de un binop. Los vec cmp/select/select_zero independientes emiten AVX2, mientras que el respaldo SSE2/escalar no cambia, el width cap sigue forzando SSE2 y fusion=off desactiva la fusión de cadenas con resultados idénticos. Sin opcodes nuevos (116), formato binario 1.2 sin cambios, MCP sigue con 20 herramientas y hay 246 pruebas. La emisión AArch64 NEON y el intérprete no cambian, y el reduce_sum empaquetado sigue reasociando como antes.

## Asignación de registros por barrido lineal

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
