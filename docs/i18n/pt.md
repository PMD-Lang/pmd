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
- Runtime personalizado da AWS Lambda

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**Benchmarks e suporte a IA (1.0.6):** as mesmas cargas medidas em 11 linguagens (Pmd interpretador/nativo, Rust, Go, C, C++, Java, Zig, Node, Deno, Bun, Python; melhor de 5 incluindo arranque, linha de arranque melhor de 20, saídas conferidas iguais; método, tabelas e limites completos em `benchmarks/RESULTS.md`, reproduzível com `python3 benchmarks/bench.py`). Esta medição correu num host partilhado diferente e mais ocupado (AMD EPYC 9D64) do que o registo 1.0.6, por isso os números absolutos não são diretamente comparáveis entre versões; `benchmarks/RESULTS.md` também regista medições antes/depois da mesma sessão. Diferenças abaixo de ~20 % são empates. O Pmd nativo é o mais rápido em vector (7.5 ms), arranque (0.6 ms) e varredura de arrays (1.3 ms), e empata com o Zig em escrita+leitura de ficheiro (93.6 contra 94.0 ms); fib (8.0 ms) perde para C/C++/Zig/Rust/Go e ganha de Bun/Java/Node/Deno/Python; strings (18.8 ms) perdem para Go/C/Zig/Bun e ganham de Rust/C++/Java/Node/Deno/Python; JSON (201.5 ms) ganha de Go/Zig/Java/Node/Deno/Python e perde para Bun e os parsers Rust/C/C++ feitos à mão (não comparável — ver RESULTS.md); arrays (7.1 ms) perdem para Rust/Go/C/Zig. HTTP numa única ligação keep-alive: Pmd `/api/hello` 4964 req/s contra Go `net/http` 4893 (`/health` 5790 contra 4996, `/` 3713 contra 4649). O verificador verificou um programa de 100k frames em 171.4 ms. O servidor MCP expõe **20 ferramentas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`) com diagnósticos estruturados (código de erro estável, posição frame/linha, dica de correção), mais `llms.txt`, `llms-full.txt`, `AGENTS.md` e programas executáveis `examples/agent/` para agentes de IA.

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

**Pmd 1.0.3 — ferramentas de análise para agentes:** `pmd repair` transforma um programa quebrado em diagnóstico estruturado mais patches legíveis por máquina, aplicando correções seguras (capability ausente, erro de digitação inequívoco de opcode/capability) em loop até verificar; `pmd audit` relata capabilities declaradas versus realmente usadas e cada local de efeito, com veredito de política allow/deny para CI; `pmd diff` compara dois programas por impressão digital SHA-256 canónica (comentários e renomeações SSA invisíveis), com mudanças de opcode/capability/assinatura e sinalizadores de risco de comportamento; `pmd budget` estima frames executados (loops constantes dobrados), profundidade/número de chamadas e memória de arena em relação aos orçamentos do chamador. As quatro também são ferramentas MCP (12 no total), suportam `--json` e códigos de saída para CI, e nunca executam o programa analisado.

**Pmd 1.0.4 — certificados de prova e repetição determinista:** `pmd certify` emite um certificado de prova JSON (`pmd-proof-certificate/1`) para um programa que passa na verificação — impressão semântica, capabilities declaradas/usadas, locais de efeitos, limites de chamada e um resumo de orçamento, selados com um resumo SHA-256; `pmd verify-cert` volta a verificar o programa e recalcula cada campo de forma independente (código de saída 1 se for inválido), pelo que um certificado não pode validar outro programa, capabilities mais amplas nem limites mais altos. Não é uma assinatura criptográfica: qualquer pessoa pode certificar um programa que realmente passa na verificação com exatamente essas capabilities. `pmd record` executa um programa no interpretador e grava cada efeito de capability (relógio, aleatório, ficheiros, FFI, impressão) por ordem, encadeado por hash; `pmd replay` volta a executá-lo alimentando-o com as saídas gravadas, sem ler o relógio nem o gerador aleatório, sem tocar em ficheiros nem chamar FFI, e sai com código 1 perante qualquer divergência. Uma gravação contém os dados devolvidos pelos efeitos, por isso trate-a como sensível. Os quatro também são ferramentas MCP (`certify`, `verify_cert`, `record`, `replay`; 16 no total).

**Pmd 1.0.5 — benchmarks expandidos e correções de desempenho:** a suite cresceu para 11 linguagens com uma comparação HTTP contra Go `net/http`, e inclui duas rondas de otimizações medidas. Ronda 1: o I/O de ficheiro nativo lê exatamente o tamanho `fstat` com um buffer de caminho na stack (antes: reserva de 64 KiB com duplicação, ~192 KiB de crescimento do heap por leitura pequena), escrita+leitura 44B x2000 nativa 81.1 ms (1.0.2, mais lenta que o interpretador) → 30.2 ms; `array_len`/`array_i64_get`/`array_f64_get` do interpretador emprestam o slot em vez de clonar o array inteiro a cada leitura, varredura x100k interpretador 2508.5 → 17.2 ms (~146x); omissão da verificação de validade para operandos provados no AOT (x86_64 + AArch64). Ronda 2: as listas de argumentos são alocadas na stack em vez do heap em cada chamada — com a omissão de validade, fib(27) nativo 20.4 ms (1.0.2) → 4.9 ms; o handler HTTP é chamado diretamente na thread de ligação, sem criar thread com stack de 256 MB nem reverificar por pedido — `/api/hello` sobe ~2.9x para 9564 req/s, `/` ~2.3x para 7991 req/s, perto dos 10531/11139 do Go; o copy-on-write de arrays usa `rep movsb`; o loop vector é desenrolado em 4 pares SSE2 (8 f64/iteração) — nenhum ganho é afirmado nos dois últimos, o ruído da VM partilhada esconde-o. Por que vector/JSON/arrays continuam atrás do grupo nativo: vector é SSE2 2-wide, não AVX2, com 4 passagens separadas sem fusão; JSON aloca por nó; arrays copiam a cada set. O formato binário `.pd` versão 1.2, os 112 opcodes e as 16 ferramentas MCP não mudam.

**Pmd 1.0.6 — desempenho de vector, JSON e arrays pequenos:** dispatch AVX2 em tempo de execução (CPUID/OSXSAVE/XCR0) com fallback SSE2 e cadeia binop/binop/cmp/select_zero/reduce_sum fundida (um ciclo, sem vetores intermédios; NEON em AArch64): vector nativo 220.5 → 7.8 ms na mesma sessão, o mais rápido da tabela de 11 linguagens com 7.5 ms. O JSON recebeu slices de strings zero-copy, stringify por chunks, caminho rápido de inteiros e profundidade armazenada O(1) no runtime nativo, mais valores partilhados com Arc e movimento de fonte morta no interpretador (JSON interpretador 575.8 → ~290 ms mesma sessão). Arrays são alterados no local quando a fonte está comprovadamente morta e arrays pequenos que não escapam usam um scratch de pilha de 128 bytes (arrays nativo 12.2 → 7.1 ms mesma sessão). cmp/select_zero AVX2 independentes ainda não são emitidos separadamente. O formato binário `.pd` versão 1.2, os 112 opcodes e as 16 ferramentas MCP não mudam.

**Pmd 1.0.7 — backends Windows/macOS, SQLite, WebSocket e TLS:** `pmd build --target windows-x86_64` gera um executável de console PE32+ (imports do kernel32: VirtualAlloc, GetStdHandle, WriteFile, ExitProcess) e `--target macos-arm64` um executável Mach-O arm64 (libSystem `_mmap`/`_write`/`_exit`, assinatura ad hoc). Ambos cobrem em 1.0.7 apenas o subconjunto inline de 59 opcodes; opcodes de operações do host (strings, JSON, arquivos, FFI, SQLite, `print_str`/`print_f`) são rejeitados pelo nome — ainda não é paridade completa Windows/macOS; Linux x86_64/AArch64 continuam os destinos completos de 116 opcodes. Quatro novos opcodes SQLite (`sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close`, 0xd3–0xd6, capability `db`) usam a `libsqlite3` do sistema via dlopen no interpretador e em binários nativos Linux; resultados são arrays JSON de objetos (limite de 100.000 linhas). O Pmd Web ganha um endpoint WebSocket echo RFC 6455 em `/ws` (eco de texto/binário, ping→pong, handshake de fechamento; não é um barramento pub/sub programável) e terminação TLS integrada via OpenSSL do sistema (`pmd serve --tls-cert PEM --tls-key PEM`; sem libssl é erro de inicialização, nunca fallback silencioso para texto puro). O GitHub Actions agora roda uma matriz macOS/Windows/Ubuntu (x86_64 + ARM64) executando nativamente as saídas PE/Mach-O/ELF. O formato binário `.pd` versão 1.2 não muda; a ISA cresce para 116 opcodes e o MCP segue com 16 ferramentas.

**Pmd 1.0.12 — desempenho nativo:** a geração x86_64 conta o orçamento de passos para baixo, guarda o resultado anterior em rax, dobra const_i64 em imediatos, preenche arrays scratch pequenos com SSE e inline const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len (erros pelo runtime embutido). Mesma sessão, best-of-9 com arranque: fib(27) 5,14→3,57 ms, strings x200k 10,41→6,32 ms, JSON x200k 130,03→74,24 ms, arrays pequenos x200k 7,34→1,75 ms (VM compartilhada, ruído). Formato binário 1.2, 116 opcodes, 16 ferramentas MCP inalterados.

## Estado

Versão 1.0.19 (fase 9). A especificação completa é o SPEC.md (inglês); esta página é um resumo.

## Limites conhecidos

Sem TLS embutido (use um proxy reverso), sem HTTP/2/WebSocket, closures com assinatura fixa fn(i64) -> i64, versões de pacotes fixadas exatamente, registros são diretórios (ainda sem serviço hospedado).

Documentação completa: SPEC.md e README.md na raiz do repositório.

Nota: resumo traduzido por máquina, ainda sem revisão nativa.

## Posicionamento (1.0.11)

O Pmd mira o segmento AI-native secure execution runtime: pessoas definem requisitos e limites, o agente emite o programa, o verificador confere antes da execução e as capabilities limitam efeitos. Comparação honesta com WebAssembly/eBPF/LLVM IR/PCC e limites do verificador em `docs/POSITIONING.md`. Harnesses de agente e benchmark justo: `benchmarks/agent_harness.py` e `benchmarks/fair_vector.py`; o agente simulado só valida o pipeline, não um modelo.

## Proof pack (1.0.13)

`docs/PROOF_PACK.md` registra a verificação reproduzível de ponta a ponta: build a partir do código limpo, site servido pelo Pmd, API Pmd + SQLite (`examples/proof_pack/`) e teste de carga HTTP real (`benchmarks/proof_pack.py`, 2000 requisições, concorrência 16, zero erros em 2026-12-12 numa VM compartilhada).

## Correções do Windows, `.well-known` e desempenho (1.0.14)

O escritor PE do Windows agora emite o byte SIB para os locais `[rsp+disp]` do seu auxiliar `write_all` (sem ele, o deslocamento era decodificado como um SIB falso), o teste fatorial do subconjunto core define `%one` antes do salto e verifica a saída do interpretador em cada host, e o interpretador carrega o SQLite no Windows via `LoadLibraryA` (`winsqlite3.dll`, depois `sqlite3.dll`; uma biblioteca ausente continua a ser o erro nomeado `libsqlite3 not found`). O `pmd serve` serve um primeiro segmento de caminho exatamente igual a `.well-known` (por ex. `/.well-known/mcp.json`); todos os outros segmentos com ponto continuam 403. O interpretador já não aloca nome de segmento/entrada da pilha de chamadas nem buffer de slots por chamada, indexa a sua cache dead-source por segmento e faz peek dos operandos de string/JSON/vetor em vez de os clonar; o código nativo x86_64 salta a materialização de valores `const_i64` cujos usos se dobram todos em imediatos e guarda em cache o ponteiro da lista de argumentos em rax através de `arg`/`arg_push`/`call`. Formato binário 1.2, 116 opcodes, 16 ferramentas MCP inalterados. A execução nativa no Windows ainda precisa de confirmação do job CI windows-2025.

## Correções da revisão técnica (1.0.15)

O repair nunca adiciona uma capability por padrão: aprove com `--allow-capability-escalation` ou `--allow a,b` (`--deny` sempre vence); cada decisão de capability fica na trilha de auditoria. Os patches de repair são cientes de tipos e verificados remontando antes de serem devolvidos (`add_i` com i64+str não sugere mais `add_f`); variáveis indefinidas só são corrigidas automaticamente com um candidato único e verificado. O verificador agora rejeita índices de array estaticamente provados fora dos limites (índice constante + comprimento conhecido, índice negativo, array vazio); índices dinâmicos mantêm a verificação em tempo de execução. Os certificados de prova incorporam seu escopo/TCB e rejeitam versões antigas, bytes alterados, capabilities modificadas, campos desconhecidos e programas incompatíveis. Falhas de carregamento do SQLite nomeiam cada candidato tentado, o erro do carregador do sistema e qualquer símbolo `sqlite3_*` ausente (`PMD_SQLITE_LIBRARY` fixa uma biblioteca). Testes diferenciais/fuzz com semente comparam interpretador, oracle e nativo. Os limites honestos (sintaxe verbosa, programas grandes, economia de tokens não comprovada, HTTP nativo, compreensão de intenção do repair) estão em `docs/LIMITATIONS.md`; nenhum número de economia de tokens é afirmado. Formato binário 1.2, 116 opcodes, 16 ferramentas MCP inalterados.

## Testes diferenciais, evidência de limites, telemetria (1.0.16)

Motor de testes diferenciais (`pmd difftest`, 10.000 programas com seed contra oráculo + subconjunto nativo), evidência estática de limites em certificados (análise de constantes e intervalos), telemetria por instrução opt-in (`pmd telemetry`); MCP cresce para 18 ferramentas.

## Propriedade de memória versionada (1.0.18)

Propriedade de memória versionada para buffers `vec<f64>` próprios no código principal: `own NAME vec_f64 COUNT gen KIND [PARAM]` declara um buffer, `%s = own_snapshot NAME` tira um snapshot imutável com token de geração, e `%n = own_mutate %token %vec` consome o token vivo, instala o novo vetor e devolve a geração seguinte. O verificador segue o token vivo de cada buffer e rejeita tokens obsoletos, conflitos de alias, dupla mutação, snapshots após mutação, mutação em loops contados, mutação condicional seguida de outra mutação e propriedade dentro de funções; snapshots antigos continuam legíveis como vetores comuns. A verificação de geração em tempo de execução nunca é desativada. Sem novos opcodes (continuam 116), formato binário 1.2 inalterado (buffers próprios usam descritor de arena kind=1, que verificadores antigos rejeitam fail-closed, mais um byte de flags no frame `load_arena`). `pmd ownership <file> [--json]` e a ferramenta MCP `ownership` relatam a evidência; MCP cresce para 20 ferramentas.

## Fusão de operadores SIMD expandida (1.0.19)

As cadeias vetoriais fundidas nativas x86_64 cobrem agora até três binops f64 encadeados com um filtro cmp/select_zero opcional, terminando em reduce_sum ou num vetor armazenado, mais filter-reduce simples e map-reduce de um binop. Vec cmp/select/select_zero independentes emitem AVX2, enquanto o fallback SSE2/escalar permanece inalterado, o width cap continua a forçar SSE2 e fusion=off desativa a fusão de cadeias com resultados idênticos. Sem novos opcodes (116), formato binário 1.2 inalterado, MCP continua com 20 ferramentas e há 246 testes. A emissão AArch64 NEON e o interpretador estão inalterados, e o reduce_sum empacotado continua a reassociar como antes.
