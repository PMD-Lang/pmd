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
[![Version: 1.0.5](https://img.shields.io/badge/Version-1.0.5-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Recursos

- 112 opcodes, um único formato de quadro fixo (`.pd`, formato binário versão 1.2), verificação antes da execução
- Compilador AOT nativo com cobertura completa para Linux x86_64 e AArch64, geração de código vetorial SIMD
- Pmd Web: servidor HTTP/1.1 cujos manipuladores são escritos no próprio Pmd
- Runtime personalizado da AWS Lambda, gerenciador de pacotes, servidores MCP e LSP, formatador e depurador por quadros
- Sem crates externos; para compilar basta o Cargo

**Benchmarks e suporte a IA (1.0.5):** as mesmas cargas medidas em 11 linguagens (Pmd interpretador/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; melhor de 5 incluindo arranque, linha de arranque melhor de 20, saídas conferidas iguais; método, tabelas e limites completos em `benchmarks/RESULTS.md`, reproduzível com `python3 benchmarks/bench.py`). A VM partilhada é ruidosa: diferenças abaixo de ~20 % são empates, e os números de vector/strings variam entre execuções com a contenção de largura de banda de memória/CPU partilhada. O Pmd nativo é o mais rápido no arranque (0.2 ms) e na varredura de arrays (1.0 ms); escrita+leitura de ficheiro (30.2 ms) fica logo atrás do Zig (28.7) e à frente de Rust/C/C++/Go; fib (4.9 ms) perde para C/C++/Zig/Rust/Go e ganha de Bun/Java/Node/Deno/Python; strings (20.9 ms) ganham de Java/Node/Deno/Python (Rust 22.5 é empate) e perdem para Go/C/Zig/C++/Bun; JSON (202.7 ms) ganha de Go/Zig/Java/Node/Python e perde para Bun/Deno e os parsers Rust/C/C++ feitos à mão (não comparável — ver RESULTS.md); vector (90.7 ms) e arrays (11.7 ms) continuam atrás do grupo nativo. HTTP numa única ligação keep-alive: Pmd `/api/hello` 9564 req/s contra Go `net/http` 10531 (apertado; `/health` 10201 contra 11064, `/` 7991 contra 11139). O verificador verificou um programa de 100k frames em 133.7 ms. O servidor MCP expõe **16 ferramentas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) com diagnósticos estruturados (código de erro estável, posição frame/linha, dica de correção), mais `llms.txt`, `llms-full.txt`, `AGENTS.md` e programas executáveis `examples/agent/` para agentes de IA.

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

**Pmd 1.0.3 — ferramentas de análise para agentes:** `pmd repair` transforma um programa quebrado em diagnóstico estruturado mais patches legíveis por máquina, aplicando correções seguras (capability ausente, erro de digitação inequívoco de opcode/capability) em loop até verificar; `pmd audit` relata capabilities declaradas versus realmente usadas e cada local de efeito, com veredito de política allow/deny para CI; `pmd diff` compara dois programas por impressão digital SHA-256 canónica (comentários e renomeações SSA invisíveis), com mudanças de opcode/capability/assinatura e sinalizadores de risco de comportamento; `pmd budget` estima frames executados (loops constantes dobrados), profundidade/número de chamadas e memória de arena em relação aos orçamentos do chamador. As quatro também são ferramentas MCP (12 no total), suportam `--json` e códigos de saída para CI, e nunca executam o programa analisado.

**Pmd 1.0.4 — certificados de prova e repetição determinista:** `pmd certify` emite um certificado de prova JSON (`pmd-proof-certificate/1`) para um programa que passa na verificação — impressão semântica, capabilities declaradas/usadas, locais de efeitos, limites de chamada e um resumo de orçamento, selados com um resumo SHA-256; `pmd verify-cert` volta a verificar o programa e recalcula cada campo de forma independente (código de saída 1 se for inválido), pelo que um certificado não pode validar outro programa, capabilities mais amplas nem limites mais altos. Não é uma assinatura criptográfica: qualquer pessoa pode certificar um programa que realmente passa na verificação com exatamente essas capabilities. `pmd record` executa um programa no interpretador e grava cada efeito de capability (relógio, aleatório, ficheiros, FFI, impressão) por ordem, encadeado por hash; `pmd replay` volta a executá-lo alimentando-o com as saídas gravadas, sem ler o relógio nem o gerador aleatório, sem tocar em ficheiros nem chamar FFI, e sai com código 1 perante qualquer divergência. Uma gravação contém os dados devolvidos pelos efeitos, por isso trate-a como sensível. Os quatro também são ferramentas MCP (`certify`, `verify_cert`, `record`, `replay`; 16 no total).

**Pmd 1.0.5 — benchmarks expandidos e correções de desempenho:** a suite cresceu para 11 linguagens com uma comparação HTTP contra Go `net/http`, e inclui duas rondas de otimizações medidas. Ronda 1: o I/O de ficheiro nativo lê exatamente o tamanho `fstat` com um buffer de caminho na stack (antes: reserva de 64 KiB com duplicação, ~192 KiB de crescimento do heap por leitura pequena), escrita+leitura 44B x2000 nativa 81.1 ms (1.0.2, mais lenta que o interpretador) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` do interpretador emprestam o slot em vez de clonar o array inteiro a cada leitura, varredura x100k interpretador 2508.5 → 17.2 ms (~146x); omissão da verificação de validade para operandos provados no AOT (x86_64 + AArch64). Ronda 2: as listas de argumentos são alocadas na stack em vez do heap em cada chamada — com a omissão de validade, fib(27) nativo 20.4 ms (1.0.2) → 4.9 ms; o handler HTTP é chamado diretamente na thread de ligação, sem criar thread com stack de 256 MB nem reverificar por pedido — `/api/hello` sobe ~2.9x para 9564 req/s, `/` ~2.3x para 7991 req/s, perto dos 10531/11139 do Go; o copy-on-write de arrays usa `rep movsb`; o loop vector é desenrolado em 4 pares SSE2 (8 f64/iteração) — nenhum ganho é afirmado nos dois últimos, o ruído da VM partilhada esconde-o. Por que vector/JSON/arrays continuam atrás do grupo nativo: vector é SSE2 2-wide, não AVX2, com 4 passagens separadas sem fusão; JSON aloca por nó; arrays copiam a cada set. O formato binário `.pd` versão 1.2, os 112 opcodes e as 16 ferramentas MCP não mudam.

## Instalação

Baixe o Pmd 1.0.5 em [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): pacotes tar para Linux x86_64 e AArch64 ou o pacote Debian, verificáveis com `SHA256SUMS`.

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

A versão estável atual é 1.0.5. A especificação completa está em [SPEC.md](SPEC.md) (em inglês); esta página é um resumo.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
