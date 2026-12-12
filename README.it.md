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
[![Version: 1.0.4](https://img.shields.io/badge/Version-1.0.4-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Funzionalità

- 112 opcode, un unico formato di frame fisso (`.pd` v1.2), verifica prima dell'esecuzione
- Compilatore AOT nativo con copertura completa per Linux x86_64 e AArch64, generazione di codice vettoriale SIMD
- Pmd Web: server HTTP/1.1 i cui handler sono scritti in Pmd stesso
- Runtime personalizzato AWS Lambda, gestore di pacchetti, server MCP e LSP, formattatore e debugger per frame
- Nessuna crate esterna; per compilare basta Cargo

**Benchmark e supporto IA:** confronto misurato nativo vs interprete (migliore di 5 esecuzioni, avvio incluso; metodo e limiti completi in `benchmarks/RESULTS.md`, riproducibile con `python3 benchmarks/bench.py`): fib(27) **22,4x**, stringhe **10,7x**, JSON **2,1x**, vettori **1,8x**, e il nativo **perde** sull'I/O su file (**0,4x**); Pmd Web ha servito `/api/hello` a **2.948 req/s** e il verificatore ha controllato un programma da 100k frame in **246 ms**. Il server MCP espone ora **16 strumenti** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) con diagnostica strutturata (codice di errore stabile, posizione frame/riga, suggerimento di correzione), più `llms.txt`, `llms-full.txt`, `AGENTS.md` ed esempi eseguibili in `examples/agent/` per gli agenti IA.

**Pmd 1.0.3 — strumenti di analisi per agenti:** `pmd repair` trasforma un programma rotto in una diagnostica strutturata più patch leggibili da macchina, applicando correzioni sicure (capability mancante, refuso opcode/capability non ambiguo) in un ciclo finché la verifica passa; `pmd audit` riporta le capability dichiarate rispetto a quelle realmente usate e ogni sito di effetto, con un verdetto di policy allow/deny per CI; `pmd diff` confronta due programmi tramite impronta SHA-256 canonica (commenti e rinominazioni SSA invisibili), con modifiche di opcode/capability/firma e flag di rischio comportamentale; `pmd budget` stima i frame eseguiti (cicli costanti ripiegati), profondità/numero di chiamate e memoria arena rispetto ai budget del chiamante. Tutti e quattro sono anche strumenti MCP (12 in totale), supportano `--json` e codici di uscita CI, e non eseguono mai il programma analizzato.

**Pmd 1.0.4 — certificati di prova e replay deterministico:** `pmd certify` emette un certificato di prova JSON (`pmd-proof-certificate/1`) per un programma che supera la verifica — impronta semantica, capability dichiarate/usate, siti degli effetti, limiti di chiamata e un riepilogo del budget, sigillati con un digest SHA-256; `pmd verify-cert` riverifica il programma e ricalcola ogni campo in modo indipendente (codice di uscita 1 se non valido), così un certificato non può convalidare un altro programma, capability più ampie o limiti più alti. Non è una firma crittografica: chiunque può certificare un programma che supera davvero la verifica con esattamente quelle capability. `pmd record` esegue un programma nell'interprete e registra ogni effetto di capability (orologio, casualità, file, FFI, stampa) in ordine, concatenato con hash; `pmd replay` lo riesegue reinserendo gli output registrati, senza leggere l'orologio o il generatore casuale, senza toccare file né chiamare FFI, e esce con codice 1 a qualsiasi divergenza. Una registrazione contiene i dati restituiti dagli effetti, quindi va trattata come sensibile. Tutti e quattro sono anche strumenti MCP (`certify`, `verify_cert`, `record`, `replay`; 16 in totale).

## Installazione

Scarica Pmd 1.0.4 da [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): archivi tar per Linux x86_64 e AArch64 o pacchetto Debian, verificabili con `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

La versione stabile attuale è 1.0.4. La specifica completa è in [SPEC.md](SPEC.md) (in inglese); questa pagina è un riassunto.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
