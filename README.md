# Pmd — Clean-Room Core (Phase 7)

A fixed-frame binary programming language for AI agents, designed and
implemented from scratch.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

Programs are graphs of 16-byte instruction frames. A static verifier
checks SSA order, bounds, type lanes, function signatures, call limits,
and capability grants before any execution; a symbolic assembler (`.pds`)
makes programs readable for humans and agents alike.

## Quick start

```sh
cargo build --release
./target/release/pmd new myapp
./target/release/pmd run examples/functions.pds
./target/release/pmd run examples/json.pds
./target/release/pmd check examples/functions.pds
./target/release/pmd build examples/functions.pds -o functions.pd
./target/release/pmd run functions.pd
./target/release/pmd build examples/functions.pds --target x86_64 -o functions
./functions
./target/release/pmd build examples/functions.pds --target aarch64 -o functions_arm
./target/release/pmd inspect functions.pd
./target/release/pmd decompile functions.pd

# Pmd Web
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/

# Packages (local-path dependencies + checksum lockfile)
./target/release/pmd install examples/packages/app
./target/release/pmd install examples/packages/app --locked
./target/release/pmd run examples/packages/app/src/main.pds

# Formatter / LSP / MCP
./target/release/pmd fmt examples/functions.pds --check
./target/release/pmd lsp                # minimal LSP over stdio
./target/release/pmd mcp                # MCP server over stdio

# AWS Lambda custom runtime
./target/release/pmd new --lambda myfn
./target/release/pmd check myfn/src/handler.pds

cargo test
```

Examples: `hello` / `loop` (Phase 1 dataflow), `functions` (recursion
and mutual recursion), `strings`, `arrays`, `json`, `stdlib` (seeded
random + time), `file_io` (capability-gated file read/write),
`closures` (closures/globals/result, Phase 7), `ffi` (C-ABI FFI
against libc, Phase 7), `web_server/` (a full Pmd Web project:
handler + static site), `tls-proxy/` (Nginx/Caddy/LiteSpeed TLS
termination samples),
`packages/` (`app` → `mathlib` → `base` local-path dependencies with
a checked-in `pmd.lock`), and `lambda/` (bootstrap + handler for the
AWS Lambda custom runtime).

## Status — Phase 7

Working today: original `.pd` binary format v1.2 (v1.0/v1.1 files
still decode and run), 112 opcodes, verifier, assembler, interpreter,
functions with up to 8 typed parameters and bounded recursion
(`limit call_depth` / `limit call_budget`), closures with typed
captures (fixed `fn(i64) -> i64` signature, passable/returnable),
module globals/constants, `result_i64` with `result_try`
propagation, capability-gated C-ABI FFI (`cap ffi`, dlopen/dlsym,
integer/pointer-sized args and returns), strings/bytes, bounded
copy-on-write arrays, JSON parse/stringify, time, seeded deterministic
random, capability-gated file I/O, counted loops, forward jumps,
vector dataflow, and CLI (`new`, `check`, `build`, `run`, `inspect`,
`decompile`; decompile output re-assembles).

- **AOT native compilation (full)**: `pmd build --target
  x86_64|aarch64` emits an ELF64 Linux executable covering **all 112
  opcodes** on both targets — static (no dynamic linker, no libc)
  except FFI programs, which are dynamic ELFs needing the target's
  `ld.so` + libc. The 60-opcode inline core (constants,
  arithmetic/comparison/select, arena load and reductions, vector
  dataflow, arrays, functions/recursion, closures, globals, result,
  counted loops, forward jumps, `assert_finite`,
  `print_i`/`print_bool`) is emitted as inline native code; the 52
  host-operation opcodes (strings/bytes, JSON, file/time/random,
  `print_str`, routing helpers, FFI — plus `print_f` for exact f64
  formatting) call an embedded native runtime library
  (`runtime/pmd_rt.rs`, position-independent, direct syscalls,
  embedded only when a program needs it: ~89 KiB; pure numeric
  binaries stay a few KiB). Same call/step limits and deterministic
  runtime errors as the interpreter; output matches the interpreter
  byte-for-byte in tests, including AArch64 binaries executed under
  qemu-aarch64 when available. The default `pmd build` target stays
  `.pd` bytecode.

  Measured 2026-12-12 on this machine (AMD EPYC 9D25, 4 vCPU,
  release build, best of 5 runs including process start;
  `benchmarks/bench.py`):

  | program | interpreter | AOT native | speedup |
  | --- | ---: | ---: | ---: |
  | vector (arena 1M, 10 passes) | 150.0 ms | 208.6 ms | 0.7x |
  | fib(27) recursion | 385.1 ms | 56.0 ms | 6.9x |
  | JSON parse/get/stringify x200k | 501.7 ms | 281.3 ms | 1.8x |
  | string concat/slice x200k | 105.9 ms | 12.1 ms | 8.8x |

  Honest read: scalar/recursion/string code is several times
  faster native; JSON is modestly faster; vector dataflow is
  currently *slower* native (scalar element loops, no SIMD yet,
  where the Rust interpreter autovectorizes).
- **Pmd Web**: `pmd new --web` scaffolds a project, `pmd serve` /
  `pmd dev` runs an HTTP/1.1 server (std-only, thread-per-connection,
  127.0.0.1:8080 by default) whose routing and handler logic are a
  `fn handle(method, path, query, body, headers) -> str` written in
  Pmd itself — exact and prefix routes, JSON APIs, method handling —
  with host-served static files (content types, traversal/dotfile/
  symlink protection, custom 404), `GET /health`, and Prometheus
  `GET /metrics`. Phase 7 completes HTTP: keep-alive (bounded
  requests per connection), custom handler response headers
  (`@header Name: value`), chunked request and response bodies, and
  gzip responses (own fixed-Huffman DEFLATE encoder). No built-in
  TLS — terminate it at a reverse proxy (`examples/tls-proxy/`).
- **MCP server**: `pmd mcp` speaks the Model Context Protocol over
  stdio (JSON-RPC 2.0, one message per line) with tools `check`,
  `run`, `inspect`, and `fmt` — each takes `source` (.pds text) or
  `path`, and returns text plus structured content. Tool failures are
  `isError` results; protocol failures are standard JSON-RPC errors.
- **Package manager**: local-path dependencies declared in `pmd.toml`
  `[dependencies]` (`mathlib = { path = "../mathlib" }`, flat form and
  exact version pins also work), imported with `use mathlib`.
  `pmd resolve` / `pmd install` write `pmd.lock` (name, version, path,
  SHA-256 checksum per package, transitive deps included, cycles and
  conflicts detected); `pmd install --locked` verifies checksums, and
  programs with imports verify an existing lockfile before running.
- **Formatter + LSP**: `pmd fmt [file...] [--check]` is a lexical,
  idempotent formatter (comments and string literals preserved
  byte-for-byte; every example is fmt-clean). `pmd lsp` is a minimal
  LSP server over stdio: diagnostics from assemble/verify and
  document formatting.
- **Lambda runtime**: `pmd new --lambda` scaffolds `bootstrap` +
  `src/handler.pds` (`fn handle(event, context) -> str`, JSON text in
  and out); `pmd lambda-run` implements the Lambda Runtime API loop
  (invocation next/response/error, init errors, 6 MiB payload cap).
  Verified against mock Runtime APIs in tests; not yet deployed to
  real AWS from this environment.

Not yet: generic closure/result signatures (closures are
`fn(i64) -> i64`, result is `result_i64` only), FFI floats/structs/
callbacks, AOT-compiled web *serving* (handler programs compile
natively like any program, but `pmd serve`, MCP, packages, and
Lambda run on the interpreter/host runtime), SIMD vector codegen,
built-in TLS (reverse-proxy samples provided), HTTP/2/WebSockets,
binary handler bodies, a package registry or version ranges (local
paths + exact pins only, one shared function namespace), MCP
resources/prompts or HTTP transport, LSP completion/hover/
definition, Lambda binary/streaming payloads. AArch64 binaries are
executed under qemu-aarch64 in tests when available (FFI ones also
need an AArch64 dynamic linker); they have not yet run on physical
ARM hardware in this environment. File access is capability-gated
but not sandboxed to a directory. See `SPEC.md`. Phase 7 is a
complete language + toolchain core to build on, not yet a full
replacement for a mature toolchain.

## Roadmap

Beyond Phase 7: generic closure/result signatures, SIMD vector
codegen and a freeing allocator for AOT, a package registry with
version ranges, LSP completion/hover/definition, MCP
resources/prompts and HTTP transport, Lambda streaming/binary
payloads and real-AWS verification, HTTP/2 and WebSockets.

---

# Pmd — Lõi Clean-Room (Giai đoạn 7)

Ngôn ngữ lập trình nhị phân frame cố định cho AI agent, được thiết kế và
viết mới hoàn toàn từ đầu.

Bản quyền (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

Chương trình là đồ thị các frame lệnh 16 byte. Verifier tĩnh kiểm tra thứ
tự SSA, giới hạn, kiểu dữ liệu, chữ ký hàm, giới hạn gọi hàm và quyền
capability trước khi chạy; assembler tượng trưng (`.pds`) giúp người và
AI cùng đọc được chương trình.

## Chạy thử

```sh
cargo build --release
./target/release/pmd new myapp
./target/release/pmd run examples/functions.pds
./target/release/pmd run examples/json.pds
./target/release/pmd check examples/functions.pds
./target/release/pmd build examples/functions.pds -o functions.pd
./target/release/pmd run functions.pd
./target/release/pmd build examples/functions.pds --target x86_64 -o functions
./functions
./target/release/pmd build examples/functions.pds --target aarch64 -o functions_arm

# Pmd Web
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/

# Package (dependency đường dẫn local + lockfile checksum)
./target/release/pmd install examples/packages/app
./target/release/pmd install examples/packages/app --locked
./target/release/pmd run examples/packages/app/src/main.pds

# Formatter / LSP / MCP
./target/release/pmd fmt examples/functions.pds --check
./target/release/pmd lsp                # LSP tối thiểu qua stdio
./target/release/pmd mcp                # MCP server qua stdio

# AWS Lambda custom runtime
./target/release/pmd new --lambda myfn
./target/release/pmd check myfn/src/handler.pds

cargo test
```

Ví dụ: `hello` / `loop` (dataflow giai đoạn 1), `functions` (đệ quy và
đệ quy lẫn nhau), `strings`, `arrays`, `json`, `stdlib` (random có seed
xác định + thời gian), `file_io` (đọc/ghi file theo capability),
`closures` (closure/global/result, giai đoạn 7), `ffi` (FFI C-ABI gọi
libc, giai đoạn 7), `web_server/` (project Pmd Web đầy đủ: handler +
trang tĩnh), `tls-proxy/` (mẫu Nginx/Caddy/LiteSpeed kết thúc TLS),
`packages/` (dependency local `app` → `mathlib` → `base` kèm
`pmd.lock` đã commit), và `lambda/` (bootstrap + handler cho AWS
Lambda custom runtime).

## Trạng thái — Giai đoạn 7

Đã chạy được: format nhị phân `.pd` v1.2 tự thiết kế (file v1.0/v1.1
vẫn đọc và chạy được), 112 opcode, verifier, assembler, interpreter,
hàm tối đa 8 tham số có kiểu và đệ quy có giới hạn
(`limit call_depth` / `limit call_budget`), closure có capture có kiểu
(chữ ký cố định `fn(i64) -> i64`, truyền/trả về được), biến toàn
cục/hằng số module, `result_i64` với lan truyền lỗi `result_try`, FFI
C-ABI theo capability (`cap ffi`, dlopen/dlsym, tham số/trả về kiểu
số nguyên/con trỏ), chuỗi/bytes, mảng có giới hạn kiểu copy-on-write,
JSON parse/stringify, thời gian, random xác định theo seed, đọc/ghi
file theo capability, vòng lặp có giới hạn, nhảy có điều kiện, xử lý
vector, và CLI đầy đủ lệnh cơ bản (decompile ra mã assemble lại được).

- **Biên dịch AOT native (đầy đủ)**: `pmd build --target
  x86_64|aarch64` sinh executable ELF64 Linux phủ **toàn bộ 112
  opcode** trên cả hai kiến trúc — tĩnh (không dynamic linker, không
  libc) trừ chương trình FFI là ELF dynamic cần `ld.so` + libc của
  kiến trúc đích. Lõi inline 60 opcode (hằng số, số học/so
  sánh/select, load arena và reduce, xử lý vector, mảng, hàm/đệ quy,
  closure, global, result, vòng lặp đếm, nhảy tiến, `assert_finite`,
  `print_i`/`print_bool`) được sinh mã native inline; 52 opcode cần
  host (chuỗi/bytes, JSON, file/time/random, `print_str`, routing
  helper, FFI — và `print_f` để format f64 chính xác) gọi runtime
  native nhúng (`runtime/pmd_rt.rs`, position-independent, syscall
  trực tiếp, chỉ nhúng khi chương trình cần: ~89 KiB; binary thuần số
  vẫn chỉ vài KiB). Cùng giới hạn gọi hàm/bước chạy và lỗi runtime xác
  định như interpreter; output khớp interpreter từng byte trong test,
  gồm cả binary AArch64 chạy dưới qemu-aarch64 khi có sẵn. Target mặc
  định của `pmd build` vẫn là bytecode `.pd`.

  Số đo ngày 12/12/2026 trên máy này (AMD EPYC 9D25, 4 vCPU, bản
  release, tốt nhất trong 5 lần chạy gồm khởi động process;
  `benchmarks/bench.py`): vector arena 1M x10 vòng — interpreter
  150,0 ms, native 208,6 ms (0,7x, native chậm hơn vì vòng lặp scalar
  chưa có SIMD); fib(27) đệ quy — 385,1 ms so với 56,0 ms (6,9x);
  JSON parse/get/stringify x200k — 501,7 ms so với 281,3 ms (1,8x);
  chuỗi concat/slice x200k — 105,9 ms so với 12,1 ms (8,8x).
- **Pmd Web**: `pmd new --web` tạo project mẫu, `pmd serve` / `pmd dev`
  chạy HTTP server HTTP/1.1 (chỉ dùng std, thread-per-connection, mặc
  định 127.0.0.1:8080) với routing và handler là hàm
  `fn handle(method, path, query, body, headers) -> str` viết bằng
  chính Pmd — route khớp chính xác và theo prefix, JSON API, xử lý
  method — kèm file tĩnh do host phục vụ (content-type, chặn
  traversal/dotfile/symlink, trang 404 tùy chỉnh), `GET /health`, và
  `GET /metrics` dạng Prometheus. Giai đoạn 7 hoàn thiện HTTP:
  keep-alive (giới hạn số request mỗi connection), header response tùy
  chỉnh từ handler (`@header Name: value`), body chunked cả hai
  chiều, và gzip response (encoder DEFLATE fixed-Huffman tự viết).
  Không có TLS tích hợp — kết thúc TLS tại reverse proxy
  (`examples/tls-proxy/`).
- **MCP server**: `pmd mcp` nói giao thức Model Context Protocol qua
  stdio (JSON-RPC 2.0, mỗi dòng một message) với các tool `check`,
  `run`, `inspect`, `fmt` — mỗi tool nhận `source` (mã .pds) hoặc
  `path`, trả về text kèm structured content. Lỗi của tool là result
  `isError`; lỗi giao thức là JSON-RPC error chuẩn.
- **Package manager**: dependency đường dẫn local khai báo trong
  `pmd.toml` mục `[dependencies]`
  (`mathlib = { path = "../mathlib" }`, dạng flat và pin version chính
  xác cũng dùng được), import bằng `use mathlib`. `pmd resolve` /
  `pmd install` ghi `pmd.lock` (tên, version, path, checksum SHA-256
  cho từng package, gồm dependency transitive, phát hiện cycle và
  xung đột tên); `pmd install --locked` kiểm chứng checksum, và chương
  trình có import sẽ kiểm chứng lockfile sẵn có trước khi chạy.
- **Formatter + LSP**: `pmd fmt [file...] [--check]` là formatter
  lexical, idempotent (giữ nguyên comment và chuỗi byte-for-byte; mọi
  ví dụ đều fmt-clean). `pmd lsp` là LSP server tối thiểu qua stdio:
  diagnostics từ assemble/verify và format tài liệu.
- **Lambda runtime**: `pmd new --lambda` tạo `bootstrap` +
  `src/handler.pds` (`fn handle(event, context) -> str`, JSON text vào
  và ra); `pmd lambda-run` triển khai vòng lặp Lambda Runtime API
  (invocation next/response/error, init error, giới hạn payload
  6 MiB). Đã kiểm chứng với mock Runtime API trong test; chưa deploy
  lên AWS thật từ môi trường này.

Chưa có: chữ ký closure/result tổng quát (closure là
`fn(i64) -> i64`, result chỉ có `result_i64`), FFI float/struct/
callback, phục vụ web bằng bản AOT (chương trình handler vẫn biên dịch
native như mọi chương trình, nhưng `pmd serve`, MCP, package và Lambda
chạy bằng interpreter/host runtime), codegen vector SIMD, TLS tích
hợp (có mẫu reverse proxy), HTTP/2/WebSocket, body nhị phân cho
handler, registry package hay version range (chỉ đường dẫn local +
pin chính xác, dùng chung một namespace hàm), MCP resources/prompts
hay HTTP transport, LSP completion/hover/definition, payload nhị
phân/streaming cho Lambda. Binary AArch64 chạy dưới qemu-aarch64 trong
test khi có sẵn (bản FFI còn cần dynamic linker AArch64); chưa chạy
trên phần cứng ARM vật lý trong môi trường này. Truy cập file được
kiểm soát bằng capability nhưng chưa sandbox theo thư mục. Xem
`SPEC.md`. Giai đoạn 7 là lõi ngôn ngữ + toolchain hoàn chỉnh để phát
triển tiếp, chưa thay thế hoàn toàn một toolchain trưởng thành.

## Lộ trình

Sau giai đoạn 7: chữ ký closure/result tổng quát, codegen vector SIMD
và allocator có giải phóng cho AOT, registry package với version
range, LSP completion/hover/definition, MCP resources/prompts và HTTP
transport, payload streaming/nhị phân cho Lambda và kiểm chứng trên
AWS thật, HTTP/2 và WebSocket.
