# Example applications

Three complete applications written in Pmd (`.pds`), each with an
independent Python acceptance suite that checks the interpreter and
the native x86_64 AOT build against an oracle. They are the
worked examples for building ordinary software in Pmd today —
including the honest limits (no argv/env/stdin/exit-code/stderr
opcode; see `docs/LIMITATIONS.md`).

| App | What it shows | Acceptance |
|---|---|---|
| [`rest_tasks/`](rest_tasks/) | REST API + SQLite + static web UI served by `pmd serve` (handler in Pmd, `net, stdio, db`) | `python3 rest_tasks/tests/acceptance_test.py` — 62 checks |
| [`cli_tools/`](cli_tools/) | CLI/JSON/file/FFI tools: config-file parameters, env via FFI, stderr + exit codes via FFI | `python3 cli_tools/acceptance_test.py` — 60 cases, 417 checks |
| [`pipeline/`](pipeline/) | Data pipeline: SIMD fusion, ZoneMap block skipping, columnar queries, autotune, certify/formal, ownership, telemetry, difftest | `python3 pipeline/acceptance.py` — 76 checks |

Each suite finds the `pmd` binary via `$PMD_BIN`, the repo
`target/release/pmd`, or the `dist/` glibc tarball (the glibc build
is required where SQLite/FFI `dlopen` system libraries; the musl
static build cannot). Generated state (databases, native binaries,
certificates) goes to temporary directories, never into this tree.
