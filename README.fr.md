[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Un langage de programmation binaire 128 bits pour agents IA

**Pmd est un langage de programmation binaire conçu pour que les agents IA écrivent des logiciels avec, les vérifient et les exécutent.** Les programmes sont des graphes de trames d'instructions fixes de 16 octets. Un vérificateur statique contrôle la structure, les bornes, les types, les limites d'appel et les autorisations avant toute exécution, et la forme assembleur symbolique (`.pds`) garde les programmes lisibles pour les humains comme pour les agents.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Fonctionnalités

- 116 opcodes, un format de trame fixe unique (`.pd`, format binaire version 1.2), vérification avant exécution
- Compilateur AOT natif couvrant intégralement Linux x86_64 et AArch64, génération de code vectoriel SIMD
- Pmd Web : serveur HTTP/1.1 dont les gestionnaires sont écrits en Pmd même
- Runtime personnalisé AWS Lambda, gestionnaire de paquets, serveurs MCP et LSP, formateur et débogueur par trame
- **Extensions pour agents IA** — plugin Claude Code + marketplace auto-hébergée (`claude plugin marketplace add PMD-Lang/pmd`), plugin/skill Codex, règles Cursor, extension VS Code (`.vsix`, avec client LSP et fournisseur MCP), extension Gemini CLI, règles Cline et skill portable `skills/pmd/` ; configuration MCP toujours `command: "pmd"` + `args: ["mcp"]`, outils avec annotations distinguant analyse en lecture seule et exécution. Guide : `docs/AGENT_EXTENSIONS.md`.
- Aucune crate externe ; Cargo suffit pour compiler
- **Fusion d'opérateurs SIMD étendue** — les chaînes vectorielles fusionnées natives x86_64 couvrent désormais jusqu'à trois binops f64 enchaînés avec un filtre cmp/select_zero optionnel, se terminant par reduce_sum ou un vecteur stocké, plus le filter-reduce nu et le map-reduce à un binop ; les vec cmp/select/select_zero autonomes émettent de l'AVX2 (repli SSE2/scalaire inchangé, le width cap force toujours SSE2, fusion=off désactive la fusion de chaînes avec des résultats identiques). Aucun nouvel opcode (116), format binaire 1.2 inchangé, MCP toujours 20 outils, 246 tests. L'émission AArch64 NEON et l'interpréteur sont inchangés ; le reduce_sum packé réassocie toujours comme avant.
- **Allocation de registres par balayage linéaire** — l'AOT natif x86_64 alloue les valeurs scalaires i64/bool/f64 dans r8..r11 par balayage linéaire des intervalles de vie SSA ; l'emplacement de frame reste le spill home, les intervalles se terminent aux appels/fusions/boucles, `PMD_REGALLOC=off` restaure l'émission frame-slot pure. AArch64 et interpréteur inchangés. Aucun nouvel opcode (116), format binaire 1.2 inchangé, MCP toujours 20 outils, 251 tests.
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **Vérification formelle de correction** — un fragment central de 21 opcodes i64/bool porte un objet de preuve par dérivation de types qu'un vérificateur indépendant redérive depuis le programme ; les preuves forgées, modifiées, rescellées ou d'un autre programme sont rejetées. Théorème `core-soundness/1` : l'évaluation dans la sémantique de référence ne se bloque jamais — elle se termine normalement ou par une erreur définie (débordement, division par zéro, profondeur d'appel, budget d'appels) en `(call_budget + 1) * frames` pas. Définition/dominance requise ; les 95 autres opcodes, la génération de code AOT native et la sécurité mémoire de l'hôte sont explicitement hors périmètre (`docs/FORMAL.md`). Via `pmd formal`, l'outil MCP `formal` et `formalEvidence` dans les certificats. Aucun nouvel opcode (116), format binaire 1.2 inchangé, MCP passe à 22 outils, 273 tests.
- **Exécution colonnaire** — un moteur de colonnes typées côté hôte convertit des données en lignes (tableau JSON d'objets, la forme de `sqlite_query`, ou buffers arena/owned d'un programme) en colonnes f64/i64/bool/chaînes encodées par dictionnaire, avec bitmaps de validité et métadonnées zone-map par bloc ; un filtre de comparaison plus un agrégat `count`/`sum`/`min`/`max`/`avg` s'exécute par lots de 1024 lignes avec saut de blocs, via `pmd columnar` et l'outil MCP `columnar`. Les nulls ne correspondent jamais à un filtre et sont sautés par les agrégats ; sommes bit-identiques au scan par lignes ; `PMD_COLUMNAR=off` est ce fallback par lignes. La conversion coûte du temps réel : à 1M de lignes, une seule requête sur des données fraîches perd contre le scan par lignes (ratio première requête ~0,19x) et la table s'amortit après environ 5 requêtes répétées. Aucun nouvel opcode (116), format binaire 1.2 inchangé, MCP passe à 21 outils, 265 tests.
- **Saut de blocs ZoneMap** — l'interpréteur met en cache les métadonnées min/max par bloc pour les buffers arena/owned `vec<f64>` (par génération de propriété) et saute les blocs qui ne peuvent pas correspondre au motif cmp+select_zero+reduce_sum ou cmp+reduce_count ; résultats bit-identiques, `PMD_ZONEMAP=off` désactive, `pmd zonemap` rapporte les métadonnées. Aussi un build Linux glibc dynamique à côté du musl statique (musl ne peut pas dlopen, SQLite/FFI/TLS de l'interpréteur exige glibc/.deb) et correction d'un panic du compilateur natif avec main vide. Aucun nouvel opcode (116), format binaire 1.2 inchangé, MCP toujours 20 outils, 258 tests.

**Benchmarks et support IA :** les mêmes charges mesurées dans 11 langages (Pmd interpréteur/natif, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python ; meilleur de 5 démarrage inclus, ligne de démarrage meilleur de 20, sorties vérifiées égales ; méthode, tableaux et limites complets dans `benchmarks/RESULTS.md`, reproductible avec `python3 benchmarks/bench.py`). Cette mesure a tourné sur un hôte partagé différent et plus chargé (AMD EPYC 9D64) que l'enregistrement, donc les chiffres absolus ne sont pas directement comparables entre versions ; `benchmarks/RESULTS.md` contient aussi des mesures avant/après de la même session. Les écarts sous ~20 % sont des égalités. Pmd natif est le plus rapide en vector (7.5 ms), au démarrage (0.6 ms) et au balayage de tableau (1.3 ms), et à égalité avec Zig en écriture+lecture de fichier (93.6 contre 94.0 ms) ; fib (8.0 ms) perd contre C/C++/Zig/Rust/Go et bat Bun/Java/Node/Deno/Python ; les chaînes (18.8 ms) perdent contre Go/C/Zig/Bun et battent Rust/C++/Java/Node/Deno/Python ; JSON (201.5 ms) bat Go/Zig/Java/Node/Deno/Python et perd contre Bun et les parseurs Rust/C/C++ écrits à la main (non comparable — voir RESULTS.md) ; arrays (7.1 ms) perdent contre Rust/Go/C/Zig. HTTP sur une seule connexion keep-alive : Pmd `/api/hello` 4964 req/s contre Go `net/http` 4893 (`/health` 5790 contre 4996, `/` 3713 contre 4649). Le vérifieur a contrôlé un programme de 100k frames en 171.4 ms. Le serveur MCP expose **22 outils** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`) avec diagnostics structurés (code d'erreur stable, position frame/ligne, conseil de correction), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` et des programmes `examples/agent/` exécutables pour les agents IA.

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

## Historique des versions

| Version | Points forts |
|---|---|
| 1.0.28 | Cross-platform distribution: Windows x86_64 zip + macOS arm64/x86_64 tarballs in every release, Homebrew tap, Scoop bucket, install.ps1 with checksum verification, prepared winget/Chocolatey/AUR/Snap/nixpkgs manifests; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.27 | AI agent extensions: portable skill, Claude Code plugin + self-hosted marketplace, Codex plugin/skill, Cursor rules, VS Code extension (.vsix with LSP client + MCP provider), Gemini CLI extension, Cline rules; MCP tool annotations (read-only analysis vs destructive/open-world execution), pmd new scaffolds AGENTS.md + .mcp.json, MCP config samples fixed to command "pmd" + args ["mcp"]; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.26 | Correctness fixes: repair capability policy reads declared caps from the assembled program (cap whitespace variants cannot bypass --deny), native frame stack sized from declared call depth (deep recursion with many locals no longer segfaults), MCP run keeps partial stdout, JSON -0 keeps its sign, arena seq_mod validation, suggest-only number-to-path/SQL conversions, packaged-asset audit with LICENSE-APACHE and 644/755 permissions; 293 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.25 | Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 285 tests. |
| 1.0.24 | Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests. |
| 1.0.23 | Formal soundness verification: 21-opcode i64/bool core fragment with typing-derivation proof objects re-validated by an independent checker (never-stuck theorem, defined errors only, step bound, explicit TCB; pmd formal + MCP formal + certificate formalEvidence); other 95 opcodes/native AOT/host memory safety explicitly not covered; no new opcodes, binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests. |
| 1.0.22 | Columnar execution: host typed-column engine over JSON/SQLite rows and arena buffers (f64/i64/bool/dictionary strings, validity bitmaps, zone-map block skipping, batched filter+aggregate, bit-identical sums, PMD_COLUMNAR=off row fallback; conversion cost and ~5-query break-even at 1M rows measured); no new opcodes, binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests. |
| 1.0.21 | ZoneMap block skipping (interpreter min/max metadata, generation-keyed, bit-identical, PMD_ZONEMAP=off); glibc dynamic Linux build + .deb Depends (musl dlopen limitation documented); empty-main AOT panic fix; no new opcodes, binary format 1.2 unchanged, MCP 20 tools, 258 tests. |
| 1.0.20 | Linear-scan register allocation (native x86_64 scalar values in r8..r11, frame slot spill home, PMD_REGALLOC=off fallback); MCP 20, 251. |
| 1.0.19 | Fusion d'opérateurs SIMD étendue : chaînes fusionnées natives x86_64 jusqu'à trois binops avec filtre cmp/select_zero optionnel se terminant par reduce_sum ou un résultat vectoriel, filter-reduce nu, map-reduce, cmp/select/select_zero autonomes en AVX2 ; correction du -0.0 en fin de chaîne fusionnée ; aucun nouvel opcode, format binaire 1.2 inchangé, MCP 20 outils, 246 tests. |
| 1.0.18 | Propriété mémoire versionnée pour les tampons `vec<f64>` possédés (`own`/`own_snapshot`/`own_mutate`, jetons de génération vérifiés statiquement, contrôle de génération à l’exécution toujours actif ; code principal uniquement, aucun nouvel opcode, format binaire 1.2 inchangé, `pmd ownership`) ; MCP passe à 20 outils. |
| 1.0.17 | Indications de planification matérielle (directive `schedule`, `--schedule`, `PMD_SCHEDULE` ; simple conseil, résultats identiques au bit près, format binaire 1.2 inchangé) et réglage matériel automatique (`pmd autotune`, candidats vérifiés, cache par CPU) ; MCP passe à 19 outils. |
| 1.0.16 | Moteur de tests différentiels (`pmd difftest`, 10 000 programmes à graine contre oracle + sous-ensemble natif), preuve statique de bornes dans les certificats (analyse de constantes et d'intervalles), télémétrie par instruction en opt-in (`pmd telemetry`) ; MCP passe à 18 outils. |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Correctifs Windows (encodage SIB du PE, SQLite via winsqlite3.dll), service statique `.well-known`, performances interpréteur/natif. |
| 1.0.13 | Proof pack : build depuis les sources propres, site servi par Pmd, API Pmd + SQLite, test de charge HTTP enregistré ; correctifs CI macOS/Windows. |
| 1.0.12 | Performance native : génération x86_64 et opérations chaînes/JSON en ligne ; fib, chaînes, JSON et petits tableaux plus rapides dans la même session de mesure. |
| 1.0.11 | Harnais de benchmark pour agents IA (50 tâches), benchmark vector équitable et document de positionnement. |
| 1.0.10 | Corrections multiplateformes : bibliothèque FFI par plateforme dans les tests, échappement des chemins Windows dans le `.pds` généré, étiquettes de version dans la doc. |
| 1.0.9 | Correction HTTP macOS (sockets bloquantes) ; FFI sous Windows ; `bootstrap.cmd` Lambda pour Windows. |
| 1.0.8 | Correction CI : clippy propre sur ARM/macOS/Windows (helpers de test x86_64-Linux sous cfg). |
| 1.0.7 | Backends Windows/macOS (cœur de 59 opcodes), opcodes SQLite (116 au total), écho WebSocket, terminaison TLS. |
| | Performance vector/JSON/petits tableaux : dispatch AVX2 et fusion de boucles, chaînes JSON zero-copy, tableaux en place. |
|  | Benchmarks en 11 langages et comparaison HTTP avec Go ; correctifs de performance fichiers, scan de tableaux et fib. |
| 1.0.4 | Certificats de preuve (`certify`/`verify-cert`) et record/replay déterministe ; MCP passe à 16 outils. |
| 1.0.3 | Outils d'analyse pour agents : `repair`, `audit`, `diff`, `budget` (CLI + MCP). |

Détails complets de chaque version : [CHANGELOG.md](./CHANGELOG.md).

## Installation

Téléchargez Pmd 1.0.28 depuis les [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) : archives pour Linux x86_64 et AArch64 ou paquet Debian, vérifiables avec `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

Windows/macOS: `pmd-1.0.28-windows-x86_64.zip`,
`pmd-1.0.28-macos-arm64.tar.gz`, `pmd-1.0.28-macos-x86_64.tar.gz`;
`brew install PMD-Lang/pmd/pmd` (macOS/Linux),
`scoop bucket add pmd https://github.com/PMD-Lang/scoop-pmd` +
`scoop install pmd` (Windows). Details: docs/DISTRIBUTION.md.


La version stable actuelle est 1.0.28. La spécification complète se trouve dans [SPEC.md](SPEC.md) (en anglais) ; cette page est un résumé.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
