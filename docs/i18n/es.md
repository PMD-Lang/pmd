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
- Runtime personalizado de AWS Lambda

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks y soporte de IA (1.0.6):** las mismas cargas medidas en 11 lenguajes (Pmd intérprete/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; mejor de 5 incluyendo arranque, fila de arranque mejor de 20, salidas comprobadas iguales; método, tablas y límites completos en `benchmarks/RESULTS.md`, reproducible con `python3 benchmarks/bench.py`). Esta medición corrió en un host compartido distinto y más ocupado (AMD EPYC 9D64) que el registro 1.0.6, así que las cifras absolutas no son directamente comparables entre versiones; `benchmarks/RESULTS.md` también registra mediciones antes/después de la misma sesión. Las diferencias menores de ~20 % son empates. Pmd nativo es el más rápido en vector (7.5 ms), arranque (0.6 ms) y escaneo de arrays (1.3 ms), y empata con Zig en escritura+lectura de archivo (93.6 frente a 94.0 ms); fib (8.0 ms) pierde contra C/C++/Zig/Rust/Go y gana a Bun/Java/Node/Deno/Python; las cadenas (18.8 ms) pierden contra Go/C/Zig/Bun y ganan a Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) gana a Go/Zig/Java/Node/Deno/Python y pierde contra Bun y los parsers Rust/C/C++ hechos a mano (no comparable — ver RESULTS.md); arrays (7.1 ms) pierden contra Rust/Go/C/Zig. HTTP en una sola conexión keep-alive: Pmd `/api/hello` 4964 req/s frente a Go `net/http` 4893 (`/health` 5790 frente a 4996, `/` 3713 frente a 4649). El verificador comprobó un programa de 100k frames en 171.4 ms. El servidor MCP expone **20 herramientas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`) con diagnósticos estructurados (código de error estable, posición de frame/línea, pista de corrección), más `llms.txt`, `llms-full.txt`, `AGENTS.md` y programas ejecutables `examples/agent/` para agentes de IA.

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

**Pmd 1.0.3 — herramientas de análisis para agentes:** `pmd repair` convierte un programa roto en un diagnóstico estructurado más parches legibles por máquina, aplicando correcciones seguras (capability faltante, error tipográfico inequívoco de opcode/capability) en bucle hasta que verifica; `pmd audit` informa de las capabilities declaradas frente a las realmente usadas y cada sitio de efecto, con un veredicto de política allow/deny para CI; `pmd diff` compara dos programas por huella SHA-256 canónica (comentarios y renombres SSA invisibles), con cambios de opcode/capability/firma y marcas de riesgo de comportamiento; `pmd budget` estima frames ejecutados (bucles constantes plegados), profundidad/número de llamadas y memoria de arena frente a presupuestos del llamante. Las cuatro son también herramientas MCP (12 en total), admiten `--json` y códigos de salida para CI, y nunca ejecutan el programa analizado.

**Pmd 1.0.4 — certificados de prueba y repetición determinista:** `pmd certify` emite un certificado de prueba JSON (`pmd-proof-certificate/1`) para un programa que pasa la verificación: huella semántica, capabilities declaradas/usadas, sitios de efectos, límites de llamada y un resumen de presupuesto, sellados con un resumen SHA-256; `pmd verify-cert` vuelve a verificar el programa y recalcula cada campo de forma independiente (código de salida 1 si no es válido), de modo que un certificado no puede validar otro programa, capabilities más amplias ni límites más altos. No es una firma criptográfica: cualquiera puede certificar un programa que realmente pasa la verificación con exactamente esas capabilities. `pmd record` ejecuta un programa en el intérprete y graba cada efecto de capability (reloj, aleatorio, archivos, FFI, impresión) en orden, encadenado por hash; `pmd replay` lo vuelve a ejecutar alimentándolo con las salidas grabadas, sin leer el reloj ni el generador aleatorio, sin tocar archivos ni llamar a FFI, y sale con código 1 ante cualquier divergencia. Una grabación contiene los datos devueltos por los efectos, así que trátala como sensible. Los cuatro también son herramientas MCP (`certify`, `verify_cert`, `record`, `replay`; 16 en total).

**Pmd 1.0.5 — benchmarks ampliados y correcciones de rendimiento:** la suite creció a 11 lenguajes con una comparación HTTP contra Go `net/http`, e incluye dos rondas de optimizaciones medidas. Ronda 1: la E/S de archivo nativa lee exactamente el tamaño `fstat` con un búfer de ruta en la pila (antes: reserva de 64 KiB con duplicación, ~192 KiB de crecimiento del heap por lectura pequeña), escritura+lectura 44B x2000 nativa 81.1 ms (1.0.2, más lenta que el intérprete) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` del intérprete toman prestado el slot en vez de clonar todo el array en cada lectura, escaneo x100k intérprete 2508.5 → 17.2 ms (~146x); omisión de la comprobación de validez para operandos probados en el AOT (x86_64 + AArch64). Ronda 2: las listas de argumentos se asignan en la pila en vez del heap en cada llamada — junto con la omisión de validez, fib(27) nativo 20.4 ms (1.0.2) → 4.9 ms; el handler HTTP se llama directamente en el hilo de conexión, sin crear un hilo con pila de 256 MB ni reverificar por petición — `/api/hello` sube ~2.9x a 9564 req/s, `/` ~2.3x a 7991 req/s, cerca de los 10531/11139 de Go; el copy-on-write de arrays usa `rep movsb`; el bucle vector se desenrolla 4 pares SSE2 (8 f64/iteración) — no se afirma ganancia en los dos últimos, el ruido de la VM compartida la oculta. Por qué vector/JSON/arrays siguen detrás del grupo nativo: vector es SSE2 2-wide, no AVX2, con 4 pasadas separadas sin fusión; JSON asigna por nodo; los arrays copian en cada set. El formato binario `.pd` versión 1.2, los 112 opcodes y las 16 herramientas MCP no cambian.

**Pmd 1.0.6 — rendimiento de vector, JSON y arrays pequeños:** dispatch AVX2 en tiempo de ejecución (CPUID/OSXSAVE/XCR0) con fallback SSE2 y cadena binop/binop/cmp/select_zero/reduce_sum fusionada (un bucle, sin vectores intermedios; NEON en AArch64): vector nativo 220.5 → 7.8 ms en la misma sesión, el más rápido de la tabla de 11 lenguajes con 7.5 ms. JSON recibió slices de cadenas zero-copy, stringify por chunks, ruta rápida de enteros y profundidad almacenada O(1) en el runtime nativo, más valores compartidos con Arc y movimiento de fuente muerta en el intérprete (JSON intérprete 575.8 → ~290 ms misma sesión). Los arrays se modifican en el sitio cuando la fuente está probadamente muerta y los arrays pequeños que no escapan usan un scratch de pila de 128 bytes (arrays nativo 12.2 → 7.1 ms misma sesión). Los cmp/select_zero AVX2 independientes aún no se emiten por separado. El formato binario `.pd` versión 1.2, los 112 opcodes y las 16 herramientas MCP no cambian.

**Pmd 1.0.7 — backends Windows/macOS, SQLite, WebSocket y TLS:** `pmd build --target windows-x86_64` genera un ejecutable de consola PE32+ (imports de kernel32: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) y `--target macos-arm64` un ejecutable Mach-O arm64 (libSystem `_mmap`/`_write`/`_exit`, firma ad hoc). Ambos cubren en 1.0.7 solo el subconjunto inline de 59 opcodes; los opcodes de operaciones del host (cadenas, JSON, archivos, FFI, SQLite, `print_str`/`print_f`) se rechazan por nombre, así que aún no es paridad completa Windows/macOS: Linux x86_64/AArch64 siguen siendo los destinos completos de 116 opcodes. Cuatro nuevos opcodes SQLite (`sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close`, 0xd3–0xd6, capability `db`) usan la `libsqlite3` del sistema vía dlopen en el intérprete y en binarios nativos Linux; los resultados son arrays JSON de objetos (límite de 100 000 filas). Pmd Web añade un endpoint WebSocket echo RFC 6455 en `/ws` (eco de texto/binario, ping→pong, handshake de cierre; no es un bus pub/sub programable) y terminación TLS integrada mediante OpenSSL del sistema (`pmd serve --tls-cert PEM --tls-key PEM`; sin libssl es error de arranque, nunca un fallback silencioso a texto plano). GitHub Actions ahora ejecuta una matriz macOS/Windows/Ubuntu (x86_64 + ARM64) que ejecuta nativamente las salidas PE/Mach-O/ELF. El formato binario `.pd` versión 1.2 no cambia; la ISA crece a 116 opcodes y MCP sigue con 16 herramientas.

**Pmd 1.0.12 — rendimiento nativo:** la generación x86_64 cuenta el presupuesto de pasos hacia abajo, cachea el resultado anterior en rax, pliega const_i64 a inmediatos, rellena arreglos scratch pequeños con SSE e inlinea const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (errores por el runtime embebido). Misma sesión, best-of-9 con arranque: fib(27) 5,14→3,57 ms, strings x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, arreglos pequeños x200k 7,34→1,75 ms (VM compartida, ruido). Formato binario 1.2, 116 opcodes, 16 herramientas MCP sin cambios.

## Estado

Versión 1.0.19 (fase 9). La especificación completa es SPEC.md (inglés); esta página es un resumen.

## Límites conocidos

Sin TLS integrado (usa un proxy inverso), sin HTTP/2/WebSocket, closures con firma fija fn(i64) -> i64, versiones de paquetes fijadas exactamente, registros como directorios (aún sin servicio alojado).

Documentación completa: SPEC.md y README.md en la raíz del repositorio.

Nota: resumen traducido automáticamente, aún sin revisión nativa.

## Posicionamiento (1.0.11)

Pmd apunta al segmento AI-native secure execution runtime: las personas fijan requisitos y límites, el agente emite el programa, el verificador comprueba antes de ejecutar y las capabilities limitan los efectos. Comparación honesta con WebAssembly/eBPF/LLVM IR/PCC y límites del verificador en `docs/POSITIONING.md`. Arnés de agente y benchmark justo: `benchmarks/agent_harness.py` y `benchmarks/fair_vector.py`; el agente simulado solo valida el pipeline, no un modelo.

## Proof pack (1.0.13)

`docs/PROOF_PACK.md` registra la comprobación reproducible de extremo a extremo: compilación desde código limpio, sitio servido por Pmd, API Pmd + SQLite (`examples/proof_pack/`) y prueba de carga HTTP real (`benchmarks/proof_pack.py`, 2000 solicitudes, concurrencia 16, cero errores el 2026-12-12 en una VM compartida).

## Correcciones de Windows, `.well-known` y rendimiento (1.0.14)

El escritor PE de Windows ahora emite el byte SIB para los locales `[rsp+disp]` de su ayudante `write_all` (sin él, el desplazamiento se decodificaba como un SIB falso), la prueba factorial del subconjunto core define `%one` antes del salto y verifica la salida del intérprete en cada host, y el intérprete carga SQLite en Windows vía `LoadLibraryA` (`winsqlite3.dll`, luego `sqlite3.dll`; una biblioteca ausente sigue siendo el error con nombre `libsqlite3 not found`). `pmd serve` sirve un primer segmento de ruta exactamente igual a `.well-known` (p. ej. `/.well-known/mcp.json`); todos los demás segmentos con punto siguen en 403. El intérprete ya no asigna nombre de segmento/entrada de pila de llamadas ni búfer de slots por llamada, indexa su caché dead-source por segmento y hace peek de operandos de cadena/JSON/vector en vez de clonarlos; el código nativo x86_64 omite materializar valores `const_i64` cuyos usos se pliegan todos a inmediatos y cachea el puntero de la lista de argumentos en rax a través de `arg`/`arg_push`/`call`. Formato binario 1.2, 116 opcodes, 16 herramientas MCP sin cambios. La ejecución nativa en Windows aún debe confirmarla el trabajo CI windows-2025.

## Correcciones de la revisión técnica (1.0.15)

Repair nunca añade una capability por defecto: apruebe con `--allow-capability-escalation` o `--allow a,b` (`--deny` siempre gana); cada decisión de capability queda en el registro de auditoría. Los parches de repair son conscientes de los tipos y se verifican reensamblando antes de devolverlos (`add_i` con i64+str ya no sugiere `add_f`); las variables no definidas solo se corrigen automáticamente con un candidato único y verificado. El verificador ahora rechaza índices de arreglo estáticamente probados fuera de rango (índice constante + longitud conocida, índice negativo, arreglo vacío); los índices dinámicos conservan la comprobación en tiempo de ejecución. Los certificados de prueba incorporan su alcance/TCB y rechazan versiones antiguas, bytes modificados, capabilities cambiadas, campos desconocidos y programas que no coinciden. Los fallos de carga de SQLite nombran cada candidato probado, el error del cargador del sistema y cualquier símbolo `sqlite3_*` ausente (`PMD_SQLITE_LIBRARY` fija una biblioteca). Pruebas diferenciales/fuzz con semilla comparan intérprete, oracle y nativo. Los límites honestos (sintaxis verbosa, programas grandes, ahorro de tokens no probado, HTTP nativo, comprensión de la intención en repair) están en `docs/LIMITATIONS.md`; no se afirma ninguna cifra de ahorro de tokens. Formato binario 1.2, 116 opcodes, 16 herramientas MCP sin cambios.

## Pruebas diferenciales, evidencia de límites, telemetría (1.0.16)

Motor de pruebas diferenciales (`pmd difftest`, 10.000 programas con semilla contra oráculo + subconjunto nativo), evidencia estática de límites en certificados (análisis de constantes e intervalos), telemetría por instrucción opt-in (`pmd telemetry`); MCP crece a 18 herramientas.

## Propiedad de memoria versionada (1.0.18)

Propiedad de memoria versionada para búferes `vec<f64>` propios en el código principal: `own NAME vec_f64 COUNT gen KIND [PARAM]` declara un búfer, `%s = own_snapshot NAME` toma una instantánea inmutable con token de generación, y `%n = own_mutate %token %vec` consume el token vivo, instala el vector nuevo y devuelve la siguiente generación. El verificador sigue el token vivo de cada búfer y rechaza tokens obsoletos, conflictos de alias, doble mutación, instantáneas tras mutación, mutación en bucles contados, mutación condicional seguida de otra mutación y propiedad dentro de funciones; las instantáneas antiguas siguen legibles como vectores ordinarios. La comprobación de generación en tiempo de ejecución nunca se desactiva. Sin opcodes nuevos (siguen 116) y formato binario 1.2 sin cambios (los búferes propios usan descriptor de arena kind=1, que los verificadores antiguos rechazan fail-closed, más un byte de flags en el frame `load_arena`). `pmd ownership <file> [--json]` y la herramienta MCP `ownership` informan la evidencia; MCP crece a 20 herramientas.

## Fusión de operadores SIMD ampliada (1.0.19)

Las cadenas vectoriales fusionadas nativas x86_64 ahora cubren hasta tres binops f64 encadenados con un filtro cmp/select_zero opcional, terminando en reduce_sum o un vector almacenado, además de filter-reduce simple y map-reduce de un binop. Los vec cmp/select/select_zero independientes emiten AVX2, mientras que el respaldo SSE2/escalar no cambia, el width cap sigue forzando SSE2 y fusion=off desactiva la fusión de cadenas con resultados idénticos. Sin opcodes nuevos (116), formato binario 1.2 sin cambios, MCP sigue con 20 herramientas y hay 246 pruebas. La emisión AArch64 NEON y el intérprete no cambian, y el reduce_sum empaquetado sigue reasociando como antes.
