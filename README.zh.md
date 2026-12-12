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
[![Version: 1.0.4](https://img.shields.io/badge/Version-1.0.4-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## 主要特性

- 112 个操作码，统一的固定帧格式（`.pd` v1.2），运行前完成验证
- 原生 AOT 编译器，完整覆盖 Linux x86_64 与 AArch64，支持 SIMD 向量代码生成
- Pmd Web：HTTP/1.1 服务器，处理程序用 Pmd 本身编写
- AWS Lambda 自定义运行时、包管理器、MCP 与 LSP 服务器、格式化工具和帧级调试器
- 无外部 crate，仅需 Cargo 即可构建

**基准测试与 AI 支持：**实测原生代码与解释器对比（5 次运行取最佳，含启动时间；完整方法与局限见 `benchmarks/RESULTS.md`，可用 `python3 benchmarks/bench.py` 复现）：fib(27) **22.4x**、字符串 **10.7x**、JSON **2.1x**、向量 **1.8x**，而原生代码在文件 I/O 上**落败**（**0.4x**）；Pmd Web 的 `/api/hello` 达到 **2,948 req/s**，验证器在 **246 ms** 内检查了 100k 帧程序。MCP 服务器现提供 **16 个工具**（`check`、`run`、`inspect`、`fmt`、`decompile`、`new`、`benchmark`、`explain`、`repair`、`audit`、`diff`、`budget`、`certify`、`verify_cert`、`record`、`replay`），带结构化诊断（稳定的错误代码、帧/行位置、修复提示），另有 `llms.txt`、`llms-full.txt`、`AGENTS.md` 以及可运行的 `examples/agent/` 示例，供 AI 智能体使用。

**Pmd 1.0.3——智能体分析工具：** `pmd repair` 将出错程序转化为结构化诊断和机器可读的补丁，自动应用安全修复（缺失能力声明、无歧义的操作码/能力名拼写错误）并循环至验证通过；`pmd audit` 报告声明与实际使用的能力及每个副作用点，并给出 allow/deny 策略判定供 CI 使用；`pmd diff` 用规范化 SHA-256 指纹（注释与 SSA 重命名不可见）比较两个程序，列出操作码/能力/签名变化与行为风险标记；`pmd budget` 估算执行帧数（折叠常量循环）、调用深度/次数与 arena 内存并与调用方预算比较。四者也都是 MCP 工具（共 12 个），支持 `--json` 与 CI 退出码，且从不执行被分析的程序。

**Pmd 1.0.4——证明证书与确定性重放：** `pmd certify` 为通过验证的程序签发 JSON 证明证书（`pmd-proof-certificate/1`），包含语义指纹、声明与实际使用的 capability、副作用点、调用限制和预算摘要，并以 SHA-256 摘要封存；`pmd verify-cert` 独立地重新验证程序并重算每个字段（无效时退出码为 1），因此证书无法为其他程序、更宽的 capability 或更高的限制背书。它不是密码学签名：任何人都能为真正以这些 capability 通过验证的程序签发证书。`pmd record` 在解释器中运行程序，按顺序记录每个 capability 副作用（时钟、随机、文件、FFI、打印）并以哈希链相连；`pmd replay` 回放记录的输出重新运行，不读取时钟或随机数、不触碰文件、不调用 FFI，出现任何偏离时退出码为 1。记录包含副作用返回的数据，应视为敏感信息。四者也都是 MCP 工具（`certify`、`verify_cert`、`record`、`replay`；共 16 个）。

## 安装

从 [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) 下载 Pmd 1.0.4：Linux x86_64 与 AArch64 的 tar 包，或 Debian 软件包，并用 `SHA256SUMS` 校验。

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

当前稳定版本为 1.0.4。完整规范见 [SPEC.md](SPEC.md)（英文）；本页为摘要。

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
