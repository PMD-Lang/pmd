# Pmd — Clean-Room Core (Phase 1)

A fixed-frame binary programming language for AI agents, designed and
implemented from scratch.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

Programs are graphs of 16-byte instruction frames. A static verifier
checks SSA order, bounds, type lanes, and capability grants before any
execution; a symbolic assembler (`.pds`) makes programs readable for
humans and agents alike.

## Quick start

```sh
cargo build --release
./target/release/pmd new myapp
./target/release/pmd check examples/hello.pds
./target/release/pmd run examples/hello.pds
./target/release/pmd build examples/hello.pds -o hello.pd
./target/release/pmd run hello.pd
./target/release/pmd inspect hello.pd
./target/release/pmd decompile hello.pd
cargo test
```

## Status — Phase 1 MVP

Working today: original `.pd` binary format, 29 opcodes, verifier,
assembler, interpreter, counted loops, forward jumps, vector dataflow,
capability-gated printing, CLI (`new`, `check`, `build`, `run`,
`inspect`, `decompile`).

Not yet: AOT native compilation, HTTP/web framework, strings, FFI,
package manager, MCP server. Those are the next phases; see `SPEC.md`.
Phase 1 is a core to build on, not yet a full replacement for a mature
toolchain.

## Roadmap

1. Phase 2 — functions/recursion, strings/bytes, stdlib (JSON, time,
   random, capability-gated file I/O).
2. Phase 3 — AOT for x86_64 and AArch64 (Graviton).
3. Phase 4 — HTTP stdlib and Pmd Web on this core.
4. Phase 5 — MCP server, package manager, formatter/LSP, Lambda runtime.

---

# Pmd — Lõi Clean-Room (Giai đoạn 1)

Ngôn ngữ lập trình nhị phân frame cố định cho AI agent, được thiết kế và
viết mới hoàn toàn từ đầu.

Bản quyền (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

Chương trình là đồ thị các frame lệnh 16 byte. Verifier tĩnh kiểm tra thứ
tự SSA, giới hạn, kiểu dữ liệu và quyền capability trước khi chạy;
assembler tượng trưng (`.pds`) giúp người và AI cùng đọc được chương trình.

## Chạy thử

```sh
cargo build --release
./target/release/pmd new myapp
./target/release/pmd check examples/hello.pds
./target/release/pmd run examples/hello.pds
./target/release/pmd build examples/hello.pds -o hello.pd
./target/release/pmd run hello.pd
cargo test
```

## Trạng thái — MVP giai đoạn 1

Đã chạy được: format nhị phân `.pd` tự thiết kế, 29 opcode, verifier,
assembler, interpreter, vòng lặp có giới hạn, nhảy có điều kiện, xử lý
vector, in kết quả theo capability, CLI đầy đủ lệnh cơ bản.

Chưa có: biên dịch AOT, HTTP/web framework, chuỗi ký tự, FFI, package
manager, MCP server. Đó là các giai đoạn tiếp theo, xem `SPEC.md`.
Giai đoạn 1 là lõi để phát triển tiếp, chưa thay thế hoàn toàn một
toolchain trưởng thành.
