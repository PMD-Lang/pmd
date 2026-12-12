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

- 112 opcodes, verificador, ensamblador (.pds), intérprete, descompilador
- Compilador AOT nativo para Linux x86_64 y AArch64 (los 112 opcodes, generación vectorial SIMD)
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

**Benchmarks y soporte de IA:** comparación medida nativo vs intérprete (mejor de 5 ejecuciones, arranque incluido; método y límites completos en `benchmarks/RESULTS.md`, reproducible con `python3 benchmarks/bench.py`): fib(27) **22,4x**, cadenas **10,7x**, JSON **2,1x**, vectores **1,8x**, y el nativo **pierde** en E/S de archivos (**0,4x**); Pmd Web sirvió `/api/hello` a **2.948 req/s** y el verificador comprobó un programa de 100k frames en **246 ms**. El servidor MCP ahora expone **16 herramientas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) con diagnósticos estructurados (código de error estable, posición de frame/línea, consejo de corrección), además de `llms.txt`, `llms-full.txt`, `AGENTS.md` y ejemplos ejecutables en `examples/agent/` para agentes de IA.

**Pmd 1.0.3 — herramientas de análisis para agentes:** `pmd repair` convierte un programa roto en un diagnóstico estructurado más parches legibles por máquina, aplicando correcciones seguras (capability faltante, error tipográfico inequívoco de opcode/capability) en bucle hasta que verifica; `pmd audit` informa de las capabilities declaradas frente a las realmente usadas y cada sitio de efecto, con un veredicto de política allow/deny para CI; `pmd diff` compara dos programas por huella SHA-256 canónica (comentarios y renombres SSA invisibles), con cambios de opcode/capability/firma y marcas de riesgo de comportamiento; `pmd budget` estima frames ejecutados (bucles constantes plegados), profundidad/número de llamadas y memoria de arena frente a presupuestos del llamante. Las cuatro son también herramientas MCP (12 en total), admiten `--json` y códigos de salida para CI, y nunca ejecutan el programa analizado.

**Pmd 1.0.4 — certificados de prueba y repetición determinista:** `pmd certify` emite un certificado de prueba JSON (`pmd-proof-certificate/1`) para un programa que pasa la verificación: huella semántica, capabilities declaradas/usadas, sitios de efectos, límites de llamada y un resumen de presupuesto, sellados con un resumen SHA-256; `pmd verify-cert` vuelve a verificar el programa y recalcula cada campo de forma independiente (código de salida 1 si no es válido), de modo que un certificado no puede validar otro programa, capabilities más amplias ni límites más altos. No es una firma criptográfica: cualquiera puede certificar un programa que realmente pasa la verificación con exactamente esas capabilities. `pmd record` ejecuta un programa en el intérprete y graba cada efecto de capability (reloj, aleatorio, archivos, FFI, impresión) en orden, encadenado por hash; `pmd replay` lo vuelve a ejecutar alimentándolo con las salidas grabadas, sin leer el reloj ni el generador aleatorio, sin tocar archivos ni llamar a FFI, y sale con código 1 ante cualquier divergencia. Una grabación contiene los datos devueltos por los efectos, así que trátala como sensible. Los cuatro también son herramientas MCP (`certify`, `verify_cert`, `record`, `replay`; 16 en total).

## Estado

Versión 1.0.4 (fase 9). La especificación completa es SPEC.md (inglés); esta página es un resumen.

## Límites conocidos

Sin TLS integrado (usa un proxy inverso), sin HTTP/2/WebSocket, closures con firma fija fn(i64) -> i64, versiones de paquetes fijadas exactamente, registros como directorios (aún sin servicio alojado).

Documentación completa: SPEC.md y README.md en la raíz del repositorio.

Nota: resumen traducido automáticamente, aún sin revisión nativa.
