# NVIDIA Inception — Application Draft for Pmd

> Draft application content for the NVIDIA Inception program, prepared for
> Pmd 1.0.14. Fill in the bracketed fields before submitting.
> **Pmd does not support GPUs today** — GPU execution is a future roadmap
> item, stated as such below. This draft claims no customers, revenue, or
> traction that does not exist, and no existing NVIDIA partnership.

[Tiếng Việt](NVIDIA_INCEPTION.vi.md)

## Applicant

| Field | Value |
| --- | --- |
| Project / product | Pmd (`.pd`) — a binary programming language for AI agents |
| Founder | Pham Van Thuong |
| Contact email | thuong@pmdlang.com |
| Website | https://pmdlang.com |
| Source code | https://github.com/PMD-Lang/pmd |
| Current version | 1.0.14 |
| Legal entity / founding date | [to fill in before submitting] |
| Country | Vietnam |
| Stage | Early-stage, founder-led open-source project (MIT) |

## What Pmd is

Pmd is AI agent infrastructure: a programming language designed for AI agents
to write, verify, and run, rather than for humans to type. Programs are
graphs of fixed 16-byte (128-bit) instruction frames — 116 opcodes in one
canonical encoding with no parsing ambiguity. Before anything executes, a
static verifier proves structure, bounds, types, call limits, and capability
grants (file, network, FFI, console), so agent-generated code carries its own
permission manifest and can be run with least privilege. A symbolic form
(`.pds`) keeps programs human-auditable, and an AOT compiler emits native
Linux executables for x86_64 and AArch64 with SIMD vector code generation
(SSE2 / NEON).

The toolchain is a single dependency-free `pmd` binary: verifier,
interpreter, AOT compiler, web server, AWS Lambda custom runtime, package
manager, MCP and LSP servers (so agents and editors can drive it directly),
formatter, and frame debugger. Documentation is published in 12 languages.

## Why this belongs in NVIDIA Inception

AI agents increasingly need to *execute* code they generate — tools, data
pipelines, inference glue, automation — safely and at native speed. Pmd is
the verified execution layer for that code: deterministic frame semantics,
static capability checks, and AOT native output, designed from the start for
machine-generated programs rather than retrofitted onto a human language.

The natural next step for agent workloads is accelerated compute. Pmd's
fixed-frame, statically verified program graph is a good fit for offloading
vector-shaped work: the compiler already recognises vector operations and
emits SIMD code on CPU (SSE2/NEON today), and the same verified graph is the
unit we intend to lower to GPU kernels.

## GPU roadmap (future work — not supported yet)

To be explicit: **Pmd 1.0.14 has no GPU support.** There is no CUDA backend,
no GPU kernel codegen, and no NVIDIA library integration in the current
release. The roadmap items we would pursue with Inception's support are:

1. **GPU code generation** — a CUDA/PTX (or NVVM) backend for the AOT
   compiler that lowers verified vector/graph regions of a `.pd` program to
   GPU kernels, keeping the verifier's bounds and capability guarantees
   intact across the CPU/GPU boundary.
2. **Agent inference workloads** — running agent-generated data-processing
   and embedding/inference-glue programs on NVIDIA GPUs with the same
   least-privilege capability model, benchmarked publicly.
3. **Hardware access for development and CI** — access to NVIDIA GPU
   instances/hardware for developing and continuously testing the GPU
   backend, which a founder-led open-source project cannot easily self-fund.
4. **Ecosystem** — guidance and connections in the AI infrastructure
   ecosystem, and visibility for a verified-execution approach to
   agent-generated code.

## Stage and traction (stated honestly)

Pmd is early-stage and founder-led. Version 1.0.14 is released with a public
website (pmdlang.com), a public GitHub repository (PMD-Lang/pmd), 12-language
documentation, and Linux packages for x86_64 and AArch64. The project does
**not** yet claim paying customers, revenue, GPU support, or significant
adoption numbers, and none are claimed here. The application is based on the
technology and the roadmap above.

## What we are asking for

Admission to NVIDIA Inception for technical guidance, GPU development/CI
resources, and ecosystem support to build Pmd's GPU backend and validate
verified agent workloads on NVIDIA hardware.

## Links

- Website: https://pmdlang.com
- GitHub: https://github.com/PMD-Lang/pmd
- Releases (v1.0.14): https://github.com/PMD-Lang/pmd/releases/tag/v1.0.14
- Contact: Pham Van Thuong <thuong@pmdlang.com>
