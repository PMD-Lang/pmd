# Positioning: AI-native secure execution runtime

Pmd is not primarily a replacement for C, Go, or Rust for human
teams. Its target segment is the **AI-native secure execution
runtime**: humans define requirements and safety limits, an AI agent
emits a program, a verifier checks it before execution, and
capabilities bound what it may touch.

## Honest comparison

| System | What it is | Where Pmd differs | Where it is ahead of Pmd |
|---|---|---|---|
| WebAssembly | Portable bytecode + sandbox, huge ecosystem | Pmd frames carry lane/capability/limit metadata for agent tooling (repair, audit, budget, certificates); native AOT without a Wasm runtime | Ecosystem, browser support, tooling maturity, formal spec process |
| eBPF | In-kernel verified programs, verifier-enforced safety | Pmd targets general user-space programs (web, Lambda, CLI), not kernel hooks | Production hardening, kernel integration, verifier research depth |
| LLVM IR | Compiler intermediate representation | Pmd is an execution format with capabilities and an agent workflow, not a compiler backend IR | Optimization quality, target coverage, decades of tooling |
| Proof-Carrying Code (PCC) | Research concept: code carries a proof a checker validates | Pmd applies the idea pragmatically (verifier + proof certificates) for agent-generated programs | PCC research has stronger formal foundations; Pmd certificates are digest-sealed records, not formal proofs |

## What the verifier does and does not guarantee

Guarantees (checked before execution): well-formed frames, lane
(type) consistency, SSA order, declared capabilities covering every
effect site, call depth/budget limits, forward-only jumps, bounded
loops.

Does **not** guarantee: business-logic correctness, that outputs
match the human's intent, freedom from side channels, or safety of
granted capabilities themselves — `ffi` is full native trust and
file capabilities resolve with host permissions. Memory safety of
the frame model is not a proof the program does the right thing.
Independent audit has not been performed; treat safety claims as
design intent plus tests, not certification.

## Benchmark honesty rules

- Agent claims require the agent harness (`benchmarks/agent_harness.py`)
  with a real model, fixed tasks/budgets, provider token counts, and
  independent expected outputs. The shipped simulated-agent run only
  proves the pipeline works; it is not model evidence.
- Performance claims require same algorithm, data, thread count,
  SIMD level, and timing scope (`benchmarks/fair_vector.py`).
  Multicore or ZoneMap/block-skipping numbers must never be compared
  against single-thread baselines without stating the difference.
