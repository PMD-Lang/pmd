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

- 112 opcodes, verificador, assembler (.pds), interpretador, descompilador
- Compilador AOT nativo para Linux x86_64 e AArch64 (todos os 112 opcodes, geração vetorial SIMD)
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

**Benchmarks e suporte a IA:** comparação medida nativo vs interpretador (melhor de 5 execuções, arranque incluído; método e limites completos em `benchmarks/RESULTS.md`, reproduzível com `python3 benchmarks/bench.py`): fib(27) **22,4x**, strings **10,7x**, JSON **2,1x**, vetores **1,8x**, e o nativo **perde** no I/O de ficheiros (**0,4x**); o Pmd Web serviu `/api/hello` a **2.948 req/s** e o verificador verificou um programa de 100k frames em **246 ms**. O servidor MCP expõe agora **16 ferramentas** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) com diagnósticos estruturados (código de erro estável, posição de frame/linha, dica de correção), além de `llms.txt`, `llms-full.txt`, `AGENTS.md` e exemplos executáveis em `examples/agent/` para agentes de IA.

**Pmd 1.0.3 — ferramentas de análise para agentes:** `pmd repair` transforma um programa quebrado em diagnóstico estruturado mais patches legíveis por máquina, aplicando correções seguras (capability ausente, erro de digitação inequívoco de opcode/capability) em loop até verificar; `pmd audit` relata capabilities declaradas versus realmente usadas e cada local de efeito, com veredito de política allow/deny para CI; `pmd diff` compara dois programas por impressão digital SHA-256 canónica (comentários e renomeações SSA invisíveis), com mudanças de opcode/capability/assinatura e sinalizadores de risco de comportamento; `pmd budget` estima frames executados (loops constantes dobrados), profundidade/número de chamadas e memória de arena em relação aos orçamentos do chamador. As quatro também são ferramentas MCP (12 no total), suportam `--json` e códigos de saída para CI, e nunca executam o programa analisado.

**Pmd 1.0.4 — certificados de prova e repetição determinista:** `pmd certify` emite um certificado de prova JSON (`pmd-proof-certificate/1`) para um programa que passa na verificação — impressão semântica, capabilities declaradas/usadas, locais de efeitos, limites de chamada e um resumo de orçamento, selados com um resumo SHA-256; `pmd verify-cert` volta a verificar o programa e recalcula cada campo de forma independente (código de saída 1 se for inválido), pelo que um certificado não pode validar outro programa, capabilities mais amplas nem limites mais altos. Não é uma assinatura criptográfica: qualquer pessoa pode certificar um programa que realmente passa na verificação com exatamente essas capabilities. `pmd record` executa um programa no interpretador e grava cada efeito de capability (relógio, aleatório, ficheiros, FFI, impressão) por ordem, encadeado por hash; `pmd replay` volta a executá-lo alimentando-o com as saídas gravadas, sem ler o relógio nem o gerador aleatório, sem tocar em ficheiros nem chamar FFI, e sai com código 1 perante qualquer divergência. Uma gravação contém os dados devolvidos pelos efeitos, por isso trate-a como sensível. Os quatro também são ferramentas MCP (`certify`, `verify_cert`, `record`, `replay`; 16 no total).

## Estado

Versão 1.0.4 (fase 9). A especificação completa é o SPEC.md (inglês); esta página é um resumo.

## Limites conhecidos

Sem TLS embutido (use um proxy reverso), sem HTTP/2/WebSocket, closures com assinatura fixa fn(i64) -> i64, versões de pacotes fixadas exatamente, registros são diretórios (ainda sem serviço hospedado).

Documentação completa: SPEC.md e README.md na raiz do repositório.

Nota: resumo traduzido por máquina, ainda sem revisão nativa.
