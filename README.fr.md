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
[![Version: 1.0.4](https://img.shields.io/badge/Version-1.0.4-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Fonctionnalités

- 112 opcodes, un format de trame fixe unique (`.pd` v1.2), vérification avant exécution
- Compilateur AOT natif couvrant intégralement Linux x86_64 et AArch64, génération de code vectoriel SIMD
- Pmd Web : serveur HTTP/1.1 dont les gestionnaires sont écrits en Pmd même
- Runtime personnalisé AWS Lambda, gestionnaire de paquets, serveurs MCP et LSP, formateur et débogueur par trame
- Aucune crate externe ; Cargo suffit pour compiler

**Benchmarks et support IA :** comparaison mesurée natif vs interpréteur (meilleur de 5 exécutions, démarrage inclus ; méthode et limites complètes dans `benchmarks/RESULTS.md`, reproductible avec `python3 benchmarks/bench.py`) : fib(27) **22,4x**, chaînes **10,7x**, JSON **2,1x**, vecteurs **1,8x**, et le natif **perd** sur les E/S fichier (**0,4x**) ; Pmd Web a servi `/api/hello` à **2 948 req/s** et le vérificateur a contrôlé un programme de 100k frames en **246 ms**. Le serveur MCP expose désormais **16 outils** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) avec des diagnostics structurés (code d'erreur stable, position frame/ligne, conseil de correction), plus `llms.txt`, `llms-full.txt`, `AGENTS.md` et des exemples exécutables `examples/agent/` pour les agents IA.

**Pmd 1.0.3 — outils d'analyse pour agents :** `pmd repair` transforme un programme cassé en diagnostic structuré plus correctifs lisibles par machine, en appliquant les corrections sûres (capability manquante, faute de frappe opcode/capability sans ambiguïté) en boucle jusqu'à vérification ; `pmd audit` rapporte les capabilities déclarées par rapport à celles réellement utilisées et chaque site d'effet, avec un verdict de politique allow/deny pour la CI ; `pmd diff` compare deux programmes par empreinte SHA-256 canonique (commentaires et renommages SSA invisibles), avec changements d'opcode/capability/signature et drapeaux de risque comportemental ; `pmd budget` estime les frames exécutées (boucles constantes pliées), la profondeur/le nombre d'appels et la mémoire d'arena par rapport aux budgets de l'appelant. Les quatre sont aussi des outils MCP (12 au total), prennent en charge `--json` et les codes de sortie CI, et n'exécutent jamais le programme analysé.

**Pmd 1.0.4 — certificats de preuve et rejeu déterministe :** `pmd certify` émet un certificat de preuve JSON (`pmd-proof-certificate/1`) pour un programme qui passe la vérification — empreinte sémantique, capabilities déclarées/utilisées, sites d'effets, limites d'appel et résumé de budget, scellés par un condensat SHA-256 ; `pmd verify-cert` revérifie le programme et recalcule chaque champ de façon indépendante (code de sortie 1 si invalide), de sorte qu'un certificat ne peut valider ni un autre programme, ni des capabilities plus larges, ni des limites plus hautes. Ce n'est pas une signature cryptographique : n'importe qui peut certifier un programme qui passe réellement la vérification avec exactement ces capabilities. `pmd record` exécute un programme dans l'interpréteur et enregistre chaque effet de capability (horloge, aléatoire, fichiers, FFI, affichage) dans l'ordre, chaîné par hachage ; `pmd replay` le réexécute en réinjectant les sorties enregistrées, sans lire l'horloge ni le générateur aléatoire, sans toucher aux fichiers ni appeler FFI, et sort avec le code 1 à la moindre divergence. Un enregistrement contient les données renvoyées par les effets : traitez-le comme sensible. Les quatre sont aussi des outils MCP (`certify`, `verify_cert`, `record`, `replay` ; 16 au total).

## Installation

Téléchargez Pmd 1.0.4 depuis les [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) : archives pour Linux x86_64 et AArch64 ou paquet Debian, vérifiables avec `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

La version stable actuelle est 1.0.4. La spécification complète se trouve dans [SPEC.md](SPEC.md) (en anglais) ; cette page est un résumé.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
