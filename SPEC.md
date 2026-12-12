# Pmd Clean-Room Specification — Phase 3

This is an original design created for the Pmd clean-room rewrite.
The binary layout, opcode numbering, assembler syntax, and implementation
were designed from scratch for this project. Only general computer-science
concepts are used: SSA form, fixed-size instruction frames, static
verification, and capability masks.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com>

## 1. Goals

- Programs are binary graphs that an AI agent can emit directly.
- Every instruction is a fixed 16-byte frame; no text parsing at run time.
- A static verifier proves SSA order, bounds, type lanes, function
  signatures, call limits, and capability use before any execution.
- Deterministic, bounded execution: forward jumps only, counted loops,
  bounded call depth and total call budget.

## 2. File format (.pd), version 1.1

All integers are little-endian. Version 1.1 extends 1.0 using previously
reserved header fields; decoders accept both 1.0 and 1.1, and a 1.0 body
is a valid 1.1 body with empty string/function pools. There is no
breaking change for Phase 1 programs.

### Header (64 bytes)

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 4 | Magic `PMDC` |
| 4 | 2 | Major version (1) |
| 6 | 2 | Minor version (1; 0 also accepted) |
| 8 | 4 | Frame count |
| 12 | 4 | Constant count |
| 16 | 4 | Arena count |
| 20 | 4 | String pool count (0 in v1.0) |
| 24 | 8 | Capability mask |
| 32 | 8 | FNV-1a checksum of the body |
| 40 | 4 | Function count (v1.1) |
| 44 | 4 | Main entry frame (v1.1) |
| 48 | 4 | Max call depth (v1.1; default 64) |
| 52 | 4 | Call budget (v1.1; default 10000) |
| 56 | 8 | Reserved (zero) |

### Body

1. Constant pool: `constant count` × 8-byte raw patterns (f64 bits / i64).
2. Arena descriptors: `arena count` × 16 bytes
   (element count u64, kind u8, generator u8, reserved u16, parameter i32).
3. String pool: per entry a u32 byte length, the raw bytes, and zero
   padding to a 4-byte boundary. Entries are at most 16 MiB.
4. Function table: per entry 32 bytes — name string-pool index u32,
   entry frame u32, body length u32, parameter count u8, return lane u8,
   8 parameter lane bytes, 10 reserved bytes.
5. Frames: `frame count` × 16 bytes.

### Frame (16 bytes)

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 1 | Opcode |
| 1 | 1 | Result lane |
| 2 | 1 | Flags |
| 3 | 1 | Reserved |
| 4 | 4 | Source A frame index (i32, -1 = none) |
| 8 | 4 | Source B frame index (i32, -1 = none) |
| 12 | 4 | Immediate (i32): index, third operand, or jump target |

The destination slot of a frame is its own index (SSA form). Operands may
only reference earlier frames **of the same segment** (see §3).

### Lanes

`0=f64`, `1=i64`, `2=bool`, `3=vec<f64>`, `4=vec<bool>`, `5=str`,
`6=bytes`, `7=arr_i64`, `8=arr_f64`, `9=json`, `10=args` (call argument
list, produced only by `arg`/`arg_push`). Scalar f64 broadcasts against
vec<f64> in arithmetic and comparisons.

### Capabilities

`stdio=1<<0`, `fs_read=1<<1`, `fs_write=1<<2`, `net=1<<3` (reserved),
`clock=1<<4`, `random=1<<5`. A frame that needs a capability not granted
in the header is rejected by the verifier, and `run` always verifies
first, so ungranted effects never execute. Capabilities gate access;
they are not a filesystem sandbox — file paths are resolved with the
host process's permissions.

### Arenas

Arenas hold generated f64 columns for dataflow examples and tests:
`zeros`, `seq` (value = index), `seq_mod p` (value = index mod p),
`const p`. At most 16,777,216 elements per arena.

## 3. Functions and segments

Function bodies occupy the first frames of the program, contiguously and
in function-table order; main code starts at `main_entry`. Each function
body and main is a **segment**: frames may only reference earlier frames
of their own segment, jumps and loops stay inside their segment, and
`param`/`return` are only valid inside a function. There are no closures
or globals in Phase 2; values cross segment boundaries only as call
arguments (at most 8, lanes checked against the callee signature) and as
the single return value. Every function body must contain a `return`;
falling off the end of a body at run time is a deterministic error.

Recursion (including mutual recursion) is allowed and always bounded:
the header declares `max_call_depth` (1..=256, default 64) and
`call_budget` (1..=1,000,000 total calls, default 10,000). The verifier
checks the declared limits are in range; exceeding either at run time is
a deterministic error, never a crash or hang. The interpreter runs on a
dedicated large-stack thread so the depth limit, not the host stack, is
what stops deep recursion.

Calls build an argument list with `arg` (first argument) and `arg_push`
(subsequent arguments); the assembler emits these automatically for
`call name %a %b ...`.

## 4. Strings, bytes, arrays

- `str` is UTF-8 text; `str_len` is its byte length. Slices use byte
  indices and must land on char boundaries. `bytes` is arbitrary bytes.
- Concatenation results are capped at 16 MiB. All indexing and slicing
  is bounds-checked with deterministic errors.
- Arrays (`arr_i64`, `arr_f64`) are bounded regions of at most
  1,000,000 elements, created with a fill value. `array_*_set` has
  copy-on-write value semantics: it returns a new array and leaves the
  input unchanged (SSA-friendly). Get/set are bounds-checked.

## 5. Stdlib

- **JSON** (`json` lane): parse and stringify objects, arrays, strings
  (full escape handling including `\u` surrogate pairs), numbers
  (f64; non-finite values are rejected), booleans, and null. Object key
  order is preserved; duplicate keys keep the first position with the
  last value. Nesting is capped at depth 128 in both parsing and
  construction. Parse errors are deterministic and carry the byte
  position. `json_get` on a missing key returns null; `json_push` /
  `json_set` treat null as an empty array / object. `json_as_*`
  conversions error on type mismatch (`json_as_i64` also requires an
  integral, in-range number).
- **Time**: `time_now_ms` returns Unix epoch milliseconds; needs the
  `clock` capability.
- **Random**: a SplitMix64 PRNG (not cryptographic). `random_seed`
  reseeds from the program; the default seed is 0, so unseeded programs
  are still deterministic. `random_next_i64`, `random_range bound`
  (result in `[0, bound)`, bound must be positive), and `random_f64`
  (result in `[0, 1)`) all need the `random` capability.
- **File I/O**: `file_read_str`, `file_exists` need `fs_read`;
  `file_write_str` (create/truncate) and `file_append_str` need
  `fs_write` and return the number of bytes written. Reads are capped
  at 16 MiB and must be valid UTF-8.

## 6. Opcodes (94 total)

Phase 1 (29): `const_f64` 0x01, `const_i64` 0x02, `load_arena` 0x03,
`add_f`/`sub_f`/`mul_f`/`div_f` 0x10–0x13, `neg_f` 0x14,
`add_i`/`sub_i`/`mul_i`/`div_i` 0x18–0x1b (checked), `cmp_gt_f`/
`cmp_lt_f`/`cmp_eq_f` 0x20–0x22, `cmp_gt_i`/`cmp_lt_i`/`cmp_eq_i`
0x23–0x25, `select` 0x30, `select_zero` 0x31, `reduce_sum` 0x40,
`reduce_count` 0x41, `assert_finite` 0x50, `print_f` 0x51,
`print_i` 0x52, `jump_if_false` 0x60, `loop_start` 0x61,
`loop_end` 0x62, `loop_index` 0x63.

Phase 2 functions (8): `const_bool` 0x04, `const_str` 0x05,
`const_bytes` 0x06, `param` 0x07, `arg` 0x08, `arg_push` 0x09,
`call` 0x0a, `return` 0x0b.

Phase 2 strings/bytes (19): `str_len` 0x70, `bytes_len` 0x71,
`str_concat` 0x72, `bytes_concat` 0x73, `str_eq` 0x74, `str_cmp` 0x75
(-1/0/1), `bytes_eq` 0x76, `str_to_bytes` 0x77, `bytes_to_str` 0x78,
`i64_to_str` 0x79, `f64_to_str` 0x7a, `str_to_i64` 0x7b,
`str_to_f64` 0x7c, `print_str` 0x7d, `str_slice` 0x7e,
`bytes_slice` 0x7f, `bytes_get` 0x80, `str_contains` 0x81,
`print_bool` 0x82.

Phase 2 arrays (7): `array_i64_new` 0x88, `array_f64_new` 0x89,
`array_len` 0x8a, `array_i64_get` 0x8b, `array_i64_set` 0x8c,
`array_f64_get` 0x8d, `array_f64_set` 0x8e.

Phase 2 conversions/logic (5): `i64_to_f64` 0x90, `f64_to_i64` 0x91
(truncating, range-checked), `not_bool` 0x92, `and_bool` 0x93,
`or_bool` 0x94.

Phase 2 JSON (17): `json_parse` 0xa0, `json_stringify` 0xa1,
`json_type` 0xa2, `json_get` 0xa3, `json_at` 0xa4, `json_len` 0xa5,
`json_as_i64` 0xa6, `json_as_f64` 0xa7, `json_as_str` 0xa8,
`json_as_bool` 0xa9, `json_null` 0xaa, `json_from_i64` 0xab,
`json_from_f64` 0xac, `json_from_str` 0xad, `json_from_bool` 0xae,
`json_push` 0xaf, `json_set` 0xb0.

Phase 2 stdlib (9): `time_now_ms` 0xb8, `random_seed` 0xb9,
`random_next_i64` 0xba, `random_range` 0xbb, `random_f64` 0xbc,
`file_read_str` 0xbd, `file_write_str` 0xbe, `file_append_str` 0xbf,
`file_exists` 0xc0.

Three-operand ops (`select`, `str_slice`, `bytes_slice`,
`array_i64_set`, `array_f64_set`, `json_set`) store the third operand's
frame index in the immediate field.

## 7. Verifier rules

One forward pass checks: SSA order and segment isolation,
constant/string/arena/function bounds, capability grants, operand lanes
(including call argument lanes against the callee signature and
`param`/`return` against the enclosing signature), function-table
contiguity and naming, declared call limits, forward-only jumps within
a segment, and properly nested counted loops that jumps cannot enter
from outside. A program that fails verification never runs.

## 8. Assembler syntax (.pds)

```text
# comment
cap stdio,random
limit call_depth 64
limit call_budget 10000
fn fact(i64) -> i64 {
  %n = param 0
  %one = const_i64 1
  %two = const_i64 2
  %is_base = cmp_lt_i %n %two
  %j = jump_if_false %is_base recurse
  %r = return %one
  label recurse:
  %n1 = sub_i %n %one
  %rec = call fact %n1
  %res = mul_i %n %rec
  %out = return %res
}
%ten = const_i64 10
%f = call fact %ten
%p = print_i %f
%s = const_str "hello\n"
```

Function definitions come before main code; calls may reference
functions defined later (mutual recursion). Names and labels are scoped
per function/main. String literals support `\n \r \t \\ \" \0 \xNN
\u{HEX}` escapes; `#` inside a string is not a comment. Loops:
`loop %count { ... }` with `%i = loop_index` inside. Labels:
`label name:` plus `%d = jump_if_false %cond name` (forward only).
`pmd decompile` output is re-assemblable.

## 9. AOT native compilation (Phase 3)

`pmd build` gains a target flag; the default stays `.pd` bytecode:

```sh
pmd build examples/hello.pds -o hello.pd            # .pd bytecode (default)
pmd build examples/hello.pds --target pd -o hello.pd
pmd build examples/hello.pds --target x86_64 -o hello
pmd build examples/hello.pds --target aarch64 -o hello_arm
./hello
```

Input may be `.pds` source or a compiled `.pd` file. Native output is a
static ELF64 Linux executable emitted directly by the compiler: no
dynamic linker, no libc, only the `write` / `mmap` / `exit` syscalls.
It has two `PT_LOAD` segments (R+X code, R+W data) and no `PT_INTERP`.
Aliases `amd64` / `arm64` are accepted for the target names. Without
`-o`, the native output name is the input file stem.

### Supported subset (48 of 94 opcodes)

Constants (`const_f64`, `const_i64`, `const_bool`), `load_arena`,
functions (`param`, `arg`, `arg_push`, `call`, `return`), f64/i64
arithmetic (`add/sub/mul/div_f`, `neg_f`, checked `add/sub/mul/div_i`),
comparisons (`cmp_gt/lt/eq_f`, `cmp_gt/lt/eq_i`), `select`,
`select_zero`, `reduce_sum`, `reduce_count`, `assert_finite`,
`print_f`, `print_i`, `print_bool`, `jump_if_false`, counted loops
(`loop_start`, `loop_end`, `loop_index`), bounded arrays
(`array_i64/f64_new`, `array_len`, `array_i64/f64_get`,
`array_i64/f64_set`, copy-on-write), and conversions/logic
(`i64_to_f64`, `f64_to_i64`, `not_bool`, `and_bool`, `or_bool`).
Scalar, `vec<f64>`, `vec<bool>`, `arr_i64`, and `arr_f64` lanes are
supported, including scalar broadcast in vector arithmetic.

Everything else — strings/bytes, `print_str`, JSON, and the
file/time/random stdlib, plus any function signature using those
lanes — is rejected at compile time with an error naming the frame
and opcode. AOT never silently emits a wrong binary; such programs
still run with the interpreter (`pmd run`).

### Native runtime semantics

Semantics match the interpreter for the supported subset: each SSA
frame has a 16-byte slot plus a validity byte, so reading a value
skipped by a jump is a deterministic runtime error; call depth, call
budget, and the 100M step limit are enforced; checked i64 arithmetic,
division by zero, array bounds, vector length mismatch, loop-count
range, `f64_to_i64` range, and `assert_finite` all fail with a
message on stderr and exit code 1. Heap values (vectors, arrays,
argument lists) come from a bump allocator over a 1 GiB anonymous
`mmap` and are never freed, so very allocation-heavy programs can
exhaust it where the interpreter would not. Frame slots live on the
native stack.

`print_f` prints plain decimal notation (no exponent, like the
interpreter) with up to 16 significant digits; integer-valued results
in i64 range, `inf`, `-inf`, `NaN`, and `-0` print exactly. For some
values the last printed digit can differ from the interpreter's
shortest-round-trip formatting.

The x86_64 backend is verified by executing the generated binaries
and comparing output with the interpreter in the test suite. The
AArch64 backend emits the same subset with the same runtime model;
its ELF structure is validated in tests and its instruction stream
was checked with a disassembler during development, but it has not
yet been executed on ARM hardware or an emulator in this environment.

## 10. Roadmap

- Phase 4: HTTP server stdlib and the Pmd Web framework on this core.
- Phase 5: MCP server, package manager, formatter/LSP, Lambda runtime.

Phase 3 is a language + core-stdlib + AOT milestone. It is
intentionally **not** equivalent to a full-featured language yet: AOT
covers the numeric core subset only (strings/JSON/file/time/random
are interpreter-only), and there is no HTTP, no FFI, no
closures/globals, no mutable aliasing (arrays and JSON values are
copy-on-write), and file access is capability-gated but not sandboxed
to a directory.
