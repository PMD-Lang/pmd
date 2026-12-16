# Pmd Clean-Room Specification — Phase 9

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

## 2. File format (.pd), version 1.2

All integers are little-endian. Version 1.1 extends 1.0 using previously
reserved header fields; version 1.2 (Phase 7) uses the function-table
reserved bytes for capture lanes and adds a globals table. Decoders
accept 1.0, 1.1, and 1.2; older bodies decode with empty
captures/globals. There is no breaking change for earlier programs.

### Header (64 bytes)

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 4 | Magic `PMDC` |
| 4 | 2 | Major version (1) |
| 6 | 2 | Minor version (2; 0 and 1 also accepted) |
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
| 56 | 4 | Global count (v1.2) |
| 60 | 4 | Reserved (zero) |

### Body

1. Constant pool: `constant count` × 8-byte raw patterns (f64 bits / i64).
2. Arena descriptors: `arena count` × 16 bytes
   (element count u64, kind u8, generator u8, reserved u16, parameter i32).
3. String pool: per entry a u32 byte length, the raw bytes, and zero
   padding to a 4-byte boundary. Entries are at most 16 MiB.
4. Function table: per entry 32 bytes — name string-pool index u32,
   entry frame u32, body length u32, parameter count u8, return lane u8,
   8 parameter lane bytes, capture count u8 (v1.2), 8 capture lane
   bytes, 1 reserved byte.
5. Globals table (v1.2): per entry 24 bytes — name string-pool index
   u32, lane u8, is-const u8, reserved u16, initializer bits u64
   (i64/f64/bool), initializer string-pool index u32 (str lane),
   reserved u32. At most 128 globals.
6. Frames: `frame count` × 16 bytes.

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
list, produced only by `arg`/`arg_push`), `11=closure` (a
`fn(i64) -> i64` plus captured values, Phase 7), `12=result_i64`
(`Ok(i64)` / `Err(str)`, Phase 7). Scalar f64 broadcasts against
vec<f64> in arithmetic and comparisons.

### Capabilities

`stdio=1<<0`, `fs_read=1<<1`, `fs_write=1<<2`, `net=1<<3` (required of HTTP handler programs, §10),
`clock=1<<4`, `random=1<<5`, `ffi=1<<6` (C-ABI FFI, §5; a full
native-code trust boundary). A frame that needs a capability not granted
in the header is rejected by the verifier, and `run` always verifies
first, so ungranted effects never execute. Capabilities gate access;
they are not a filesystem sandbox — file paths are resolved with the
host process's permissions.

### Arenas

Arenas hold generated f64 columns for dataflow examples and tests:
`zeros`, `seq` (value = index), `seq_mod p` (value = index mod p,
`p` must be positive), `const p`. The generator parameter is
stored as i32; the assembler rejects a missing, non-numeric, or
out-of-i32-range parameter, and the verifier rejects
`seq_mod p` with `p <= 0` and unknown generator kinds in
`.pd` files. At most 16,777,216 elements per arena.

## 3. Functions and segments

Function bodies occupy the first frames of the program, contiguously and
in function-table order; main code starts at `main_entry`. Each function
body and main is a **segment**: frames may only reference earlier frames
of their own segment, jumps and loops stay inside their segment, and
`param`/`return` are only valid inside a function. Values cross segment
boundaries as call arguments (at most 8, lanes checked against the
callee signature), as the single return value, as closure captures
(Phase 7, below), and through module globals. Every function body must
contain a `return`; falling off the end of a body at run time is a
deterministic error.

Recursion (including mutual recursion) is allowed and always bounded:
the header declares `max_call_depth` (1..=256, default 64) and
`call_budget` (1..=1,000,000 total calls, default 10,000). The verifier
checks the declared limits are in range; exceeding either at run time is
a deterministic error, never a crash or hang. The interpreter runs on a
dedicated large-stack thread so the depth limit, not the host stack, is
what stops deep recursion. Native binaries reserve a frame
stack sized from the declared depth and the largest segment
frame (see §9), so the same bound holds natively: deep
recursion with many locals is a deterministic limit error
past the declared depth, never a stack-overflow crash.

Calls build an argument list with `arg` (first argument) and `arg_push`
(subsequent arguments); the assembler emits these automatically for
`call name %a %b ...`.

### Closures, globals, result, FFI (Phase 7)

- **Closures**: a function may declare `captures(lanes)` (at most 8,
  no `args` lane) after its return lane:
  `fn add_cap(i64) -> i64 captures(i64, str) { ... %base = capture 0 ... }`.
  `%cl = closure_new add_cap %base %tag` copies the capture values
  into a `closure` value; `%r = call_closure %cl %x` invokes it.
  Closure targets must have signature `fn(i64) -> i64` — the fixed
  signature is what lets closures be passed as parameters, returned,
  stored via `select`, and verified statically. A capturing function
  cannot be invoked by plain `call` (verifier error); closure calls
  count against the same depth/budget limits as plain calls.
- **Globals/constants**: `global counter i64 10` /
  `const greeting str "hi"` before all functions (lanes i64/f64/bool/
  str, literal initializer, at most 128). `%v = global_get counter`,
  `%s = global_set counter %v` (returns the stored value; setting a
  `const` is a verifier error). Mutable globals are shared by every
  function in one run and reset to their initializers for each `run`
  and each host `call_function` — so each HTTP request starts fresh.
- **Result**: `result_i64` is `Ok(i64)` or `Err(str)`:
  `result_ok`, `result_err`, `result_is_ok`, `result_unwrap` (runtime
  error carrying the message on Err), `result_unwrap_or %r %default`,
  `result_err_msg` (empty string on Ok), and `result_try %r`, which
  unwraps Ok or immediately returns the Err from the enclosing
  function (the verifier requires it to return `result_i64`).
- **FFI**: `%r = ffi_call_i64 "libc.so.6" "abs" "w:i" %x` and
  `%s = ffi_call_str "libc.so.6" "strerror" "s:i" %errno`, gated by
  the `ffi` capability. The signature is `ret:args`: return kind
  `i` (i64/size_t), `w` (i32, sign-extended), `u` (u32,
  zero-extended), or `s` (`char*` copied to a Pmd string, only with
  `ffi_call_str`); 0..=4 argument kinds, `i` (i64 by value) or `s`
  (str as a NUL-terminated `char*`; interior NULs are an error). No
  floats, structs, or callbacks. Libraries are `dlopen`ed
  (`RTLD_NOW`) and symbols `dlsym`ed; failures are deterministic
  errors carrying the `dlerror` text. **`cap ffi` is a full
  native-code trust boundary** — only enable it for programs trusted
  exactly as much as native code. See `examples/ffi.pds`.

## 4. Strings, bytes, arrays

- `str` is UTF-8 text; `str_len` is its byte length. Slices use byte
  indices and must land on char boundaries. `bytes` is arbitrary bytes.
- Concatenation results are capped at 16 MiB. All indexing and slicing
  is bounds-checked with deterministic errors.
- Arrays (`arr_i64`, `arr_f64`) are bounded regions of at most
  1,000,000 elements, created with a fill value. `array_*_set` has
  copy-on-write value semantics: it returns a new array and leaves the
  input unchanged (SSA-friendly). Get/set are bounds-checked: the verifier additionally rejects an access whose index is
  statically proven out of bounds (constant propagation knows the
  index and the array length, or the index is a negative constant);
  dynamic indices keep the runtime check in interpreter and native
  code, unchanged.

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
  integral, in-range number). The sign of zero is preserved:
  parsing `-0` yields negative zero and stringifying it emits
  `-0`, in the interpreter and the native runtime. JSON numbers
  are f64: `json_from_i64` is exact only for `|v| <= 2^53`;
  beyond that the value rounds to the nearest f64 (documented
  semantics, not an error — use strings for exact big integers).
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
- **SQLite** (`db` capability): `sqlite_open path` returns an
  opaque i64 handle (never a raw pointer), `sqlite_exec handle sql`
  returns the changed-row count, `sqlite_query handle sql` returns
  rows as a JSON array of objects (NULL -> null, INTEGER/FLOAT ->
  number, TEXT -> string, BLOB -> `blob:<hex>`; at most 100,000
  rows), and `sqlite_close handle` returns true. The system
  `libsqlite3` is loaded with `dlopen` on Unix and with
  `LoadLibraryA` on Windows (`winsqlite3.dll`, then `sqlite3.dll`;
  no bundled copy). A loader failure names every
  candidate tried, the OS loader error for each (`dlerror` /
  `GetLastError`), and the first missing `sqlite3_*` symbol when a
  library loads but is not a complete SQLite;
  `PMD_SQLITE_LIBRARY` pins an explicit library name/path, and
  `pmd::sqlite_loader_report()` returns the same report. See
  `examples/sqlite.pds`.

## 6. Opcodes (116 total)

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

Phase 4 routing helpers (4): `str_starts_with` 0xc1, `str_ends_with`
0xc2, `str_index_of` 0xc3 (byte index of first occurrence, -1 when
absent), `json_valid` 0xc4 (bool; lets a handler reject a malformed
JSON body with 400 instead of failing).

Phase 7 closures/globals/result/FFI (14): `closure_new` 0xc5
(immediate = function index, src_a = capture list or -1), `capture`
0xc6 (immediate = capture index), `call_closure` 0xc7, `global_get`
0xc8 / `global_set` 0xc9 (immediate = global index), `result_ok`
0xca, `result_err` 0xcb, `result_is_ok` 0xcc, `result_unwrap` 0xcd,
`result_unwrap_or` 0xce, `result_err_msg` 0xcf, `result_try` 0xd0,
`ffi_call_i64` 0xd1, `ffi_call_str` 0xd2 (immediate = string-pool
index of the `library\0symbol\0ret:args` spec, src_a = argument
list or -1).

SQLite (4): `sqlite_open` 0xd3 (src_a = path str, returns i64
handle), `sqlite_exec` 0xd4 (handle, sql str -> i64 changed rows),
`sqlite_query` 0xd5 (handle, sql str -> str JSON rows),
`sqlite_close` 0xd6 (handle -> bool). All need the `db` capability.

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
from outside. Phase 7 adds: closure target signature and capture-lane
checks, plain-`call` rejection for capturing functions, global
name/lane/initializer checks and `const` write rejection,
`result_try` enclosing-return check, and FFI spec/signature/argument
checks plus the `ffi` capability. A program that fails verification
never runs.

## 8. Assembler syntax (.pds)

```text
# comment
cap stdio, random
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
`pmd decompile` output is re-assemblable. A top-level `use <package>`
line imports a package dependency (§12); it is expanded before
assembly and is not part of the binary format.

## 9. AOT native compilation (Phase 3 core, Phase 6 full coverage, Phase 7 language completion)

`pmd build` gains a target flag; the default stays `.pd` bytecode:

```sh
pmd build examples/hello.pds -o hello.pd            # .pd bytecode (default)
pmd build examples/hello.pds --target pd -o hello.pd
pmd build examples/hello.pds --target x86_64 -o hello
pmd build examples/hello.pds --target aarch64 -o hello_arm
pmd build examples/functions.pds --target windows-x86_64 -o functions.exe
pmd build examples/functions.pds --target macos-arm64 -o functions_macos
./hello
```

Input may be `.pds` source or a compiled `.pd` file. Native output is
an ELF64 Linux executable emitted directly by the compiler. Programs
without FFI are fully static: no dynamic linker, no libc, only Linux
syscalls (`write`, `mmap`, `exit` from generated code; the embedded
runtime also uses `read`, `close`, `openat`, `newfstatat`,
`clock_gettime`), two `PT_LOAD` segments (R+X code, R+W data), no
`PT_INTERP`. Programs using `ffi_call_*` are dynamic ELFs instead:
`PT_INTERP` (the target's `ld.so`), `PT_DYNAMIC` with
`DT_NEEDED libc.so.6`, and `GLOB_DAT` relocations filling GOT slots
for `dlopen`/`dlsym`/`dlerror` in the data page; the embedded runtime
then performs the actual `dlopen`/`dlsym`/call. An FFI binary
therefore needs the target's dynamic linker and libc at run time.
Programs using `sqlite_*` are dynamic ELFs for the same reason (the
runtime `dlopen`s the system `libsqlite3`). Aliases `amd64` /
`arm64` / `linux-x86_64` / `linux-aarch64` are accepted for the
Linux target names. Without `-o`, the native output name is the
input file stem (plus `.exe` for Windows).

**Windows/macOS core subset**: `--target windows-x86_64`
emits a PE32+ console executable (kernel32 imports `VirtualAlloc`,
`GetStdHandle`, `WriteFile`, `ExitProcess`; fixed image base, NX on,
no ASLR relocations) and `--target macos-arm64` emits a Mach-O
arm64 executable (PIE, libSystem `_mmap`/`_write`/`_exit` bound
through `__got`, ad-hoc linker-signed code signature as Apple
Silicon requires). Both cover the 59 inline-codegen opcodes except
`print_f` (numeric/vector/array/function/closure/global/result
code, `print_i`/`print_bool`). Host-operation opcodes
(strings/JSON/file/time/random/FFI/SQLite/`print_str`/`print_f`)
are rejected at build time by name: a Windows/macOS port of the
embedded runtime does not exist yet, and emitting a binary that
would fail at runtime would be worse than a clear error. The
GitHub Actions matrix (`.github/workflows/ci.yml`) executes these
backends natively on `windows-2025` and `blacksmith-6vcpu-macos-15` runners, plus
Linux x86_64 and Linux ARM64 legs.

**Frame stack.** Segment frames live on a stack the native
entry reserves for the program: main frame plus
`max_call_depth` times the largest function frame (plus
per-call and runtime/libc headroom), aligned to 64 KiB.
Linux x86_64/AArch64 `mmap` it and switch the stack
pointer before calling main; macOS ARM64 does the same
around the dyld entry and restores the original stack
before returning; Windows PE reserves the computed size
in the image header. A reservation over 64 GiB is a
deterministic compile error (reduce locals or the
declared `limit call_depth`); an allocation failure at
startup is a deterministic runtime error. Large segment frames probe each stack page on entry,
which Windows guard-page stack growth requires. Per-call
code is otherwise unchanged; startup pays one extra
`mmap`.

### Full coverage (116 of 116 opcodes, both Linux targets)

Phase 6 completed the compiler, Phase 7 kept coverage complete
for its 14 new opcodes and the 4 SQLite opcodes:
every opcode compiles on both Linux x86_64 and AArch64, in every
lane, including function signatures
with `str`/`bytes`/`json` parameters and returns. Two code paths:

- **Inline code generation (60 opcodes)**: constants
  (`const_f64`, `const_i64`, `const_bool`), `load_arena`, functions
  (`param`, `arg`, `arg_push`, `call`, `return`), f64/i64 arithmetic
  (`add/sub/mul/div_f`, `neg_f`, checked `add/sub/mul/div_i`),
  comparisons (`cmp_gt/lt/eq_f`, `cmp_gt/lt/eq_i`), `select`,
  `select_zero`, `reduce_sum`, `reduce_count`, `assert_finite`,
  `print_i`, `print_bool`, `jump_if_false`, counted loops
  (`loop_start`, `loop_end`, `loop_index`), closures (`closure_new`,
  `capture`, `call_closure`), globals (`global_get`, `global_set`),
  `result_i64` (`result_ok`, `result_err`, `result_is_ok`,
  `result_unwrap`, `result_unwrap_or`, `result_err_msg`,
  `result_try`), bounded arrays
  (`array_i64/f64_new`, `array_len`, `array_i64/f64_get`,
  `array_i64/f64_set`, copy-on-write), and conversions/logic
  (`i64_to_f64`, `f64_to_i64`, `not_bool`, `and_bool`, `or_bool`).
  Scalar, `vec<f64>`, `vec<bool>`, `arr_i64`, and `arr_f64` lanes,
  including scalar broadcast in vector arithmetic. `select` copies
  the full 16-byte slot, so it also selects `str`/`bytes`/`json`
  values.
- **Embedded native runtime (56 opcodes)**: `const_str`,
  `const_bytes`, all string/bytes operations (`str_len`,
  `bytes_len`, `str_concat`, `bytes_concat`, `str_eq`, `str_cmp`,
  `bytes_eq`, `str_to_bytes`, `bytes_to_str`, `i64_to_str`,
  `f64_to_str`, `str_to_i64`, `str_to_f64`, `print_str`,
  `str_slice`, `bytes_slice`, `bytes_get`, `str_contains`), all JSON
  operations (`json_parse`, `json_stringify`, `json_type`,
  `json_get`, `json_at`, `json_len`, `json_as_i64`, `json_as_f64`,
  `json_as_str`, `json_as_bool`, `json_null`, `json_from_i64`,
  `json_from_f64`, `json_from_str`, `json_from_bool`, `json_push`,
  `json_set`, `json_valid`), the stdlib (`time_now_ms`,
  `random_seed`, `random_next_i64`, `random_range`, `random_f64`,
  `file_read_str`, `file_write_str`, `file_append_str`,
  `file_exists`), the Phase 4 routing helpers
  (`str_starts_with`, `str_ends_with`, `str_index_of`), FFI
  (`ffi_call_i64`, `ffi_call_str`), and SQLite (`sqlite_open`,
  `sqlite_exec`, `sqlite_query`, `sqlite_close`). `print_f`
  also goes through the runtime (internal code, not a language
  opcode) for exact f64 formatting.

The runtime is a native library in the usual compiler sense
(like libgcc/compiler-rt): source in `runtime/pmd_rt.rs`
(`no_std`, no writable static state, direct syscalls), compiled
position-independent for each target by `runtime/build_runtime.py`
and embedded from `src/rt_x86_64.bin` / `src/rt_aarch64.bin` only
when a program uses a host-operation opcode or `print_f` (~89 KiB;
pure numeric binaries without `print_f` stay a few KiB and embed
nothing). The build script verifies the only dynamic relocations
are RELATIVE ones; the AOT compiler applies them for the load
address it chooses, page-aligning the image (AArch64 ADRP pairs
require it). The runtime implements primitive operations; it does
not interpret Pmd frames. Generated code fills a context block in
the data page (heap cursor/end, RNG state, opcode, frame index,
destination/operand slot addresses, constant-pool pointer, and for
FFI the GOT-resolved `dlopen`/`dlsym`/`dlerror` addresses) and calls
the runtime entry point; capabilities were already checked by the
verifier at compile time. Closures are heap objects
`[fn_index, capture_count, captures...]` dispatched by a compare
chain over closure-compatible functions, with captures passed in a
second argument register (rsi/x1); globals live in the data page
after the runtime context and are initialized by `_start`;
`result_i64` is a heap object `[tag, value, err_ptr, err_len]`, and
`result_try` on Err returns it directly from the enclosing segment.

JSON values in native code are immutable 32-byte heap nodes
(tag + payload; arrays/objects hold pointer/entry arrays);
`json_push`/`json_set` copy the container, matching the
interpreter's copy-on-write semantics. Strings/bytes are
pointer+length slots; `const_str`/`const_bytes` point into the
constant pool in the code segment, slices point into their input.

### Native runtime semantics

Semantics match the interpreter for all 116 opcodes: each SSA frame
has a 16-byte slot plus a validity byte, so reading a value skipped
by a jump is a deterministic runtime error; call depth, call budget,
and the 100M step limit are enforced; checked i64 arithmetic,
division by zero, array/bytes/JSON bounds, vector length mismatch,
loop-count range, `f64_to_i64` range, `assert_finite`, string slice
char boundaries, JSON parse errors (same messages and byte
positions), file errors, and size limits all fail with a message on
stderr and exit code 1. Seeded random is bit-identical to the
interpreter (SplitMix64, default seed 0). Heap values (vectors,
arrays, argument lists, strings, JSON nodes) come from a bump
allocator over a 1 GiB anonymous `mmap` and are never freed, so very
allocation-heavy programs can exhaust it where the interpreter would
not. Frame slots live on the native stack.

`print_f`, `f64_to_str`, and JSON number formatting use exact
shortest-round-trip f64 formatting (plain decimal, no exponent),
matching the interpreter digit for digit.

Verification: `tests/phase6.rs` runs group programs that
collectively exercise the Phase 6 opcodes and `tests/phase7.rs` a
program exercising all 14 Phase 7 opcodes (both asserted against
`Op::ALL`, 116 total)
plus every example, compiled for both targets, executed natively —
x86_64 directly, AArch64 under qemu-aarch64 when available
(`PMD_QEMU_AARCH64` overrides the binary) — with stdout compared
byte-for-byte against the interpreter, and runtime-error cases
compared by exit code and message. AArch64 binaries have not yet
run on physical ARM hardware in this environment. Phase 6 also
fixed three pre-existing backend bugs found by executing AArch64
code for the first time and by the new coverage programs: AArch64
FP arithmetic/comparison encodings had a baked-in register field,
x86_64 `cmp_eq_f` tested parity backwards (always wrong), and
x86_64 vector `cmp_eq_f` clobbered its input pointer.

### Measured performance (2026-12-12)

Best of 5 runs including process start, release build (Pmd
1.0.6), AMD EPYC 9D64 (4 vCPU) in this environment;
`benchmarks/bench.py` reproduces it and `benchmarks/RESULTS.md`
records the full 11-language tables (Pmd, Rust, Go, C, C++, Java,
Zig, Node, Deno, Bun, Python), HTTP against Go `net/http`, the
same-session before/after optimization numbers, and the caveat
that this host was different and busier than the 1.0.5 record's,
so absolute numbers are not comparable across releases. Outputs
verified identical across implementations.

| program | interpreter | AOT native (x86_64) | speedup |
| --- | ---: | ---: | ---: |
| vector (arena 1M, 10 passes) | 229.1 ms | 7.5 ms | 30.6x |
| fib(27) recursion | 548.4 ms | 8.0 ms | 68.7x |
| JSON parse/get/stringify x200k | 294.1 ms | 201.5 ms | 1.5x |
| string concat/slice x200k | 105.8 ms | 18.8 ms | 5.6x |

Vector element loops are SIMD: AVX2 4-wide f64 on x86_64 when
runtime CPU detection (CPUID + OSXSAVE + XCR0) proves support,
SSE2 2-wide otherwise; NEON 2-wide on AArch64; scalar tails
everywhere. The fused chain shape (binop, binop, cmp,
select_zero, reduce_sum over the same vector) compiles to one
loop with no intermediate vector allocations on x86_64 (AVX2 and
SSE2 paths); standalone AVX2 cmp/select_zero are not separately
emitted. Packed reduce_sum reassociates the sum; last bits may
differ from the interpreter for non-exact inputs, and NaN lanes
compare false for gt/lt/eq exactly as in the interpreter. The AOT
bump heap is mapped with best-effort MADV_HUGEPAGE. Differences
under ~20% are ties on this shared VM.

## 10. HTTP server and Pmd Web (Phase 4, completed Phase 7)

The HTTP runtime (`src/http.rs`) is written from scratch on `std::net`;
there are no external dependencies. Design split: the host runtime
owns sockets, request parsing, static files, and the reserved
`/health` + `/metrics` endpoints, while **routing and handler logic
live in the Pmd program**. This keeps the framework programmable in
Pmd without forcing socket-level opcodes into the language; the `net`
capability gates it instead.

### Handler contract

A web program declares `cap net` and defines:

```text
fn handle(str, str, str, str, str) -> str
  params: method, path, query, body, headers
  return: "<status>\n<content-type>\n<body>"
```

- `method`: `GET`/`POST`/`PUT`/`PATCH`/`DELETE`/`OPTIONS`. `HEAD` is
  dispatched as `GET` and the response body is suppressed on the wire
  (Content-Length keeps the GET value), so handlers only write `GET`.
  Any other method token is answered `405` by the host before the
  handler runs.
- `path`: percent-decoded, query removed, always starting with `/`.
  Exact routes use `str_eq`; prefix routes use `str_starts_with`.
- `query`: raw query string, not percent-decoded (`""` when absent).
- `body`: request body as UTF-8 text (`""` when absent). A non-UTF-8
  body is rejected `400` before the handler runs.
- `headers`: `"name: value"` lines, names lower-cased.
- Return status `0` means **pass**: fall through to static files, then
  404. Any other status must be 100..=599; a malformed return value
  or a handler runtime error becomes `500` (details logged by
  `pmd serve`, not leaked to the client).
- Custom response headers (Phase 7, backward compatible): lines
  starting with `@header Name: value` directly after the content-type
  line are response headers (`Location`, `Set-Cookie`,
  `Cache-Control`, ...), not body. A handler `Cache-Control`
  replaces the host default. Host-owned headers (`Content-Length`,
  `Connection`, `Transfer-Encoding`, `Content-Encoding`, `Server`,
  `Date`) and malformed names/values are rejected as malformed
  handler responses (`500`). The special line
  `@header X-Pmd-Transfer: chunked` asks for a chunked response and
  is not sent to the client. The only ambiguity versus old handlers
  is a body whose first lines literally start with `@header `.
- Each request calls `handle` through `call_function` with a fresh
  executor: the program's declared call depth/budget and the
  interpreter step limit apply per request, the random generator
  restarts from its default seed, and module globals restart from
  their initializers. There is no wall-clock handler
  timeout beyond those bounds. `pmd serve` verifies the program and
  the handler signature at startup and does **not** execute `main`
  (main is for `pmd run` smoke checks). Handler print output needs
  `cap stdio` and is logged to the server's stderr.

### Host endpoints and static files

- `GET /health` → `{"status":"ok","uptime_seconds":N}` JSON.
  `GET /metrics` → Prometheus text: `pmd_http_requests_total`,
  `pmd_http_responses_total{class="2xx"|"3xx"|"4xx"|"5xx"}`,
  `pmd_http_active_connections`, `pmd_http_uptime_seconds`, `pmd_up 1`.
  Both are reserved: answered before the handler, other methods `405`.
- Static files are served from the docroot for any path the handler
  passes on, plus a `/static/<rest>` prefix route onto the docroot
  root. A directory serves its `index.html`. Content-Type by
  extension: html/css/js/json/svg/png/jpg/gif/webp/ico/txt/md/xml/
  wasm/pdf/woff/woff2, else `application/octet-stream`.
- Path safety: the path is percent-decoded first, then any segment
  starting with `.` (dotfiles, `.`, `..`) is `403`, with one
  exception: a first segment exactly equal to `.well-known` is
  served (so `/.well-known/mcp.json` works; dot-segments inside it
  are still `403`). Backslash/control characters are `400`, and the
  canonicalized file must stay inside the canonicalized docroot, so
  symlink escapes are `403` too. Static files are capped at 16 MiB.
- `404`: `public/404.html` when present (except under `/api/`, which
  gets a JSON error), else a plain-text/JSON error body. A static
  file hit with a non-GET/HEAD method is `405` with `Allow: GET, HEAD`;
  `OPTIONS` on a static file is `204` with `Allow`.

### Protocol behavior and limits

HTTP/1.0 and 1.1 request lines and headers, `Content-Length` and
chunked request bodies (chunk extensions ignored, trailers read and
discarded, `Expect: 100-continue` honored; chunked together with
`Content-Length` is `400`, other transfer-encodings `501`).
**Keep-alive** (Phase 7): HTTP/1.1 connections are reused by default
(HTTP/1.0 defaults to close; the `Connection` header overrides),
bounded by `max_requests_per_connection` (default 100) and the read
timeout for idle connections; pipelined bytes are carried into the
next request. Responses carry `Server`, `Date`, `Content-Type`,
`Connection: keep-alive|close`, and `Cache-Control: no-cache`
(unless the handler set its own), plus `Content-Length` or
`Transfer-Encoding: chunked` (per-handler via `X-Pmd-Transfer`, or
for every response with `chunked_response` / `--chunked-response`;
HEAD is never chunked and keeps the GET Content-Length).
**gzip** (Phase 7): compressible responses (text/*, JSON, JS, XML,
SVG) of at least `gzip_min_bytes` (default 256) are gzipped when the
client sends `Accept-Encoding: gzip` (honoring `q=0`), with
`Content-Encoding: gzip` and `Vary: Accept-Encoding`; disable with
`gzip: false` / `--no-gzip`. The encoder is an own fixed-Huffman
DEFLATE implementation with greedy LZ77 matching — correct and
dependency-free, with a ratio somewhat worse than zlib (no dynamic
Huffman table, no lazy matching). Defaults, all configurable in
`ServerConfig`: header block ≤ 16 KiB (`431`), body ≤ 1 MiB (`413`,
chunked bodies included), read/write timeouts 5 s (`408` on a
stalled request), at most 128 concurrent connections (excess
`503`), thread-per-connection so a disconnected or slow client
never blocks others. Conflicting/duplicate `Content-Length` is
`400`.

**TLS**: `pmd serve --tls-cert cert.pem --tls-key key.pem`
terminates TLS through the system OpenSSL library, loaded with
`dlopen` like FFI/SQLite — no bundled TLS stack and no external
crates. A missing libssl or unreadable cert/key is a startup
error, never a silent plaintext fallback. Reverse-proxy
termination (Nginx/Caddy/LiteSpeed samples in
`examples/tls-proxy/`) remains supported and is still the way to
get HTTP/2. **WebSocket**: the reserved `/ws` endpoint
answers RFC 6455 upgrades and echoes text/binary messages
(fragmentation reassembled, ping -> pong, close -> close, client
frames must be masked, message cap = `max_body_bytes`); it is an
echo endpoint, not a pub/sub bus.
Not in this phase: HTTP/2 (the proxy can offer it),
range requests, directory listings, binary request/response bodies
for the handler, and AOT-compiled web serving — **the web server
runs on the interpreter/host runtime** (handler programs themselves
compile natively, like any other program; socket serving is host
code, not Pmd frames).

### CLI and project layout

```sh
pmd new --web myapp        # scaffold (also: pmd new myapp --web)
pmd serve myapp            # 127.0.0.1:8080 by default (loopback only)
pmd serve myapp --port 3000 --host 0.0.0.0 --docroot public
pmd serve myapp --no-gzip --chunked-response
pmd serve myapp --tls-cert cert.pem --tls-key key.pem   # https + wss /ws
pmd dev myapp              # alias for pmd serve
pmd serve src/main.pds     # serve a handler file directly
```

The scaffold is `src/main.pds` (handler with `GET /api/hello`,
`POST /api/echo` with JSON validation, `GET /api/time`, JSON 404 for
unknown `/api/*`, pass-through otherwise), `public/` (`index.html`,
`style.css`, `app.js`, `404.html`), `pmd.toml`, and `README.md`.
`pmd.toml` is a flat subset (`name`, `port`, `host`, `docroot`,
`entry` as `key = value` lines); CLI flags override it. Serving a
directory uses `src/main.pds` or `main.pds` as the handler and
`public/` as the docroot when present; a directory with no handler
program is served static-only. `examples/web_server/` is the same
project, checked into the repo and exercised by the test suite over
real TCP on an ephemeral port.

## 11. MCP server (Phase 5 tools, Phase 8 resources/prompts, 1.0.3 agent analysis tools, 1.0.4 proof/replay tools, 1.0.16 difftest/telemetry tools, 1.0.17 autotune tool, 1.0.18 ownership tool, 1.0.22 columnar tool, 1.0.23 formal tool)

`pmd mcp` serves the Model Context Protocol over stdio: JSON-RPC 2.0,
one message per line, no external dependencies. Methods:
`initialize` (known protocol versions `2024-11-05`, `2025-03-26`,
`2025-06-18` are echoed; anything else is answered with `2025-06-18`;
the reply carries `tools` / `resources` / `prompts` capabilities and
`serverInfo` `pmd` + toolchain version), `notifications/initialized`
and other notifications (no response), `ping` (empty result),
`tools/list`, `tools/call`, `resources/list`, `resources/read`,
`resources/templates/list`, `prompts/list`, and `prompts/get`.
Protocol failures are JSON-RPC errors with the standard codes
(`-32700` parse error, `-32600` invalid request, `-32601` method not
found, `-32602` unknown tool/prompt or missing prompt argument,
`-32002` resource not found); tool failures are results with
`isError: true`, per MCP convention. Batch arrays are handled
element-wise.

Every entry in `tools/list` carries MCP `annotations`
(`readOnlyHint`, `destructiveHint`, `idempotentHint`,
`openWorldHint`). Analysis tools (`check`, `inspect`, `fmt`,
`decompile`, `explain`, `repair`, `audit`, `diff`, `budget`,
`certify`, `verify_cert`, `ownership`, `formal`, `columnar`) and
`replay` are read-only and idempotent: they never execute the
program (replay feeds recorded effects back and touches nothing
outside). Execution tools (`run`, `benchmark`, `record`,
`telemetry`) are destructive and open-world because the program
runs with its declared capabilities. `new` (writes scaffold files
when `path` is given) and `autotune` (writes its per-CPU cache)
are neither read-only nor idempotent; `difftest` executes only
generated stdio-only programs. Annotations are client approval
hints, not a security boundary — capability declarations remain
the gate. Client configuration is an executable plus arguments
(`"command": "pmd", "args": ["mcp"]`); `"command": "pmd mcp"`
is not a valid MCP client config. The repository packages the
server and the agent workflow for Claude Code, Codex, Cursor,
VS Code, Gemini CLI, and Cline; see `docs/AGENT_EXTENSIONS.md`.

Tools return human-readable `content` text plus a `structuredContent`
object. Program tools take exactly one of `source` (`.pds` text) or
`path` (`.pds`/`.pd` file; package imports resolve against the
nearest `pmd.toml`). Tool failures carry `ok: false`, the `error`
message, a stable diagnostic `code` (`PMD_CAPABILITY`,
`PMD_LANE_MISMATCH`, `PMD_SSA_ORDER`, `PMD_UNKNOWN_OPCODE`, ...),
`frame` and/or `line` position when known, and a fix `hint` when one
can be derived; plain-text assembler/verifier errors carry the same
information as `(source line N)` plus a `; hint: ...` suffix.

- `check` — assemble + verify; frame count, capabilities, function
  signatures.
- `run` — verify and execute in the interpreter; the printed lines
  and duration. On a runtime error the lines printed before
  the error are returned with the error (`isError: true`),
  matching CLI stdout, telemetry, and record; analysis tools
  (`repair`/`audit`/`diff`/`budget`/`replay`/`verify_cert`)
  instead report `ok: false` with `isError: false`, because
  the report itself is the result. Capabilities declared in the source gate
  file/time/random effects exactly as with `pmd run`.
- `inspect` — counts, call limits, capabilities, function table.
- `fmt` — format `source` (§13); formatted text + whether it changed.
- `decompile` — re-assemblable `.pds` listing of a program.
- `new` — scaffold a project (`template`: `hello`/`web`/`lambda`,
  same files as `pmd new [--web|--lambda]`, shared implementation in
  `src/scaffold.rs`; every template also includes `AGENTS.md` and
  `.mcp.json` for coding agents). Without `path` nothing is written and the files
  are returned; with `path` they are written there, refusing a
  non-empty directory unless `overwrite` is true.
- `benchmark` — run the program repeatedly (`iterations` 1..=50,
  default 5) timing the interpreter (verification included), and
  unless `native` is false also compile it for the host architecture
  and time the native binary (process startup included); reports
  min/median/mean ms, compile time, binary size, output lines,
  whether outputs match, and the median speedup. Side effects repeat
  per iteration.
- `explain` — explain a program (functions, capabilities, limits,
  opcode mix) or an `error` string (code, position, hint); a program
  that fails to assemble/verify gets its failure explained, with
  `valid: false` in the structured content.
- `repair` — repair loop for a broken program (§16): per-round
  diagnostic plus machine-readable patches; safe fixes applied and
  re-checked until the program verifies. Takes `source`/`path` (a
  `.pd` path is decompiled first) and optional `maxRounds` (1..=32,
  default 8). Returns `ok`, `steps`, `appliedPatches`, and
  `repairedSource`; an unrepairable program is `ok: false` with
  suggested patches, not a tool error.
- `audit` — capability audit (§16): declared vs used, effect sites,
  and a policy verdict against optional `allow`/`deny` capability
  name arrays and `failOnUnused`.
- `diff` — semantic diff (§16) of `sourceA`/`pathA` against
  `sourceB`/`pathB`: canonical fingerprints, opcode/capability/
  signature/global deltas, frames added/removed, behavior risks.
- `budget` — static budget estimate (§16) against optional
  `maxFrames` / `maxExecutedFrames` / `maxArenaBytes` /
  `maxCallDepth` / `maxCallBudget` and `strictUnknown`.
- `certify` — issue a JSON proof certificate (§17) for a verifying
  program; refuses programs that do not verify.
- `verify_cert` — check a proof certificate (§17) independently:
  re-verify the program and recompute every field.
- `record` — execute in the interpreter like `run`, recording every
  capability effect in order (§17); a handler invocation can be
  recorded by naming the entry function and its arguments.
- `replay` — deterministically replay a recording (§17) without
  reading the clock/RNG, touching files, or calling FFI; divergence
  is reported, not silently accepted.
- `difftest` — differential testing engine (§19): seeded
  generated programs compared interpreter/native against an
  independent oracle. Takes no program argument.
- `telemetry` — run with opt-in per-instruction execution counts (§19); counts only, no operand values.
- `autotune` — automatic hardware tuning (§20): schedule
  candidates measured within a budget, each verified against a
  scalar oracle before it can win. Takes no program argument.
- `ownership` — static versioned-ownership evidence (§21): owned `vec<f64>` buffers plus every
  `own_snapshot`/`own_mutate` site with its token frame. Analysis
  only; never executes the program.
- `columnar` — columnar execution (§25): filter+aggregate
  over JSON/SQLite rows or a program's arena buffers. Executes
  the query, never the program.
- `formal` — formal soundness verification (§26): prove a
  program in the 21-opcode i64/bool core fragment and check the
  proof with the independent checker, or check a supplied
  `proof`; `eval` runs the reference semantics. Never executes
  the interpreter.

The four analysis tools never execute the program they analyze and
write no files. The server exposes 22 tools in total. `record`
and `telemetry` execute like `run`; `replay` touches nothing
outside; `difftest` executes only its own generated stdio-only
programs; `autotune` measures only its own vector workload.

Resources (Phase 8) are bundled, read-only documents so a client can
ground itself before writing `.pds` source; `resources/read` never
reads arbitrary files from disk:

- `pmd://spec` — this specification (SPEC.md, embedded).
- `pmd://readme` — README.md (English + Vietnamese, embedded).
- `pmd://opcodes` — the opcode table generated from the toolchain
  (byte code, name, required capability for all 116 opcodes).
- `pmd://llms` / `pmd://llms-full` — the agent-facing summaries
  (llms.txt / llms-full.txt at the repository root, embedded).
- `pmd://agents` — AGENTS.md: how to write correct `.pds`, common
  errors and fixes (embedded).
- `pmd://examples/{hello,functions,closures,strings,arrays,json,
  stdlib,loop}` and `pmd://examples/agent/{hello,web_handler,
  json_api,file_io}` — bundled example programs (also advertised as
  the `pmd://examples/{name}` resource template).

Prompts (Phase 8): `write-program` (required `task`, optional
`capabilities`), `review-program` (`source`), `explain-program`
(`source`), and `fix-program` (`source` + `error`). Each returns one
user message that points the model at the spec/opcode/example
resources and at the `check`/`run` tools for verification. Missing
required arguments and unknown prompts are `-32602` errors.

Security note: a stdio MCP server runs with the user's privileges and
the `run` / `benchmark` / `record` / `telemetry` tools execute the program they are
given (benchmark repeatedly), including any file I/O its capability
declarations allow; the `repair` / `audit` / `diff` / `budget`
analysis tools and `certify` / `verify_cert` / `replay` do not
execute effects (`replay` touches nothing outside). `new` writes
files only for an explicit `path`.
Connect only trusted local clients, as with any local MCP server.
There is no HTTP/SSE transport and no sampling in this phase.

## 12. Package manager (Phase 5 path deps, Phase 8 registry + git)

Dependencies are declared in `pmd.toml` (the same manifest the web
and Lambda tooling read; each tool reads its own keys/sections) and
come from three sources:

```toml
name = "app"
version = "0.1.0"
entry = "src/main.pds"
registry = "../registry"          # default registry directory

[dependencies]
mathlib = { path = "../mathlib" }                     # local path
strlib  = { version = "0.1.0" }                       # registry, exact pin
gitlib  = { git = "file:///srv/gitlib.git", rev = "main" }
# flat form: mathlib = "../mathlib"
# exact version pins also check path/git deps:
#   mathlib = { path = "../mathlib", version = "0.2.0" }
# a registry dep may override the location:
#   strlib = { version = "0.1.0", registry = "../other-registry" }
```

- **Registry format**: a plain directory (disk, file share, or a git
  checkout) with `index.toml` at its root — `version = 1` plus one
  `[[package]]` entry per published version carrying `name`,
  `version`, `checksum` (`sha256:<hex>` over the payload, same
  algorithm as the lockfile), and `path` (payload directory relative
  to the registry root, conventionally `packages/<name>/<version>`).
  `pmd publish [dir] --registry <dir>` copies a package (manifest
  name+version required) into that layout and updates the index;
  published versions are immutable — re-publishing different contents
  under the same name+version is an error, identical contents is
  idempotent. Registry dependencies must pin an exact version (no
  ranges); the registry location resolves from the dependency's
  `registry` key, else the declaring manifest's `registry`, else the
  project root's, else `$PMD_REGISTRY`. Before use, the payload's
  checksum is verified against the index, and index paths that
  escape the registry root (absolute, `..`, escaping symlinks) are
  rejected.
- **Git dependencies** are cloned/fetched with the system `git` CLI
  (no git library is linked). `rev` may be a branch, tag, or commit;
  without it the remote HEAD at install time is used. URLs may be
  `file://`, `https://`, `http://`, `ssh://`, `git://`, scp-like
  `git@host:path`, or a local path; URLs starting with `-` and the
  `ext::` command transport are rejected, and git never prompts for
  credentials (`GIT_TERMINAL_PROMPT=0`).
- **Materialization**: git checkouts and registry payloads live
  under `<project>/.pmd/packages/<name>` (a managed cache — do not
  edit it; a `.pmd-source` marker records kind/url/commit or
  name/version/checksum). Path dependencies are used in place.
  Package copies reject symlinks and special files and skip `.git/`,
  `target/`, the root `.pmd/` cache, `pmd.lock`, and `.pmd-source`.
- `pmd install [dir]` resolves the graph (transitive deps included,
  cycles and same-name/different-source conflicts detected), fetches
  or refreshes git/registry copies, and writes `pmd.lock`: per
  package its name, version (from its own manifest, `0.0.0` when
  undeclared), path relative to the project root, `source`
  (`path+<rel>`, `git+<url>#<resolved commit>`, or
  `registry+<name>@<version>`), and a `sha256:` checksum over its
  files (every regular file, sorted by relative path, except
  `.git/`, `target/`, the root `.pmd/`, symlinks, `pmd.lock`, and
  `.pmd-source`; SHA-256 is implemented in-tree). `pmd resolve` is
  the same resolution without the refresh guarantee for existing
  copies.
- `pmd install [dir] --locked` verifies the existing lockfile and
  writes nothing: existing git/registry copies are never refreshed
  (a tampered `.pmd/` copy, a changed path dependency, or a registry
  index checksum that no longer matches the lock is an error naming
  the package), while a missing copy is re-fetched at exactly the
  locked commit/version and then checksum-verified. When `pmd.lock`
  exists, `pmd check`/`run`/`build`/`serve` of a program with imports
  verify it the same way before assembling; without a lockfile the
  graph resolves in memory (fetching missing git/registry copies).
- Programs import with a top-level `use <package>` line. The
  dependency's entry (manifest `entry`, else `src/lib.pds`, `lib.pds`,
  `src/main.pds`, `main.pds`) must stay inside the package directory
  (traversal/escaping symlinks rejected) and is included textually
  above the importing program, transitively, each package once. A
  library entry may contain comments, `cap`/`limit`/`arena`/`use`
  directives, and `fn` definitions — no main code (checked, with a
  clear error). A package may only `use` packages it declares.
  Function names share one namespace, so two packages defining the
  same function is the assembler's duplicate-function error.
  Dependency names must be import identifiers
  (`[A-Za-z_][A-Za-z0-9_]*`); the manifest key is the import name and
  may alias a differently-named directory/repository. Registry/git
  packages should declare registry/git dependencies of their own (a
  relative path dependency only makes sense inside the same payload
  or repository).
- Examples: `examples/packages/` (`app` → `mathlib` → `base`
  local-path dependencies with a checked-in `pmd.lock`, plus
  `registry-app` → `strlib`) and `examples/registry/` (the registry
  directory `strlib 0.1.0` was published into).

Not in this phase: version ranges (exact pins only), a hosted
registry service or registry authentication, workspaces, or
per-package namespacing of functions.

## 13. Formatter and LSP (Phase 5, Phase 8 completion/hover/definition)

`pmd fmt [file...] [--check]` formats `.pds` source in place (stdin →
stdout with no file). The formatter is purely lexical — string
literals and comments survive byte-for-byte — with canonical rules:
two-space indent per `fn`/`loop` block, one space between tokens, no
space before `,`/`)`/`:` or after `(`, spaces around `=` and `->`,
`fn name(lane, lane) -> lane {` and `cap stdio, random` shapes, two
spaces before a trailing comment, blank-line runs collapsed to one,
exactly one trailing newline. Formatting is idempotent, unbalanced
braces are an error, and `--check` reports without writing (nonzero
exit when anything is unformatted). Every checked-in example is
fmt-clean and the test suite enforces it.

`pmd lsp` is a Language Server Protocol server over stdio
(`Content-Length`-framed JSON-RPC; positions are UTF-16 code units):
`initialize` (full document sync + formatting + completion + hover +
definition capabilities), `textDocument/didOpen` / `didChange` /
`didClose` with `publishDiagnostics` from assemble/verify (line taken
from the assembler's `line N:` prefix when present; `use` imports
resolve against the nearest `pmd.toml`), `textDocument/formatting`
(one full-document edit), and the `shutdown`/`exit` lifecycle.

Phase 8 adds, over the same document tracking:

- `textDocument/completion` — keywords, capability names, type
  lanes, all 116 opcodes (detail: byte code, short doc, required
  capability), functions/globals/constants/labels/`%slots` defined in
  the document, and functions from `use`d packages (detail names the
  package). Package info is resolved through the project manifest
  once per project root per server session and never fetches:
  git/registry packages must already be installed (`pmd install`),
  and the server should be restarted after dependencies change.
- `textDocument/hover` — function signatures (document or package,
  with provenance), opcode docs (byte code + required capability),
  slot/global/constant/label definitions, and keyword/capability/
  lane docs; `null` where nothing is known.
- `textDocument/definition` — function definitions in the document
  or in a package entry file, slot definitions (nearest at or before
  the cursor), global/constant/label definitions, and `use
  <package>` jumps to the package entry file.

Rename, references, incremental sync, workspace symbols, and
signature help are roadmap, not implemented; unknown requests get
method-not-found.

## 14. Lambda runtime (Phase 5)

`pmd new --lambda <dir>` scaffolds an AWS Lambda custom-runtime
project: an executable `bootstrap` script, `src/handler.pds`,
`pmd.toml`, `event.json`, and a README with deploy instructions.
`examples/lambda/` is the same project checked in. The handler
contract:

```text
fn handle(str, str) -> str
  params: event JSON text, context JSON text
  return: response JSON text
```

The one-argument `fn handle(str) -> str` form is also accepted. The
context object carries `request_id`, `deadline_ms`, `trace_id`,
`function_name`, `function_version`, and `memory_limit_mb` when the
platform provides them. The handler runs in the interpreter with the
program's declared call limits; `use` imports resolve against the
nearest `pmd.toml` (lockfile checksums verified when present);
handler print output needs `cap stdio` and goes to stderr (Lambda
logs). Main is not executed per invocation.

`pmd lambda-run [handler.pds]` is the runtime loop, implemented from
scratch against the public Lambda Runtime API: long-poll
`GET $AWS_LAMBDA_RUNTIME_API/2018-06-01/runtime/invocation/next`
(request id from the `Lambda-Runtime-Aws-Request-Id` header; no read
timeout, since the platform freezes the process between invocations),
then `POST .../invocation/{id}/response` with the handler's JSON, or
`POST .../invocation/{id}/error` with
`{errorMessage, errorType: "Pmd.HandlerError", stackTrace}` when the
handler fails or returns non-JSON. Startup failures post to
`.../runtime/init/error` (`Pmd.InitError`) before exiting nonzero.
The trace id header is propagated to `_X_AMZN_TRACE_ID`. The
deployment package contains `bootstrap`, the `pmd` binary for the
Lambda architecture next to it (the script execs `./pmd lambda-run`,
falling back to `pmd` on `PATH`), and `src/handler.pds`; copying the
`pmd` binary itself to `bootstrap` also works — invoked under that
name with no arguments it runs the runtime directly.
`PMD_LAMBDA_MAX_INVOCATIONS=N` exits cleanly after N invocations, a
local-testing aid for mock Runtime APIs.

Limits: event and response payloads are capped at 6 MiB (Lambda's
synchronous payload limit); JSON text only (no binary payloads, no
streaming responses); one invocation at a time per process; no
wall-clock handler timeout beyond the interpreter's step/call bounds
and the platform deadline. The runtime is verified against a mock
Runtime API in the test suite (and a Python mock during development);
it has not been deployed to real AWS in this environment.

## 15. Debugger and tracer (Phase 8)

`pmd debug <file.pds|.pd>` runs the program in the interpreter with
a per-frame hook and pauses before the first main frame, reading
commands from stdin one per line — sessions are scriptable
(`printf 'break fn fact\ncontinue\nslots\nquit\n' | pmd debug
prog.pds`). `pmd trace <file>` prints every frame as it executes and
never pauses. Program output is flushed as it is produced; both end
with a status line (`Program finished.` / `Trace finished.` /
`Debugger quit.` / `Program error: ...`, the last also exiting
nonzero).

Commands: `help`; `break <frame>`, `break fn <name>`, `break main`
(breakpoints hit on every loop iteration / recursive entry);
`breakpoints`; `delete <frame|name>`; `clear`; `step` (one frame,
into calls); `next` (next frame at this call depth); `finish` (run
until the current function returns); `continue`; `slots` (computed
SSA slots of the current segment with values); `print %<frame>`;
`globals`; `where` (call stack of segment names, plus args/captures);
`frame`; `trace on|off` (print frames while running); `quit`. An
empty line repeats the last step/next/continue; end of stdin means
"continue to completion" with no more pauses, so piped scripts are
safe. Values print in a short truncated form (lane included).

Frames are the unit, exactly as in `pmd inspect` / `pmd decompile`
output: there is no source-line mapping, no restart, no reverse
execution, and no attaching to a running process or to AOT binaries
(the debugger is interpreter-only). The hook itself is public API:
`run_with_debug_hook` calls it before every frame with the pc,
frame, enclosing function, depth, segment slots, args/captures,
globals, output so far, and call stack; returning
`DebugAction::Quit` aborts with `Err(DEBUG_QUIT)`. Normal `run` pays
only an `Option` check per frame.

## 16. Agent analysis tools

Four analyses over a program, implemented once in `src/agent.rs` and
exposed as CLI subcommands (`pmd repair|audit|diff|budget`, each with
`--json`) and as the MCP tools of the same names (§11). None of them
executes the analyzed program. The `.pd` format, opcode set, and
verifier rules are unchanged.

### Repair loop (`pmd repair`)

Input is `.pds` source (a `.pd` file is decompiled first). Each round
assembles + verifies; on failure it derives concrete patches from
the structured diagnostic and applies at most one **safe** patch,
then re-checks, up to `--max-rounds` (default 8, max 32).

**Capability policy.** Repair never adds a capability by
default. `add_capability` (and fixing a capability-name typo, which
also grants the capability) is applied only with explicit approval:
`--allow-capability-escalation`, or naming the capability in
`--allow a,b`. `--deny a,b` always wins over both, and a final
program declaring a denied/non-allowed capability is not `ok` even
if it verifies. The policy is checked before and after every
applied patch and on the final source; every capability decision
is recorded in the report's `auditTrail` (JSON) / audit lines
(human), with `policyViolations` listed separately. Declaring a
capability is not the host granting it: `audit` remains the CI
gate for the final program. Declared capabilities are read
from the assembled program (the same source `audit` uses),
so every `cap` spelling the assembler accepts — any
whitespace, commas optional — is subject to the policy;
for source that does not assemble yet, a fail-closed token
scan applies. MCP `repair` takes the same policy as
`allowCapabilityEscalation` / `allow` / `deny`.

**Type-aware, verified patches.** Every patch is checked
by re-assembling the patched source before it is returned
(`verified: true`): it must verify outright or move the failure to
a different diagnostic, and a patch leaving a lane mismatch on the
patched line is filtered out. A lane-sibling opcode is suggested
only when all operands already have the sibling's lane (`add_i` on
`i64 + str` never suggests `add_f`); conversion patches are
concrete (the conversion frame is inserted and the operand
rewritten). Opcode-typo candidates are likewise type-checked
against the operand lanes.

Safe (auto-applied) patches are unambiguous, logic-preserving,
and verified:

- `fix_opcode` — a typo with a single type-compatible verified
  candidate within edit distance 2 (`prnt_i` → `print_i`). An
  ambiguous typo (`add`, equally close to `add_f` and `add_i`) is
  suggested, never applied.
- `fix_value_name` — an undefined `%name` with a single close
  candidate defined earlier in the same segment whose patched
  source verifies/progresses. Ambiguous ties are suggested, never
  applied, and no value is ever invented.
- `add_capability` / `fix_capability_name` — only under the
  capability policy above.

A conversion that changes the semantic domain is never
safe, even when it verifies: converting an i64/f64 to `str`
for a file path (`file_read_str`/`file_write_str`/
`file_append_str`/`file_exists`) or SQL text
(`sqlite_open`/`sqlite_exec`/`sqlite_query`) is suggested,
not applied, because digits becoming a filename or query
is a logic decision. Typo patches replace the
opcode/operand token, never an identically spelled
left-hand side.

Everything else is a suggestion patch for the calling agent:
`swap_lane_opcode`, `insert_conversion`, `clamp_limit`, or
`manual` (the diagnostic hint). Patches carry `kind`,
`description`, `line`, `before`/`after` text, `applied`, and
`verified`. The loop stops when the program verifies within
policy, when no safe patch exists, when a patch makes no
progress, or when rounds run out. `--write` / `--out FILE` save
the repaired source only when it verifies; the exit code is 1
when the program was not repaired. Repair is rule-based and does
not understand program intent: "verifies" is not "correct" (see
`docs/LIMITATIONS.md`).

### Capability audit (`pmd audit`)

Reports capabilities **declared** in the header vs **used** by frames
(`net` counts as used when a `fn handle(str, str, str, str, str) ->
str` handler exists), declared-but-unused (least-privilege warning),
used-but-undeclared (only possible for a never-verified `.pd`), and
every **effect site**: frame, opcode, capability, and the literal
file path or FFI `library:symbol` when statically known. Policy:
`--allow a,b` (anything declared/used outside the list violates),
`--deny a,b`, and `--fail-on-unused`. Unknown capability names in a
policy are an error, never a silent pass. Exit code 1 on any
violation, so `pmd audit prog.pds --deny ffi,fs_write --json` gates
CI. Audit is a report, not a sandbox: it does not change what the
program may do at run time.

### Semantic fingerprint and diff (`pmd diff`)

Each frame gets a canonical SHA-256 hash over its opcode, its
segment signature, the hashes of the frames it reads (Merkle-style
through the SSA graph), and the resolved meaning of its immediate
(constant value, string bytes, arena descriptor, callee signature,
global identity, FFI spec, jump/loop distance). Comments, source
lines, SSA names, and constant/string pool ordering do not affect
frame hashes; changing any value, operand, or effect does, and the
change propagates to downstream frames. The program **fingerprint**
hashes the capability mask, call limits, arenas, globals, function
table (name + signature + ordered body hashes), and ordered main
frame hashes. Equal fingerprints mean the same frame graph,
effects, and limits.

`pmd diff a b` reports both fingerprints, opcode-mix delta,
capabilities added/removed, functions added/removed, signature
changes, globals added/removed, limit changes, frames added/removed
(multiset difference over frame hashes, with opcode and short hash),
and **behavior-risk** flags: capability widened, function
removed/signature changed, new effect sites, call limits raised, or
a frame-graph change with none of those. `--fail-on-diff` exits 1
when fingerprints differ. Limits: the fingerprint is syntactic over
the frame graph, not a proof of equivalent behavior — reordering
independent frames changes it, and two different graphs can compute
the same result.

### Budget estimate (`pmd budget`)

Static cost estimate: frame counts (main vs functions), call sites,
recursive functions, longest static call chain from main, declared
`call_depth`/`call_budget`, loop bounds, and memory (arena bytes =
elements × 8, string pool bytes, frame bytes = frames × 16). The
**executed-frame estimate** folds constant loop counts (including
constant arithmetic for the count and nesting) and expands
non-recursive calls; forward jumps make it an upper bound, since a
jump may skip frames the estimate counts. Runtime loop counts,
recursion, and closure calls make the affected estimate **unknown**
(reported in `unknowns` with the reason, never treated as zero);
loop counts are still bounded at run time (10,000,000 iterations per
entry) and recursion by the declared limits. Budgets:
`--max-frames`, `--max-executed-frames`, `--max-arena-bytes`,
`--max-call-depth`, `--max-call-budget` (the last two check the
declared limits); `--strict-unknown` fails when a budgeted estimate
is unknown. Exit code 1 over budget.

## 17. Proof certificates and deterministic replay

Two evidence mechanisms over a verified program, implemented in
`src/proof.rs` and exposed as CLI subcommands (`pmd certify`,
`pmd verify-cert`, `pmd record`, `pmd replay`, each with `--json`) and
as the MCP tools `certify`, `verify_cert`, `record`, `replay` (§11).
The `.pd` binary format version 1.2, opcode set, and verifier rules are unchanged;
neither mechanism adds opcodes or changes program semantics.

### Proof certificate (`pmd certify` / `pmd verify-cert`)

`pmd certify <file> [--out FILE] [--json]` verifies the program and
issues a JSON certificate (default output `<file>.cert.json`). A
program that does not verify is refused — no certificate is issued
for it. The certificate format is `pmd-proof-certificate/1`:

| Field | Meaning |
| --- | --- |
| `format` | `pmd-proof-certificate/1` |
| `fingerprint` | canonical semantic SHA-256 fingerprint (§16) |
| `pdSha256`, `pdBytes` | SHA-256 and byte length of the `.pd` encoding |
| `frames`, `mainFrames` | total frames; frames in main |
| `functions` | per function: `name`, `params`, `returns`, `captures`, `frames` |
| `globals`, `arenas` | module globals and arena descriptors |
| `capabilitiesDeclared` / `capabilitiesUsed` / `capabilitiesUnused` | capability sets (§16 audit) |
| `effectSites` | every effect: `frame`, `op`, `capability`, `detail` (literal path or FFI `library:symbol` when statically known) |
| `ffiLibraries` | shared libraries named by FFI effect sites |
| `maxCallDepth`, `callBudget` | declared call limits |
| `budget` | budget summary: `estimatedExecutedFrames`, `estimatedCalls`, `arenaBytes`, `unknowns` (§16) |
| `boundsEvidence` | static bounds evidence: `totalAccessSites`, `provenSafe`, `runtimeChecked`, per-site `frame`/`op`/`status`/`indexInterval`/`length`, `method` (§19) |
| `formalEvidence` | formal core-fragment evidence: `status` (`proven_core` / `not_in_core_fragment`), `theorem`, `coreOpcodeCount`, `framesChecked`, `stepBound`, `proofDigest`, `progressCasesChecked`, `reason`, `method` (§26) |
| `formatVersion` | `.pd` format version (`1.2`) |
| `pmdVersion`, `verifierVersion` | issuing toolchain / verifier version |
| `scope` | guarantees, non-guarantees, trusted computing base, and assumptions (recomputed and required to match exactly) |
| `claim` | the statement the certificate makes about the program |
| `digest` | SHA-256 seal over the canonical JSON of the certificate |

`pmd verify-cert <file> <cert.json> [--json]` checks a certificate
**independently**: it does not trust the issuer, the claim, or the
digest alone. It re-verifies the program and recomputes every field
from the program itself, then compares. The exit code is 1 when the
certificate is invalid. Detected forgeries include an edited field
or byte, a forged (widened or narrowed) capability set, a
certificate presented for a different program, raised call limits,
unknown/extra fields, a stripped or altered `scope`, and a stale
certificate from another toolchain version (`pmdVersion` /
`verifierVersion` must match the verifying toolchain exactly;
re-certify instead of trusting an old document).

Scope, precisely: a valid certificate guarantees only that the
exact program identified by `fingerprint` + `pdSha256` passes the
verifier at `verifierVersion`, declares/uses exactly the listed
capabilities and effect sites, and carries the listed call limits,
budget summary, bounds evidence, and formal evidence. When
`formalEvidence.status` is `proven_core`, it additionally
guarantees the §26 core-fragment theorem for that program; when
`not_in_core_fragment`, no formal guarantee is claimed. It does not guarantee program correctness,
approval by any trusted party, termination or any wall-clock
bound, or OS-level sandboxing (file paths and `ffi` run with
host-process trust). The trusted computing base is the verifier +
fingerprint code in `verifierVersion`, the SHA-256 seal, and the
host runtime that later executes the program.

Honest limit: a certificate is **not a cryptographic signature**.
There is no key and no issuer identity, so anyone can issue a
certificate for a program that truly verifies with exactly the
capabilities and limits it states. What cannot be done is make a
certificate validate for a different program, for wider capabilities,
for higher limits, or for a program the verifier rejects — because
validation recomputes everything from the program rather than
checking a signature over the issuer's claims.

### Deterministic replay (`pmd record` / `pmd replay`)

`pmd record <file> [--out FILE] [--json] [--call FN --arg S ...]`
executes the program in the interpreter — with the same capability
trust as `pmd run` — and records **every capability effect in
execution order**: clock reads, random (`seed`/`next`/`range`/`f64`),
file read/write/append/exists, FFI calls, and print. The recording
format is `pmd-replay-recording/1`:

| Field | Meaning |
| --- | --- |
| `format` | `pmd-replay-recording/1` |
| `fingerprint` | canonical semantic SHA-256 fingerprint of the program |
| `entry` | `main`, or a function call with its arguments (`--call FN --arg S ...`; this is how web/Lambda handler invocations are recorded) |
| `events` | ordered effects: `seq`, `frame`, `op`, `input`, `output`, and `chain` (see below) |
| `finalChain` | hash-chain value after the last event |
| `lines` | printed output lines |
| `last` | final result value, when the entry returns one |
| `error` | the runtime error, when the run failed |
| `digest` | SHA-256 seal over the canonical JSON of the recording |

Each event carries a `chain` value: a running SHA-256 hash chain over
the events in order, so inserting, removing, or reordering events
breaks every subsequent chain value and `finalChain`. The `digest`
seal additionally covers the whole recording, so editing any field
(including `lines`, `last`, or `error`) is detected before replay
begins. A run that fails at run time records its error, and replaying
it reproduces that error.

`pmd replay <file> <recording.json> [--json]` re-executes the program
in the interpreter, feeding back the recorded effect outputs instead
of performing the effects. Replay **never reads the clock or the
RNG, never touches the filesystem** (file writes/appends are matched
against the recording and counted, not performed) **and never calls
FFI**. The exit code is 1 on **divergence**, which includes: an effect
or effect input different from the recording; extra, missing, or
reordered events; printed output, `last`, or `error` different from
the recording; and an edited recording (digest or hash-chain
mismatch). A replay that exits 0 proves the program, given exactly
the recorded effect outputs, deterministically reproduces the
recorded run.

Honest limits: record/replay is **interpreter-only** — native AOT
binaries neither record nor replay. A recording contains the data
effects returned (file contents read, FFI results, clock/random
values), so it is as sensitive as the data the program touched and
should be handled accordingly. Replay proves determinism given the
recorded inputs; it does not prove the recorded run was the run that
should have happened, and it does not re-check the outside world.

## 18. Overall status and roadmap

Phase 9 adds SIMD vector codegen, a huge-page AOT heap, release
packaging, CI, and 12-language summary docs on top of the Phase 8
ecosystem around the Phase 7 language core:
binary format version 1.2, 116 opcodes (no new opcodes in Phase 8, so AOT coverage
stays **all 116 opcodes on x86_64 and AArch64** — 60 inline + 52 via
an embedded native runtime; static ELFs, dynamic only for FFI
programs), closures with captures, module globals/constants,
`result_i64` with `result_try`, capability-gated C-ABI FFI, Pmd Web
(HTTP/1.1 keep-alive, custom handler headers, chunked bodies both
ways, gzip; TLS via reverse proxy), MCP server with tools +
resources + prompts, a package manager with path/registry/git
dependencies and a checksum lockfile, formatter + LSP with
diagnostics/formatting/completion/hover/definition, a frame
debugger/tracer, a Lambda custom runtime, the agent
analysis tools (repair loop, capability audit, semantic
fingerprint/diff, budget estimate; §16), and the proof
certificates and deterministic replay (certify/verify-cert,
record/replay; §17; MCP server), the earlier
performance work (native file I/O exact-size reads, interpreter
array peek, AOT validity-check elision on both backends,
stack-allocated argument lists, direct HTTP handler call on the
connection thread, `rep movsb` array copy-on-write, vector loop
unroll; 11-language benchmarks in `benchmarks/RESULTS.md`), and
the performance work (AVX2 runtime dispatch with SSE2
fallback, fused vector chains, JSON zero-copy/chunked fast paths
with O(1) stored depth, in-place array set for provably dead
sources, small-array stack scratch, Arc-shared interpreter
array/JSON values), and the platform work (Windows PE and
macOS Mach-O core-subset backends, SQLite stdlib opcodes,
WebSocket echo endpoint, TLS via system OpenSSL, GitHub Actions
macOS/Windows/Ubuntu matrix), the cross-platform CI
fixes (per-OS clippy, macOS blocking HTTP sockets, per-platform
FFI system library, Windows Lambda `bootstrap.cmd`), and the
cross-platform test fixes (per-platform FFI library in the
error test, escaped Windows host paths in generated `.pds`
source), the differential testing engine, bounds evidence, and
telemetry (§19), schedule hints with automatic hardware tuning
(§20), versioned memory ownership (§21), and expanded SIMD
operator fusion (§22; MCP server at 22
tools). Toolchain version 1.0.28; no external crates (git dependencies use the system git CLI;
the embedded runtime blobs are built from `runtime/pmd_rt.rs` with
rustc and committed; building Pmd itself needs only cargo).

Honest limits: closures have the fixed signature `fn(i64) -> i64`
(captures themselves are fully typed); globals are i64/f64/bool/str
with literal initializers and reset per run/request; `result_i64`
is the only result type; FFI is integer/pointer-sized arguments and
returns only (no floats/structs/callbacks), is a full native-code
trust boundary behind `cap ffi`, and makes AOT output dynamic
(needs the target's `ld.so` + libc; AArch64 FFI execution is
verified only where an AArch64 dynamic linker is available — in
this environment AArch64 FFI binaries are compile-checked, and
non-FFI AArch64 binaries run under qemu-aarch64 when present, not
yet on physical ARM hardware). AOT vector codegen is SIMD
(AVX2 4-wide f64 on x86_64 with runtime dispatch and SSE2
fallback, NEON 2-wide on AArch64, scalar tails; packed
reduce_sum reassociates, so last bits may differ from the
interpreter for non-exact inputs) and the AOT heap is a
never-freeing 1 GiB bump allocator over a best-effort huge-page
(MADV_HUGEPAGE) mapping. Release artifacts (musl tarballs for
x86_64/AArch64, amd64 .deb, SHA256SUMS) are built by
scripts/package-release.sh; install.sh installs from a tarball or
GitHub Releases (PMD-Lang/pmd). Web serving,
MCP, packages, the debugger, and Lambda run on the interpreter/host
runtime (their Pmd programs compile natively, the host loops are not
AOT-compiled). HTTP has no built-in TLS (reverse-proxy samples
provided), no HTTP/2/WebSockets/range requests, and handler bodies
are UTF-8 text. Packages pin exact versions only, registries are
directories (no hosted service/auth), and functions share one
namespace; MCP is stdio-only; the LSP has no rename/references/
incremental sync and caches package info per session; the debugger
is frame-level and interpreter-only; proof certificates are
digest-sealed evidence, not cryptographic signatures (no key or
issuer identity), and record/replay is interpreter-only, with
recordings containing returned effect data; Lambda is JSON-text,
6 MiB,
mock-verified only. There is no mutable aliasing (arrays/JSON are
copy-on-write, captures are copies), and file access is
capability-gated but not sandboxed to a directory. Pmd is a working
language + toolchain core to build on, not yet a full replacement
for a mature toolchain.

Roadmap beyond Phase 9: generic closure/result signatures, a
freeing allocator and AVX2 dispatch for AOT, AOT-compiled web
serving, package version ranges and a hosted registry, LSP
rename/references, MCP HTTP transport, Lambda streaming/binary
payloads and real-AWS verification, HTTP/2 and WebSockets.

## 19. Differential testing, bounds evidence, telemetry

Three evidence mechanisms, implemented in
`src/difftest.rs`, the verifier (`src/lib.rs`), `src/proof.rs`,
and the interpreter, exposed as CLI subcommands and MCP tools
(`difftest`, `telemetry`, `autotune`, `ownership`). Binary
format 1.2
and the 116-opcode set are unchanged.

### Differential testing (`pmd difftest`)

`pmd difftest [--seed N] [--count N] [--native N] [--json]`
(defaults: seed 1, count 1000, native 0) generates deterministic
programs from the master seed in four families — i64 arithmetic
(add/sub/mul/div by non-zero constant, comparison, select),
mixed exact-binary-fraction f64/string/array/JSON, control flow
(counted loops with `loop_index`, function calls, globals,
copy-on-write array threading), and expected-error (dynamic
out-of-bounds, division by a computed zero, integer overflow) —
and compares the interpreter, and native AOT for the first
`--native` programs (host target, isolated temporary directory;
Windows/macOS only for programs inside the inline core subset),
against an independent oracle computed alongside generation in
plain Rust. Generated programs declare only the `stdio`
capability: the compared side effects are printed lines, exit
status, and error class. Floating point uses exact binary
fractions with exact string comparison of shortest round-trip
formatting; NaN/Inf are not generated. A mismatch is reported
with index, derived program seed, family, tier
(`assemble`/`verify`/`interpreter`/`native`), the full
reproducing source, and expected vs actual lines/error; the exit
code is 1 on any mismatch. Release verification:
10,000 programs (seed 20261212) plus 200 native x86_64
executions, no mismatch. This is regression evidence over the
generated families, not a correctness proof for arbitrary
programs, effects, or floating-point edges.

### Static bounds evidence

The verifier's forward pass runs constant propagation plus
interval analysis (proven inclusive i64 intervals: constants,
add/sub/mul with overflow yielding "unknown", `loop_index` over a
constant-count loop, known lengths, `bytes_get` result range,
`select` union) and known-length tracking for arrays, strings,
bytes, and constant-parsed JSON. Every array get/set, `bytes_get`,
`str_slice`/`bytes_slice`, and `json_at` access site is
classified `proven_safe` (index interval inside the proven
length on every execution) or `runtime_checked` (the runtime
bounds check decides; it always remains enabled). An access
proven entirely out of bounds — including slice bounds — is
rejected by the verifier. Proof certificates embed this as
`boundsEvidence` (§17); `verify-cert` recomputes it exactly.
Bounds evidence covers the listed access sites only and is not a
whole-program memory-safety proof.

### Per-instruction telemetry (`pmd telemetry`)

`pmd telemetry <file> [--json|--text]` (JSON default) runs the
program in the interpreter with opt-in exact execution counts per
opcode and per frame, reporting printed lines and the program
error if any; counts include the frame that raised a runtime
error and exclude frames never reached. Only counts are
recorded — no operand values, paths, or program data. Normal
runs collect nothing. Measured overhead (same session, best/
median of 9 including startup): fib(27) +1.3%/+1.5%, strings
x200k +1.3%/+0.7%, JSON x200k within noise. Telemetry is
interpreter-only; native binaries do not report counts, and
standard performance benchmarks run with telemetry off.

## 20. Hardware schedule hints and automatic tuning

A program may carry an optional schedule hint: advice about how
vector kernels should be executed on hardware. The assembler
accepts one or more top-level directives (never inside a
function), later keys overlaying earlier ones:

```text
schedule width 4 chunk 8192 workers 2 align 32 locality stream fusion on
```

Keys: `width` (f64 SIMD lanes, 1/2/4/8), `chunk` (elements per
chunk, power of two 64..=1048576), `workers` (1..=32), `align`
(power of two 8..=256), `locality` (`auto`/`stream`/`temporal`),
`fusion` (`auto`/`on`/`off`). The same hint is accepted as a spec
string (`width=4,chunk=8192,...`) by `pmd run/build --schedule`,
the `PMD_SCHEDULE` environment variable (`off` disables), and the
`run_with_schedule` API.

Semantics: a hint never changes program meaning, never grants a
capability, and never fails a run — width and workers clamp to
what the CPU supports (runtime AVX-512F/AVX2/SSE2/NEON detection),
and an unparsable host override is ignored. Results are
bit-identical for every schedule: elementwise kernels are
order-independent, and `reduce_sum` always reduces sequentially.
The interpreter honors chunk/workers/locality in its vector
kernels (parallel execution above 65,536 elements); native AOT
honors `fusion off` (no fused-chain emission) and a width cap
(`width <= 2` takes the non-AVX2 path through the existing runtime
dispatch). `align` rounds chunk sizes to a multiple of the
alignment in elements; it does not guarantee allocation
alignment.

Encoding: the hint is packed into the previously reserved header
word at bytes 60..64 of the `.pd` file. Binary format remains
1.2; older decoders ignore the word, and older files carry zero there, meaning no hint. Unknown/reserved bits
decode as no advice.

`pmd autotune` (MCP `autotune`) performs automatic hardware
tuning: within a fixed time budget (default 2000 ms) it measures
schedule candidates (width/chunk/workers/locality/fusion) on a
fused vector workload at several sizes (default 4096, 65536,
1000000 elements), verifies every candidate's result against a
scalar oracle before accepting its timing — a candidate with a
wrong result can never win — and caches the winner per CPU
identity + compiler version + workload size. Deterministic mode
fixes candidate order and repetitions and skips the cache;
`--off` reports the baseline only. The JSON report carries, per
size, baseline and candidate median/min/spread timings, the
winning schedule, speedup vs baseline, break-even runs
(tuning cost divided by per-run saving, when tuning helps), and
whether the winner came from cache.

## 21. Versioned memory ownership

An owned `vec<f64>` buffer is declared at top level (main code
only, never inside a function):

```text
own buf vec_f64 4 gen seq
%snap = own_snapshot buf
%one = const_f64 10.0
%next = add_f %snap %one
%tok2 = own_mutate %snap %next
%sum = reduce_sum %tok2
```

Syntax: `own NAME vec_f64 COUNT gen KIND [PARAM]` uses the same
generator kinds as arena declarations. `%s = own_snapshot NAME`
produces an immutable snapshot of the buffer's current contents
together with its generation token (one SSA value, lane
`vec<f64>`). `%n = own_mutate %token %vec` consumes the live
token, installs `%vec` as the buffer's new contents, and returns
the snapshot/token of the next generation. Older snapshots remain
readable as ordinary vectors after a mutation; only their use as
a mutation token expires.

Verifier rules: the verifier tracks the single live token of
every owned buffer in main code and rejects, statically, a stale
token, an alias conflict (mutating through an older snapshot
while a newer token is live), double mutation through one token,
`own_snapshot` after a mutation (the snapshot must come from the
`own_mutate` result), `own_mutate` inside a counted loop, a
conditional mutation followed by further mutation (after the
merge the live token is not statically knowable), and any
ownership declaration or operation inside a function. Scope is
deliberately narrow: `vec<f64>` buffers in main code only, not
the whole heap and not other element types; loop/conditional
mutation is rejected rather than supported.

Encoding: no new opcode is added (the set stays at 116) and the
binary format stays 1.2. An owned buffer is stored as an arena
descriptor with kind=1; older verifiers reject descriptor
kind != 0, so a older toolchain fails closed on an ownership
program instead of misreading it. `own_snapshot` and `own_mutate`
reuse the `load_arena` frame with a flags byte (1 = snapshot,
2 = mutate). Programs without ownership decode and run unchanged
on older and newer toolchains alike.

Runtime: the interpreter checks the generation on every mutation
and this check is never removed or made optional; a stale token
that reaches execution fails deterministically. In native AOT
(x86_64 and AArch64) a snapshot generates the original arena —
the verifier only permits snapshots before the first mutation —
and a mutation aliases the installed vector slot, so native
mutation performs no clone. The Rust host API exposes thread-safe
`OwnedVec` and `OwnershipToken`: mutation checks the generation
and installs the new vector under one lock, so when two threads
race the same token exactly one succeeds.

Tooling: `pmd ownership <file> [--json]` and the MCP `ownership`
tool (MCP grows from 19 to 20 tools) report the owned buffers and
every snapshot/mutate site with its token frame, without
executing the program. `examples/ownership.pds` is a runnable
example. Measured cost is recorded in `benchmarks/RESULTS.md`,
including that interpreter mutation clones the operand vector
(about 2.1x a plain add chain in the recorded x2,000-mutation
measurement) while native mutation ties the plain chain.

## 22. Expanded SIMD operator fusion

Native x86_64 AOT emission fuses consecutive elementwise vector
frames into one loop with no intermediate vector allocations.
A fused chain is up to three chained f64 binops (`add_f`,
`sub_f`, `mul_f`, `div_f`; each later binop consumes the
previous result and one external vec<f64> or scalar f64 operand
on either side), optionally followed by a compare
(`cmp_gt_f`/`cmp_lt_f`/`cmp_eq_f` against an external operand on
either side) and `select_zero`, ending either in `reduce_sum`
or as a stored vector result. Two shorter shapes fuse as well:
one binop ending in `reduce_sum` (map-reduce) and a bare
`cmp`/`select_zero`/`reduce_sum` filter-reduce on an external
vector. Every intermediate must be used only inside the chain,
no jump may land inside it, and all vector operands must have
equal length (checked at runtime exactly as unfused). Previously only the single shape binop/binop/cmp/select_zero/
reduce_sum fused.

Standalone vector `cmp_*_f`, `select`, and `select_zero` frames
(not part of a chain) now emit AVX2 4-wide loops on x86_64
(`vcmppd`/`vmovmskpd` with mask-bit expansion for compares,
mask-byte expansion via `vpmovzxbd`/`vpmovsxdq`/`vpcmpeqq` for
selects) when the runtime CPU/OS dispatch allows AVX2 and at
least four elements remain; the SSE2 pair loop and scalar tail
handle the rest and the fallback, and a schedule width cap
(`width <= 2`, §20) still forces the non-AVX2 path. The
schedule `fusion=off` hint disables chain fusion (frames then
execute one by one); standalone AVX2 emission is width
dispatch, not fusion, and is unaffected by `fusion=off`.

Semantics are unchanged: elementwise results are identical
fused or unfused, NaN compares false so NaN lanes are dropped
by the filter exactly as unfused cmp/select_zero drops them,
dropped lanes contribute +0.0 to a fused reduce (a sum over
only dropped lanes is +0.0, not the -0.0 identity — the fused
scalar tail previously skipped the add and got this sign
wrong for short vectors), and packed `reduce_sum` accumulation
reassociates as it already did, so last bits may differ from
the interpreter's sequential sum for non-exact inputs.
AArch64 NEON emission and the interpreter are unchanged; no opcode is added (116) and binary format 1.2 is
unchanged. Measured same-session numbers, including the
fusion-off allocation cost and the standalone on/off tie, are
recorded in `benchmarks/RESULTS.md`.

## 23. Linear-scan register allocation

Native x86_64 AOT (Linux and Windows) runs a linear-scan register
allocator over scalar `i64`/`bool`/`f64` SSA values. Live intervals
are computed from definition/use positions per segment and truncated
at the first frame that may clobber the allocator pool `r8`..`r11`:
calls, host/vector operations, jumps, loop boundaries, control-flow
merges, and fused chains. The frame slot remains the spill home: it
is always stored, except when every use lies inside the interval, in
which case the slot store is elided (the validity byte is still set,
so a jump skipping the definition still errors at the use). Uses
past an interval reload the slot exactly as frame-slot emission did.
On register pressure the interval ending latest spills to its slot.
Calling convention and ABI are unchanged: allocated registers are
caller-saved and never live across a call. `PMD_REGALLOC=off`
restores pure frame-slot emission with identical results. AArch64
emission and the interpreter are unchanged; no opcode is
added (116) and binary format 1.2 is unchanged. Measured
same-session numbers, including compile-latency cost, are recorded
in `benchmarks/RESULTS.md`.

## 24. ZoneMap block skipping

The interpreter maintains per-block zone-map metadata — minimum,
maximum, element count, and NaN count over 1024-element blocks —
for arena and owned `vec<f64>` buffers, cached per buffer and
ownership generation (§21). A mutation installs a new generation,
so metadata from an older generation is never reused. When the
consecutive frames `cmp_gt_f`/`cmp_lt_f`/`cmp_eq_f` (vector from
such a buffer, scalar threshold) + `select_zero` + `reduce_sum`,
or the comparison + `reduce_count`, execute with intermediates
used only inside the pattern, blocks whose min/max prove the
predicate cannot match are skipped and the remaining blocks are
scanned in original order. Every other shape falls back to the
ordinary frame-by-frame execution; native AOT emission is
unchanged. Results are bit-identical to the unfused frames: NaN
elements never match gt/lt/eq and are excluded from min/max, a
NaN threshold matches nothing, infinities participate in min/max,
`-0.0 == 0.0`, and the filter-reduce sum reproduces the unfused
`-0.0` result for empty and all-(-0.0) buffers.
`PMD_ZONEMAP=off` disables skipping with identical results.
`pmd zonemap <file> [--json]` reports buffer metadata and
prunable sites without executing the program. No opcode is added
(116), binary format 1.2 is unchanged, and MCP stays at 20 tools.
Measured numbers, including the unsorted-data case where no block
can be skipped, are in `benchmarks/RESULTS.md`.

## 25. Columnar execution

The host columnar engine converts row-shaped data — a JSON array
of objects, which is also the shape `sqlite_query` returns — into
typed columns (`f64`, `i64`, `bool`, dictionary-encoded strings)
with a validity bitmap per column for nulls and per-block
zone-map metadata (§24) on numeric columns. A query is one
optional comparison filter (`>`, `<`, `==`, `>=`, `<=`, `!=`;
`bool` and string columns support only `==`/`!=`) plus one
aggregate (`count`, `sum`, `min`, `max`, `avg`), executed in
1024-row batches; blocks whose metadata proves the filter cannot
match are skipped. Missing keys and JSON `null` are null: a null
never satisfies a filter (including `!=`) and is skipped by
aggregates. A column mixing non-null JSON types, or holding
nested arrays/objects, is rejected at conversion; JSON numbers
become `f64` columns and `i64` columns come from the typed host
API. `sum`/`avg` accumulate matched non-null values sequentially
in original row order, bit-identical to a row scan for every
batch size and worker count (workers parallelize only
`count`/`min`/`max`); a sum over only `-0.0` values is `-0.0`,
over no values `+0.0`. NaN never matches `>`/`<`/`==`/`>=`/`<=`
and always matches `!=`, propagates into `sum`/`avg`, and is
ignored by `min`/`max` (empty/all-NaN `min`/`max`/`avg` is
null); infinities participate normally; `-0.0 == 0.0`. `i64`
sums accumulate in `i128` and error past the `i64` range.
Surfaces: the host Rust API (`ColumnTable::from_json_rows`,
`from_sqlite_rows`, `from_program_arenas` — each arena/owned
buffer is one `f64` column `a0`, `a1`, ... over its
generation-0 contents — and typed `add_*_column` builders),
`pmd columnar <file.json|file.pds> [--where col>value]
[--agg sum:col] [--json]`, and the MCP `columnar` tool (21 tools
total). A program's schedule hint sets batch size (`chunk`) and
worker cap. There is no interpreter peephole and no new opcode
(116); binary format 1.2 is unchanged, and native AOT is
unchanged. `PMD_COLUMNAR=off` selects the row-wise fallback with
identical results. Conversion cost is real: measured numbers,
including the first-query loss against the row scan and the
repeated-query break-even, are in `benchmarks/RESULTS.md`.

## 26. Formal soundness verification

Formal soundness verification covers a 21-opcode core fragment —
`const_i64`, `const_bool`, `param`, `arg`, `arg_push`, `call`,
`return`, `add_i`, `sub_i`, `mul_i`, `div_i`, `cmp_gt_i`,
`cmp_lt_i`, `cmp_eq_i`, `select`, `not_bool`, `and_bool`,
`or_bool`, `jump_if_false`, `print_i`, `print_bool` — over `i64`
and `bool` values, with `stdio` as the only declarable
capability, no arenas/globals/captures, `i64`/`bool` function
signatures, call limits in range, SSA-order operands with
definedness (dominance: no forward jump may skip an operand's
definition on the way to its use), jumps landing strictly inside
their segment, and every function ending in a `return` frame.
The full fragment definition, reference semantics, typing rules,
and trusted computing base are normative in `docs/FORMAL.md`;
this section summarizes the guarantee and the surfaces.

A fragment program carries a machine-checkable proof object
(`pmd-formal-proof/1`): a typing derivation with one step per
frame (opcode, inferred lane, rule name), bound to the exact
program encoding by its `.pd` SHA-256 and sealed with a digest.
The independent checker in `src/formal.rs` re-derives every
premise from the program — segment layout, SSA order, dominance,
operand lanes, call signatures, capability, limits — without
calling the prover or the general verifier, and requires every
proof step to match. Forged, edited, resealed, stale-version, or
wrong-program proofs are rejected; the digest seal is
tamper-evidence, not the basis of trust.

**Theorem (`core-soundness/1`).** If the checker accepts a proof
for a program, evaluating it in the reference semantics of
`docs/FORMAL.md` is never stuck: it completes normally or ends
in a defined error (integer overflow, integer division by zero,
call-depth limit, call-budget limit), within
`(call_budget + 1) * frames` frame steps. The argument is
progress and preservation over the derivation plus a dominance
lemma and the forward-jump step bound; 358 progress cases over
boundary values are machine-checked on every assessment, and
agreement with the interpreter on the fragment is
differential-tested. The induction argument is a documented
proof sketch, not a proof-assistant development, and no such
claim is made.

Surfaces: `pmd formal <file> [--json] [--proof-out FILE]
[--check-proof FILE] [--eval]` (exit 1 outside the fragment or
on a rejected supplied proof; `--eval` runs the reference
semantics, never the interpreter), the MCP `formal` tool (22
tools total; outside the fragment is a structured
`eligible: false` result with the precise reason), and the
certificate `formalEvidence` field (§17). Explicitly not
covered: the other 95 opcodes, native AOT code generation on
any target, whole-program memory safety of the host runtime,
and program correctness. No opcode is added (116), binary
format 1.2 is unchanged, and measured proving/checking costs
are in `benchmarks/RESULTS.md`.

## 27. Application hardening and example applications

No opcode is added (116), binary format 1.2 is unchanged, and
program semantics do not change. Three defects found by
building complete applications are fixed, and the
applications ship in `examples/apps/`:

- **Host-effect opcodes inside functions (native x86_64).**
  Every opcode, including the embedded-runtime host
  operations (`file_*`, `ffi_call_*`, `time_now_ms`, SQLite,
  random, JSON/string runtime ops), may execute inside a
  function at any call depth, with the same result as the
  interpreter. Previously the native segment prologue did
  not align the stack, so the embedded runtime was entered
  on the wrong stack parity at even call depths and
  host-effect opcodes inside a function segfaulted. Segment
  prologues now align `rsp` so every segment runs at the
  same parity regardless of depth, including recursion.
  AArch64 already kept its stack 16-byte aligned.
- **Streaming stdout.** Under `pmd run`, each `print_*` line
  is written and flushed to stdout as it executes, in
  program order against direct FFI `write` calls. Output
  printed before a runtime error or an FFI `exit` is kept,
  matching native binaries byte-for-byte. The library
  exposes this as `run_streaming` /
  `run_with_schedule_streaming` with an `OutputSink`; plain
  `run` still collects lines in `RunOutput` for hosts (MCP,
  HTTP handlers, replay).
- **ZoneMap site detection.** A prunable filter/reduce
  pattern (§24) is reported by `pmd zonemap` and used for
  block skipping regardless of what follows it. Detection
  counts only frame fields that actually hold frame indices
  for each opcode (plus jump/loop targets); constant-pool,
  arena, function, and literal indices in `imm` are not
  frame references. Previously a later constant whose
  pool index equalled an intermediate frame dropped the
  site and its skipping (results stayed correct).

Example applications (`examples/apps/`): `rest_tasks`
(REST API + SQLite + static web UI, handler in Pmd),
`cli_tools` (config-file CLI, JSON/file processing, FFI
env/stderr/exit-code tools), and `pipeline` (fusion,
ZoneMap, columnar, autotune, certify/formal, ownership,
telemetry, difftest), each with an independent Python
acceptance suite (62 checks; 60 cases / 417 checks; 76
checks). The CLI limits they document are part of the
honest scope: there is no argv/env/stdin/exit-code/stderr
opcode — parameters come from a fixed-name config file,
environment from FFI `setenv`/`getenv`, stderr and exit
codes from FFI `write(2, ...)`/`exit(code)`, stdin from
`file_read_str "/dev/stdin"` on Linux only (UTF-8, 16 MiB
cap); JSON input is capped at about 16 MiB. See
`docs/LIMITATIONS.md`.

## 28. Repair hardening and static SQLite (shipped in 1.0.25)

No opcode is added (116) and binary format 1.2 is unchanged.
Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity); SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds; AArch64 glibc asset; kv_store and repair_lab example apps; version-consistency audit gate; 285 tests, MCP 22 tools, 116 opcodes. Repair auto-apply rules and measured limits are in
`docs/REPAIR.md`; the corpus is `examples/apps/repair_lab/`.
Release binaries link the vendored SQLite amalgamation
(`vendor/sqlite3/`, public domain) when built with
`PMD_STATIC_SQLITE=1`; `PMD_SQLITE_LIBRARY` still forces the
system library. FFI and TLS remain dynamic-loading features
and fail in musl static builds with "Dynamic loading not
supported".

## 29. Correctness fixes (1.0.28)

No opcode is added (116), binary format 1.2 is unchanged,
MCP stays at 22 tools, and the test suite is 301 tests.
Repair capability policy reads declared capabilities from
the assembled program, so `cap` whitespace/comma variants
cannot bypass a deny list (§16). Native binaries reserve a
frame stack sized from the declared call depth and largest
frame, so deep recursion with many locals cannot segfault
(§9); an over-64-GiB reservation or allocation failure is a
deterministic error. MCP `run` keeps partial stdout on
runtime errors (§11). JSON `-0` keeps its sign and
`json_from_i64` exactness is bounded by f64 (`|v| <= 2^53`,
§5). Arena `seq_mod` requires a positive i32 modulus (§2).
Lane conversions into a path/SQL string are suggested,
never auto-applied, and typo repair targets the
opcode/operand token (§16). The version audit inspects
packaged release assets (names, packaged binary version,
`install.sh` pin, docs, licenses, 644/755 permissions).
