# Pmd formal soundness verification (1.0.23)

This document states exactly what Pmd proves formally, how the
proof is checked by machine, and what remains outside the claim.
The implementation is `src/formal.rs`; the surfaces are
`pmd formal <file> [--json] [--proof-out FILE] [--check-proof FILE]
[--eval]`, the MCP `formal` tool (22 tools total), and the
`formalEvidence` field of proof certificates (`pmd certify` /
`pmd verify-cert`). No opcode is added (116), binary format 1.2 is
unchanged, and program semantics do not change: this is evidence
about a fragment of the existing language, not a new language.

## Scope in one paragraph

The theorem covers a **21-opcode core fragment** over `i64` and
`bool` values. It does not cover the other 95 opcodes
(f64/vector/string/bytes/array/JSON/closure/global/result/FFI/
SQLite and host effects), native AOT code generation on any
target, whole-program memory safety of the host runtime, or
program correctness. A program outside the fragment is not
"unsafe" and does not fail verification; it simply carries no
formal guarantee, and every surface says so with the precise
reason (`not_in_core_fragment`).

## The core fragment

Opcodes: `const_i64`, `const_bool`, `param`, `arg`, `arg_push`,
`call`, `return`, `add_i`, `sub_i`, `mul_i`, `div_i`, `cmp_gt_i`,
`cmp_lt_i`, `cmp_eq_i`, `select`, `not_bool`, `and_bool`,
`or_bool`, `jump_if_false`, `print_i`, `print_bool`.

A program is in the fragment when:

- every frame uses a core opcode, with no frame flags;
- function parameters and returns are `i64`/`bool`, functions have
  no captures, and there are no arenas or globals/constants;
- the only capability that may be declared is `stdio`, and the
  print opcodes require it;
- call limits are in range (`max_call_depth` 1..=256,
  `call_budget` 1..=1,000,000);
- segments follow the usual layout (function bodies contiguous
  from frame 0 in table order, then main), operands are earlier
  frames of the same segment (SSA order), and operand lanes match
  the typing rules below;
- **definedness (dominance):** for every operand use, no forward
  jump from before the operand's definition lands at or before
  the use, skipping the definition. The general verifier accepts
  a jump that skips a definition and the interpreter then raises
  the defined error `value %N has not been computed`; the fragment
  excludes that shape so the theorem can promise definedness;
- jumps land strictly inside their segment, and the last frame of
  every function is a `return`, so a call cannot fall off the end
  of a function body.

`examples/formal.pds` is a runnable fragment program.

## Reference semantics

The reference semantics (`eval_core` in `src/formal.rs`) is a
small evaluator for the fragment, written independently of the
interpreter's execution loop. A configuration is a segment
activation: a program counter, a slot per frame of the segment
(initially uncomputed), the call arguments, the call depth, and
the shared state (printed lines, total calls, step count).
Execution is frame by frame; `jump_if_false` either falls through
or moves the counter forward to its target; `call` activates the
callee segment and resumes with its return value; `return` ends
the activation. Per opcode:

| Opcode | Semantics |
|---|---|
| `const_i64 k` | the `i64` constant-pool entry `k` |
| `const_bool b` | `b` (`imm` 0 or 1) |
| `param k` | the `k`-th call argument |
| `arg %a` / `arg_push %l %a` | build / extend an argument list |
| `call f %args` | check depth, then budget, then activate `f`; the frame's value is the return value |
| `return %a` | end the activation with `%a` |
| `add_i`/`sub_i`/`mul_i`/`div_i` | checked `i64` arithmetic; overflow is a defined error, division by zero is a defined error |
| `cmp_gt_i`/`cmp_lt_i`/`cmp_eq_i` | `i64` comparison to `bool` |
| `select %m %a %b` | `%a` if `%m` else `%b` (both branches computed first, as SSA requires) |
| `not_bool`/`and_bool`/`or_bool` | boolean logic |
| `jump_if_false %c L` | value is `%c`; next frame is `L` if `%c` is false, else the following frame |
| `print_i %a` / `print_bool %a` | append the decimal/`true`/`false` line; value is `%a` |

Outcomes are: **normal completion** (printed lines and the last
main value), or one of four **defined errors** —
`integer_overflow`, `integer_division_by_zero`,
`call_depth_limit`, `call_budget_limit` — matching the
interpreter's checked arithmetic and call limits. Any other
outcome (reading an uncomputed slot, a lane mismatch at run time,
a jump or call leaving its segment, a function ending without a
return, a non-core opcode) is a **stuck** state. The evaluator
reports stuck states as errors; it never invents a value.

## Typing rules

The proof object is a typing derivation: one step per frame with
the opcode, the inferred lane (`i64`, `bool`, or `args[...]` for
argument lists), and the rule name. The rules, with `Γ` the lanes
of earlier frames in the segment:

- `T-ConstI64`: constant index in bounds ⇒ `i64`.
  `T-ConstBool`: immediate 0/1 ⇒ `bool`.
- `T-Param`: inside a function, index in bounds ⇒ the declared
  parameter lane.
- `T-Arg`: operand not an argument list ⇒ `args[lane]`.
  `T-ArgPush`: list plus a non-list operand, at most 8 entries.
- `T-Call`: callee exists, has no captures, argument lanes equal
  the parameter lanes exactly (no argument frame for a
  zero-parameter callee) ⇒ the return lane.
- `T-Return`: inside a function, operand lane equals the declared
  return lane.
- `T-ArithI`: two `i64` operands ⇒ `i64`.
  `T-CmpI`: two `i64` operands ⇒ `bool`.
- `T-Select`: `bool` mask, branches agree on `i64` or `bool`.
- `T-Not` / `T-Logic`: `bool` operands ⇒ `bool`.
- `T-JumpIfFalse`: `bool` condition, target a later frame
  strictly inside the segment ⇒ `bool`.
- `T-Print`: `stdio` granted, operand lane matches the print
  opcode ⇒ that lane.

Every operand premise also carries the SSA-order and dominance
conditions above; segment layout, signature lanes, capability,
and limits are global premises checked once per program.

## Theorem

**Core soundness (`core-soundness/1`).** If the independent
checker (`check_proof`) accepts a proof object for a program `P`,
then evaluating `P` in the reference semantics is never stuck: it
completes normally or ends in one of the four defined errors, and
it does so within `(call_budget + 1) * frames` frame steps.

### Proof sketch

Progress and preservation over the derivation, by induction on
execution steps, maintaining the invariant that every computed
slot holds a value of its derived lane and every operand of the
next frame is computed:

- *Definedness.* An operand of the frame at `pc` is defined at an
  earlier frame `d` of the same segment, and dominance says no
  jump from before `d` lands in `(d, pc]`. Every execution path
  to `pc` therefore passes through `d` (paths only move forward,
  by fall-through or by a jump; a jump that skipped `d` would
  land in `(d, pc]` from before `d`), so the slot is computed.
- *Progress per opcode.* With operands computed and lane-correct,
  each core opcode either produces a value, transfers control
  inside the segment, returns, or raises a defined error:
  constants and parameters are in bounds by the typing premises;
  arithmetic is total because checked operations return a value
  or overflow, and division checks zero first; comparisons,
  logic, select, and print are total on lane-correct inputs;
  `jump_if_false` targets a frame strictly inside the segment;
  `call` checks depth and budget as defined errors before
  activating a callee whose argument lanes match by `T-Call`, and
  the callee's last frame is a `return` with jumps landing
  strictly inside, so the activation ends in a return value or a
  defined error propagated from inside; `return` ends the
  activation with a lane-correct value.
- *Preservation.* The produced value has the derived lane by the
  same per-opcode case analysis, so the invariant holds for the
  next frame; argument lists carry exactly the lanes `T-Arg` /
  `T-ArgPush` recorded, which is what `T-Call` and `T-Param`
  rely on across activations.
- *Step bound.* Jumps are forward-only and there are no loops in
  the fragment, so one activation executes each of its frames at
  most once. There is one main activation and at most
  `call_budget` successful call activations (the budget check is
  a defined error before activation), hence at most
  `(call_budget + 1) * frames` steps.

### What is machine-checked, and what is not

Checked by code in this repository on every assessment:

1. The derivation itself: `prove` builds it, and the separate
   checker `check_proof` re-derives every premise from the
   program — segment layout, SSA order, dominance, lanes, call
   signatures, capability, limits — and requires each proof step
   (frame, opcode, lane, rule) to match. The checker does not
   call the prover or the general verifier. Editing a lane, rule,
   or opcode, dropping a step, changing the version, or
   presenting a proof for a different program is rejected, even
   if the digest seal is recomputed over the forged document:
   the seal is tamper-evidence, not the basis of trust.
2. Progress cases: `check_progress_lemmas` enumerates the scalar
   progress cases over boundary values (`i64::MIN`, -2, -1, 0, 1,
   2, `i64::MAX`, both booleans, both jump directions,
   call/return, depth and budget limits) as 358 tiny programs
   that must prove, pass the checker, and evaluate to a value of
   the claimed lane or a defined error. This is a boundary
   enumeration, not an enumeration of all `i64` pairs; totality
   for arbitrary values rests on Rust's checked arithmetic (TCB
   below).
3. Agreement with the interpreter on the fragment is
   differential-tested (generated core programs plus the general
   `pmd difftest` engine), not assumed: the theorem is about the
   reference semantics, and the tests tie that semantics to the
   interpreter's observable lines and defined errors.

Not machine-checked: the induction itself (progress/preservation
composition and the dominance argument) is the proof sketch
above, written for human review; there is no proof-assistant
development (no Coq/Lean/Isabelle artifact) and no claim of one.
The per-program derivation and the progress cases are the
machine-checked parts; a reader who wants the full guarantee
should read the checker — it is deliberately small — against the
rules above.

## Trusted computing base

The guarantee trusts:

- the core proof checker and reference semantics in
  `src/formal.rs`, as the definition of the fragment;
- the shared program representation (`Program`, `Frame`, `Op`,
  `Lane`) and the assembler/decoder that produced it;
- the SHA-256 seal binding a proof to one exact program encoding
  (a certificate additionally binds its semantic fingerprint);
- Rust's checked `i64` arithmetic.

It does not trust the general verifier, the interpreter, or the
AOT compiler: the checker re-derives its premises, and
interpreter agreement is tested. Anyone can prove a program that
truly is in the fragment — a proof is evidence about the program,
not an approval by a trusted party, and not a cryptographic
signature.

## Surfaces

- `pmd formal <file> [--json] [--proof-out FILE] [--eval]` proves
  and checks, prints the guarantee, step bound, proof digest, and
  scope; exit 1 when the program is outside the fragment.
  `--check-proof FILE` checks a supplied proof document instead
  of generating one; exit 1 when it is rejected. `--eval` also
  runs the reference semantics and reports printed lines, the
  defined error if any, and the step count. The interpreter is
  never executed by this command.
- MCP `formal` takes `source`/`path`, optional `proof` (object or
  JSON text) and `eval`; outside the fragment is a structured
  `eligible: false` result with the reason.
- Proof certificates carry `formalEvidence` beside
  `boundsEvidence`: `proven_core` with theorem id, frames
  checked, step bound, proof digest, and progress-case count, or
  `not_in_core_fragment` with the reason. `verify-cert`
  recomputes it exactly; tampering with it invalidates the
  certificate. The certificate scope text states the conditional
  guarantee and the non-guarantee beyond the fragment.

## Cost

Proving and checking are single passes over the frames plus an
`O(frames log jumps)` dominance sweep; measured numbers,
including a jump-heavy shape, are in `benchmarks/RESULTS.md`
(reproduce with `cargo run --release --example formal_bench`). The 358
progress cases run once per process and are cached. There is no
run-time cost: nothing is added to program execution, native or
interpreted.
