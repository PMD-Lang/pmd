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
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## Recursos

- 116 opcodes, um único formato de quadro fixo (`.pd`, formato binário versão 1.2), verificação antes da execução
- Compilador AOT nativo com cobertura completa para Linux x86_64 e AArch64, geração de código vetorial SIMD
- Pmd Web: servidor HTTP/1.1 cujos manipuladores são escritos no próprio Pmd
- Runtime personalizado da AWS Lambda, gerenciador de pacotes, servidores MCP e LSP, formatador e depurador por quadros
- **Extensões para agentes de IA** — plugin do Claude Code + marketplace auto-hospedado (`claude plugin marketplace add PMD-Lang/pmd`), plugin/skill do Codex, regras do Cursor, extensão do VS Code (`.vsix`, com cliente LSP e fornecedor MCP), extensão do Gemini CLI, regras do Cline e o skill portátil `skills/pmd/`; configuração MCP sempre `command: "pmd"` + `args: ["mcp"]`, ferramentas com annotations que distinguem análise só de leitura e execução. Guia: `docs/AGENT_EXTENSIONS.md`.
- Sem crates externos; para compilar basta o Cargo
- **Fusão de operadores SIMD expandida** — as cadeias vetoriais fundidas nativas x86_64 cobrem agora até três binops f64 encadeados com um filtro cmp/select_zero opcional, terminando em reduce_sum ou num vetor armazenado, mais filter-reduce simples e map-reduce de um binop; vec cmp/select/select_zero independentes emitem AVX2 (fallback SSE2/escalar inalterado, o width cap continua a forçar SSE2, fusion=off desativa a fusão de cadeias com resultados idênticos). Sem novos opcodes (116), formato binário 1.2 inalterado, MCP continua com 20 ferramentas, 246 testes. A emissão AArch64 NEON e o interpretador estão inalterados; o reduce_sum empacotado continua a reassociar como antes.
- **Alocação de registos por varredura linear** — o AOT nativo x86_64 aloca valores escalares i64/bool/f64 em r8..r11 por varredura linear dos intervalos vivos SSA; o slot de frame continua spill home, os intervalos terminam em chamadas/fusões/ciclos, `PMD_REGALLOC=off` restaura a emissão frame-slot pura. AArch64 e interpretador inalterados. Sem novos opcodes (116), formato binário 1.2 inalterado, MCP continua com 20 ferramentas, 251 testes.
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **Verificação formal de correção** — um fragmento central de 21 opcodes i64/bool carrega um objeto de prova por derivação de tipos que um verificador independente re-deriva do programa; provas falsificadas, editadas, resseladas ou de outro programa são rejeitadas. Teorema `core-soundness/1`: a avaliação na semântica de referência nunca fica presa — termina normalmente ou com um erro definido (overflow, divisão por zero, profundidade de chamada, orçamento de chamadas) em `(call_budget + 1) * frames` passos. Definição/dominância é exigida; os outros 95 opcodes, a geração de código AOT nativa e a segurança de memória do host estão explicitamente fora (`docs/FORMAL.md`). Via `pmd formal`, a ferramenta MCP `formal` e `formalEvidence` nos certificados. Sem opcodes novos (116), formato binário 1.2 inalterado, MCP cresce para 22 ferramentas, 273 testes.
- **Execução colunar** — um motor de colunas tipadas no host converte dados por linhas (array JSON de objetos, a forma de `sqlite_query`, ou buffers arena/owned de um programa) em colunas f64/i64/bool/strings com dicionário, com bitmaps de validade e metadados zone-map por bloco; um filtro de comparação mais um agregado `count`/`sum`/`min`/`max`/`avg` corre em lotes de 1024 linhas com salto de blocos, via `pmd columnar` e a ferramenta MCP `columnar`. Nulos nunca correspondem a um filtro e são saltados pelos agregados; somas bit-idênticas ao scan por linhas; `PMD_COLUMNAR=off` é esse fallback por linhas. A conversão custa tempo real: com 1M de linhas uma única query sobre dados novos perde para o scan por linhas (rácio da primeira query ~0,19x) e a tabela amortiza após cerca de 5 queries repetidas. Sem novos opcodes (116), formato binário 1.2 inalterado, MCP cresce para 21 ferramentas, 265 testes.
- **Salto de blocos ZoneMap** — o interpretador guarda metadados min/max por bloco para buffers arena/owned `vec<f64>` (por geração de propriedade) e salta blocos que não podem corresponder ao padrão cmp+select_zero+reduce_sum ou cmp+reduce_count; resultados bit-idênticos, `PMD_ZONEMAP=off` desativa, `pmd zonemap` reporta os metadados. Também uma build Linux glibc dinâmica ao lado da musl estática (musl não faz dlopen, SQLite/FFI/TLS do interpretador precisa de glibc/.deb) e correção de panic do compilador nativo com main vazio. Sem novos opcodes (116), formato binário 1.2 inalterado, MCP continua com 20 ferramentas, 258 testes.

**Benchmarks e suporte a IA:** as mesmas cargas medidas em 11 linguagens (Pmd interpretador/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; melhor de 5 incluindo arranque, linha de arranque melhor de 20, saídas conferidas iguais; método, tabelas e limites completos em `benchmarks/RESULTS.md`, reproduzível com `python3 benchmarks/bench.py`). Esta medição correu num host partilhado diferente e mais ocupado (AMD EPYC 9D64) do que o registo, por isso os números absolutos não são diretamente comparáveis entre versões; `benchmarks/RESULTS.md` também regista medições antes/depois da mesma sessão. Diferenças abaixo de ~20 % são empates. O Pmd nativo é o mais rápido em vector (7.5 ms), arranque (0.6 ms) e varredura de arrays (1.3 ms), e empata com o Zig em escrita+leitura de ficheiro (93.6 contra 94.0 ms); fib (8.0 ms) perde para C/C++/Zig/Rust/Go e ganha de Bun/Java/Node/Deno/Python; strings (18.8 ms) perdem para Go/C/Zig/Bun e ganham de Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) ganha de Go/Zig/Java/Node/Deno/Python e perde para Bun e os parsers Rust/C/C++ feitos à mão (não comparável — ver RESULTS.md); arrays (7.1 ms) perdem para Rust/Go/C/Zig. HTTP numa única ligação keep-alive: Pmd `/api/hello` 4964 req/s contra Go `net/http` 4893 (`/health` 5790 contra 4996, `/` 3713 contra 4649). O verificador verificou um programa de 100k frames em 171.4 ms. O servidor MCP expõe **22 ferramentas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`) com diagnósticos estruturados (código de erro estável, posição frame/linha, dica de correção), mais `llms.txt`, `llms-full.txt`, `AGENTS.md` e programas executáveis `examples/agent/` para agentes de IA.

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

## Histórico de versões

| Versão | Destaques |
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
| 1.0.19 | Fusão de operadores SIMD expandida: cadeias fundidas nativas x86_64 até três binops com filtro cmp/select_zero opcional terminando em reduce_sum ou num resultado vetorial, filter-reduce simples, map-reduce, cmp/select/select_zero independentes em AVX2; correção do -0.0 na cauda fundida; sem novos opcodes, formato binário 1.2 inalterado, MCP 20 ferramentas, 246 testes. |
| 1.0.18 | Propriedade de memória versionada para buffers `vec<f64>` próprios (`own`/`own_snapshot`/`own_mutate`, tokens de geração verificados estaticamente, verificação de geração em tempo de execução sempre ativa; apenas código principal, sem novos opcodes, formato binário 1.2 inalterado, `pmd ownership`); MCP cresce para 20 ferramentas. |
| 1.0.17 | Dicas de agendamento de hardware (diretiva `schedule`, `--schedule`, `PMD_SCHEDULE`; apenas aconselhamento, resultados idênticos bit a bit, formato binário 1.2 inalterado) e ajuste automático de hardware (`pmd autotune`, candidatos verificados, cache por CPU); MCP cresce para 19 ferramentas. |
| 1.0.16 | Motor de testes diferenciais (`pmd difftest`, 10.000 programas com seed contra oráculo + subconjunto nativo), evidência estática de limites em certificados (análise de constantes e intervalos), telemetria por instrução opt-in (`pmd telemetry`); MCP cresce para 18 ferramentas. |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Correções do Windows (codificação SIB no PE, SQLite via winsqlite3.dll), serviço estático `.well-known`, desempenho do interpretador/nativo. |
| 1.0.13 | Proof pack: build a partir do código limpo, site servido pelo Pmd, API Pmd + SQLite, teste de carga HTTP registrado; correções de CI macOS/Windows. |
| 1.0.12 | Desempenho nativo: geração x86_64 e operações de strings/JSON inline; fib, strings, JSON e arrays pequenos mais rápidos na mesma sessão de medição. |
| 1.0.11 | Harness de benchmark para agentes de IA (50 tarefas), benchmark vector justo e documento de posicionamento. |
| 1.0.10 | Correções multiplataforma: biblioteca FFI por plataforma nos testes, escape de caminhos Windows no `.pds` gerado, rótulos de versão na documentação. |
| 1.0.9 | Correção HTTP no macOS (sockets bloqueantes); FFI no Windows; `bootstrap.cmd` do Lambda para Windows. |
| 1.0.8 | Correção de CI: clippy limpo em ARM/macOS/Windows (helpers de teste x86_64-Linux atrás de cfg). |
| 1.0.7 | Backends Windows/macOS (núcleo de 59 opcodes), opcodes SQLite (116 no total), eco WebSocket, terminação TLS. |
| | Desempenho de vector/JSON/arrays pequenos: dispatch AVX2 e fusão de loops, strings JSON zero-copy, arrays no local. |
|  | Benchmarks em 11 linguagens e comparação HTTP com Go; correções de desempenho de arquivos, varredura de arrays e fib. |
| 1.0.4 | Certificados de prova (`certify`/`verify-cert`) e record/replay determinístico; MCP cresce para 16 ferramentas. |
| 1.0.3 | Ferramentas de análise para agentes: `repair`, `audit`, `diff`, `budget` (CLI + MCP). |

Detalhes completos de cada versão: [CHANGELOG.md](./CHANGELOG.md).

## Instalação

Baixe o Pmd 1.0.28 em [GitHub Releases](https://github.com/PMD-Lang/pmd/releases): pacotes tar para Linux x86_64 e AArch64 ou o pacote Debian, verificáveis com `SHA256SUMS`.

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


A versão estável atual é 1.0.28. A especificação completa está em [SPEC.md](SPEC.md) (em inglês); esta página é um resumo.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
