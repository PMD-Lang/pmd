# Pmd — Clean-Room Core (Phase 3)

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
./target/release/pmd check examples/functions.pds
./target/release/pmd run examples/functions.pds
./target/release/pmd run examples/json.pds
./target/release/pmd build examples/functions.pds -o functions.pd
./target/release/pmd run functions.pd
./target/release/pmd build examples/functions.pds --target x86_64 -o functions
./functions
./target/release/pmd build examples/functions.pds --target aarch64 -o functions_arm
./target/release/pmd inspect functions.pd
./target/release/pmd decompile functions.pd
cargo test
```

Examples: `hello` / `loop` (Phase 1 dataflow), `functions` (recursion
and mutual recursion), `strings`, `arrays`, `json`, `stdlib` (seeded
random + time), `file_io` (capability-gated file read/write).

## Status — Phase 3

Working today: original `.pd` binary format v1.1 (Phase 1 v1.0 files
still decode and run), 94 opcodes, verifier, assembler, interpreter,
functions with up to 8 typed parameters and bounded recursion
(`limit call_depth` / `limit call_budget`), strings/bytes, bounded
copy-on-write arrays, JSON parse/stringify, time, seeded deterministic
random, capability-gated file I/O, counted loops, forward jumps, vector
dataflow, CLI (`new`, `check`, `build`, `run`, `inspect`, `decompile`;
decompile output re-assembles), and AOT native compilation:
`pmd build --target x86_64|aarch64` emits a static ELF64 Linux
executable (no dynamic linker, no libc) for the numeric core subset —
48 of 94 opcodes: constants, arithmetic/comparison/select, arena load
and reductions, vector dataflow, arrays, functions/recursion, counted
loops, forward jumps, `assert_finite`, and `print_f`/`print_i`/
`print_bool`, with the same call/step limits and deterministic runtime
errors as the interpreter. The default `pmd build` target stays `.pd`
bytecode.

Not yet: AOT for strings/bytes/JSON/file/time/random (those opcodes
fail AOT compilation with a clear error and still run in the
interpreter), HTTP/web framework, FFI, closures or globals, package
manager, MCP server. The AArch64 backend's ELF output is validated in
tests but has not yet been executed on ARM hardware in this
environment. File access is capability-gated but not sandboxed to a
directory. Those are the next phases; see `SPEC.md`. Phase 3 is a
language core to build on, not yet a full replacement for a mature
toolchain.

## Roadmap

1. Phase 4 — HTTP stdlib and Pmd Web on this core.
2. Phase 5 — MCP server, package manager, formatter/LSP, Lambda runtime.

---

# Pmd — Lõi Clean-Room (Giai đoạn 3)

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
./target/release/pmd check examples/functions.pds
./target/release/pmd run examples/functions.pds
./target/release/pmd run examples/json.pds
./target/release/pmd build examples/functions.pds -o functions.pd
./target/release/pmd run functions.pd
./target/release/pmd build examples/functions.pds --target x86_64 -o functions
./functions
./target/release/pmd build examples/functions.pds --target aarch64 -o functions_arm
cargo test
```

Ví dụ: `hello` / `loop` (dataflow giai đoạn 1), `functions` (đệ quy và
đệ quy lẫn nhau), `strings`, `arrays`, `json`, `stdlib` (random có seed
xác định + thời gian), `file_io` (đọc/ghi file theo capability).

## Trạng thái — Giai đoạn 3

Đã chạy được: format nhị phân `.pd` v1.1 tự thiết kế (file v1.0 của giai
đoạn 1 vẫn đọc và chạy được), 94 opcode, verifier, assembler,
interpreter, hàm tối đa 8 tham số có kiểu và đệ quy có giới hạn
(`limit call_depth` / `limit call_budget`), chuỗi/bytes, mảng có giới
hạn kiểu copy-on-write, JSON parse/stringify, thời gian, random xác
định theo seed, đọc/ghi file theo capability, vòng lặp có giới hạn,
nhảy có điều kiện, xử lý vector, CLI đầy đủ lệnh cơ bản (decompile ra
mã assemble lại được), và biên dịch AOT native:
`pmd build --target x86_64|aarch64` sinh executable ELF64 Linux tĩnh
(không dynamic linker, không libc) cho tập lõi số học — 48/94 opcode:
hằng số, số học/so sánh/select, load arena và reduce, xử lý vector,
mảng, hàm/đệ quy, vòng lặp đếm, nhảy tiến, `assert_finite`, và
`print_f`/`print_i`/`print_bool`, với cùng giới hạn gọi hàm/bước chạy
và lỗi runtime xác định như interpreter. Target mặc định của
`pmd build` vẫn là bytecode `.pd`.

Chưa có: AOT cho chuỗi/bytes/JSON/file/time/random (các opcode đó báo
lỗi rõ ràng khi build AOT và vẫn chạy bằng interpreter), HTTP/web
framework, FFI, closure/biến toàn cục, package manager, MCP server.
Backend AArch64 đã được kiểm chứng cấu trúc ELF trong test nhưng chưa
chạy trên phần cứng ARM trong môi trường này. Truy cập file được kiểm
soát bằng capability nhưng chưa sandbox theo thư mục. Đó là các giai
đoạn tiếp theo, xem `SPEC.md`. Giai đoạn 3 là lõi ngôn ngữ để phát
triển tiếp, chưa thay thế hoàn toàn một toolchain trưởng thành.
