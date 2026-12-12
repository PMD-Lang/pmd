# Pmd — Clean-Room Core (Phase 9, v0.9.0)

![Pmd](assets/pmd-mark.svg)

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md) — summaries in `docs/i18n/` (machine-translated except en/vi, no native review yet)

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

# Packages (path / registry / git dependencies + checksum lockfile)
./target/release/pmd install examples/packages/app
./target/release/pmd install examples/packages/app --locked
./target/release/pmd run examples/packages/app/src/main.pds
./target/release/pmd install examples/packages/registry-app   # strlib from examples/registry
./target/release/pmd run examples/packages/registry-app/src/main.pds
# publish a package version into a registry directory:
# ./target/release/pmd publish mylib --registry examples/registry

# Formatter / LSP / MCP / debugger
./target/release/pmd fmt examples/functions.pds --check
./target/release/pmd lsp                # LSP over stdio (diagnostics, fmt, completion, hover, definition)
./target/release/pmd mcp                # MCP server over stdio (tools, resources, prompts)
./target/release/pmd debug examples/functions.pds   # frame debugger (stdin commands, scriptable)
./target/release/pmd trace examples/functions.pds   # print every frame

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
a checked-in `pmd.lock`, plus `registry-app` depending on `strlib`
from the local registry), `registry/` (a Phase 8 registry directory:
`index.toml` + published payloads), and `lambda/` (bootstrap +
handler for the AWS Lambda custom runtime).

## Status — Phase 9 (v0.9.0)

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
  | vector (arena 1M, 10 passes) | 146.5 ms | 46.4 ms | 3.2x |
  | fib(27) recursion | 435.6 ms | 15.0 ms | 29.0x |
  | JSON parse/get/stringify x200k | 501.6 ms | 180.4 ms | 2.8x |
  | string concat/slice x200k | 105.1 ms | 9.8 ms | 10.7x |

  Phase 9 fixed the vector gap two ways: **SIMD vector codegen**
  (SSE2 2-wide f64 on x86_64 — baseline, no CPUID dispatch needed;
  NEON 2-wide on AArch64) for vector binops, comparisons, select /
  select_zero, neg, `assert_finite`, `reduce_sum`, and wide
  `reduce_count` (psadbw / uaddlp), each with a scalar tail; and a
  **huge-page heap** (`madvise(MADV_HUGEPAGE)` on the 1 GiB bump
  heap, best-effort) — the old native slowdown was mostly virgin
  page faults on every allocation, not the element loops, which is
  why every benchmark improved. Across repeated runs native vector time varied 46-87 ms
  (huge-page allocation variance), always faster than the
  interpreter. Caveats: on kernels with THP fully
  disabled the page-fault cost returns; packed `reduce_sum`
  reassociates the sum, so last bits can differ from the
  interpreter for non-exact inputs (exact for integer-valued data).
  AArch64 NEON encodings were verified by disassembly
  (llvm-objdump) in this environment, where qemu-aarch64 was not
  available; tests execute them under qemu when present.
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
  `path`, and returns text plus structured content — plus Phase 8
  **resources** (`pmd://spec`, `pmd://readme`, `pmd://opcodes`, and
  `pmd://examples/*`, via `resources/list` / `resources/read` /
  `resources/templates/list`) and **prompts** (`write-program`,
  `review-program`, `explain-program`, `fix-program`). Tool failures
  are `isError` results; protocol failures are standard JSON-RPC
  errors (unknown resource: `-32002`).
- **Package manager**: dependencies declared in `pmd.toml`
  `[dependencies]` come from a local path
  (`mathlib = { path = "../mathlib" }`), a **registry**
  (`strlib = { version = "0.1.0" }` — exact pin, registry directory
  from `registry = "..."` in the manifest or `$PMD_REGISTRY`), or
  **git** (`gitlib = { git = "file:///srv/gitlib.git", rev = "main" }`,
  cloned with the system git), imported with `use mathlib`. A
  registry is a plain directory: `index.toml` (name/version/SHA-256
  checksum/payload path per published version) plus payloads under
  `packages/<name>/<version>/`; `pmd publish --registry <dir>`
  publishes immutably. `pmd install` fetches git/registry packages
  into `.pmd/packages/` (payload checksums verified against the
  index, index/entry path traversal rejected) and writes `pmd.lock`
  (name, version, path, source — `path+…`, `git+<url>#<commit>`,
  `registry+<name>@<version>` — and checksum; transitive deps,
  cycles, and conflicts handled). `pmd install --locked` verifies
  checksums without refreshing (tampering is an error; a missing
  copy is re-fetched at exactly the locked commit/version), and
  programs with imports verify an existing lockfile before running.
- **Formatter + LSP**: `pmd fmt [file...] [--check]` is a lexical,
  idempotent formatter (comments and string literals preserved
  byte-for-byte; every example is fmt-clean). `pmd lsp` is an LSP
  server over stdio: diagnostics from assemble/verify (package
  imports resolved), document formatting, and Phase 8
  **completion** (keywords, capabilities, lanes, all opcodes,
  document and package functions, slots), **hover** (signatures,
  opcode docs), and **definition** (document, package entry files,
  slots, `use` lines).
- **Debugger**: `pmd debug <file>` pauses before main and reads
  scriptable stdin commands — `break <frame>` / `break fn <name>`,
  `step`, `next`, `finish`, `continue`, `slots`, `print %N`,
  `globals`, `where`, `quit` (EOF continues to completion);
  `pmd trace <file>` prints every frame as it executes.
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
Lambda run on the interpreter/host runtime),
built-in TLS (reverse-proxy samples provided), HTTP/2/WebSockets,
binary handler bodies, package version ranges or a hosted registry
service (registries are directories; exact pins only, one shared
function namespace), MCP HTTP transport, LSP rename/references/
incremental sync, a source-level debugger (frames are the unit; no
restart or reverse execution), Lambda binary/streaming payloads. AArch64 binaries are
executed under qemu-aarch64 in tests when available (FFI ones also
need an AArch64 dynamic linker); they have not yet run on physical
ARM hardware in this environment. File access is capability-gated
but not sandboxed to a directory. See `SPEC.md`. Phase 9 (v0.9.0 — not 1.0.0 yet: no built-in TLS,
no generic closure/result signatures, no hosted registry, AArch64
not yet run on physical hardware in this environment) is a complete
language + toolchain core to build on, not yet a full replacement
for a mature toolchain.

- **Release packaging (Phase 9)**: `scripts/package-release.sh`
  builds `dist/pmd-<version>-linux-x86_64.tar.gz`,
  `dist/pmd-<version>-linux-aarch64.tar.gz` (musl, static),
  `dist/pmd_<version>_amd64.deb`, and `dist/SHA256SUMS`;
  `./install.sh` installs from an unpacked tarball, a local tarball
  (`PMD_TARBALL=...`), or GitHub Releases (`PMD_DOWNLOAD=1`,
  PMD-Lang/pmd). CI (`.github/workflows/ci.yml`) runs
  `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  and `cargo test` on Ubuntu, plus an AArch64 build check.

## Roadmap

Beyond Phase 9: generic closure/result signatures, a freeing
allocator for AOT, AVX2 dispatch where available, package version
ranges and a hosted registry, LSP rename/references, MCP HTTP
transport, Lambda streaming/binary payloads and real-AWS
verification, HTTP/2 and WebSockets, built-in TLS.

---

# Pmd — Lõi Clean-Room (Giai đoạn 9, v0.9.0)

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

# Package (dependency path / registry / git + lockfile checksum)
./target/release/pmd install examples/packages/app
./target/release/pmd install examples/packages/app --locked
./target/release/pmd run examples/packages/app/src/main.pds
./target/release/pmd install examples/packages/registry-app   # strlib từ examples/registry
./target/release/pmd run examples/packages/registry-app/src/main.pds
# publish một version package vào thư mục registry:
# ./target/release/pmd publish mylib --registry examples/registry

# Formatter / LSP / MCP / debugger
./target/release/pmd fmt examples/functions.pds --check
./target/release/pmd lsp                # LSP qua stdio (diagnostics, fmt, completion, hover, definition)
./target/release/pmd mcp                # MCP server qua stdio (tools, resources, prompts)
./target/release/pmd debug examples/functions.pds   # debugger theo frame (lệnh stdin, script được)
./target/release/pmd trace examples/functions.pds   # in mọi frame khi chạy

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
`pmd.lock` đã commit, và `registry-app` phụ thuộc `strlib` từ
registry local), `registry/` (thư mục registry giai đoạn 8:
`index.toml` + payload đã publish), và `lambda/` (bootstrap +
handler cho AWS Lambda custom runtime).

## Trạng thái — Giai đoạn 9 (v0.9.0)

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
  146,5 ms, native 46,4 ms (3,2x); fib(27) đệ quy — 435,6 ms so với
  15,0 ms (29,0x); JSON parse/get/stringify x200k — 501,6 ms so với
  180,4 ms (2,8x); chuỗi concat/slice x200k — 105,1 ms so với 9,8 ms
  (10,7x). Giai đoạn 9 sửa điểm yếu vector bằng codegen SIMD (SSE2
  x86_64, NEON AArch64) và heap huge-page (`MADV_HUGEPAGE`, best
  effort — kernel tắt THP hoàn toàn thì chi phí page fault quay
  lại); `reduce_sum` đóng gói có tái kết hợp tổng nên bit cuối có
  thể khác interpreter với dữ liệu không nguyên. Encoding NEON đã
  kiểm chứng bằng disassembly trong môi trường này (không có
  qemu-aarch64); test sẽ chạy dưới qemu khi có sẵn.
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
  `path`, trả về text kèm structured content — cùng **resources**
  giai đoạn 8 (`pmd://spec`, `pmd://readme`, `pmd://opcodes`,
  `pmd://examples/*` qua `resources/list` / `resources/read` /
  `resources/templates/list`) và **prompts** (`write-program`,
  `review-program`, `explain-program`, `fix-program`). Lỗi của tool
  là result `isError`; lỗi giao thức là JSON-RPC error chuẩn
  (resource không tồn tại: `-32002`).
- **Package manager**: dependency khai báo trong `pmd.toml` mục
  `[dependencies]` lấy từ đường dẫn local
  (`mathlib = { path = "../mathlib" }`), **registry**
  (`strlib = { version = "0.1.0" }` — pin version chính xác, thư mục
  registry khai báo bằng `registry = "..."` trong manifest hoặc
  `$PMD_REGISTRY`), hoặc **git**
  (`gitlib = { git = "file:///srv/gitlib.git", rev = "main" }`, clone
  bằng git hệ thống), import bằng `use mathlib`. Registry là một thư
  mục thường: `index.toml` (tên/version/checksum SHA-256/đường dẫn
  payload cho từng version đã publish) và payload dưới
  `packages/<name>/<version>/`; `pmd publish --registry <dir>` publish
  bất biến (không ghi đè version đã có). `pmd install` tải package
  git/registry vào `.pmd/packages/` (kiểm chứng checksum payload với
  index, chặn path traversal ở index/entry) và ghi `pmd.lock` (tên,
  version, path, source — `path+…`, `git+<url>#<commit>`,
  `registry+<name>@<version>` — và checksum; gồm dependency
  transitive, phát hiện cycle và xung đột). `pmd install --locked`
  kiểm chứng checksum mà không làm mới (sửa tay bị báo lỗi; thiếu bản
  copy thì tải lại đúng commit/version đã khóa), và chương trình có
  import kiểm chứng lockfile sẵn có trước khi chạy.
- **Formatter + LSP**: `pmd fmt [file...] [--check]` là formatter
  lexical, idempotent (giữ nguyên comment và chuỗi byte-for-byte; mọi
  ví dụ đều fmt-clean). `pmd lsp` là LSP server qua stdio:
  diagnostics từ assemble/verify (resolve cả import package), format
  tài liệu, và giai đoạn 8 thêm **completion** (keyword, capability,
  lane, toàn bộ opcode, hàm trong file và trong package, slot),
  **hover** (chữ ký hàm, tài liệu opcode), **definition** (trong
  file, file entry của package, slot, dòng `use`).
- **Debugger**: `pmd debug <file>` dừng trước main và đọc lệnh từ
  stdin, script được — `break <frame>` / `break fn <name>`, `step`,
  `next`, `finish`, `continue`, `slots`, `print %N`, `globals`,
  `where`, `quit` (EOF thì chạy tiếp đến hết); `pmd trace <file>` in
  mọi frame khi thực thi.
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
chạy bằng interpreter/host runtime), TLS tích
hợp (có mẫu reverse proxy), HTTP/2/WebSocket, body nhị phân cho
handler, version range cho package hay dịch vụ registry hosted
(registry là thư mục; chỉ pin chính xác, dùng chung một namespace
hàm), MCP HTTP transport, LSP rename/references/incremental sync,
debugger theo dòng nguồn (đơn vị là frame; không restart/chạy
ngược), payload nhị phân/streaming cho Lambda. Binary AArch64 chạy dưới qemu-aarch64 trong
test khi có sẵn (bản FFI còn cần dynamic linker AArch64); chưa chạy
trên phần cứng ARM vật lý trong môi trường này. Truy cập file được
kiểm soát bằng capability nhưng chưa sandbox theo thư mục. Xem
`SPEC.md`. Giai đoạn 9 (v0.9.0 — chưa phải 1.0.0: chưa TLS tích hợp,
chưa chữ ký closure/result tổng quát, chưa registry hosted, AArch64
chưa chạy trên phần cứng thật trong môi trường này) là lõi ngôn ngữ
+ toolchain hoàn chỉnh để phát triển tiếp, chưa thay thế hoàn toàn
một toolchain trưởng thành. Đóng gói phát hành:
`scripts/package-release.sh` tạo tarball linux-x86_64/aarch64 (musl
tĩnh), gói .deb amd64 và SHA256SUMS trong `dist/`; `./install.sh`
cài từ tarball local hoặc GitHub Releases (PMD-Lang/pmd); CI chạy
fmt/clippy/test trên Ubuntu.

## Lộ trình

Sau giai đoạn 9: chữ ký closure/result tổng quát, allocator có giải
phóng cho AOT, dispatch AVX2 khi có, version range cho package và
registry hosted, LSP rename/references, MCP HTTP transport, payload
streaming/nhị phân cho Lambda và kiểm chứng trên AWS thật, HTTP/2,
WebSocket và TLS tích hợp.
