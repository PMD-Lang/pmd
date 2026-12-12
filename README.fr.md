# Pmd — Français

![Pmd](assets/pmd-mark.svg)

Pmd est un langage de programmation binaire à frames fixes pour agents IA, conçu et implémenté à partir de zéro. Les programmes sont des graphes de frames d'instruction de 16 octets ; un vérificateur statique contrôle l'ordre SSA, les bornes, les lanes de types, les signatures de fonctions, les limites d'appel et les capacités accordées avant toute exécution.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Installation

Depuis une archive de release, un paquet .deb, ou compilation des sources avec Cargo (aucune crate externe).

```sh
# release tarball / .deb: see GitHub Releases (PMD-Lang/pmd)
./install.sh            # from an unpacked tarball (default prefix ~/.local)
cargo build --release   # or build from source
```

## Démarrage rapide

```sh
./target/release/pmd new myapp
./target/release/pmd run examples/functions.pds
./target/release/pmd build examples/functions.pds --target x86_64 -o functions
./functions
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/
./target/release/pmd mcp                # MCP server over stdio
cargo test
```

## Fonctionnalités

- 112 opcodes, vérificateur, assembleur (.pds), interpréteur, décompilateur
- Compilateur AOT natif pour Linux x86_64 et AArch64 (les 112 opcodes, génération vectorielle SIMD)
- Pmd Web : serveur HTTP/1.1 dont le handler est écrit en Pmd (keep-alive, chunked, gzip)
- Gestionnaire de paquets : dépendances par chemin, registre-répertoire et git, lockfile avec sommes de contrôle
- Serveur MCP (tools/resources/prompts), LSP (complétion/survol/définition), débogueur par frame
- Runtime personnalisé AWS Lambda

## Statut

Version 0.9.0 (phase 9). La spécification complète est SPEC.md (anglais) ; cette page est un résumé.

## Limites connues

Pas de TLS intégré (utiliser un reverse proxy), pas de HTTP/2/WebSocket, closures à signature fixe fn(i64) -> i64, versions de paquets épinglées exactement, registres sous forme de répertoires (pas encore de service hébergé).

Documentation complète : SPEC.md et README.md à la racine du dépôt.

Note : résumé traduit automatiquement, sans relecture native pour le moment.
