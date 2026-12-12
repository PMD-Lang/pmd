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

- 112 opcodes, verifier, assembler (.pds), interpreter, decompiler
- AOT-native compiler voor Linux x86_64 en AArch64 (alle 112 opcodes, SIMD-vectorcodegen)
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

**Benchmarks en AI-ondersteuning:** gemeten vergelijking native vs interpreter (beste van 5 runs, inclusief opstarttijd; volledige methode en beperkingen in `benchmarks/RESULTS.md`, reproduceerbaar met `python3 benchmarks/bench.py`): fib(27) **22,4x**, strings **10,7x**, JSON **2,1x**, vectoren **1,8x**, en native **verliest** bij bestands-I/O (**0,4x**); Pmd Web serveerde `/api/hello` met **2.948 req/s** en de verifier controleerde een programma van 100k frames in **246 ms**. De MCP-server biedt nu **16 tools** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) met gestructureerde diagnostiek (stabiele foutcode, frame-/regelpositie, hersteltip), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` en uitvoerbare `examples/agent/`-programma's voor AI-agents.

**Pmd 1.0.3 — analysetools voor agents:** `pmd repair` verandert een kapot programma in een gestructureerde diagnose plus machineleesbare patches en past veilige correcties (ontbrekende capability, ondubbelzinnige opcode-/capability-typo) in een lus toe tot verificatie slaagt; `pmd audit` rapporteert gedeclareerde versus werkelijk gebruikte capabilities en elke effectplek, met een allow/deny-policyoordeel voor CI; `pmd diff` vergelijkt twee programma's via een canonieke SHA-256-vingerafdruk (commentaar en SSA-hernoemingen zijn onzichtbaar), met opcode-/capability-/signatuurwijzigingen en gedragsrisicovlaggen; `pmd budget` schat uitgevoerde frames (constante lussen gevouwen), aanroepdiepte/-aantal en arena-geheugen tegen caller-budgetten. Alle vier zijn ook MCP-tools (12 in totaal), ondersteunen `--json` en CI-exitcodes, en voeren het geanalyseerde programma nooit uit.

**Pmd 1.0.4 — bewijscertificaten en deterministische replay:** `pmd certify` geeft een JSON-bewijscertificaat (`pmd-proof-certificate/1`) af voor een programma dat de verificatie doorstaat — semantische vingerafdruk, gedeclareerde/gebruikte capabilities, effectlocaties, oproeplimieten en een budgetoverzicht, verzegeld met een SHA-256-digest; `pmd verify-cert` verifieert het programma onafhankelijk opnieuw en herberekent elk veld (exitcode 1 als het ongeldig is), zodat een certificaat geen ander programma, bredere capabilities of hogere limieten kan legitimeren. Het is geen cryptografische handtekening: iedereen kan een programma certificeren dat met precies die capabilities echt verifieert. `pmd record` voert een programma uit in de interpreter en legt elk capability-effect (klok, willekeur, bestanden, FFI, afdrukken) in volgorde vast, met een hash-keten; `pmd replay` voert het opnieuw uit met de vastgelegde uitvoer als invoer, zonder de klok of toevalsgenerator te lezen, bestanden aan te raken of FFI aan te roepen, en eindigt met exitcode 1 bij elke afwijking. Een opname bevat de gegevens die effecten teruggaven, behandel haar dus als gevoelig. Alle vier zijn ook MCP-tools (`certify`, `verify_cert`, `record`, `replay`; 16 in totaal).

## Status

Versie 1.0.4 (fase 9). De volledige specificatie is SPEC.md (Engels); deze pagina is een samenvatting.

## Bekende grenzen

Geen ingebouwde TLS (gebruik een reverse proxy), geen HTTP/2/WebSockets, closures met vaste signatuur fn(i64) -> i64, pakketversies exact vastgepind, registries zijn mappen (nog geen gehoste dienst).

Volledige documentatie: SPEC.md en README.md in de repository-root.

Opmerking: machinaal vertaalde samenvatting, nog geen native review.
