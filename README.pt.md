[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — Uma linguagem de programação binária de 128 bits para agentes de IA

**Pmd é uma linguagem de programação binária projetada para agentes de IA escreverem, verificarem e executarem.** Os programas são grafos de quadros de instruções fixos de 16 bytes. Um verificador estático confere estrutura, limites, tipos, limites de chamadas e permissões de capacidade antes da execução, e a forma de montagem simbólica (`.pds`) mantém os programas legíveis para humanos e agentes.

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.4](https://img.shields.io/badge/Version-1.0.4-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Recursos

- 112 opcodes, um único formato de quadro fixo (`.pd` v1.2), verificação antes da execução
- Compilador AOT nativo com cobertura completa para Linux x86_64 e AArch64, geração de código vetorial SIMD
- Pmd Web: servidor HTTP/1.1 cujos manipuladores são escritos no próprio Pmd
- Runtime personalizado da AWS Lambda, gerenciador de pacotes, servidores MCP e LSP, formatador e depurador por quadros
- Sem crates externos; para compilar basta o Cargo

**Benchmarks e suporte a IA:** comparação medida nativo vs interpretador (melhor de 5 execuções, arranque incluído; método e limites completos em `benchmarks/RESULTS.md`, reproduzível com `python3 benchmarks/bench.py`): fib(27) **22,4x**, strings **10,7x**, JSON **2,1x**, vetores **1,8x**, e o nativo **perde** no I/O de ficheiros (**0,4x**); o Pmd Web serviu `/api/hello` a **2.948 req/s** e o verificador verificou um programa de 100k frames em **246 ms**. O servidor MCP expõe agora **16 ferramentas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) com diagnósticos estruturados (código de erro estável, posição de frame/linha, dica de correção), além de `llms.txt`, `llms-full.txt`, `AGENTS.md` e exemplos executáveis em `examples/agent/` para agentes de IA.

**Pmd 1.0.3 — ferramentas de análise para agentes:** `pmd repair` transforma um programa quebrado em diagnóstico estruturado mais patches legíveis por máquina, aplicando correções seguras (capability ausente, erro de digitação inequívoco de opcode/capability) em loop até verificar; `pmd audit` relata capabilities declaradas versus realmente usadas e cada local de efeito, com veredito de política allow/deny para CI; `pmd diff` compara dois programas por impressão digital SHA-256 canónica (comentários e renomeações SSA invisíveis), com mudanças de opcode/capability/assinatura e sinalizadores de risco de comportamento; `pmd budget` estima frames executados (loops constantes dobrados), profundidade/número de chamadas e memória de arena em relação aos orçamentos do chamador. As quatro também são ferramentas MCP (12 no total), suportam `--json` e códigos de saída para CI, e nunca executam o programa analisado.

**Pmd 1.0.4 — certificados de prova e repetição determinista:** `pmd certify` emite um certificado de prova JSON (`pmd-proof-certificate/1`) para um programa que passa na verificação — impressão semântica, capabilities declaradas/usadas, locais de efeitos, limites de chamada e um resumo de orçamento, selados com um resumo SHA-256; `pmd verify-cert` volta a verificar o programa e recalcula cada campo de forma independente (código de saída 1 se for inválido), pelo que um certificado não pode validar outro programa, capabilities mais amplas nem limites mais altos. Não é uma assinatura criptográfica: qualquer pessoa pode certificar um programa que realmente passa na verificação com exatamente essas capabilities. `pmd record` executa um programa no interpretador e grava cada efeito de capability (relógio, aleatório, ficheiros, FFI, impressão) por ordem, encadeado por hash; `pmd replay` volta a executá-lo alimentando-o com as saídas gravadas, sem ler o relógio nem o gerador aleatório, sem tocar em ficheiros nem chamar FFI, e sai com código 1 perante qualquer divergência. Uma gravação contém os dados devolvidos pelos efeitos, por isso trate-a como sensível. Os quatro também são ferramentas MCP (`certify`, `verify_cert`, `record`, `replay`; 16 no total).

## Instalação

Baixe o Pmd 1.0.4 em [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): pacotes tar para Linux x86_64 e AArch64 ou o pacote Debian, verificáveis com `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

A versão estável atual é 1.0.4. A especificação completa está em [SPEC.md](SPEC.md) (em inglês); esta página é um resumo.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
