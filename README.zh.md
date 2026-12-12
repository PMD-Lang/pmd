[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — 面向 AI 智能体的 128 位二进制编程语言

**Pmd 是为 AI 智能体编写、验证和运行而设计的二进制编程语言。** 程序是由固定 16 字节指令帧组成的图。静态验证器在运行前检查结构、边界、类型、调用限制和能力授权；符号汇编形式（`.pds`）使程序对人类和智能体都易于阅读。

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.2](https://img.shields.io/badge/Version-1.0.2-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## 主要特性

- 112 个操作码，统一的固定帧格式（`.pd` v1.2），运行前完成验证
- 原生 AOT 编译器，完整覆盖 Linux x86_64 与 AArch64，支持 SIMD 向量代码生成
- Pmd Web：HTTP/1.1 服务器，处理程序用 Pmd 本身编写
- AWS Lambda 自定义运行时、包管理器、MCP 与 LSP 服务器、格式化工具和帧级调试器
- 无外部 crate，仅需 Cargo 即可构建

**Pmd 1.0.2——基准测试与 AI 支持：**实测原生代码与解释器对比（5 次运行取最佳，含启动时间；完整方法与局限见 `benchmarks/RESULTS.md`，可用 `python3 benchmarks/bench.py` 复现）：fib(27) **22.4x**、字符串 **10.7x**、JSON **2.1x**、向量 **1.8x**，而原生代码在文件 I/O 上**落败**（**0.4x**）；Pmd Web 的 `/api/hello` 达到 **2,948 req/s**，验证器在 **246 ms** 内检查了 100k 帧程序。MCP 服务器现提供 **8 个工具**（`check`、`run`、`inspect`、`fmt`、`decompile`、`new`、`benchmark`、`explain`），带结构化诊断（稳定的错误代码、帧/行位置、修复提示），另有 `llms.txt`、`llms-full.txt`、`AGENTS.md` 以及可运行的 `examples/agent/` 示例，供 AI 智能体使用。

## 安装

从 [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) 下载 Pmd 1.0.2：Linux x86_64 与 AArch64 的 tar 包，或 Debian 软件包，并用 `SHA256SUMS` 校验。

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

当前稳定版本为 1.0.2。完整规范见 [SPEC.md](SPEC.md)（英文）；本页为摘要。

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
