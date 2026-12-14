# Pmd — Italiano (summary)

Pmd è un linguaggio di programmazione binario a frame fissi per agenti IA, progettato e implementato da zero. I programmi sono grafi di frame di istruzione da 16 byte; un verificatore statico controlla ordine SSA, limiti, lane di tipi, firme delle funzioni, limiti di chiamata e capacità concesse prima dell'esecuzione.

## Installazione

Da un tarball di release, pacchetto .deb o compilando i sorgenti con Cargo (nessuna crate esterna).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Funzionalità

- 116 opcode, verificatore, assembler (.pds), interprete, decompilatore
- Compilatore AOT nativo per Linux x86_64 e AArch64 (tutti i 116 opcode, generazione vettoriale SIMD)
- Pmd Web: server HTTP/1.1 con handler scritto in Pmd stesso (keep-alive, chunked, gzip)
- Gestore pacchetti: dipendenze da percorso, registro-directory e git, lockfile con checksum
- Server MCP (tools/resources/prompts), LSP (completamento/hover/definizione), debugger per frame
- **Estensioni per agenti IA** — plugin Claude Code + marketplace self-hosted (`claude plugin marketplace add PMD-Lang/pmd`), plugin/skill Codex, regole Cursor, estensione VS Code (`.vsix`, con client LSP e provider MCP), estensione Gemini CLI, regole Cline e la skill portabile `skills/pmd/`; configurazione MCP sempre `command: "pmd"` + `args: ["mcp"]`, strumenti con annotations che distinguono analisi in sola lettura ed esecuzione. Guida: `docs/AGENT_EXTENSIONS.md`.
- Runtime personalizzato AWS Lambda

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmark e supporto IA:** gli stessi carichi misurati in 11 linguaggi (Pmd interprete/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; migliore di 5 avvio incluso, riga di avvio migliore di 20, output verificati uguali; metodo, tabelle e limiti completi in `benchmarks/RESULTS.md`, riproducibile con `python3 benchmarks/bench.py`). Questa misura è girata su un host condiviso diverso e più occupato (AMD EPYC 9D64) rispetto alla registrazione, quindi i numeri assoluti non sono direttamente confrontabili tra versioni; `benchmarks/RESULTS.md` registra anche misure prima/dopo della stessa sessione. (Details: CHANGELOG.md.)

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

**Pmd 1.0.3 — strumenti di analisi per agenti:** `pmd repair` trasforma un programma rotto in una diagnostica strutturata più patch leggibili da macchina, applicando correzioni sicure (capability mancante, refuso opcode/capability non ambiguo) in un ciclo finché la verifica passa; `pmd audit` riporta le capability dichiarate rispetto a quelle realmente usate e ogni sito di effetto, con un verdetto di policy allow/deny per CI; `pmd diff` confronta due programmi tramite impronta SHA-256 canonica (commenti e rinominazioni SSA invisibili), con modifiche di opcode/capability/firma e flag di rischio comportamentale; `pmd budget` stima i frame eseguiti (cicli costanti ripiegati), profondità/numero di chiamate e memoria arena rispetto ai budget del chiamante. Tutti e quattro sono anche strumenti MCP (12 in totale), supportano `--json` e codici di uscita CI, e non eseguono mai il programma analizzato. (Details: CHANGELOG.md.)

**Pmd 1.0.4 — certificati di prova e replay deterministico:** `pmd certify` emette un certificato di prova JSON (`pmd-proof-certificate/1`) per un programma che supera la verifica — impronta semantica, capability dichiarate/usate, siti degli effetti, limiti di chiamata e un riepilogo del budget, sigillati con un digest SHA-256; `pmd verify-cert` riverifica il programma e ricalcola ogni campo in modo indipendente (codice di uscita 1 se non valido), così un certificato non può convalidare un altro programma, capability più ampie o limiti più alti. Non è una firma crittografica: chiunque può certificare un programma che supera davvero la verifica con esattamente quelle capability. (Details: CHANGELOG.md.)

**Pmd 1.0.5 — benchmark ampliati e correzioni di prestazioni:** la suite è cresciuta a 11 linguaggi con un confronto HTTP contro Go `net/http`, e include due round di ottimizzazioni misurate. Round 1: l'I/O file nativo legge esattamente la dimensione `fstat` con un buffer di percorso sullo stack (prima: riserva 64 KiB con raddoppio, ~192 KiB di crescita heap per piccola lettura), scrittura+lettura 44B x2000 nativa 81.1 ms (1.0.2, più lenta dell'interprete) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` dell'interprete prendono in prestito lo slot invece di clonare l'intero array a ogni lettura, scansione x100k interprete 2508.5 → 17.2 ms (~146x); omissione del controllo di validità per operandi provati nell'AOT (x86_64 + AArch64). (Details: CHANGELOG.md.)

**Pmd 1.0.6 — prestazioni vector, JSON e array piccoli:** dispatch AVX2 a runtime (CPUID/OSXSAVE/XCR0) con fallback SSE2 e catena binop/binop/cmp/select_zero/reduce_sum fusa (un ciclo, nessun vettore intermedio; NEON su AArch64): vector nativo 220.5 → 7.8 ms nella stessa sessione, il più veloce della tabella a 11 linguaggi con 7.5 ms. JSON ha ricevuto slice di stringhe zero-copy, stringify a chunk, percorso rapido interi e profondità memorizzata O(1) nel runtime nativo, più valori condivisi con Arc e spostamento della sorgente morta nell'interprete (JSON interprete 575.8 → ~290 ms stessa sessione). (Details: CHANGELOG.md.)

**Pmd 1.0.7 — backend Windows/macOS, SQLite, WebSocket e TLS:** `pmd build --target windows-x86_64` produce un eseguibile console PE32+ (import kernel32: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) e `--target macos-arm64` un eseguibile Mach-O arm64 (libSystem `_mmap`/`_write`/`_exit`, firma ad hoc). Entrambi in 1.0.7 coprono solo il sottoinsieme inline di 59 opcode; gli opcode di operazioni host (stringhe, JSON, file, FFI, SQLite, `print_str`/`print_f`) sono rifiutati per nome — non è ancora parità completa Windows/macOS; Linux x86_64/AArch64 restano i target completi da 116 opcode. (Details: CHANGELOG.md.)

**Pmd 1.0.12 — prestazioni native:** la generazione x86_64 conta il budget di passi all'indietro, memorizza il risultato precedente in rax, piega const_i64 in immediati, riempie i piccoli array scratch con SSE e inline const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (errori tramite runtime incorporato). Stessa sessione, best-of-9 con avvio: fib(27) 5,14→3,57 ms, stringhe x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, piccoli array x200k 7,34→1,75 ms (VM condivisa, rumore). Formato binario 1.2, 116 opcode, 16 strumenti MCP invariati.

## Stato

Versione 1.0.28 (fase 9). La specifica completa è SPEC.md (inglese); questa pagina è un riassunto.

## Limiti noti

Nessun TLS integrato (usare un reverse proxy), niente HTTP/2/WebSocket, closure con firma fissa fn(i64) -> i64, versioni dei pacchetti fissate esattamente, registri come directory (nessun servizio ospitato per ora).

Documentazione completa: SPEC.md e README.md nella radice del repository.

Nota: riassunto tradotto automaticamente, non ancora revisionato da madrelingua.

## Posizionamento

Pmd punta al segmento AI-native secure execution runtime: le persone fissano requisiti e limiti, l'agente emette il programma, il verificatore controlla prima dell'esecuzione e le capability limitano gli effetti. Confronto onesto con WebAssembly/eBPF/LLVM IR/PCC e limiti del verificatore in `docs/POSITIONING.md`. Harness agente e benchmark equo: `benchmarks/agent_harness.py` e `benchmarks/fair_vector.py`; l'agente simulato valida solo la pipeline, non un modello.

## Proof pack

`docs/PROOF_PACK.md` registra la verifica riproducibile end-to-end: build da sorgenti puliti, sito servito da Pmd, API Pmd + SQLite (`examples/proof_pack/`) e test di carico HTTP reale (`benchmarks/proof_pack.py`, 2000 richieste, concorrenza 16, zero errori il 2026-12-12 su una VM condivisa).

## Correzioni Windows, `.well-known` e prestazioni

Lo scrittore PE di Windows ora emette il byte SIB per i locali `[rsp+disp]` del suo helper `write_all` (senza, lo spostamento veniva decodificato come un falso SIB), il test fattoriale del sottoinsieme core definisce `%one` prima del salto e verifica l'output dell'interprete su ogni host, e l'interprete carica SQLite su Windows via `LoadLibraryA` (`winsqlite3.dll`, poi `sqlite3.dll`; una libreria assente resta l'errore nominato `libsqlite3 not found`). `pmd serve` serve un primo segmento di percorso esattamente uguale a `.well-known` (ad es. `/.well-known/mcp.json`); tutti gli altri segmenti con punto restano 403. L'interprete non alloca più nome del segmento/voce dello stack di chiamata o buffer di slot per chiamata, indicizza la sua cache dead-source per segmento e fa peek degli operandi stringa/JSON/vettore invece di clonarli; il codice nativo x86_64 salta la materializzazione dei valori `const_i64` i cui usi si piegano tutti in immediati e mette in cache il puntatore alla lista degli argomenti in rax attraverso `arg`/`arg_push`/`call`. Formato binario 1.2, 116 opcode, 16 strumenti MCP invariati. L'esecuzione nativa su Windows deve ancora essere confermata dal job CI windows-2025.

## Correzioni della revisione tecnica

Repair non aggiunge mai una capability per impostazione predefinita: approva con `--allow-capability-escalation` o `--allow a,b` (`--deny` vince sempre); ogni decisione sulle capability è nella traccia di audit. Le patch di repair sono consapevoli dei tipi e verificate riassemblando prima di essere restituite (`add_i` con i64+str non suggerisce più `add_f`); le variabili non definite vengono corrette automaticamente solo con un candidato unico e verificato. Il verificatore ora rifiuta gli indici di array staticamente provati fuori limite (indice costante + lunghezza nota, indice negativo, array vuoto); gli indici dinamici mantengono il controllo a runtime. I certificati di prova incorporano ambito/TCB e rifiutano versioni vecchie, byte modificati, capability cambiate, campi sconosciuti e programmi non corrispondenti. I fallimenti di caricamento SQLite nominano ogni candidato provato, l'errore del loader del sistema e qualsiasi simbolo `sqlite3_*` mancante (`PMD_SQLITE_LIBRARY` fissa una libreria). Test differenziali/fuzz con seme confrontano interprete, oracle e nativo. I limiti onesti (sintassi verbosa, programmi grandi, risparmio di token non provato, HTTP nativo, comprensione dell'intento in repair) sono in `docs/LIMITATIONS.md`; nessuna cifra di risparmio di token viene affermata. Formato binario 1.2, 116 opcode, 16 strumenti MCP invariati.

## Test differenziale, evidenza dei limiti, telemetria

Motore di test differenziale (`pmd difftest`, 10.000 programmi con seed contro oracolo + sottoinsieme nativo), evidenza statica dei limiti nei certificati (analisi di costanti e intervalli), telemetria per istruzione opt-in (`pmd telemetry`); MCP sale a 18 strumenti.

## Proprietà della memoria versionata

Proprietà della memoria versionata per buffer `vec<f64>` posseduti nel codice principale: `own NAME vec_f64 COUNT gen KIND [PARAM]` dichiara un buffer, `%s = own_snapshot NAME` prende uno snapshot immutabile con token di generazione, e `%n = own_mutate %token %vec` consuma il token vivo, installa il nuovo vettore e restituisce la generazione successiva. Il verificatore segue il token vivo di ogni buffer e rifiuta token obsoleti, conflitti di alias, doppia mutazione, snapshot dopo mutazione, mutazione in loop contati, mutazione condizionale seguita da altra mutazione e proprietà dentro le funzioni; gli snapshot vecchi restano leggibili come vettori ordinari. Il controllo di generazione a runtime non viene mai disattivato. Nessun nuovo opcode (sempre 116), formato binario 1.2 invariato (i buffer posseduti usano il descrittore arena kind=1, che i vecchi verificatori rifiutano fail-closed, più un byte di flags nel frame `load_arena`). `pmd ownership <file> [--json]` e lo strumento MCP `ownership` riportano l’evidenza; MCP sale a 20 strumenti.

## Fusione di operatori SIMD estesa

Le catene vettoriali fuse native x86_64 coprono ora fino a tre binop f64 concatenati con un filtro cmp/select_zero opzionale, terminando in reduce_sum o in un vettore memorizzato, più filter-reduce semplice e map-reduce con un binop. I vec cmp/select/select_zero autonomi emettono AVX2, mentre il fallback SSE2/scalare resta invariato, il width cap forza ancora SSE2 e fusion=off disattiva la fusione delle catene con risultati identici. Nessun nuovo opcode (116), formato binario 1.2 invariato, MCP sempre 20 strumenti e 246 test. Emissione AArch64 NEON e interprete sono invariati, e il reduce_sum impacchettato riassocia ancora come prima.

## Allocazione dei registri a scansione lineare

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
