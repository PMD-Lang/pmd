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

- 112 opcode, verificatore, assembler (.pds), interprete, decompilatore
- Compilatore AOT nativo per Linux x86_64 e AArch64 (tutti i 112 opcode, generazione vettoriale SIMD)
- Pmd Web: server HTTP/1.1 con handler scritto in Pmd stesso (keep-alive, chunked, gzip)
- Gestore pacchetti: dipendenze da percorso, registro-directory e git, lockfile con checksum
- Server MCP (tools/resources/prompts), LSP (completamento/hover/definizione), debugger per frame
- Runtime personalizzato AWS Lambda

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Pmd 1.0.2 — benchmark e supporto IA:** confronto misurato nativo vs interprete (migliore di 5 esecuzioni, avvio incluso; metodo e limiti completi in `benchmarks/RESULTS.md`, riproducibile con `python3 benchmarks/bench.py`): fib(27) **22,4x**, stringhe **10,7x**, JSON **2,1x**, vettori **1,8x**, e il nativo **perde** sull'I/O su file (**0,4x**); Pmd Web ha servito `/api/hello` a **2.948 req/s** e il verificatore ha controllato un programma da 100k frame in **246 ms**. Il server MCP espone ora **8 strumenti** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`) con diagnostica strutturata (codice di errore stabile, posizione frame/riga, suggerimento di correzione), più `llms.txt`, `llms-full.txt`, `AGENTS.md` ed esempi eseguibili in `examples/agent/` per gli agenti IA.

## Stato

Versione 1.0.2 (fase 9). La specifica completa è SPEC.md (inglese); questa pagina è un riassunto.

## Limiti noti

Nessun TLS integrato (usare un reverse proxy), niente HTTP/2/WebSocket, closure con firma fissa fn(i64) -> i64, versioni dei pacchetti fissate esattamente, registri come directory (nessun servizio ospitato per ora).

Documentazione completa: SPEC.md e README.md nella radice del repository.

Nota: riassunto tradotto automaticamente, non ancora revisionato da madrelingua.
