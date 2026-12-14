# Pmd — known limitations and honest scope (1.0.28)

This page states what Pmd does **not** do, or has not proven, as of
1.0.28. It exists so nobody has to infer guarantees from marketing
copy. Items are keyed to the technical review IDs
(PMD-001..013) where applicable. The normative specification is
`SPEC.md`; measured performance is in `benchmarks/RESULTS.md`.

## Syntax verbosity (PMD-006)

`.pds` source is flat SSA: one `%name = opcode operands` per line,
every value named, no expressions, no implicit conversion, no
`if`/`while` keywords. That is deliberate — the verifier and the
repair loop work on exactly this shape — but it is more verbose
than Python/Go for the same logic, and there is currently **no**
higher-level authoring DSL, macro system, or expression syntax
that lowers to it. If you write Pmd by hand, expect more lines.
A DSL prototype is a roadmap idea, not a shipped feature; no
verbosity ratio is claimed because none has been measured
like-for-like.

## Large programs (PMD-007)

A large application is many instruction frames. Functions,
closures (fixed `fn(i64) -> i64` signature), globals, packages
(path/registry-directory/git with exact version pins and a
checksum lockfile), `diff`, and MCP tools that return only the
relevant diagnostic/patch exist and help, but there is **no**
measured evidence yet for very large programs: no published
frame counts / build times / context sizes for a large real
codebase, no incremental compilation, no package version ranges,
no hosted registry. The verifier is a single forward pass and
checked a 100k-frame program in ~171 ms in the record, but
that is one synthetic data point, not a scalability guarantee.

## Token / cost savings for AI agents (PMD-008)

**Unproven.** Pmd's binary frame format (16 bytes/frame) does not
by itself save LLM tokens: models emit text (`.pds` source, tool
calls), not frames. No controlled benchmark has yet compared
input/output tokens, retries, latency, cost per successful task,
or pass rate for the same model solving the same tasks in Pmd vs
Python/Rust/Go, with and without `repair`/MCP. The agent harness
in `benchmarks/agent_harness.py` is a pipeline check with a
simulated agent, not model evidence. Do not quote a token-saving
percentage for Pmd; there isn't a measured one. The honest claim
is narrower: structured diagnostics, verified repair patches, and
capability audit are designed to shorten the fix loop, and that
effect still has to be measured.

## System library compatibility (PMD-001/009)

Release binaries link SQLite **statically** (vendored
public-domain amalgamation 3.55.0, `PMD_STATIC_SQLITE=1` at
packaging time), so `cap db` works in every Linux flavour
including musl static builds that cannot dlopen. Builds from
source without that flag, and any build with
`PMD_SQLITE_LIBRARY` set, load the **system** `libsqlite3` at
run time instead. TLS still loads system OpenSSL at run time,
and FFI is dynamic loading by definition: in musl static
builds both fail with "Dynamic loading not supported" — use a
glibc build for FFI/TLS from the interpreter. Static OpenSSL
and rustls were evaluated and not adopted: OpenSSL static
linking carries license/patent-notice and update-cadence
obligations, and rustls would add the first external crate
dependency; neither is forced. Compatibility of the dynamic
paths therefore still depends on the host: library presence,
architecture, ABI, and transitive dependencies. The loader
diagnostics name every candidate tried, the OS loader error for
each (`dlerror`/`GetLastError`), and the first missing
`sqlite3_*` symbol when a library loads but is not a complete
SQLite; `PMD_SQLITE_LIBRARY` pins an explicit name/path, and
`pmd::sqlite_loader_report()` exposes the same report. That makes
failures diagnosable, but it is not a compatibility matrix: Pmd
has not been smoke-tested on every distro/ABI (Alpine/musl,
Amazon Linux, …), AArch64 execution is verified in CI/emulation
rather than on physical ARM hardware in this environment, and
Windows/macOS AOT remains the 59-opcode core subset without
SQLite. There is no SBOM or reproducible-build attestation yet;
release artifacts carry `SHA256SUMS` checksums only.

## Compiler correctness evidence (PMD-010)

Evidence is growing but finite. the differential
testing engine (`pmd difftest`, MCP `difftest`) generates seeded
programs in four families (i64 arithmetic, mixed exact-fraction
f64/string/array/JSON, control flow, expected-error) and compares
interpreter and native AOT against an independent oracle; the
Release verification ran 10,000 generated programs (seed
20261212) plus 200 native x86_64 executions with no mismatch.
Generated programs use only the `stdio` capability and exact
binary fractions, so this does not cover file/clock/random/FFI
effects, NaN/Inf generation, concurrency, 100,000 fuzz inputs, or
formal verification of code generation (the formal result
below covers a 21-opcode core fragment in a reference semantics,
not code generation). Parser/decoder fuzzing
(600 mutated sources, 300 random `.pd` inputs, every truncation
and single-byte flip of a valid `.pd` — all must fail cleanly,
never panic) remains CI-sized. Treat "tests pass" as regression
evidence, not as a correctness certificate for arbitrary
programs.

## Native HTTP (PMD-011)

`pmd serve` is a host (Rust) HTTP/1.1 server; the request handler
is a Pmd program executed by the **interpreter** per request.
There is no AOT-compiled native HTTP server, no HTTP/2, no
programmable WebSocket handlers (`/ws` is an echo endpoint), and
TLS terminates via the system OpenSSL. Published throughput
numbers are loopback, single-host, recorded runs (see
`docs/PROOF_PACK.md` and `benchmarks/RESULTS.md`) — re-run before
quoting. Sustained-load behaviour (p99 under concurrency, memory
growth, slow clients, shutdown under load) has only the recorded
proof-pack load test behind it, not a long soak test.

## Repair does not understand intent (PMD-012)

`repair` is rule-based over verifier diagnostics. it
is type-aware (a wrong-type patch such as `add_f` for
`i64 + str` is filtered out), every patch is verified by
re-assembling the patched source before it is returned, undefined
variables are auto-fixed only for a unique verified candidate,
and capabilities are never added without explicit policy
approval (allow/deny, denylist wins, audit trail). None of that
means the repaired program does what you *meant*: repair cannot
infer business rules, and "verifies" ≠ "correct". Keep a human or
agent review step plus real tests (ideally hidden/acceptance
tests) in the loop, and bound the number of repair rounds.

## Proof certificates (PMD-013)

A certificate guarantees only that the exact program identified
by its semantic fingerprint + `.pd` SHA-256 passes the Pmd
verifier at the named `verifierVersion`, declares/uses exactly
the listed capabilities and effect sites, and carries the listed
call limits, budget summary, `boundsEvidence` (access sites
proven safe by constant + interval analysis vs left to the
runtime check; evidence about the listed sites only, not
whole-program memory safety), and `formalEvidence` (
`proven_core` with a proof digest and step bound for programs
inside the 21-opcode core fragment, or `not_in_core_fragment`
with the reason and no formal claim). The full scope — guarantees,
non-guarantees, trusted computing base (verifier + fingerprint
code, SHA-256 seal, host runtime), and assumptions — is embedded
in every certificate as the `scope` object and recomputed during
verification. It is **not** a cryptographic signature (anyone can
certify a program that truly verifies), not a formal proof, not
an approval by a trusted party, and not an OS sandbox: file
paths and `ffi` run with host-process trust. Certificates from
another toolchain version, with edited bytes, changed
capabilities, unknown fields, or a mismatched program fail
verification; re-certify with the current toolchain.

## Formal soundness verification

The formal result is deliberately narrow. It covers a
21-opcode `i64`/`bool` core fragment (`const_i64`, `const_bool`,
`param`, `arg`, `arg_push`, `call`, `return`, `add_i`, `sub_i`,
`mul_i`, `div_i`, `cmp_gt_i`, `cmp_lt_i`, `cmp_eq_i`, `select`,
`not_bool`, `and_bool`, `or_bool`, `jump_if_false`, `print_i`,
`print_bool`), `stdio` only, no arenas/globals/captures,
definedness/dominance required (a jump that skips an operand's
definition is outside the fragment, even though the general
verifier accepts it and the interpreter raises a defined
error), jumps strictly inside their segment, and functions
ending in `return`. For such a program, a typing-derivation
proof object is re-validated by an independent checker that
re-derives every premise from the program; forged, edited,
resealed, stale, or wrong-program proofs are rejected. The
theorem (`core-soundness/1`) is that reference-semantics
evaluation is never stuck: it completes or ends in a defined
error (overflow, division by zero, call depth, call budget)
within `(call_budget + 1) * frames` steps. Honest limits: the
other 95 opcodes, native AOT code generation, and host memory
safety are not covered; agreement between the reference
semantics and the interpreter is differential-tested, not
proved; 358 progress cases over boundary values are
machine-checked, but the induction argument is a documented
proof sketch (`docs/FORMAL.md`), not a proof-assistant
development; and the trusted computing base includes the
checker/reference semantics in `src/formal.rs`, the shared
program representation and assembler/decoder, the SHA-256
seal, and Rust checked arithmetic. Most real programs use
opcodes outside the fragment and carry no formal guarantee;
every surface (`pmd formal`, MCP `formal`, certificate
`formalEvidence`) says so with the precise reason.

## Command-line surface: no argv/env/stdin/exit/stderr opcode

The 116-opcode set has no `argv`, `env_get`, `stdin_read`,
`exit`, or `print_err` opcode, and `pmd run` rejects extra
arguments (a native binary silently ignores argv). What
works today, verified by `examples/apps/cli_tools/`:
parameters from a fixed-name JSON config file in the
working directory (least-privilege `fs_read`, typed,
defaults possible; one instance per directory, no
`--help`/flags); environment via FFI
`setenv(name, default, 0)` then `getenv(name)` (a bare
`getenv` of an unset variable is a runtime error, and
`cap ffi` is full native-code trust); stderr and exit codes
via FFI `write(2, ...)` and `exit(code)` — without FFI a
program always exits 0 and must report status on stdout or
in a file; stdin via `file_read_str "/dev/stdin"` on Linux
only (UTF-8 only, 16 MiB cap, blocks until EOF). Printed
stdout itself streams in program order in both runtimes
including across runtime errors and FFI
`exit`. JSON inputs are likewise capped at about 16 MiB
(`json parse error: input exceeds size limit`, enforced
cleanly with no truncation), which bounds `pmd columnar`
over JSON as well as `file_read_str`.

## Capabilities are a manifest, not a sandbox

Capability declarations are verified before execution and bound
which effect opcodes a program may use, but they do not isolate
the process: file paths resolve with the host process's
permissions, `ffi` is full native-code trust, and there are no
CPU/RAM/I/O quotas beyond call depth/budget and loop bounds.
Run untrusted Pmd the way you would run untrusted native code:
in an OS-level sandbox you control.

## Compiler techniques: shipped scope and remaining work (1.0.28)

Shipped in 1.0.16: differential testing engine, static bounds
evidence, per-instruction telemetry. Shipped in 1.0.17: hardware
schedule hints and automatic hardware tuning. Shipped in 1.0.18:
versioned memory ownership. Shipped in 1.0.19: expanded SIMD
operator fusion. Shipped in 1.0.20: linear-scan register
allocation (native x86_64 scalar values in r8..r11, frame slot as
spill home, intervals truncated at calls/merges/loop boundaries,
PMD_REGALLOC=off fallback; AArch64 keeps frame-slot emission).
Shipped in 1.0.21: ZoneMap block skipping (below).
Shipped in 1.0.22: columnar execution (below).
Shipped in 1.0.23: formal soundness verification for the
21-opcode core fragment (above). Shipped in 1.0.24:
application-hardening fixes (native host-effect opcodes
inside functions, streaming interpreter stdout, ZoneMap
site detection) and complete example applications.
Shipped in 1.0.25: repair-loop hardening measured on an
oracle-judged broken-code corpus (docs/REPAIR.md),
statically linked SQLite in release binaries, AArch64 glibc
asset, kv_store/repair_lab apps, version-audit gate.
Shipped in 1.0.26: correctness fixes — repair policy from
the assembled program, native frame stack sized from
declared call depth, MCP run partial stdout, JSON -0
sign, arena seq_mod validation, suggest-only
number-to-path/SQL conversions, packaged-asset audit.
Repair still does not fix business logic or dynamic
runtime errors, and FFI/TLS still need dlopen (glibc
build). Native frame-stack reservations over 64 GiB are
a deterministic compile error; JSON numbers are f64, so
`json_from_i64` rounds beyond `|v| <= 2^53`.
Honest scope of fusion: native x86_64 only — fused chains of up to
three binops with an optional cmp/select_zero filter ending in
reduce_sum or a vector result, bare filter-reduce, map-reduce, and
standalone AVX2 cmp/select/select_zero with SSE2/scalar fallback.
AArch64 NEON emission and the interpreter did not change; packed reduce_sum still reassociates (last bits may differ
from the sequential interpreter sum for non-exact inputs), and
fusion=off disables chain fusion with identical results while
standalone AVX2 is width dispatch. Honest scope of ownership:
owned `vec<f64>` buffers in main code only
(`own`/`own_snapshot`/`own_mutate`, generation tokens tracked by
the verifier, runtime generation check never disabled) — it does
not cover the whole heap, other element types, or functions;
mutation inside a counted loop or under a condition followed by
further mutation is rejected rather than supported, and a snapshot
after a mutation must come from the `own_mutate` result.
Interpreter mutation clones the operand vector (measured about
2.1x a plain add chain for x2,000 mutations of a 1000-element
buffer; native mutation aliases the installed slot and ties).
Honest scope of the pair: hints advise the interpreter
vector kernels (chunk/workers/locality; parallel above 65,536
elements) and native fusion/width-cap only — worker parallelism
does not apply to native code, `reduce_sum` remains sequential for
bit-identical results, and `align` rounds chunk sizes but does not
guarantee allocation alignment. The autotuner tunes one fused
vector workload shape; its winner is a measured schedule for that
shape and size on that CPU, not a guarantee for other programs.
Honest scope of ZoneMap: per-block min/max/count/NaN-count
metadata (1024-element blocks) over arena and owned `vec<f64>`
buffers in the interpreter, applied only to the consecutive
cmp + select_zero + reduce_sum and cmp + reduce_count patterns
whose vector comes directly from such a buffer. Metadata is cached
per buffer and ownership generation; mutation installs a new
generation and stale metadata is never reused. Everything else
falls back to the ordinary full scan, and native AOT is unchanged.
Unsorted data whose blocks all span the predicate threshold cannot
be skipped and gains nothing from the metadata (measured and
published in `benchmarks/RESULTS.md`); `PMD_ZONEMAP=off` disables
skipping with identical results. Already present in part: SIMD operator fusion for the
binop/binop/cmp/select_zero/reduce_sum vector chain
(AVX2/SSE2/NEON; expanded as above), static bounds
analysis (extended), arena descriptors with generation
kinds, copy-on-write arrays/JSON.
Honest scope of columnar execution: a host-side engine,
not a language feature — typed columns (f64/i64/bool/
dictionary-encoded strings, validity bitmaps, per-column
zone-map blocks) built from JSON/SQLite row objects, program
arena buffers, or typed host columns, queried with one
comparison filter plus one count/sum/min/max/avg aggregate in
1024-row batches. There are no joins, group-by, projections, or
multi-predicate filters, no interpreter peephole, and native AOT
is unchanged; mixed-type and nested JSON columns are rejected at
conversion (the row path remains). Conversion of 1M four-column
rows measured about 155-170 ms on the shared VM, so a single
query loses to the row scan (first-query ratio about 0.2x) and
the table pays off only across repeated queries (break-even
roughly 5-8 queries at 1M rows; small tables never pay).
`PMD_COLUMNAR=off` runs the row-wise fallback with identical
results. Formal soundness verification shipped for
the core fragment only (above); there is still no
machine-checked proof of whole-verifier or codegen soundness,
and certificates state their scope and trusted computing base
for everything outside the fragment. No claim is made that Pmd is faster than C or Rust on
any workload without a same-algorithm, same-thread-count
measurement; see `benchmarks/RESULTS.md`.

