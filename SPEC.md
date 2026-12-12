# Pmd Clean-Room Specification — Phase 1

This is an original design created for the Pmd clean-room rewrite.
The binary layout, opcode numbering, assembler syntax, and implementation
were designed from scratch for this project. Only general computer-science
concepts are used: SSA form, fixed-size instruction frames, static
verification, and capability masks.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com>

## 1. Goals

- Programs are binary graphs that an AI agent can emit directly.
- Every instruction is a fixed 16-byte frame; no text parsing at run time.
- A static verifier proves SSA order, bounds, type lanes, and capability
  use before any execution.
- Deterministic, bounded execution: forward jumps only, counted loops.

## 2. File format (.pd)

All integers are little-endian.

### Header (64 bytes)

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 4 | Magic `PMDC` |
| 4 | 2 | Major version (1) |
| 6 | 2 | Minor version (0) |
| 8 | 4 | Frame count |
| 12 | 4 | Constant count |
| 16 | 4 | Arena count |
| 20 | 4 | Flags (reserved, 0) |
| 24 | 8 | Capability mask |
| 32 | 8 | FNV-1a checksum of the body |
| 40 | 24 | Reserved (zero) |

### Body

1. Constant pool: `constant count` × 8-byte raw patterns (f64 bits / i64).
2. Arena descriptors: `arena count` × 16 bytes
   (element count u64, kind u8, generator u8, reserved u16, parameter i32).
3. Frames: `frame count` × 16 bytes.

### Frame (16 bytes)

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 1 | Opcode |
| 1 | 1 | Result lane |
| 2 | 1 | Flags |
| 3 | 1 | Reserved |
| 4 | 4 | Source A frame index (i32, -1 = none) |
| 8 | 4 | Source B frame index (i32, -1 = none) |
| 12 | 4 | Immediate (i32): constant/arena index, third operand, or jump target |

The destination slot of a frame is its own index (SSA form). Operands may
only reference earlier frames.

### Lanes

`0=f64`, `1=i64`, `2=bool`, `3=vec<f64>`, `4=vec<bool>`.
Scalar f64 broadcasts against vec<f64> in arithmetic and comparisons.

### Capabilities

`stdio=1<<0`, `fs_read=1<<1`, `fs_write=1<<2`, `net=1<<3`, `clock=1<<4`.
A frame that needs a capability not granted in the header is rejected by
the verifier. In Phase 1 only `print_f`/`print_i` need a capability
(`stdio`); the other bits are reserved for later phases.

### Arenas

Phase 1 arenas hold generated f64 columns, used for dataflow examples and
tests: `zeros`, `seq` (value = index), `seq_mod p` (value = index mod p),
`const p`. File/network-backed arenas arrive with the stdlib phase.

## 3. Opcodes (Phase 1)

| Code | Name | Meaning |
| --- | --- | --- |
| 0x01 | const_f64 | f64 constant from pool (imm = index) |
| 0x02 | const_i64 | i64 constant from pool (imm = index) |
| 0x03 | load_arena | load arena column (imm = arena index) |
| 0x10–0x13 | add_f sub_f mul_f div_f | f64 arithmetic, broadcast allowed |
| 0x14 | neg_f | f64 negation |
| 0x18–0x1b | add_i sub_i mul_i div_i | checked i64 arithmetic |
| 0x20–0x22 | cmp_gt_f cmp_lt_f cmp_eq_f | f64 comparison → bool / vec<bool> |
| 0x23–0x25 | cmp_gt_i cmp_lt_i cmp_eq_i | i64 comparison → bool |
| 0x30 | select | mask ? a : b (imm = else frame) |
| 0x31 | select_zero | mask ? value : 0 |
| 0x40 | reduce_sum | vec<f64> → f64 |
| 0x41 | reduce_count | vec<bool> → i64 |
| 0x50 | assert_finite | contract: value must be finite |
| 0x51 | print_f | print f64 (needs stdio) |
| 0x52 | print_i | print i64 (needs stdio) |
| 0x60 | jump_if_false | forward jump if condition is false |
| 0x61 | loop_start | counted loop, imm = matching loop_end |
| 0x62 | loop_end | imm = matching loop_start |
| 0x63 | loop_index | current iteration index (i64) |

## 4. Verifier rules

One forward pass checks: SSA order, constant/arena bounds, capability
grants, operand lanes, forward-only jumps, properly nested counted loops,
and that jumps never land inside a loop body from outside it. A program
that fails verification never runs.

## 5. Assembler syntax (.pds)

```text
# comment
cap stdio
arena a0 f64 4096 gen seq_mod 200
%data  = load_arena a0
%limit = const_f64 100.0
%mask  = cmp_gt %data %limit
%sq    = mul_f %data %data
%kept  = select_zero %mask %sq
%total = reduce_sum %kept
%ok    = assert_finite %total
%out   = print_f %ok
```

Loops: `loop %count { ... }` with `%i = loop_index` inside.
Labels: `label name:` plus `%d = jump_if_false %cond name` (forward only).

## 6. Roadmap

- Phase 2: functions/recursion, strings/bytes, richer stdlib (JSON, time,
  random, file I/O under capability control).
- Phase 3: AOT native code generation for x86_64 and AArch64.
- Phase 4: HTTP server stdlib and the Pmd Web framework on this core.
- Phase 5: MCP server, package manager, formatter/LSP, Lambda runtime.

Phase 1 is an MVP core. It is intentionally **not** equivalent to a
full-featured language yet: no AOT, no HTTP, no strings, no FFI.
