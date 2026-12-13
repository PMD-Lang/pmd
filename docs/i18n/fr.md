# Pmd — Français (summary)

Pmd est un langage de programmation binaire à frames fixes pour agents IA, conçu et implémenté à partir de zéro. Les programmes sont des graphes de frames d'instruction de 16 octets ; un vérificateur statique contrôle l'ordre SSA, les bornes, les lanes de types, les signatures de fonctions, les limites d'appel et les capacités accordées avant toute exécution.

## Installation

Depuis une archive de release, un paquet .deb, ou compilation des sources avec Cargo (aucune crate externe).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Fonctionnalités

- 116 opcodes, vérificateur, assembleur (.pds), interpréteur, décompilateur
- Compilateur AOT natif pour Linux x86_64 et AArch64 (les 116 opcodes, génération vectorielle SIMD)
- Pmd Web : serveur HTTP/1.1 dont le handler est écrit en Pmd (keep-alive, chunked, gzip)
- Gestionnaire de paquets : dépendances par chemin, registre-répertoire et git, lockfile avec sommes de contrôle
- Serveur MCP (tools/resources/prompts), LSP (complétion/survol/définition), débogueur par frame
- **Extensions pour agents IA** — plugin Claude Code + marketplace auto-hébergée (`claude plugin marketplace add PMD-Lang/pmd`), plugin/skill Codex, règles Cursor, extension VS Code (`.vsix`, avec client LSP et fournisseur MCP), extension Gemini CLI, règles Cline et skill portable `skills/pmd/` ; configuration MCP toujours `command: "pmd"` + `args: ["mcp"]`, outils avec annotations distinguant analyse en lecture seule et exécution. Guide : `docs/AGENT_EXTENSIONS.md`.
- Runtime personnalisé AWS Lambda

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks et support IA :** les mêmes charges mesurées dans 11 langages (Pmd interpréteur/natif, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python ; meilleur de 5 démarrage inclus, ligne de démarrage meilleur de 20, sorties vérifiées égales ; méthode, tableaux et limites complets dans `benchmarks/RESULTS.md`, reproductible avec `python3 benchmarks/bench.py`). Cette mesure a tourné sur un hôte partagé différent et plus chargé (AMD EPYC 9D64) que l'enregistrement, donc les chiffres absolus ne sont pas directement comparables entre versions ; `benchmarks/RESULTS.md` contient aussi des mesures avant/après de la même session. (Details: CHANGELOG.md.)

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

**Pmd 1.0.3 — outils d'analyse pour agents :** `pmd repair` transforme un programme cassé en diagnostic structuré plus correctifs lisibles par machine, en appliquant les corrections sûres (capability manquante, faute de frappe opcode/capability sans ambiguïté) en boucle jusqu'à vérification ; `pmd audit` rapporte les capabilities déclarées par rapport à celles réellement utilisées et chaque site d'effet, avec un verdict de politique allow/deny pour la CI ; `pmd diff` compare deux programmes par empreinte SHA-256 canonique (commentaires et renommages SSA invisibles), avec changements d'opcode/capability/signature et drapeaux de risque comportemental ; `pmd budget` estime les frames exécutées (boucles constantes pliées), la profondeur/le nombre d'appels et la mémoire d'arena par rapport aux budgets de l'appelant. Les quatre sont aussi des outils MCP (12 au total), prennent en charge `--json` et les codes de sortie CI, et n'exécutent jamais le programme analysé. (Details: CHANGELOG.md.)

**Pmd 1.0.4 — certificats de preuve et rejeu déterministe :** `pmd certify` émet un certificat de preuve JSON (`pmd-proof-certificate/1`) pour un programme qui passe la vérification — empreinte sémantique, capabilities déclarées/utilisées, sites d'effets, limites d'appel et résumé de budget, scellés par un condensat SHA-256 ; `pmd verify-cert` revérifie le programme et recalcule chaque champ de façon indépendante (code de sortie 1 si invalide), de sorte qu'un certificat ne peut valider ni un autre programme, ni des capabilities plus larges, ni des limites plus hautes. Ce n'est pas une signature cryptographique : n'importe qui peut certifier un programme qui passe réellement la vérification avec exactement ces capabilities. (Details: CHANGELOG.md.)

**Pmd 1.0.5 — benchmarks étendus et correctifs de performance :** la suite est passée à 11 langages avec une comparaison HTTP contre Go `net/http`, et deux rounds d'optimisations mesurées sont inclus. Round 1 : l'I/O fichier native lit exactement la taille `fstat` avec un tampon de chemin sur la pile (avant : réserve de 64 KiB doublée, ~192 KiB de croissance du tas par petite lecture), écriture+lecture 44B x2000 native 81.1 ms (1.0.2, plus lente que l'interpréteur) → 30.2 ms ; `array_len`/`array_i64_get`/`array_f64_get` de l'interpréteur empruntent le slot au lieu de cloner tout le tableau à chaque lecture, balayage x100k interpréteur 2508.5 → 17.2 ms (~146x) ; suppression du contrôle de validité pour les opérandes prouvés dans l'AOT (x86_64 + AArch64). (Details: CHANGELOG.md.)

**Pmd 1.0.6 — performance vector, JSON et petits tableaux :** dispatch AVX2 à l'exécution (CPUID/OSXSAVE/XCR0) avec repli SSE2 et chaîne binop/binop/cmp/select_zero/reduce_sum fusionnée (une boucle, aucun vecteur intermédiaire ; NEON sur AArch64) : vector natif 220.5 → 7.8 ms dans la même session, le plus rapide du tableau 11 langages à 7.5 ms. JSON a reçu des tranches de chaînes zero-copy, un stringify par chunks, un chemin rapide entier et une profondeur stockée O(1) dans le runtime natif, plus des valeurs partagées par Arc et le déplacement de source morte dans l'interpréteur (JSON interpréteur 575.8 → ~290 ms même session). (Details: CHANGELOG.md.)

**Pmd 1.0.7 — backends Windows/macOS, SQLite, WebSocket et TLS :** `pmd build --target windows-x86_64` produit un exécutable console PE32+ (imports kernel32 : VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) et `--target macos-arm64` un exécutable Mach-O arm64 (libSystem `_mmap`/`_write`/`_exit`, signature ad hoc). Les deux ne couvrent en 1.0.7 que le sous-ensemble inline de 59 opcodes ; les opcodes d'opérations hôte (chaînes, JSON, fichiers, FFI, SQLite, `print_str`/`print_f`) sont rejetés nommément — ce n'est donc pas encore une parité Windows/macOS complète ; Linux x86_64/AArch64 restent les cibles complètes à 116 opcodes. (Details: CHANGELOG.md.)

**Pmd 1.0.12 — performance native :** la génération x86_64 compte le budget d'étapes à rebours, met en cache le résultat précédent dans rax, plie const_i64 en immédiats, remplit les petits tableaux scratch en SSE et inline const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (erreurs via le runtime embarqué). Même session, best-of-9 démarrage inclus : fib(27) 5,14→3,57 ms, chaînes x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, petits tableaux x200k 7,34→1,75 ms (VM partagée, bruit). Format binaire 1.2, 116 opcodes, 16 outils MCP inchangés.

## Statut

Version 1.0.27 (phase 9). La spécification complète est SPEC.md (anglais) ; cette page est un résumé.

## Limites connues

Pas de TLS intégré (utiliser un reverse proxy), pas de HTTP/2/WebSocket, closures à signature fixe fn(i64) -> i64, versions de paquets épinglées exactement, registres sous forme de répertoires (pas encore de service hébergé).

Documentation complète : SPEC.md et README.md à la racine du dépôt.

Note : résumé traduit automatiquement, sans relecture native pour le moment.

## Positionnement

Pmd vise le segment AI-native secure execution runtime : l'humain fixe exigences et limites, l'agent émet le programme, le vérificateur contrôle avant exécution, les capabilities bornent les effets. Comparaison honnête avec WebAssembly/eBPF/LLVM IR/PCC et limites du vérificateur dans `docs/POSITIONING.md`. Harnais agent et benchmark équitable : `benchmarks/agent_harness.py` et `benchmarks/fair_vector.py` ; l'agent simulé ne prouve que le pipeline, pas un modèle.

## Proof pack

`docs/PROOF_PACK.md` consigne la vérification de bout en bout reproductible : build depuis les sources propres, site servi par Pmd, API Pmd + SQLite (`examples/proof_pack/`) et test de charge HTTP réel (`benchmarks/proof_pack.py`, 2000 requêtes, concurrence 16, zéro erreur le 2026-12-12 sur une VM partagée).

## Correctifs Windows, `.well-known` et performances

L'écrivain PE Windows émet désormais l'octet SIB pour les locales `[rsp+disp]` de son aide `write_all` (sans lui, le déplacement se décodait en faux SIB), le test factoriel du sous-ensemble core définit `%one` avant le saut et vérifie la sortie de l'interpréteur sur chaque hôte, et l'interpréteur charge SQLite sous Windows via `LoadLibraryA` (`winsqlite3.dll`, puis `sqlite3.dll` ; une bibliothèque absente reste l'erreur nommée `libsqlite3 not found`). `pmd serve` sert un premier segment de chemin exactement égal à `.well-known` (par ex. `/.well-known/mcp.json`) ; tous les autres segments en point restent 403. L'interpréteur n'alloue plus nom de segment/entrée de pile d'appels ni tampon de slots par appel, indexe son cache dead-source par segment et peek les opérandes chaînes/JSON/vecteurs au lieu de les cloner ; le code natif x86_64 saute la matérialisation des `const_i64` dont tous les usages se plient en immédiats et met en cache le pointeur de liste d'arguments dans rax à travers `arg`/`arg_push`/`call`. Format binaire 1.2, 116 opcodes, 16 outils MCP inchangés. L'exécution native Windows doit encore être confirmée par le job CI windows-2025.

## Correctifs de la revue technique

Repair n'ajoute jamais de capability par défaut : approuvez avec `--allow-capability-escalation` ou `--allow a,b` (`--deny` l'emporte toujours) ; chaque décision de capability figure dans la piste d'audit. Les correctifs de repair sont sensibles aux types et vérifiés par réassemblage avant d'être renvoyés (`add_i` sur i64+str ne suggère plus `add_f`) ; les variables non définies ne sont corrigées automatiquement que pour un candidat unique et vérifié. Le vérificateur rejette désormais les indices de tableau statiquement prouvés hors limites (indice constant + longueur connue, indice négatif, tableau vide) ; les indices dynamiques conservent le contrôle à l'exécution. Les certificats de preuve intègrent leur portée/TCB et rejettent les anciennes versions, les octets modifiés, les capabilities changées, les champs inconnus et les programmes non correspondants. Les échecs de chargement SQLite nomment chaque candidat essayé, l'erreur du chargeur du système et tout symbole `sqlite3_*` manquant (`PMD_SQLITE_LIBRARY` épingle une bibliothèque). Des tests différentiels/fuzz avec graine comparent interpréteur, oracle et natif. Les limites honnêtes (syntaxe verbeuse, grands programmes, économie de tokens non prouvée, HTTP natif, compréhension de l'intention par repair) sont dans `docs/LIMITATIONS.md` ; aucun chiffre d'économie de tokens n'est revendiqué. Format binaire 1.2, 116 opcodes, 16 outils MCP inchangés.

## Tests différentiels, preuve de bornes, télémétrie

Moteur de tests différentiels (`pmd difftest`, 10 000 programmes à graine contre oracle + sous-ensemble natif), preuve statique de bornes dans les certificats (analyse de constantes et d'intervalles), télémétrie par instruction en opt-in (`pmd telemetry`) ; MCP passe à 18 outils.

## Propriété mémoire versionnée

Propriété mémoire versionnée pour les tampons `vec<f64>` possédés dans le code principal : `own NAME vec_f64 COUNT gen KIND [PARAM]` déclare un tampon, `%s = own_snapshot NAME` prend un instantané immuable avec jeton de génération, et `%n = own_mutate %token %vec` consomme le jeton vivant, installe le nouveau vecteur et renvoie la génération suivante. Le vérificateur suit le jeton vivant de chaque tampon et rejette jetons périmés, conflits d’alias, double mutation, instantanés après mutation, mutation en boucle comptée, mutation conditionnelle suivie d’une autre mutation et propriété dans les fonctions ; les anciens instantanés restent lisibles comme vecteurs ordinaires. Le contrôle de génération à l’exécution n’est jamais désactivé. Aucun nouvel opcode (toujours 116), format binaire 1.2 inchangé (les tampons possédés utilisent le descripteur d’arène kind=1, que les anciens vérificateurs rejettent en fail-closed, plus un octet de flags sur la trame `load_arena`). `pmd ownership <file> [--json]` et l’outil MCP `ownership` rapportent l’évidence ; MCP passe à 20 outils.

## Fusion d'opérateurs SIMD étendue

Les chaînes vectorielles fusionnées natives x86_64 couvrent désormais jusqu'à trois binops f64 enchaînés avec un filtre cmp/select_zero optionnel, se terminant par reduce_sum ou un vecteur stocké, plus le filter-reduce nu et le map-reduce à un binop. Les vec cmp/select/select_zero autonomes émettent de l'AVX2, tandis que le repli SSE2/scalaire reste inchangé, que le width cap force toujours SSE2 et que fusion=off désactive la fusion de chaînes avec des résultats identiques. Aucun nouvel opcode (116), format binaire 1.2 inchangé, MCP toujours 20 outils et 246 tests. L'émission AArch64 NEON et l'interpréteur sont inchangés, et le reduce_sum packé réassocie toujours comme avant.

## Allocation de registres par balayage linéaire

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
