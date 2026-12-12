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
[![Version: 1.0.12](https://img.shields.io/badge/Version-1.0.12-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Fonctionnalités

- 116 opcodes, un format de trame fixe unique (`.pd`, format binaire version 1.2), vérification avant exécution
- Compilateur AOT natif couvrant intégralement Linux x86_64 et AArch64, génération de code vectoriel SIMD
- Pmd Web : serveur HTTP/1.1 dont les gestionnaires sont écrits en Pmd même
- Runtime personnalisé AWS Lambda, gestionnaire de paquets, serveurs MCP et LSP, formateur et débogueur par trame
- Aucune crate externe ; Cargo suffit pour compiler

**Benchmarks et support IA (1.0.6) :** les mêmes charges mesurées dans 11 langages (Pmd interpréteur/natif, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python ; meilleur de 5 démarrage inclus, ligne de démarrage meilleur de 20, sorties vérifiées égales ; méthode, tableaux et limites complets dans `benchmarks/RESULTS.md`, reproductible avec `python3 benchmarks/bench.py`). Cette mesure a tourné sur un hôte partagé différent et plus chargé (AMD EPYC 9D64) que l'enregistrement 1.0.6, donc les chiffres absolus ne sont pas directement comparables entre versions ; `benchmarks/RESULTS.md` contient aussi des mesures avant/après de la même session. Les écarts sous ~20 % sont des égalités. Pmd natif est le plus rapide en vector (7.5 ms), au démarrage (0.6 ms) et au balayage de tableau (1.3 ms), et à égalité avec Zig en écriture+lecture de fichier (93.6 contre 94.0 ms) ; fib (8.0 ms) perd contre C/C++/Zig/Rust/Go et bat Bun/Java/Node/Deno/Python ; les chaînes (18.8 ms) perdent contre Go/C/Zig/Bun et battent Rust/C++/Java/Node/Deno/Python ; JSON (201.5 ms) bat Go/Zig/Java/Node/Deno/Python et perd contre Bun et les parseurs Rust/C/C++ écrits à la main (non comparable — voir RESULTS.md) ; arrays (7.1 ms) perdent contre Rust/Go/C/Zig. HTTP sur une seule connexion keep-alive : Pmd `/api/hello` 4964 req/s contre Go `net/http` 4893 (`/health` 5790 contre 4996, `/` 3713 contre 4649). Le vérifieur a contrôlé un programme de 100k frames en 171.4 ms. Le serveur MCP expose **16 outils** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) avec diagnostics structurés (code d'erreur stable, position frame/ligne, conseil de correction), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` et des programmes `examples/agent/` exécutables pour les agents IA.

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

**Pmd 1.0.3 — outils d'analyse pour agents :** `pmd repair` transforme un programme cassé en diagnostic structuré plus correctifs lisibles par machine, en appliquant les corrections sûres (capability manquante, faute de frappe opcode/capability sans ambiguïté) en boucle jusqu'à vérification ; `pmd audit` rapporte les capabilities déclarées par rapport à celles réellement utilisées et chaque site d'effet, avec un verdict de politique allow/deny pour la CI ; `pmd diff` compare deux programmes par empreinte SHA-256 canonique (commentaires et renommages SSA invisibles), avec changements d'opcode/capability/signature et drapeaux de risque comportemental ; `pmd budget` estime les frames exécutées (boucles constantes pliées), la profondeur/le nombre d'appels et la mémoire d'arena par rapport aux budgets de l'appelant. Les quatre sont aussi des outils MCP (12 au total), prennent en charge `--json` et les codes de sortie CI, et n'exécutent jamais le programme analysé.

**Pmd 1.0.4 — certificats de preuve et rejeu déterministe :** `pmd certify` émet un certificat de preuve JSON (`pmd-proof-certificate/1`) pour un programme qui passe la vérification — empreinte sémantique, capabilities déclarées/utilisées, sites d'effets, limites d'appel et résumé de budget, scellés par un condensat SHA-256 ; `pmd verify-cert` revérifie le programme et recalcule chaque champ de façon indépendante (code de sortie 1 si invalide), de sorte qu'un certificat ne peut valider ni un autre programme, ni des capabilities plus larges, ni des limites plus hautes. Ce n'est pas une signature cryptographique : n'importe qui peut certifier un programme qui passe réellement la vérification avec exactement ces capabilities. `pmd record` exécute un programme dans l'interpréteur et enregistre chaque effet de capability (horloge, aléatoire, fichiers, FFI, affichage) dans l'ordre, chaîné par hachage ; `pmd replay` le réexécute en réinjectant les sorties enregistrées, sans lire l'horloge ni le générateur aléatoire, sans toucher aux fichiers ni appeler FFI, et sort avec le code 1 à la moindre divergence. Un enregistrement contient les données renvoyées par les effets : traitez-le comme sensible. Les quatre sont aussi des outils MCP (`certify`, `verify_cert`, `record`, `replay` ; 16 au total).

**Pmd 1.0.5 — benchmarks étendus et correctifs de performance :** la suite est passée à 11 langages avec une comparaison HTTP contre Go `net/http`, et deux rounds d'optimisations mesurées sont inclus. Round 1 : l'I/O fichier native lit exactement la taille `fstat` avec un tampon de chemin sur la pile (avant : réserve de 64 KiB doublée, ~192 KiB de croissance du tas par petite lecture), écriture+lecture 44B x2000 native 81.1 ms (1.0.2, plus lente que l'interpréteur) → 30.2 ms ; `array_len`/`array_i64_get`/`array_f64_get` de l'interpréteur empruntent le slot au lieu de cloner tout le tableau à chaque lecture, balayage x100k interpréteur 2508.5 → 17.2 ms (~146x) ; suppression du contrôle de validité pour les opérandes prouvés dans l'AOT (x86_64 + AArch64). Round 2 : les listes d'arguments sont allouées sur la pile plutôt que sur le tas à chaque appel — avec la suppression du contrôle de validité, fib(27) natif 20.4 ms (1.0.2) → 4.9 ms ; le handler HTTP est appelé directement sur le thread de connexion, sans thread à pile de 256 MB ni re-vérification par requête — `/api/hello` monte ~2.9x à 9564 req/s, `/` ~2.3x à 7991 req/s, près des 10531/11139 de Go ; le copy-on-write des tableaux utilise `rep movsb` ; la boucle vector est déroulée sur 4 paires SSE2 (8 f64/itération) — aucun gain n'est revendiqué pour les deux derniers, le bruit de la VM partagée le masque. Pourquoi vector/JSON/arrays restent derrière le groupe natif : vector est en SSE2 2-wide, pas AVX2, avec 4 passes séparées sans fusion ; JSON alloue par nœud ; les tableaux copient à chaque set. Le format binaire `.pd` version 1.2, les 112 opcodes et les 16 outils MCP sont inchangés.

**Pmd 1.0.6 — performance vector, JSON et petits tableaux :** dispatch AVX2 à l'exécution (CPUID/OSXSAVE/XCR0) avec repli SSE2 et chaîne binop/binop/cmp/select_zero/reduce_sum fusionnée (une boucle, aucun vecteur intermédiaire ; NEON sur AArch64) : vector natif 220.5 → 7.8 ms dans la même session, le plus rapide du tableau 11 langages à 7.5 ms. JSON a reçu des tranches de chaînes zero-copy, un stringify par chunks, un chemin rapide entier et une profondeur stockée O(1) dans le runtime natif, plus des valeurs partagées par Arc et le déplacement de source morte dans l'interpréteur (JSON interpréteur 575.8 → ~290 ms même session). Les tableaux sont modifiés sur place quand la source est prouvée morte et les petits tableaux non échappants utilisent un scratch de pile de 128 octets (arrays natif 12.2 → 7.1 ms même session). Les cmp/select_zero AVX2 autonomes ne sont pas encore émis séparément. Le format binaire `.pd` version 1.2, les 112 opcodes et les 16 outils MCP sont inchangés.

**Pmd 1.0.7 — backends Windows/macOS, SQLite, WebSocket et TLS :** `pmd build --target windows-x86_64` produit un exécutable console PE32+ (imports kernel32 : VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) et `--target macos-arm64` un exécutable Mach-O arm64 (libSystem `_mmap`/`_write`/`_exit`, signature ad hoc). Les deux ne couvrent en 1.0.7 que le sous-ensemble inline de 59 opcodes ; les opcodes d'opérations hôte (chaînes, JSON, fichiers, FFI, SQLite, `print_str`/`print_f`) sont rejetés nommément — ce n'est donc pas encore une parité Windows/macOS complète ; Linux x86_64/AArch64 restent les cibles complètes à 116 opcodes. Quatre nouveaux opcodes SQLite (`sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close`, 0xd3–0xd6, capability `db`) utilisent la `libsqlite3` système via dlopen dans l'interpréteur et les binaires natifs Linux ; les résultats sont des tableaux JSON d'objets (limite 100 000 lignes). Pmd Web gagne un endpoint WebSocket echo RFC 6455 sur `/ws` (écho texte/binaire, ping→pong, handshake de fermeture ; pas un bus pub/sub programmable) et une terminaison TLS intégrée via OpenSSL système (`pmd serve --tls-cert PEM --tls-key PEM` ; libssl absent = erreur de démarrage, jamais de repli silencieux en clair). GitHub Actions exécute désormais une matrice macOS/Windows/Ubuntu (x86_64 + ARM64) qui lance nativement les sorties PE/Mach-O/ELF. Le format binaire `.pd` version 1.2 est inchangé ; l'ISA passe à 116 opcodes et MCP reste à 16 outils.

**Pmd 1.0.12 — performance native :** la génération x86_64 compte le budget d'étapes à rebours, met en cache le résultat précédent dans rax, plie const_i64 en immédiats, remplit les petits tableaux scratch en SSE et inline const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (erreurs via le runtime embarqué). Même session, best-of-9 démarrage inclus : fib(27) 5,14→3,57 ms, chaînes x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, petits tableaux x200k 7,34→1,75 ms (VM partagée, bruit). Format binaire 1.2, 116 opcodes, 16 outils MCP inchangés.

## Installation

Téléchargez Pmd 1.0.12 depuis les [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) : archives pour Linux x86_64 et AArch64 ou paquet Debian, vérifiables avec `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

La version stable actuelle est 1.0.12. La spécification complète se trouve dans [SPEC.md](SPEC.md) (en anglais) ; cette page est un résumé.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
