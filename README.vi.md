# Pmd — Tiếng Việt

![Pmd](assets/pmd-mark.svg)

Pmd là ngôn ngữ lập trình nhị phân frame cố định cho AI agent, được thiết kế và viết mới hoàn toàn từ đầu. Chương trình là đồ thị các frame lệnh 16 byte; verifier tĩnh kiểm tra thứ tự SSA, giới hạn, lane kiểu, chữ ký hàm, giới hạn gọi hàm và capability trước khi chạy.

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## Cài đặt

Từ tarball phát hành, gói .deb, hoặc biên dịch từ mã nguồn bằng Cargo (không dùng crate ngoài).

```sh
# release tarball / .deb: see GitHub Releases (PMD-Lang/pmd)
./install.sh            # from an unpacked tarball (default prefix ~/.local)
cargo build --release   # or build from source
```

## Chạy thử

```sh
./target/release/pmd new myapp
./target/release/pmd run examples/functions.pds
./target/release/pmd build examples/functions.pds --target x86_64 -o functions
./functions
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/
./target/release/pmd mcp                # MCP server over stdio
cargo test
```

## Tính năng

- 112 opcode, verifier, assembler (.pds), interpreter, decompiler
- Biên dịch AOT native cho Linux x86_64 và AArch64 (đủ 112 opcode, codegen vector SIMD)
- Pmd Web: HTTP server HTTP/1.1 với handler viết bằng chính Pmd (keep-alive, chunked, gzip)
- Package manager: dependency path, registry thư mục và git, kèm lockfile checksum
- MCP server (tools/resources/prompts), LSP (completion/hover/definition), debugger theo frame
- AWS Lambda custom runtime

## Trạng thái

Phiên bản 0.9.0 (Giai đoạn 9). Đặc tả đầy đủ ở SPEC.md (tiếng Anh); trang này là bản tóm tắt.

## Giới hạn đã biết

Chưa có TLS tích hợp (dùng reverse proxy), chưa HTTP/2/WebSocket, closure chữ ký cố định fn(i64) -> i64, package chỉ pin version chính xác, registry là thư mục (chưa có dịch vụ hosted).

Tài liệu đầy đủ: SPEC.md và README.md ở thư mục gốc repo.
