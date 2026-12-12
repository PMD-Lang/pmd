[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Un linguaggio di programmazione binario a 128 bit per agenti IA

**Pmd è un linguaggio di programmazione binario progettato perché gli agenti IA lo scrivano, lo verifichino e lo eseguano.** I programmi sono grafi di frame di istruzioni fissi da 16 byte. Un verificatore statico controlla struttura, limiti, tipi, limiti di chiamata e permessi di capacità prima dell'esecuzione, e la forma assembler simbolica (`.pds`) mantiene i programmi leggibili per umani e agenti.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.5](https://img.shields.io/badge/Version-1.0.5-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Funzionalità

- 112 opcode, un unico formato di frame fisso (`.pd`, formato binario versione 1.2), verifica prima dell'esecuzione
- Compilatore AOT nativo con copertura completa per Linux x86_64 e AArch64, generazione di codice vettoriale SIMD
- Pmd Web: server HTTP/1.1 i cui handler sono scritti in Pmd stesso
- Runtime personalizzato AWS Lambda, gestore di pacchetti, server MCP e LSP, formattatore e debugger per frame
- Nessuna crate esterna; per compilare basta Cargo

**Benchmark e supporto IA (1.0.5):** gli stessi carichi misurati in 11 linguaggi (Pmd interprete/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; migliore di 5 avvio incluso, riga di avvio migliore di 20, output verificati uguali; metodo, tabelle e limiti completi in `benchmarks/RESULTS.md`, riproducibile con `python3 benchmarks/bench.py`). La VM condivisa è rumorosa: differenze sotto ~20 % sono pareggi, e i numeri vector/strings variano tra esecuzioni per la contesa di banda di memoria/CPU condivisa. Pmd nativo è il più veloce all'avvio (0.2 ms) e nella scansione array (1.0 ms); scrittura+lettura file (30.2 ms) è appena dietro Zig (28.7) e davanti a Rust/C/C++/Go; fib (4.9 ms) perde contro C/C++/Zig/Rust/Go e batte Bun/Java/Node/Deno/Python; le stringhe (20.9 ms) battono Java/Node/Deno/Python (Rust 22.5 è pareggio) e perdono contro Go/C/Zig/C++/Bun; JSON (202.7 ms) batte Go/Zig/Java/Node/Python e perde contro Bun/Deno e i parser Rust/C/C++ scritti a mano (non confrontabile — vedi RESULTS.md); vector (90.7 ms) e arrays (11.7 ms) restano dietro il gruppo nativo. HTTP su una singola connessione keep-alive: Pmd `/api/hello` 9564 req/s contro Go `net/http` 10531 (vicino; `/health` 10201 contro 11064, `/` 7991 contro 11139). Il verificatore ha controllato un programma da 100k frame in 133.7 ms. Il server MCP espone **16 strumenti** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) con diagnostica strutturata (codice errore stabile, posizione frame/riga, suggerimento di correzione), più `llms.txt`, `llms-full.txt`, `AGENTS.md` e programmi eseguibili `examples/agent/` per agenti IA.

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

**Pmd 1.0.3 — strumenti di analisi per agenti:** `pmd repair` trasforma un programma rotto in una diagnostica strutturata più patch leggibili da macchina, applicando correzioni sicure (capability mancante, refuso opcode/capability non ambiguo) in un ciclo finché la verifica passa; `pmd audit` riporta le capability dichiarate rispetto a quelle realmente usate e ogni sito di effetto, con un verdetto di policy allow/deny per CI; `pmd diff` confronta due programmi tramite impronta SHA-256 canonica (commenti e rinominazioni SSA invisibili), con modifiche di opcode/capability/firma e flag di rischio comportamentale; `pmd budget` stima i frame eseguiti (cicli costanti ripiegati), profondità/numero di chiamate e memoria arena rispetto ai budget del chiamante. Tutti e quattro sono anche strumenti MCP (12 in totale), supportano `--json` e codici di uscita CI, e non eseguono mai il programma analizzato.

**Pmd 1.0.4 — certificati di prova e replay deterministico:** `pmd certify` emette un certificato di prova JSON (`pmd-proof-certificate/1`) per un programma che supera la verifica — impronta semantica, capability dichiarate/usate, siti degli effetti, limiti di chiamata e un riepilogo del budget, sigillati con un digest SHA-256; `pmd verify-cert` riverifica il programma e ricalcola ogni campo in modo indipendente (codice di uscita 1 se non valido), così un certificato non può convalidare un altro programma, capability più ampie o limiti più alti. Non è una firma crittografica: chiunque può certificare un programma che supera davvero la verifica con esattamente quelle capability. `pmd record` esegue un programma nell'interprete e registra ogni effetto di capability (orologio, casualità, file, FFI, stampa) in ordine, concatenato con hash; `pmd replay` lo riesegue reinserendo gli output registrati, senza leggere l'orologio o il generatore casuale, senza toccare file né chiamare FFI, e esce con codice 1 a qualsiasi divergenza. Una registrazione contiene i dati restituiti dagli effetti, quindi va trattata come sensibile. Tutti e quattro sono anche strumenti MCP (`certify`, `verify_cert`, `record`, `replay`; 16 in totale).

**Pmd 1.0.5 — benchmark ampliati e correzioni di prestazioni:** la suite è cresciuta a 11 linguaggi con un confronto HTTP contro Go `net/http`, e include due round di ottimizzazioni misurate. Round 1: l'I/O file nativo legge esattamente la dimensione `fstat` con un buffer di percorso sullo stack (prima: riserva 64 KiB con raddoppio, ~192 KiB di crescita heap per piccola lettura), scrittura+lettura 44B x2000 nativa 81.1 ms (1.0.2, più lenta dell'interprete) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` dell'interprete prendono in prestito lo slot invece di clonare l'intero array a ogni lettura, scansione x100k interprete 2508.5 → 17.2 ms (~146x); omissione del controllo di validità per operandi provati nell'AOT (x86_64 + AArch64). Round 2: le liste di argomenti sono allocate sullo stack invece che sull'heap a ogni chiamata — con l'omissione di validità, fib(27) nativo 20.4 ms (1.0.2) → 4.9 ms; l'handler HTTP è chiamato direttamente sul thread di connessione, senza creare un thread con stack da 256 MB né riverificare per richiesta — `/api/hello` sale ~2.9x a 9564 req/s, `/` ~2.3x a 7991 req/s, vicino ai 10531/11139 di Go; il copy-on-write degli array usa `rep movsb`; il loop vector è srotolato su 4 coppie SSE2 (8 f64/iterazione) — nessun guadagno è affermato per gli ultimi due, il rumore della VM condivisa lo copre. Perché vector/JSON/arrays restano dietro il gruppo nativo: vector è SSE2 2-wide, non AVX2, con 4 passaggi separati senza fusione; JSON alloca per nodo; gli array copiano a ogni set. Il formato binario `.pd` versione 1.2, i 112 opcode e i 16 strumenti MCP sono invariati.

## Installazione

Scarica Pmd 1.0.5 da [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): archivi tar per Linux x86_64 e AArch64 o pacchetto Debian, verificabili con `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

La versione stabile attuale è 1.0.5. La specifica completa è in [SPEC.md](SPEC.md) (in inglese); questa pagina è un riassunto.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
