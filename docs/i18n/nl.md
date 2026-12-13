# Pmd — Nederlands (summary)

Pmd is een binaire programmeertaal met vaste frames voor AI-agenten, vanaf nul ontworpen en geïmplementeerd. Programma's zijn grafen van instructieframes van 16 bytes; een statische verifier controleert SSA-volgorde, grenzen, type-lanes, functiesignaturen, oproeplimieten en toegekende capabilities vóór elke uitvoering.

## Installatie

Vanuit een release-tarball, een .deb-pakket of door de broncode met Cargo te bouwen (geen externe crates).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Functies

- 116 opcodes, verifier, assembler (.pds), interpreter, decompiler
- AOT-native compiler voor Linux x86_64 en AArch64 (alle 116 opcodes, SIMD-vectorcodegen)
- Pmd Web: HTTP/1.1-server waarvan de handler in Pmd zelf is geschreven (keep-alive, chunked, gzip)
- Pakketbeheerder: pad-, registry-map- en git-afhankelijkheden met checksum-lockfile
- MCP-server (tools/resources/prompts), LSP (completion/hover/definition), frame-debugger
- AWS Lambda custom runtime

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks en AI-ondersteuning (1.0.6):** dezelfde workloads gemeten in 11 talen (Pmd interpreter/native, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; best of 5 inclusief opstart, opstartrij best of 20, outputs op gelijkheid gecontroleerd; methode, tabellen en grenzen volledig in `benchmarks/RESULTS.md`, reproduceerbaar met `python3 benchmarks/bench.py`). Deze meting draaide op een andere, drukkere gedeelde host (AMD EPYC 9D64) dan de 1.0.6-registratie, dus absolute cijfers zijn niet direct vergelijkbaar tussen releases; `benchmarks/RESULTS.md` bevat ook voor/na-metingen uit dezelfde sessie. Verschillen onder ~20% zijn gelijkstand. Pmd native is het snelst bij vector (7.5 ms), opstart (0.6 ms) en array-scan (1.3 ms), en gelijk met Zig bij bestand schrijven+lezen (93.6 tegenover 94.0 ms); fib (8.0 ms) verliest van C/C++/Zig/Rust/Go en wint van Bun/Java/Node/Deno/Python; strings (18.8 ms) verliezen van Go/C/Zig/Bun en winnen van Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) wint van Go/Zig/Java/Node/Deno/Python en verliest van Bun en de handgeschreven Rust-/C-/C++-parsers (niet vergelijkbaar — zie RESULTS.md); arrays (7.1 ms) verliezen van Rust/Go/C/Zig. HTTP over één keep-alive-verbinding: Pmd `/api/hello` 4964 req/s tegenover Go `net/http` 4893 (`/health` 5790 tegenover 4996, `/` 3713 tegenover 4649). De verifier controleerde een programma van 100k frames in 171.4 ms. De MCP-server biedt **20 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`) met gestructureerde diagnostiek (stabiele foutcode, frame-/regelpositie, correctiehint), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` en uitvoerbare `examples/agent/`-programma's voor AI-agenten.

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

**Pmd 1.0.3 — analysetools voor agents:** `pmd repair` verandert een kapot programma in een gestructureerde diagnose plus machineleesbare patches en past veilige correcties (ontbrekende capability, ondubbelzinnige opcode-/capability-typo) in een lus toe tot verificatie slaagt; `pmd audit` rapporteert gedeclareerde versus werkelijk gebruikte capabilities en elke effectplek, met een allow/deny-policyoordeel voor CI; `pmd diff` vergelijkt twee programma's via een canonieke SHA-256-vingerafdruk (commentaar en SSA-hernoemingen zijn onzichtbaar), met opcode-/capability-/signatuurwijzigingen en gedragsrisicovlaggen; `pmd budget` schat uitgevoerde frames (constante lussen gevouwen), aanroepdiepte/-aantal en arena-geheugen tegen caller-budgetten. Alle vier zijn ook MCP-tools (12 in totaal), ondersteunen `--json` en CI-exitcodes, en voeren het geanalyseerde programma nooit uit.

**Pmd 1.0.4 — bewijscertificaten en deterministische replay:** `pmd certify` geeft een JSON-bewijscertificaat (`pmd-proof-certificate/1`) af voor een programma dat de verificatie doorstaat — semantische vingerafdruk, gedeclareerde/gebruikte capabilities, effectlocaties, oproeplimieten en een budgetoverzicht, verzegeld met een SHA-256-digest; `pmd verify-cert` verifieert het programma onafhankelijk opnieuw en herberekent elk veld (exitcode 1 als het ongeldig is), zodat een certificaat geen ander programma, bredere capabilities of hogere limieten kan legitimeren. Het is geen cryptografische handtekening: iedereen kan een programma certificeren dat met precies die capabilities echt verifieert. `pmd record` voert een programma uit in de interpreter en legt elk capability-effect (klok, willekeur, bestanden, FFI, afdrukken) in volgorde vast, met een hash-keten; `pmd replay` voert het opnieuw uit met de vastgelegde uitvoer als invoer, zonder de klok of toevalsgenerator te lezen, bestanden aan te raken of FFI aan te roepen, en eindigt met exitcode 1 bij elke afwijking. Een opname bevat de gegevens die effecten teruggaven, behandel haar dus als gevoelig. Alle vier zijn ook MCP-tools (`certify`, `verify_cert`, `record`, `replay`; 16 in totaal).

**Pmd 1.0.5 — uitgebreide benchmarks en prestatiecorrecties:** de suite groeide naar 11 talen met een HTTP-vergelijking tegen Go `net/http`, en bevat twee rondes gemeten optimalisaties. Ronde 1: native bestands-I/O leest exact de `fstat`-grootte met een padbuffer op de stack (voorheen 64 KiB reserve met verdubbeling, ~192 KiB heap-groei per kleine lezing), bestand 44B schrijven+lezen x2000 native 81.1 ms (1.0.2, trager dan de interpreter) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` van de interpreter lenen de slot in plaats van bij elke lezing de hele array te klonen, array-scan x100k interpreter 2508.5 → 17.2 ms (~146x); weglaten van de validiteitscontrole voor bewezen operanden in de AOT (x86_64 + AArch64). Ronde 2: argumentlijsten worden op de stack in plaats van de heap bij elke aanroep gealloceerd — samen met het weglaten van de validiteitscontrole fib(27) native 20.4 ms (1.0.2) → 4.9 ms; de HTTP-handler wordt direct op de verbindingsthread aangeroepen, zonder thread met 256 MB stack te starten en zonder herverificatie per request — `/api/hello` stijgt ~2.9x naar 9564 req/s, `/` ~2.3x naar 7991 req/s, dicht bij Go 10531/11139; array-copy-on-write gebruikt `rep movsb`; de vectorloop is 4 SSE2-paren uitgerold (8 f64/iteratie) — voor de laatste twee wordt geen winst geclaimd, de ruis van de gedeelde VM overstemt die. Waarom vector/JSON/arrays achterblijven bij de native groep: vector is SSE2 2-wide, geen AVX2, met 4 aparte passes zonder fusie; JSON alloceert per node; arrays kopiëren bij elke set. Het `.pd`-binaire formaat versie 1.2, de 112 opcodes en de 16 MCP-tools zijn ongewijzigd.

**Pmd 1.0.6 — prestaties voor vector, JSON en kleine arrays:** AVX2-runtime-dispatch (CPUID/OSXSAVE/XCR0) met SSE2-fallback en een gefuseerde binop/binop/cmp/select_zero/reduce_sum-keten (één lus, geen tussen-vectoren; NEON op AArch64) brachten vector native in dezelfde sessie van 220.5 naar 7.8 ms, met 7.5 ms snelste in de 11-talen-tabel. JSON kreeg zero-copy string-slices, chunked stringify, een integer-snelpad en O(1)-opgeslagen diepte in de native runtime, plus Arc-gedeelde waarden en dead-source-move in de interpreter (JSON-interpreter 575.8 → ~290 ms dezelfde sessie). Arrays worden ter plekke gezet als de bron aantoonbaar dood is en kleine niet-ontsnappende arrays gebruiken een 128-byte stack-scratch (arrays native 12.2 → 7.1 ms dezelfde sessie). Losse AVX2 cmp/select_zero worden nog niet apart geëmitteerd. Het `.pd`-binaire formaat versie 1.2, de 112 opcodes en de 16 MCP-tools zijn ongewijzigd.

**Pmd 1.0.7 — Windows/macOS-backends, SQLite, WebSocket en TLS:** `pmd build --target windows-x86_64` maakt een PE32+-consoleprogramma (kernel32-imports: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) en `--target macos-arm64` een Mach-O-arm64-programma (libSystem `_mmap`/`_write`/`_exit`, ad-hoc handtekening). Beide dekken in 1.0.7 alleen de inline kernset van 59 opcodes; host-operatie-opcodes (strings, JSON, bestanden, FFI, SQLite, `print_str`/`print_f`) worden bij naam geweigerd — nog geen volledige Windows/macOS-pariteit dus; Linux x86_64/AArch64 blijven de volledige 116-opcode-doelen. Vier nieuwe SQLite-opcodes (`sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close`, 0xd3–0xd6, capability `db`) gebruiken de systeem-`libsqlite3` via dlopen in de interpreter en Linux-native binaries; resultaten zijn JSON-arrays van objecten (limiet 100.000 rijen). Pmd Web krijgt een RFC 6455 WebSocket-echo-endpoint op `/ws` (tekst/binaire echo, ping→pong, close-handshake; geen programmeerbare pub/sub-bus) en ingebouwde TLS-terminatie via systeem-OpenSSL (`pmd serve --tls-cert PEM --tls-key PEM`; ontbrekende libssl is een startfout, nooit stille plaintext-fallback). GitHub Actions draait nu een macOS/Windows/Ubuntu-matrix (x86_64 + ARM64) die PE/Mach-O/ELF-uitvoer native uitvoert. Het `.pd`-binaire formaat versie 1.2 blijft ongewijzigd; de ISA groeit naar 116 opcodes en MCP blijft 16 tools.

**Pmd 1.0.12 — native prestaties:** x86_64-codegeneratie telt het stappenbudget omlaag, cached het vorige frame-resultaat in rax, vouwt const_i64 tot immediates, vult kleine scratch-arrays met SSE en inlinet const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (foutpaden via de ingebedde runtime). Zelfde sessie, best-of-9 incl. start: fib(27) 5,14→3,57 ms, strings x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, kleine arrays x200k 7,34→1,75 ms (gedeelde VM, ruis). Binair formaat 1.2, 116 opcodes, 16 MCP-tools ongewijzigd.

## Status

Versie 1.0.19 (fase 9). De volledige specificatie is SPEC.md (Engels); deze pagina is een samenvatting.

## Bekende grenzen

Geen ingebouwde TLS (gebruik een reverse proxy), geen HTTP/2/WebSockets, closures met vaste signatuur fn(i64) -> i64, pakketversies exact vastgepind, registries zijn mappen (nog geen gehoste dienst).

Volledige documentatie: SPEC.md en README.md in de repository-root.

Opmerking: machinaal vertaalde samenvatting, nog geen native review.

## Positionering (1.0.11)

Pmd richt zich op het segment AI-native secure execution runtime: mensen stellen eisen en grenzen, de agent levert het programma, de verifier controleert vóór uitvoering en capabilities begrenzen effecten. Eerlijke vergelijking met WebAssembly/eBPF/LLVM IR/PCC en verifiergrenzen in `docs/POSITIONING.md`. Agent- en eerlijke-benchmarkharnesses: `benchmarks/agent_harness.py` en `benchmarks/fair_vector.py`; de gesimuleerde agent valideert alleen de pipeline, geen model.

## Proof pack (1.0.13)

`docs/PROOF_PACK.md` legt de reproduceerbare end-to-end controle vast: build uit schone broncode, website geserveerd door Pmd, Pmd + SQLite API (`examples/proof_pack/`) en echte HTTP-loadtest (`benchmarks/proof_pack.py`, 2000 verzoeken, gelijktijdigheid 16, nul fouten op 2026-12-12 op een gedeelde VM).

## Windows-fixes, `.well-known` en prestaties (1.0.14)

De Windows-PE-schrijver emitteert nu de SIB-byte voor `[rsp+disp]`-locals in zijn `write_all`-helper (zonder die werd de displacement als een valse SIB gedecodeerd), de faculteitstest van de kernset definieert `%one` vóór de sprong en controleert de interpreteruitvoer op elke host, en de interpreter laadt SQLite op Windows via `LoadLibraryA` (`winsqlite3.dll`, daarna `sqlite3.dll`; een ontbrekende bibliotheek blijft de benoemde fout `libsqlite3 not found`). `pmd serve` bedient een eerste padsegment dat exact `.well-known` is (bijv. `/.well-known/mcp.json`); alle andere puntsegmenten blijven 403. De interpreter alloceert niet langer per aanroep segmentnaam/call-stack-item of slotbuffer, indexeert zijn dead-source-cache per segment en peekt string-/JSON-/vectoroperanden in plaats van ze te klonen; native x86_64-code slaat het materialiseren over van `const_i64`-waarden waarvan alle gebruiken tot immediates vouwen en cachet de argumentlijstpointer in rax door `arg`/`arg_push`/`call`. Binair formaat 1.2, 116 opcodes, 16 MCP-tools ongewijzigd. Native Windows-uitvoering moet nog worden bevestigd door de windows-2025-CI-job.

## Fixes uit de technische review (1.0.15)

Repair voegt standaard nooit een capability toe: keur goed met `--allow-capability-escalation` of `--allow a,b` (`--deny` wint altijd); elke capability-beslissing staat in het audittrail. Repair-patches zijn typebewust en worden vóór teruggave geverifieerd door opnieuw te assembleren (`add_i` bij i64+str stelt geen `add_f` meer voor); ongedefinieerde variabelen worden alleen automatisch hersteld bij één unieke geverifieerde kandidaat. De verifier weigert nu statisch bewijsbaar ongeldige array-indexen (constante index + bekende lengte, negatieve index, lege array); dynamische indexen behouden de runtime-controle. Proof-certificaten bevatten hun reikwijdte/TCB en weigeren oude versies, gewijzigde bytes, gewijzigde capabilities, onbekende velden en niet-overeenkomende programma's. SQLite-laadfouten noemen elke geprobeerde kandidaat, de OS-loaderfout en ontbrekende `sqlite3_*`-symbolen (`PMD_SQLITE_LIBRARY` pint een bibliotheek). Geseede differentiële/fuzz-tests vergelijken interpreter, oracle en native. Eerlijke grenzen (breedsprakige syntaxis, grote programma's, onbewezen tokenbesparing, native HTTP, intentiebegrip van repair) staan in `docs/LIMITATIONS.md`; er wordt geen tokenbesparingscijfer geclaimd. Binair formaat 1.2, 116 opcodes, 16 MCP-tools ongewijzigd.

## Differentiële tests, bounds-bewijs, telemetrie (1.0.16)

Differentiële testengine (`pmd difftest`, 10.000 programma's met seed tegen oracle + native subset), statisch bounds-bewijs in proof-certificaten (constante- + intervalanalyse), opt-in telemetrie per instructie (`pmd telemetry`); MCP groeit naar 19 tools.

## Geversioneerd geheugeneigendom (1.0.18)

Geversioneerd geheugeneigendom voor eigen `vec<f64>`-buffers in main-code: `own NAME vec_f64 COUNT gen KIND [PARAM]` declareert een buffer, `%s = own_snapshot NAME` neemt een onveranderlijke snapshot plus generatietoken, en `%n = own_mutate %token %vec` verbruikt het levende token, installeert de nieuwe vector en geeft de volgende generatie terug. De verifier volgt het levende token per buffer en wijst verouderde tokens, aliasconflicten, dubbele mutatie, snapshots na mutatie, mutatie in getelde loops, voorwaardelijke mutatie gevolgd door verdere mutatie en eigendom in functies af; oudere snapshots blijven als gewone vectoren leesbaar. De runtime-generatiecontrole wordt nooit uitgeschakeld. Geen nieuwe opcodes (nog steeds 116), binair formaat 1.2 ongewijzigd (eigen buffers gebruiken arena-descriptor kind=1, die oudere verifiers fail-closed afwijzen, plus een flags-byte op het `load_arena`-frame). `pmd ownership <file> [--json]` en de MCP-tool `ownership` rapporteren het bewijs; MCP groeit naar 20 tools.

## Uitgebreide SIMD-operatorfusie (1.0.19)

Native gefuseerde vectorketens op x86_64 dekken nu tot drie aaneengeschakelde f64-binops met een optioneel cmp/select_zero-filter, eindigend in reduce_sum of een opgeslagen vector, plus kale filter-reduce en map-reduce met één binop. Zelfstandige vec cmp/select/select_zero emitteren AVX2, terwijl de SSE2-/scalaire fallback ongewijzigd blijft, de width cap nog steeds SSE2 afdwingt en fusion=off ketenfusie uitschakelt met identieke resultaten. Geen nieuwe opcodes (116), binair formaat 1.2 ongewijzigd, MCP nog steeds 20 tools en 246 tests. AArch64 NEON-emissie en de interpreter zijn ongewijzigd, en packed reduce_sum reassocieert nog steeds zoals voorheen.
