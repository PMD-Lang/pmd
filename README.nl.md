[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Een 128-bits binaire programmeertaal voor AI-agenten

**Pmd is een binaire programmeertaal die AI-agenten schrijven, verifiëren en uitvoeren.** Programma's zijn grafen van vaste instructieframes van 16 bytes. Een statische verificator controleert vóór uitvoering de structuur, grenzen, typen, aanroeplimieten en capaciteitsrechten, en de symbolische assemblervorm (`.pds`) houdt programma's leesbaar voor mensen en agenten.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.5](https://img.shields.io/badge/Version-1.0.5-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Functies

- 112 opcodes, één vast frameformaat (`.pd`, binair formaat versie 1.2), verificatie vóór uitvoering
- Native AOT-compiler met volledige dekking voor Linux x86_64 en AArch64, SIMD-vectorcode
- Pmd Web: HTTP/1.1-server waarvan de handlers in Pmd zelf worden geschreven
- AWS Lambda custom runtime, pakketbeheerder, MCP- en LSP-servers, formatter en frame-debugger
- Geen externe crates; bouwen kan met alleen Cargo

**Benchmarks en AI-ondersteuning (1.0.5):** dezelfde workloads gemeten in 11 talen (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 inclusief opstart, opstartrij best of 20, outputs op gelijkheid gecontroleerd; methode, tabellen en grenzen volledig in `benchmarks/RESULTS.md`, reproduceerbaar met `python3 benchmarks/bench.py`). De gedeelde VM is luidruchtig: verschillen onder ~20% zijn gelijkstand, en de vector/strings-cijfers schommelen tussen runs door gedeelde geheugenbandbreedte-/CPU-contentie. Pmd native is het snelst bij opstart (0.2 ms) en array-scan (1.0 ms); bestand schrijven+lezen (30.2 ms) zit vlak achter Zig (28.7) en vóór Rust/C/C++/Go; fib (4.9 ms) verliest van C/C++/Zig/Rust/Go en wint van Bun/Java/Node/Deno/Python; strings (20.9 ms) winnen van Java/Node/Deno/Python (Rust 22.5 is gelijkstand) en verliezen van Go/C/Zig/C++/Bun; JSON (202.7 ms) wint van Go/Zig/Java/Node/Python en verliest van Bun/Deno en de handgeschreven Rust-/C-/C++-parsers (niet vergelijkbaar — zie RESULTS.md); vector (90.7 ms) en arrays (11.7 ms) blijven achter bij de native groep. HTTP over één keep-alive-verbinding: Pmd `/api/hello` 9564 req/s tegenover Go `net/http` 10531 (krap; `/health` 10201 tegenover 11064, `/` 7991 tegenover 11139). De verifier controleerde een programma van 100k frames in 133.7 ms. De MCP-server biedt **16 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) met gestructureerde diagnostiek (stabiele foutcode, frame-/regelpositie, correctiehint), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` en uitvoerbare `examples/agent/`-programma's voor AI-agenten.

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

**Pmd 1.0.3 — analysetools voor agents:** `pmd repair` verandert een kapot programma in een gestructureerde diagnose plus machineleesbare patches en past veilige correcties (ontbrekende capability, ondubbelzinnige opcode-/capability-typo) in een lus toe tot verificatie slaagt; `pmd audit` rapporteert gedeclareerde versus werkelijk gebruikte capabilities en elke effectplek, met een allow/deny-policyoordeel voor CI; `pmd diff` vergelijkt twee programma's via een canonieke SHA-256-vingerafdruk (commentaar en SSA-hernoemingen zijn onzichtbaar), met opcode-/capability-/signatuurwijzigingen en gedragsrisicovlaggen; `pmd budget` schat uitgevoerde frames (constante lussen gevouwen), aanroepdiepte/-aantal en arena-geheugen tegen caller-budgetten. Alle vier zijn ook MCP-tools (12 in totaal), ondersteunen `--json` en CI-exitcodes, en voeren het geanalyseerde programma nooit uit.

**Pmd 1.0.4 — bewijscertificaten en deterministische replay:** `pmd certify` geeft een JSON-bewijscertificaat (`pmd-proof-certificate/1`) af voor een programma dat de verificatie doorstaat — semantische vingerafdruk, gedeclareerde/gebruikte capabilities, effectlocaties, oproeplimieten en een budgetoverzicht, verzegeld met een SHA-256-digest; `pmd verify-cert` verifieert het programma onafhankelijk opnieuw en herberekent elk veld (exitcode 1 als het ongeldig is), zodat een certificaat geen ander programma, bredere capabilities of hogere limieten kan legitimeren. Het is geen cryptografische handtekening: iedereen kan een programma certificeren dat met precies die capabilities echt verifieert. `pmd record` voert een programma uit in de interpreter en legt elk capability-effect (klok, willekeur, bestanden, FFI, afdrukken) in volgorde vast, met een hash-keten; `pmd replay` voert het opnieuw uit met de vastgelegde uitvoer als invoer, zonder de klok of toevalsgenerator te lezen, bestanden aan te raken of FFI aan te roepen, en eindigt met exitcode 1 bij elke afwijking. Een opname bevat de gegevens die effecten teruggaven, behandel haar dus als gevoelig. Alle vier zijn ook MCP-tools (`certify`, `verify_cert`, `record`, `replay`; 16 in totaal).

**Pmd 1.0.5 — uitgebreide benchmarks en prestatiecorrecties:** de suite groeide naar 11 talen met een HTTP-vergelijking tegen Go `net/http`, en bevat twee rondes gemeten optimalisaties. Ronde 1: native bestands-I/O leest exact de `fstat`-grootte met een padbuffer op de stack (voorheen 64 KiB reserve met verdubbeling, ~192 KiB heap-groei per kleine lezing), bestand 44B schrijven+lezen x2000 native 81.1 ms (1.0.2, trager dan de interpreter) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` van de interpreter lenen de slot in plaats van bij elke lezing de hele array te klonen, array-scan x100k interpreter 2508.5 → 17.2 ms (~146x); weglaten van de validiteitscontrole voor bewezen operanden in de AOT (x86_64 + AArch64). Ronde 2: argumentlijsten worden op de stack in plaats van de heap bij elke aanroep gealloceerd — samen met het weglaten van de validiteitscontrole fib(27) native 20.4 ms (1.0.2) → 4.9 ms; de HTTP-handler wordt direct op de verbindingsthread aangeroepen, zonder thread met 256 MB stack te starten en zonder herverificatie per request — `/api/hello` stijgt ~2.9x naar 9564 req/s, `/` ~2.3x naar 7991 req/s, dicht bij Go 10531/11139; array-copy-on-write gebruikt `rep movsb`; de vectorloop is 4 SSE2-paren uitgerold (8 f64/iteratie) — voor de laatste twee wordt geen winst geclaimd, de ruis van de gedeelde VM overstemt die. Waarom vector/JSON/arrays achterblijven bij de native groep: vector is SSE2 2-wide, geen AVX2, met 4 aparte passes zonder fusie; JSON alloceert per node; arrays kopiëren bij elke set. Het `.pd`-binaire formaat versie 1.2, de 112 opcodes en de 16 MCP-tools zijn ongewijzigd.

## Installatie

Download Pmd 1.0.5 van [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): tarballs voor Linux x86_64 en AArch64 of het Debian-pakket, te verifiëren met `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

De huidige stabiele versie is 1.0.5. De volledige specificatie staat in [SPEC.md](SPEC.md) (Engels); deze pagina is een samenvatting.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
