# Pmd Clean-Room Specification — Phase 6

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

`stdio=1<<0`, `fs_read=1<<1`, `fs_write=1<<2`, `net=1<<3` (required of HTTP handler programs, §10),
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

## 6. Opcodes (98 total)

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
line imports a local-path dependency (§12); it is expanded before
assembly and is not part of the binary format.

## 9. AOT native compilation (Phase 3 core, Phase 6 full coverage)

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
dynamic linker, no libc, only Linux syscalls (`write`, `mmap`, `exit`
from generated code; the embedded runtime also uses `read`, `close`,
`openat`, `newfstatat`, `clock_gettime`). It has two `PT_LOAD`
segments (R+X code, R+W data) and no `PT_INTERP`. Aliases `amd64` /
`arm64` are accepted for the target names. Without `-o`, the native
output name is the input file stem.

### Full coverage (98 of 98 opcodes, both targets)

Phase 6 completes the compiler: every opcode compiles on both
x86_64 and AArch64, in every lane, including function signatures
with `str`/`bytes`/`json` parameters and returns. Two code paths:

- **Inline code generation (48 opcodes)**: constants
  (`const_f64`, `const_i64`, `const_bool`), `load_arena`, functions
  (`param`, `arg`, `arg_push`, `call`, `return`), f64/i64 arithmetic
  (`add/sub/mul/div_f`, `neg_f`, checked `add/sub/mul/div_i`),
  comparisons (`cmp_gt/lt/eq_f`, `cmp_gt/lt/eq_i`), `select`,
  `select_zero`, `reduce_sum`, `reduce_count`, `assert_finite`,
  `print_i`, `print_bool`, `jump_if_false`, counted loops
  (`loop_start`, `loop_end`, `loop_index`), bounded arrays
  (`array_i64/f64_new`, `array_len`, `array_i64/f64_get`,
  `array_i64/f64_set`, copy-on-write), and conversions/logic
  (`i64_to_f64`, `f64_to_i64`, `not_bool`, `and_bool`, `or_bool`).
  Scalar, `vec<f64>`, `vec<bool>`, `arr_i64`, and `arr_f64` lanes,
  including scalar broadcast in vector arithmetic. `select` copies
  the full 16-byte slot, so it also selects `str`/`bytes`/`json`
  values.
- **Embedded native runtime (50 opcodes)**: `const_str`,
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
  `file_exists`), and the Phase 4 routing helpers
  (`str_starts_with`, `str_ends_with`, `str_index_of`). `print_f`
  also goes through the runtime (internal code, not a language
  opcode) for exact f64 formatting.

The runtime is a native library in the usual compiler sense
(like libgcc/compiler-rt): source in `runtime/pmd_rt.rs`
(`no_std`, no writable static state, direct syscalls), compiled
position-independent for each target by `runtime/build_runtime.py`
and embedded from `src/rt_x86_64.bin` / `src/rt_aarch64.bin` only
when a program uses a host-operation opcode or `print_f` (~88 KiB;
pure numeric binaries without `print_f` stay a few KiB and embed
nothing). The build script verifies the only dynamic relocations
are RELATIVE ones; the AOT compiler applies them for the load
address it chooses, page-aligning the image (AArch64 ADRP pairs
require it). The runtime implements primitive operations; it does
not interpret Pmd frames. Generated code fills a context block in
the data page (heap cursor/end, RNG state, opcode, frame index,
destination/operand slot addresses, constant-pool pointer) and
calls the runtime entry point; capabilities were already checked by
the verifier at compile time.

JSON values in native code are immutable 32-byte heap nodes
(tag + payload; arrays/objects hold pointer/entry arrays);
`json_push`/`json_set` copy the container, matching the
interpreter's copy-on-write semantics. Strings/bytes are
pointer+length slots; `const_str`/`const_bytes` point into the
constant pool in the code segment, slices point into their input.

### Native runtime semantics

Semantics match the interpreter for all 98 opcodes: each SSA frame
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
collectively exercise all 98 opcodes (asserted against `Op::ALL`)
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

Best of 5 runs including process start, release build, AMD EPYC
9D25 (4 vCPU) in this environment; `benchmarks/bench.py`
reproduces it. Outputs verified identical.

| program | interpreter | AOT native (x86_64) | speedup |
| --- | ---: | ---: | ---: |
| vector (arena 1M, 10 passes) | 150.0 ms | 208.6 ms | 0.7x |
| fib(27) recursion | 385.1 ms | 56.0 ms | 6.9x |
| JSON parse/get/stringify x200k | 501.7 ms | 281.3 ms | 1.8x |
| string concat/slice x200k | 105.9 ms | 12.1 ms | 8.8x |

Vector dataflow is currently slower native: element loops are
scalar (no SIMD codegen yet) while the Rust interpreter
autovectorizes. Everything else measured is faster native.

## 10. HTTP server and Pmd Web (Phase 4)

The HTTP runtime (`src/http.rs`) is written from scratch on `std::net`;
there are no external dependencies. Design split: the host runtime
owns sockets, request parsing, static files, and the reserved
`/health` + `/metrics` endpoints, while **routing and handler logic
live in the Pmd program**. This keeps the framework programmable in
Pmd without forcing socket-level opcodes into a language that has no
closures or unbounded loops; the `net` capability gates it instead.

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
  `pmd serve`, not leaked to the client). The handler cannot set
  extra response headers (no `Location`/`Set-Cookie`) in this phase.
- Each request calls `handle` through `call_function` with a fresh
  executor: the program's declared call depth/budget and the
  interpreter step limit apply per request, and the random generator
  restarts from its default seed. There is no wall-clock handler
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
  starting with `.` (dotfiles, `.`, `..` — including `.well-known`)
  is `403`, backslash/control characters are `400`, and the
  canonicalized file must stay inside the canonicalized docroot, so
  symlink escapes are `403` too. Static files are capped at 16 MiB.
- `404`: `public/404.html` when present (except under `/api/`, which
  gets a JSON error), else a plain-text/JSON error body. A static
  file hit with a non-GET/HEAD method is `405` with `Allow: GET, HEAD`;
  `OPTIONS` on a static file is `204` with `Allow`.

### Protocol behavior and limits

HTTP/1.0 and 1.1 request lines, headers, and `Content-Length` bodies
(including `Expect: 100-continue`). One request per connection;
responses carry `Server`, `Date`, `Content-Type`, `Content-Length`,
`Connection: close`, and `Cache-Control: no-cache`. Defaults, all
configurable in `ServerConfig`: header block ≤ 16 KiB (`431`), body
≤ 1 MiB (`413`), read/write timeouts 5 s (`408` on a stalled
request), at most 128 concurrent connections (excess `503`),
thread-per-connection so a disconnected or slow client never blocks
others. Conflicting/duplicate `Content-Length` is `400`; chunked
request bodies are `501` (send `Content-Length`).

Not in this phase: TLS, keep-alive, HTTP/2, WebSockets, chunked
request or response bodies, range requests, compression, directory
listings, binary request/response bodies for the handler, custom
response headers from the handler, and AOT-compiled web serving —
**the web server runs on the interpreter/host runtime** (handler
programs themselves compile natively since Phase 6, like any other
program; socket serving is host code, not Pmd frames).

### CLI and project layout

```sh
pmd new --web myapp        # scaffold (also: pmd new myapp --web)
pmd serve myapp            # 127.0.0.1:8080 by default (loopback only)
pmd serve myapp --port 3000 --host 0.0.0.0 --docroot public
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

## 11. MCP server (Phase 5)

`pmd mcp` serves the Model Context Protocol over stdio: JSON-RPC 2.0,
one message per line, no external dependencies. Methods:
`initialize` (known protocol versions `2024-11-05`, `2025-03-26`,
`2025-06-18` are echoed; anything else is answered with `2025-06-18`;
the reply carries the `tools` capability and `serverInfo`
`pmd` + toolchain version), `notifications/initialized` and other
notifications (no response), `ping` (empty result), `tools/list`,
and `tools/call`. Protocol failures are JSON-RPC errors with the
standard codes (`-32700` parse error, `-32600` invalid request,
`-32601` method not found, `-32602` unknown tool); tool failures are
results with `isError: true`, per MCP convention. Batch arrays are
handled element-wise.

Tools — each takes exactly one of `source` (`.pds` text) or `path`
(`.pds`/`.pd` file; package imports resolve against the nearest
`pmd.toml`), and returns human-readable `content` text plus a
`structuredContent` object:

- `check` — assemble + verify; frame count, capabilities, function
  signatures.
- `run` — verify and execute in the interpreter; the printed lines.
  Capabilities declared in the source gate file/time/random effects
  exactly as with `pmd run`.
- `inspect` — counts, call limits, capabilities, function table.
- `fmt` — format `source` (§13); formatted text + whether it changed.

Security note: a stdio MCP server runs with the user's privileges and
the `run` tool executes the program it is given, including any file
I/O its capability declarations allow. Connect only trusted local
clients, as with any local MCP server. There is no HTTP/SSE transport,
no resources/prompts, and no sampling in this phase.

## 12. Package manager (Phase 5)

Local-path dependencies only; there is no network registry in this
phase. A project declares them in `pmd.toml` (the same manifest the
web and Lambda tooling read; each tool reads its own keys/sections):

```toml
name = "app"
version = "0.1.0"
entry = "src/main.pds"

[dependencies]
mathlib = { path = "../mathlib" }
# flat form: mathlib = "../mathlib"
# exact version pin: mathlib = { path = "../mathlib", version = "0.2.0" }
```

- `pmd resolve [dir]` and `pmd install [dir]` walk the graph
  (transitive path dependencies included), detect cycles and
  same-name/different-path conflicts, check exact version pins, and
  write `pmd.lock`: per package its name, version (from its own
  manifest, `0.0.0` when undeclared), path relative to the project
  root, `source = "path+..."`, and a `sha256:` checksum over its
  files (every regular file, sorted by relative path, except `.git/`,
  `target/`, symlinks, and `pmd.lock` itself; SHA-256 is implemented
  in-tree). Local paths need no downloading, so install is
  resolve + lock + verify.
- `pmd install [dir] --locked` verifies the existing lockfile against
  a fresh resolution and writes nothing: a missing dependency, a
  version/path change, or a checksum mismatch is an error naming the
  package. When `pmd.lock` exists, `pmd check`/`run`/`build`/`serve`
  of a program with imports verify it the same way before assembling;
  without a lockfile the graph resolves in memory.
- Programs import with a top-level `use <package>` line. The
  dependency's entry (manifest `entry`, else `src/lib.pds`, `lib.pds`,
  `src/main.pds`, `main.pds`) is included textually above the
  importing program, transitively, each package once. A library entry
  may contain comments, `cap`/`limit`/`arena`/`use` directives, and
  `fn` definitions — no main code (checked, with a clear error). A
  package may only `use` packages it declares. Function names share
  one namespace, so two packages defining the same function is the
  assembler's duplicate-function error. Dependency names must be
  import identifiers (`[A-Za-z_][A-Za-z0-9_]*`); the manifest key is
  the import name and may alias a differently-named directory.
- `examples/packages/` is a checked-in example (`app` → `mathlib` →
  `base`, with its `pmd.lock` verified by the test suite).

Not in this phase: a registry, version ranges (exact pins only),
workspaces, publishing, or per-package namespacing of functions.

## 13. Formatter and LSP (Phase 5)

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

`pmd lsp` is a minimal Language Server Protocol server over stdio
(`Content-Length`-framed JSON-RPC): `initialize` (full document sync
+ document formatting capabilities), `textDocument/didOpen` /
`didChange` / `didClose` with `publishDiagnostics` from
assemble/verify (line taken from the assembler's `line N:` prefix
when present), `textDocument/formatting` (one full-document edit),
and the `shutdown`/`exit` lifecycle. Completion, hover,
go-to-definition, rename, incremental sync, and workspace symbols
are roadmap, not implemented; unknown requests get method-not-found.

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

## 15. Overall status and roadmap

Phase 6 completes the native compiler: language core (format v1.1,
98 opcodes, verifier, assembler, interpreter), functions/recursion,
strings/bytes/arrays, JSON/time/random/file stdlib, AOT native
codegen for **all 98 opcodes on x86_64 and AArch64** (48 inline +
50 via an embedded native runtime), Pmd Web (HTTP/1.1, handler
routing in Pmd), MCP server, local-path package manager with
checksum lockfile, formatter + minimal LSP, and a Lambda custom
runtime. Toolchain version 0.6.0; no external dependencies (the
embedded runtime blobs are built from `runtime/pmd_rt.rs` with
rustc and committed; building Pmd itself needs only cargo).

Honest limits, unchanged or new: AOT vector codegen is scalar (no
SIMD; measured slower than the interpreter on vector dataflow) and
the AOT heap is a never-freeing 1 GiB bump allocator; AArch64 is
verified under qemu-aarch64, not yet on physical ARM hardware here;
web serving, MCP, packages, and Lambda run on the
interpreter/host runtime (their Pmd programs compile natively, the
host loops are not AOT-compiled); HTTP has no
TLS/keep-alive/HTTP/2/chunked bodies and the handler cannot set
custom response headers; packages are local-path only with exact
version pins and one shared function namespace; MCP is stdio-only
with tools (no resources/prompts); LSP is diagnostics + formatting
only; Lambda is JSON-text, 6 MiB, mock-verified only. There is
still no FFI, no closures/globals, no mutable aliasing
(arrays/JSON are copy-on-write), and file access is
capability-gated but not sandboxed to a directory. Pmd is a working
language + toolchain core to build on, not yet a full replacement
for a mature toolchain.

Roadmap beyond Phase 6: SIMD vector codegen and a freeing allocator
for AOT, AOT-compiled web serving, a package registry with version
ranges, LSP completion/hover/definition, MCP resources/prompts and
HTTP transport, Lambda streaming/binary payloads and real-AWS
verification, HTTP TLS/keep-alive.
