# Pmd — 中文

![Pmd](assets/pmd-mark.svg)

Pmd 是一种面向 AI 智能体的定长帧二进制编程语言，从零设计与实现。程序由 16 字节指令帧组成的图构成；静态验证器在执行前检查 SSA 顺序、边界、类型通道、函数签名、调用限制与能力授权。

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## 安装

可从发布 tarball、.deb 包安装，或使用 Cargo 从源码构建（无外部 crate）。

```sh
# release tarball / .deb: see GitHub Releases (PMD-Lang/pmd)
./install.sh            # from an unpacked tarball (default prefix ~/.local)
cargo build --release   # or build from source
```

## 快速开始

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

## 功能

- 112 条操作码、验证器、汇编器 (.pds)、解释器、反编译器
- 面向 Linux x86_64 与 AArch64 的 AOT 原生编译器（全部 112 条操作码，SIMD 向量代码生成）
- Pmd Web：处理程序用 Pmd 本身编写的 HTTP/1.1 服务器（keep-alive、分块、gzip）
- 包管理器：路径、注册表目录与 git 依赖，带校验和锁文件
- MCP 服务器（tools/resources/prompts）、LSP（补全/悬停/定义）、帧调试器
- AWS Lambda 自定义运行时

## 状态

版本 0.9.0（第 9 阶段）。完整规范见 SPEC.md（英文）；本页为摘要。

## 已知限制

无内置 TLS（请使用反向代理），无 HTTP/2/WebSocket，闭包签名固定为 fn(i64) -> i64，包版本为精确锁定，注册表为目录（尚无托管服务）。

完整文档：仓库根目录的 SPEC.md 与 README.md。

注：本文为机器翻译摘要，尚未经母语者审校。
