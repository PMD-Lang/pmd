[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Un langage de programmation binaire 128 bits pour agents IA

**Pmd est un langage de programmation binaire conçu pour être écrit, vérifié et exécuté par des agents IA.** Les programmes sont des graphes de trames d'instructions fixes de 16 octets. Un vérificateur statique contrôle la structure, les bornes, les types, les limites d'appel et les autorisations avant toute exécution, et la forme assembleur symbolique (`.pds`) garde les programmes lisibles pour les humains comme pour les agents.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.5](https://img.shields.io/badge/Version-1.0.5-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Fonctionnalités

- 112 opcodes, un format de trame fixe unique (`.pd`, format binaire version 1.2), vérification avant exécution
- Compilateur AOT natif couvrant intégralement Linux x86_64 et AArch64, génération de code vectoriel SIMD
- Pmd Web : serveur HTTP/1.1 dont les gestionnaires sont écrits en Pmd même
- Runtime personnalisé AWS Lambda, gestionnaire de paquets, serveurs MCP et LSP, formateur et débogueur par trame
- Aucune crate externe ; Cargo suffit pour compiler

**Benchmarks et support IA (1.0.5) :** les mêmes charges mesurées dans 11 langages (Pmd interpréteur/natif, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python ; meilleur de 5 démarrage inclus, ligne de démarrage meilleur de 20, sorties vérifiées égales ; méthode, tableaux et limites complets dans `benchmarks/RESULTS.md`, reproductible avec `python3 benchmarks/bench.py`). La VM partagée est bruyante : les écarts sous ~20 % sont des égalités, et les chiffres vector/strings varient d'une exécution à l'autre sous la contention de bande passante mémoire/CPU partagée. Pmd natif est le plus rapide au démarrage (0.2 ms) et au balayage de tableau (1.0 ms) ; écriture+lecture de fichier (30.2 ms) juste derrière Zig (28.7), devant Rust/C/C++/Go ; fib (4.9 ms) perd contre C/C++/Zig/Rust/Go et bat Bun/Java/Node/Deno/Python ; les chaînes (20.9 ms) battent Java/Node/Deno/Python (Rust 22.5 est une égalité) et perdent contre Go/C/Zig/C++/Bun ; JSON (202.7 ms) bat Go/Zig/Java/Node/Python et perd contre Bun/Deno et les parseurs Rust/C/C++ écrits à la main (non comparable — voir RESULTS.md) ; vector (90.7 ms) et arrays (11.7 ms) restent derrière le groupe natif. HTTP sur une seule connexion keep-alive : Pmd `/api/hello` 9564 req/s contre Go `net/http` 10531 (serré ; `/health` 10201 contre 11064, `/` 7991 contre 11139). Le vérifieur a contrôlé un programme de 100k frames en 133.7 ms. Le serveur MCP expose **16 outils** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) avec diagnostics structurés (code d'erreur stable, position frame/ligne, conseil de correction), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` et des programmes `examples/agent/` exécutables pour les agents IA.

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

**Pmd 1.0.3 — outils d'analyse pour agents :** `pmd repair` transforme un programme cassé en diagnostic structuré plus correctifs lisibles par machine, en appliquant les corrections sûres (capability manquante, faute de frappe opcode/capability sans ambiguïté) en boucle jusqu'à vérification ; `pmd audit` rapporte les capabilities déclarées par rapport à celles réellement utilisées et chaque site d'effet, avec un verdict de politique allow/deny pour la CI ; `pmd diff` compare deux programmes par empreinte SHA-256 canonique (commentaires et renommages SSA invisibles), avec changements d'opcode/capability/signature et drapeaux de risque comportemental ; `pmd budget` estime les frames exécutées (boucles constantes pliées), la profondeur/le nombre d'appels et la mémoire d'arena par rapport aux budgets de l'appelant. Les quatre sont aussi des outils MCP (12 au total), prennent en charge `--json` et les codes de sortie CI, et n'exécutent jamais le programme analysé.

**Pmd 1.0.4 — certificats de preuve et rejeu déterministe :** `pmd certify` émet un certificat de preuve JSON (`pmd-proof-certificate/1`) pour un programme qui passe la vérification — empreinte sémantique, capabilities déclarées/utilisées, sites d'effets, limites d'appel et résumé de budget, scellés par un condensat SHA-256 ; `pmd verify-cert` revérifie le programme et recalcule chaque champ de façon indépendante (code de sortie 1 si invalide), de sorte qu'un certificat ne peut valider ni un autre programme, ni des capabilities plus larges, ni des limites plus hautes. Ce n'est pas une signature cryptographique : n'importe qui peut certifier un programme qui passe réellement la vérification avec exactement ces capabilities. `pmd record` exécute un programme dans l'interpréteur et enregistre chaque effet de capability (horloge, aléatoire, fichiers, FFI, affichage) dans l'ordre, chaîné par hachage ; `pmd replay` le réexécute en réinjectant les sorties enregistrées, sans lire l'horloge ni le générateur aléatoire, sans toucher aux fichiers ni appeler FFI, et sort avec le code 1 à la moindre divergence. Un enregistrement contient les données renvoyées par les effets : traitez-le comme sensible. Les quatre sont aussi des outils MCP (`certify`, `verify_cert`, `record`, `replay` ; 16 au total).

**Pmd 1.0.5 — benchmarks étendus et correctifs de performance :** la suite est passée à 11 langages avec une comparaison HTTP contre Go `net/http`, et deux rounds d'optimisations mesurées sont inclus. Round 1 : l'I/O fichier native lit exactement la taille `fstat` avec un tampon de chemin sur la pile (avant : réserve de 64 KiB doublée, ~192 KiB de croissance du tas par petite lecture), écriture+lecture 44B x2000 native 81.1 ms (1.0.2, plus lente que l'interpréteur) → 30.2 ms ; `array_len`/`array_i64_get`/`array_f64_get` de l'interpréteur empruntent le slot au lieu de cloner tout le tableau à chaque lecture, balayage x100k interpréteur 2508.5 → 17.2 ms (~146x) ; suppression du contrôle de validité pour les opérandes prouvés dans l'AOT (x86_64 + AArch64). Round 2 : les listes d'arguments sont allouées sur la pile plutôt que sur le tas à chaque appel — avec la suppression du contrôle de validité, fib(27) natif 20.4 ms (1.0.2) → 4.9 ms ; le handler HTTP est appelé directement sur le thread de connexion, sans thread à pile de 256 MB ni re-vérification par requête — `/api/hello` monte ~2.9x à 9564 req/s, `/` ~2.3x à 7991 req/s, près des 10531/11139 de Go ; le copy-on-write des tableaux utilise `rep movsb` ; la boucle vector est déroulée sur 4 paires SSE2 (8 f64/itération) — aucun gain n'est revendiqué pour les deux derniers, le bruit de la VM partagée le masque. Pourquoi vector/JSON/arrays restent derrière le groupe natif : vector est en SSE2 2-wide, pas AVX2, avec 4 passes séparées sans fusion ; JSON alloue par nœud ; les tableaux copient à chaque set. Le format binaire `.pd` version 1.2, les 112 opcodes et les 16 outils MCP sont inchangés.

## Installation

Téléchargez Pmd 1.0.5 depuis les [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) : archives pour Linux x86_64 et AArch64 ou paquet Debian, vérifiables avec `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

La version stable actuelle est 1.0.5. La spécification complète se trouve dans [SPEC.md](SPEC.md) (en anglais) ; cette page est un résumé.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
