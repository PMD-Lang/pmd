# Pmd — Português (summary)

Pmd é uma linguagem de programação binária de frames fixos para agentes de IA, projetada e implementada do zero. Os programas são grafos de frames de instrução de 16 bytes; um verificador estático confere a ordem SSA, limites, lanes de tipos, assinaturas de funções, limites de chamada e capacidades concedidas antes de executar.

## Instalação

A partir de um tarball de release, pacote .deb ou compilando o código-fonte com Cargo (sem crates externos).

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## Recursos

- 116 opcodes, verificador, assembler (.pds), interpretador, descompilador
- Compilador AOT nativo para Linux x86_64 e AArch64 (todos os 116 opcodes, geração vetorial SIMD)
- Pmd Web: servidor HTTP/1.1 cujo handler é escrito no próprio Pmd (keep-alive, chunked, gzip)
- Gerenciador de pacotes: dependências por caminho, registro-diretório e git, lockfile com checksums
- Servidor MCP (tools/resources/prompts), LSP (completar/hover/definição), depurador por frame
- **Extensões para agentes de IA** — plugin do Claude Code + marketplace auto-hospedado (`claude plugin marketplace add PMD-Lang/pmd`), plugin/skill do Codex, regras do Cursor, extensão do VS Code (`.vsix`, com cliente LSP e fornecedor MCP), extensão do Gemini CLI, regras do Cline e o skill portátil `skills/pmd/`; configuração MCP sempre `command: "pmd"` + `args: ["mcp"]`, ferramentas com annotations que distinguem análise só de leitura e execução. Guia: `docs/AGENT_EXTENSIONS.md`.
- Runtime personalizado da AWS Lambda

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks e suporte a IA:** as mesmas cargas medidas em 11 linguagens (Pmd interpretador/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; melhor de 5 incluindo arranque, linha de arranque melhor de 20, saídas conferidas iguais; método, tabelas e limites completos em `benchmarks/RESULTS.md`, reproduzível com `python3 benchmarks/bench.py`). Esta medição correu num host partilhado diferente e mais ocupado (AMD EPYC 9D64) do que o registo, por isso os números absolutos não são diretamente comparáveis entre versões; `benchmarks/RESULTS.md` também regista medições antes/depois da mesma sessão. (Details: CHANGELOG.md.)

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

**Pmd 1.0.3 — ferramentas de análise para agentes:** `pmd repair` transforma um programa quebrado em diagnóstico estruturado mais patches legíveis por máquina, aplicando correções seguras (capability ausente, erro de digitação inequívoco de opcode/capability) em loop até verificar; `pmd audit` relata capabilities declaradas versus realmente usadas e cada local de efeito, com veredito de política allow/deny para CI; `pmd diff` compara dois programas por impressão digital SHA-256 canónica (comentários e renomeações SSA invisíveis), com mudanças de opcode/capability/assinatura e sinalizadores de risco de comportamento; `pmd budget` estima frames executados (loops constantes dobrados), profundidade/número de chamadas e memória de arena em relação aos orçamentos do chamador. As quatro também são ferramentas MCP (12 no total), suportam `--json` e códigos de saída para CI, e nunca executam o programa analisado. (Details: CHANGELOG.md.)

**Pmd 1.0.4 — certificados de prova e repetição determinista:** `pmd certify` emite um certificado de prova JSON (`pmd-proof-certificate/1`) para um programa que passa na verificação — impressão semântica, capabilities declaradas/usadas, locais de efeitos, limites de chamada e um resumo de orçamento, selados com um resumo SHA-256; `pmd verify-cert` volta a verificar o programa e recalcula cada campo de forma independente (código de saída 1 se for inválido), pelo que um certificado não pode validar outro programa, capabilities mais amplas nem limites mais altos. Não é uma assinatura criptográfica: qualquer pessoa pode certificar um programa que realmente passa na verificação com exatamente essas capabilities. (Details: CHANGELOG.md.)

**Pmd 1.0.5 — benchmarks expandidos e correções de desempenho:** a suite cresceu para 11 linguagens com uma comparação HTTP contra Go `net/http`, e inclui duas rondas de otimizações medidas. Ronda 1: o I/O de ficheiro nativo lê exatamente o tamanho `fstat` com um buffer de caminho na stack (antes: reserva de 64 KiB com duplicação, ~192 KiB de crescimento do heap por leitura pequena), escrita+leitura 44B x2000 nativa 81.1 ms (1.0.2, mais lenta que o interpretador) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` do interpretador emprestam o slot em vez de clonar o array inteiro a cada leitura, varredura x100k interpretador 2508.5 → 17.2 ms (~146x); omissão da verificação de validade para operandos provados no AOT (x86_64 + AArch64). (Details: CHANGELOG.md.)

**Pmd 1.0.6 — desempenho de vector, JSON e arrays pequenos:** dispatch AVX2 em tempo de execução (CPUID/OSXSAVE/XCR0) com fallback SSE2 e cadeia binop/binop/cmp/select_zero/reduce_sum fundida (um ciclo, sem vetores intermédios; NEON em AArch64): vector nativo 220.5 → 7.8 ms na mesma sessão, o mais rápido da tabela de 11 linguagens com 7.5 ms. O JSON recebeu slices de strings zero-copy, stringify por chunks, caminho rápido de inteiros e profundidade armazenada O(1) no runtime nativo, mais valores partilhados com Arc e movimento de fonte morta no interpretador (JSON interpretador 575.8 → ~290 ms mesma sessão). (Details: CHANGELOG.md.)

**Pmd 1.0.7 — backends Windows/macOS, SQLite, WebSocket e TLS:** `pmd build --target windows-x86_64` gera um executável de console PE32+ (imports do kernel32: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) e `--target macos-arm64` um executável Mach-O arm64 (libSystem `_mmap`/`_write`/`_exit`, assinatura ad hoc). Ambos cobrem em 1.0.7 apenas o subconjunto inline de 59 opcodes; opcodes de operações do host (strings, JSON, arquivos, FFI, SQLite, `print_str`/`print_f`) são rejeitados pelo nome — ainda não é paridade completa Windows/macOS; Linux x86_64/AArch64 continuam os destinos completos de 116 opcodes. (Details: CHANGELOG.md.)

**Pmd 1.0.12 — desempenho nativo:** a geração x86_64 conta o orçamento de passos para baixo, guarda o resultado anterior em rax, dobra const_i64 em imediatos, preenche arrays scratch pequenos com SSE e inline const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (erros pelo runtime embutido). Mesma sessão, best-of-9 com arranque: fib(27) 5,14→3,57 ms, strings x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, arrays pequenos x200k 7,34→1,75 ms (VM compartilhada, ruído). Formato binário 1.2, 116 opcodes, 16 ferramentas MCP inalterados.

## Estado

Versão 1.0.28 (fase 9). A especificação completa é o SPEC.md (inglês); esta página é um resumo.

## Limites conhecidos

Sem TLS embutido (use um proxy reverso), sem HTTP/2/WebSocket, closures com assinatura fixa fn(i64) -> i64, versões de pacotes fixadas exatamente, registros são diretórios (ainda sem serviço hospedado).

Documentação completa: SPEC.md e README.md na raiz do repositório.

Nota: resumo traduzido por máquina, ainda sem revisão nativa.

## Posicionamento

O Pmd mira o segmento AI-native secure execution runtime: pessoas definem requisitos e limites, o agente emite o programa, o verificador confere antes da execução e as capabilities limitam efeitos. Comparação honesta com WebAssembly/eBPF/LLVM IR/PCC e limites do verificador em `docs/POSITIONING.md`. Harnesses de agente e benchmark justo: `benchmarks/agent_harness.py` e `benchmarks/fair_vector.py`; o agente simulado só valida o pipeline, não um modelo.

## Proof pack

`docs/PROOF_PACK.md` registra a verificação reproduzível de ponta a ponta: build a partir do código limpo, site servido pelo Pmd, API Pmd + SQLite (`examples/proof_pack/`) e teste de carga HTTP real (`benchmarks/proof_pack.py`, 2000 requisições, concorrência 16, zero erros em 2026-12-12 numa VM compartilhada).

## Correções do Windows, `.well-known` e desempenho

O escritor PE do Windows agora emite o byte SIB para os locais `[rsp+disp]` do seu auxiliar `write_all` (sem ele, o deslocamento era decodificado como um SIB falso), o teste fatorial do subconjunto core define `%one` antes do salto e verifica a saída do interpretador em cada host, e o interpretador carrega o SQLite no Windows via `LoadLibraryA` (`winsqlite3.dll`, depois `sqlite3.dll`; uma biblioteca ausente continua a ser o erro nomeado `libsqlite3 not found`). O `pmd serve` serve um primeiro segmento de caminho exatamente igual a `.well-known` (por ex. `/.well-known/mcp.json`); todos os outros segmentos com ponto continuam 403. O interpretador já não aloca nome de segmento/entrada da pilha de chamadas nem buffer de slots por chamada, indexa a sua cache dead-source por segmento e faz peek dos operandos de string/JSON/vetor em vez de os clonar; o código nativo x86_64 salta a materialização de valores `const_i64` cujos usos se dobram todos em imediatos e guarda em cache o ponteiro da lista de argumentos em rax através de `arg`/`arg_push`/`call`. Formato binário 1.2, 116 opcodes, 16 ferramentas MCP inalterados. A execução nativa no Windows ainda precisa de confirmação do job CI windows-2025.

## Correções da revisão técnica

O repair nunca adiciona uma capability por padrão: aprove com `--allow-capability-escalation` ou `--allow a,b` (`--deny` sempre vence); cada decisão de capability fica na trilha de auditoria. Os patches de repair são cientes de tipos e verificados remontando antes de serem devolvidos (`add_i` com i64+str não sugere mais `add_f`); variáveis indefinidas só são corrigidas automaticamente com um candidato único e verificado. O verificador agora rejeita índices de array estaticamente provados fora dos limites (índice constante + comprimento conhecido, índice negativo, array vazio); índices dinâmicos mantêm a verificação em tempo de execução. Os certificados de prova incorporam seu escopo/TCB e rejeitam versões antigas, bytes alterados, capabilities modificadas, campos desconhecidos e programas incompatíveis. Falhas de carregamento do SQLite nomeiam cada candidato tentado, o erro do carregador do sistema e qualquer símbolo `sqlite3_*` ausente (`PMD_SQLITE_LIBRARY` fixa uma biblioteca). Testes diferenciais/fuzz com semente comparam interpretador, oracle e nativo. Os limites honestos (sintaxe verbosa, programas grandes, economia de tokens não comprovada, HTTP nativo, compreensão de intenção do repair) estão em `docs/LIMITATIONS.md`; nenhum número de economia de tokens é afirmado. Formato binário 1.2, 116 opcodes, 16 ferramentas MCP inalterados.

## Testes diferenciais, evidência de limites, telemetria

Motor de testes diferenciais (`pmd difftest`, 10.000 programas com seed contra oráculo + subconjunto nativo), evidência estática de limites em certificados (análise de constantes e intervalos), telemetria por instrução opt-in (`pmd telemetry`); MCP cresce para 18 ferramentas.

## Propriedade de memória versionada

Propriedade de memória versionada para buffers `vec<f64>` próprios no código principal: `own NAME vec_f64 COUNT gen KIND [PARAM]` declara um buffer, `%s = own_snapshot NAME` tira um snapshot imutável com token de geração, e `%n = own_mutate %token %vec` consome o token vivo, instala o novo vetor e devolve a geração seguinte. O verificador segue o token vivo de cada buffer e rejeita tokens obsoletos, conflitos de alias, dupla mutação, snapshots após mutação, mutação em loops contados, mutação condicional seguida de outra mutação e propriedade dentro de funções; snapshots antigos continuam legíveis como vetores comuns. A verificação de geração em tempo de execução nunca é desativada. Sem novos opcodes (continuam 116), formato binário 1.2 inalterado (buffers próprios usam descritor de arena kind=1, que verificadores antigos rejeitam fail-closed, mais um byte de flags no frame `load_arena`). `pmd ownership <file> [--json]` e a ferramenta MCP `ownership` relatam a evidência; MCP cresce para 20 ferramentas.

## Fusão de operadores SIMD expandida

As cadeias vetoriais fundidas nativas x86_64 cobrem agora até três binops f64 encadeados com um filtro cmp/select_zero opcional, terminando em reduce_sum ou num vetor armazenado, mais filter-reduce simples e map-reduce de um binop. Vec cmp/select/select_zero independentes emitem AVX2, enquanto o fallback SSE2/escalar permanece inalterado, o width cap continua a forçar SSE2 e fusion=off desativa a fusão de cadeias com resultados idênticos. Sem novos opcodes (116), formato binário 1.2 inalterado, MCP continua com 20 ferramentas e há 246 testes. A emissão AArch64 NEON e o interpretador estão inalterados, e o reduce_sum empacotado continua a reassociar como antes.

## Alocação de registos por varredura linear

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
