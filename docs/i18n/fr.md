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

- 112 opcodes, vérificateur, assembleur (.pds), interpréteur, décompilateur
- Compilateur AOT natif pour Linux x86_64 et AArch64 (les 112 opcodes, génération vectorielle SIMD)
- Pmd Web : serveur HTTP/1.1 dont le handler est écrit en Pmd (keep-alive, chunked, gzip)
- Gestionnaire de paquets : dépendances par chemin, registre-répertoire et git, lockfile avec sommes de contrôle
- Serveur MCP (tools/resources/prompts), LSP (complétion/survol/définition), débogueur par frame
- Runtime personnalisé AWS Lambda

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

## Statut

Version 1.0.1 (phase 9). La spécification complète est SPEC.md (anglais) ; cette page est un résumé.

## Limites connues

Pas de TLS intégré (utiliser un reverse proxy), pas de HTTP/2/WebSocket, closures à signature fixe fn(i64) -> i64, versions de paquets épinglées exactement, registres sous forme de répertoires (pas encore de service hébergé).

Documentation complète : SPEC.md et README.md à la racine du dépôt.

Note : résumé traduit automatiquement, sans relecture native pour le moment.
