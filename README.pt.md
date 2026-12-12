# Pmd — Português

![Pmd](assets/pmd-mark.svg)

Pmd é uma linguagem de programação binária de frames fixos para agentes de IA, projetada e implementada do zero. Os programas são grafos de frames de instrução de 16 bytes; um verificador estático confere a ordem SSA, limites, lanes de tipos, assinaturas de funções, limites de chamada e capacidades concedidas antes de executar.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Instalação

A partir de um tarball de release, pacote .deb ou compilando o código-fonte com Cargo (sem crates externos).

```sh
# release tarball / .deb: see GitHub Releases (PMD-Lang/pmd)
./install.sh            # from an unpacked tarball (default prefix ~/.local)
cargo build --release   # or build from source
```

## Início rápido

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

## Recursos

- 112 opcodes, verificador, assembler (.pds), interpretador, descompilador
- Compilador AOT nativo para Linux x86_64 e AArch64 (todos os 112 opcodes, geração vetorial SIMD)
- Pmd Web: servidor HTTP/1.1 cujo handler é escrito no próprio Pmd (keep-alive, chunked, gzip)
- Gerenciador de pacotes: dependências por caminho, registro-diretório e git, lockfile com checksums
- Servidor MCP (tools/resources/prompts), LSP (completar/hover/definição), depurador por frame
- Runtime personalizado da AWS Lambda

## Estado

Versão 0.9.0 (fase 9). A especificação completa é o SPEC.md (inglês); esta página é um resumo.

## Limites conhecidos

Sem TLS embutido (use um proxy reverso), sem HTTP/2/WebSocket, closures com assinatura fixa fn(i64) -> i64, versões de pacotes fixadas exatamente, registros são diretórios (ainda sem serviço hospedado).

Documentação completa: SPEC.md e README.md na raiz do repositório.

Nota: resumo traduzido por máquina, ainda sem revisão nativa.
