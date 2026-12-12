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

## Stato

Versione 0.9.0 (fase 9). La specifica completa è SPEC.md (inglese); questa pagina è un riassunto.

## Limiti noti

Nessun TLS integrato (usare un reverse proxy), niente HTTP/2/WebSocket, closure con firma fissa fn(i64) -> i64, versioni dei pacchetti fissate esattamente, registri come directory (nessun servizio ospitato per ora).

Documentazione completa: SPEC.md e README.md nella radice del repository.

Nota: riassunto tradotto automaticamente, non ancora revisionato da madrelingua.
