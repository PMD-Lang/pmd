# Pmd — Clean-Room Core (Phase 2)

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
./target/release/pmd inspect functions.pd
./target/release/pmd decompile functions.pd
cargo test
```

Examples: `hello` / `loop` (Phase 1 dataflow), `functions` (recursion
and mutual recursion), `strings`, `arrays`, `json`, `stdlib` (seeded
random + time), `file_io` (capability-gated file read/write).

## Status — Phase 2

Working today: original `.pd` binary format v1.1 (Phase 1 v1.0 files
still decode and run), 94 opcodes, verifier, assembler, interpreter,
functions with up to 8 typed parameters and bounded recursion
(`limit call_depth` / `limit call_budget`), strings/bytes, bounded
copy-on-write arrays, JSON parse/stringify, time, seeded deterministic
random, capability-gated file I/O, counted loops, forward jumps, vector
dataflow, CLI (`new`, `check`, `build`, `run`, `inspect`, `decompile`;
decompile output re-assembles).

Not yet: AOT native compilation, HTTP/web framework, FFI, closures or
globals, package manager, MCP server. File access is capability-gated
but not sandboxed to a directory. Those are the next phases; see
`SPEC.md`. Phase 2 is a language core to build on, not yet a full
replacement for a mature toolchain.

## Roadmap

1. Phase 3 — AOT for x86_64 and AArch64 (Graviton).
2. Phase 4 — HTTP stdlib and Pmd Web on this core.
3. Phase 5 — MCP server, package manager, formatter/LSP, Lambda runtime.

---

# Pmd — Lõi Clean-Room (Giai đoạn 2)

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
cargo test
```

Ví dụ: `hello` / `loop` (dataflow giai đoạn 1), `functions` (đệ quy và
đệ quy lẫn nhau), `strings`, `arrays`, `json`, `stdlib` (random có seed
xác định + thời gian), `file_io` (đọc/ghi file theo capability).

## Trạng thái — Giai đoạn 2

Đã chạy được: format nhị phân `.pd` v1.1 tự thiết kế (file v1.0 của giai
đoạn 1 vẫn đọc và chạy được), 94 opcode, verifier, assembler,
interpreter, hàm tối đa 8 tham số có kiểu và đệ quy có giới hạn
(`limit call_depth` / `limit call_budget`), chuỗi/bytes, mảng có giới
hạn kiểu copy-on-write, JSON parse/stringify, thời gian, random xác
định theo seed, đọc/ghi file theo capability, vòng lặp có giới hạn,
nhảy có điều kiện, xử lý vector, CLI đầy đủ lệnh cơ bản (decompile ra
mã assemble lại được).

Chưa có: biên dịch AOT, HTTP/web framework, FFI, closure/biến toàn cục,
package manager, MCP server. Truy cập file được kiểm soát bằng
capability nhưng chưa sandbox theo thư mục. Đó là các giai đoạn tiếp
theo, xem `SPEC.md`. Giai đoạn 2 là lõi ngôn ngữ để phát triển tiếp,
chưa thay thế hoàn toàn một toolchain trưởng thành.
