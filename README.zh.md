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
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## 主要特性

- 112 个操作码，统一的固定帧格式（`.pd`, 二进制格式版本 1.2），运行前完成验证
- 原生 AOT 编译器，完整覆盖 Linux x86_64 与 AArch64，支持 SIMD 向量代码生成
- Pmd Web：HTTP/1.1 服务器，处理程序用 Pmd 本身编写
- AWS Lambda 自定义运行时、包管理器、MCP 与 LSP 服务器、格式化工具和帧级调试器
- **AI 代理扩展** — Claude Code 插件 + 自托管 marketplace（`claude plugin marketplace add PMD-Lang/pmd`）、Codex 插件/技能、Cursor 规则、VS Code 扩展（`.vsix`，含 LSP 客户端与 MCP 提供程序）、Gemini CLI 扩展、Cline 规则，以及可移植技能 `skills/pmd/`；MCP 配置始终为 `command: "pmd"` + `args: ["mcp"]`，工具带 annotations 区分只读分析与执行。指南：`docs/AGENT_EXTENSIONS.md`。
- 无外部 crate，仅需 Cargo 即可构建
- **扩展 SIMD 算子融合** — 原生 x86_64 融合向量链现在涵盖最多三个串联的 f64 binop，可带可选的 cmp/select_zero 过滤器，以 reduce_sum 或存储的向量结尾，外加裸 filter-reduce 和单 binop map-reduce；独立的 vec cmp/select/select_zero 发出 AVX2（SSE2/标量回退不变，width cap 仍强制 SSE2，fusion=off 禁用链融合且结果完全相同）。无新操作码（116），二进制格式 1.2 不变，MCP 仍为 20 个工具，246 个测试。AArch64 NEON 发射与解释器不变；packed reduce_sum 仍像以前一样重结合。
- **线性扫描寄存器分配** — 原生 x86_64 AOT 通过 SSA 活跃区间线性扫描将标量 i64/bool/f64 分配到 r8..r11；帧槽仍是溢出位置，区间在调用/合并/循环边界结束，`PMD_REGALLOC=off` 恢复纯帧槽发射。AArch64 与解释器不变。无新操作码 (116)，二进制格式 1.2 不变，MCP 仍 20 个工具，251 个测试。
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **形式健全性验证** — 由 21 个 i64/bool 核心操作码组成的片段携带类型推导证明对象，独立检查器会从程序重新推导；伪造、修改、重新封印或属于其他程序的证明都会被拒绝。定理 `core-soundness/1`：参考语义求值永不卡住——它正常完成，或以定义好的错误（溢出、除以零、调用深度、调用预算）在 `(call_budget + 1) * frames` 步内结束。要求定义性/支配性；其余 95 个操作码、原生 AOT 代码生成和主机内存安全明确不在范围内（`docs/FORMAL.md`）。通过 `pmd formal`、MCP `formal` 工具和证书中的 `formalEvidence` 提供。无新操作码（116），二进制格式 1.2 不变，MCP 增至 22 个工具，273 个测试。
- **列式执行** — 主机端类型化列引擎将行式数据（JSON 对象数组、`sqlite_query` 的形状，或程序的 arena/owned 缓冲区）转换为带有效性位图和逐块 zone-map 元数据的 f64/i64/bool/字典编码字符串列；一个比较过滤器加一个 `count`/`sum`/`min`/`max`/`avg` 聚合以 1024 行批次运行并跳过块，通过 `pmd columnar` 和 MCP `columnar` 工具使用。null 永不匹配过滤器且被聚合跳过；求和与行扫描逐位相同；`PMD_COLUMNAR=off` 即该行回退。转换需要真实时间：100 万行时对新数据的单个查询输给行扫描（首查比率约 0.19x），约 5 次重复查询后回本。无新操作码（116），二进制格式 1.2 不变，MCP 增至 21 个工具，265 个测试。
- **ZoneMap 块跳过** — 解释器为 arena/owned `vec<f64>` 缓冲区缓存每块 min/max 元数据（按所有权 generation），跳过可证明不匹配 cmp+select_zero+reduce_sum 或 cmp+reduce_count 模式的块；结果逐位相同，`PMD_ZONEMAP=off` 可禁用，`pmd zonemap` 报告元数据。另有 glibc 动态 Linux 构建与 musl 静态构建并行（musl 无法 dlopen，解释器 SQLite/FFI/TLS 需要 glibc/.deb），并修复原生编译器空 main panic。无新操作码（116），二进制格式 1.2 不变，MCP 仍为 20 个工具，258 个测试。

**基准测试与 AI 支持：**相同工作负载在 11 种语言中测量（Pmd 解释器/原生、Rust、Go、C、C++、Java、Zig、Node、Deno、Bun、Python；5 次取最佳含启动，启动行 20 次取最佳，输出已交叉核对一致；完整方法、表格与限制见 `benchmarks/RESULTS.md`，可用 `python3 benchmarks/bench.py` 复现）。本次运行在另一台更繁忙的共享主机（AMD EPYC 9D64）上，绝对数字不能与  记录直接比较；`benchmarks/RESULTS.md` 还记录了同一会话内的优化前后测量。小于 ~20% 的差异视为平局。Pmd 原生在 vector（7.5 ms）、启动（0.6 ms）和数组扫描（1.3 ms）最快，文件写入+读取与 Zig 平局（93.6 对 94.0 ms）；fib（8.0 ms）输给 C/C++/Zig/Rust/Go，胜 Bun/Java/Node/Deno/Python；字符串（18.8 ms）输给 Go/C/Zig/Bun，胜 Rust/C++/Java/Node/Deno/Python；JSON（201.5 ms）胜 Go/Zig/Java/Node/Deno/Python，输给 Bun 和手写的 Rust/C/C++ 解析器（不可比——见 RESULTS.md）；arrays（7.1 ms）输给 Rust/Go/C/Zig。单条 keep-alive 连接 HTTP：Pmd `/api/hello` 4964 req/s 对 Go `net/http` 4893（`/health` 5790 对 4996，`/` 3713 对 4649）。验证器在 171.4 ms 内检查了 100k 帧程序。MCP 服务器提供 **22 个工具** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`)，带结构化诊断（稳定错误码、帧/行位置、修复提示），以及 `llms.txt`、`llms-full.txt`、`AGENTS.md` 和可运行的 `examples/agent/` 程序，供 AI 代理使用。

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) | 548.4 | 8.0 | 3.1 | 5.4 | 2.1 | 2.1 | 57.0 | 2.2 | 115.9 | 49.5 | 18.3 | 77.4 |
| strings x200k | 105.8 | 18.8 | 31.5 | 10.4 | 8.8 | 19.8 | 127.5 | 10.0 | 133.1 | 52.1 | 17.3 | 138.1 |
| json x200k | 294.1 | 201.5 | 77.9 | 1271.4 | 93.9 | 111.1 | 379.9 | 1197.1 | 351.1 | 211.1 | 115.9 | 1542.1 |
| vector 1M f64 x10 | 229.1 | 7.5 | 14.9 | 28.2 | 23.9 | 28.6 | 119.6 | 13.0 | 148.0 | 71.4 | 37.5 | 1726.2 |
| arrays create/set/get x200k | 79.5 | 7.1 | 2.5 | 5.8 | 5.3 | 9.1 | 79.3 | 3.7 | 139.8 | 61.1 | 31.5 | 108.8 |
| arrays scan x100k | 21.9 | 1.3 | 2.1 | 4.5 | 2.4 | 3.9 | 51.1 | 2.2 | 111.0 | 36.2 | 12.7 | 49.3 |
| file write+read 44B x2000 | 111.5 | 93.6 | 101.2 | 141.3 | 106.5 | 100.6 | 231.1 | 94.0 | 217.3 | 149.3 | 97.6 | 197.0 |
| startup | 2.7 | 0.6 | 2.0 | 3.6 | 1.5 | 1.5 | 47.2 | 1.3 | 110.2 | 30.9 | 9.6 | 33.3 |

## 版本历史

| 版本 | 主要变化 |
|---|---|
| 1.0.28 | Cross-platform distribution: Windows x86_64 zip + macOS arm64/x86_64 tarballs in every release, Homebrew tap, Scoop bucket, install.ps1 with checksum verification, prepared winget/Chocolatey/AUR/Snap/nixpkgs manifests; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.27 | AI agent extensions: portable skill, Claude Code plugin + self-hosted marketplace, Codex plugin/skill, Cursor rules, VS Code extension (.vsix with LSP client + MCP provider), Gemini CLI extension, Cline rules; MCP tool annotations (read-only analysis vs destructive/open-world execution), pmd new scaffolds AGENTS.md + .mcp.json, MCP config samples fixed to command "pmd" + args ["mcp"]; 301 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.26 | Correctness fixes: repair capability policy reads declared caps from the assembled program (cap whitespace variants cannot bypass --deny), native frame stack sized from declared call depth (deep recursion with many locals no longer segfaults), MCP run keeps partial stdout, JSON -0 keeps its sign, arena seq_mod validation, suggest-only number-to-path/SQL conversions, packaged-asset audit with LICENSE-APACHE and 644/755 permissions; 293 tests, MCP 22 tools, 116 opcodes, binary format 1.2. |
| 1.0.25 | Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 285 tests. |
| 1.0.24 | Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests. |
| 1.0.23 | Formal soundness verification: 21-opcode i64/bool core fragment with typing-derivation proof objects re-validated by an independent checker (never-stuck theorem, defined errors only, step bound, explicit TCB; pmd formal + MCP formal + certificate formalEvidence); other 95 opcodes/native AOT/host memory safety explicitly not covered; no new opcodes, binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests. |
| 1.0.22 | Columnar execution: host typed-column engine over JSON/SQLite rows and arena buffers (f64/i64/bool/dictionary strings, validity bitmaps, zone-map block skipping, batched filter+aggregate, bit-identical sums, PMD_COLUMNAR=off row fallback; conversion cost and ~5-query break-even at 1M rows measured); no new opcodes, binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests. |
| 1.0.21 | ZoneMap block skipping (interpreter min/max metadata, generation-keyed, bit-identical, PMD_ZONEMAP=off); glibc dynamic Linux build + .deb Depends (musl dlopen limitation documented); empty-main AOT panic fix; no new opcodes, binary format 1.2 unchanged, MCP 20 tools, 258 tests. |
| 1.0.20 | Linear-scan register allocation (native x86_64, r8..r11, PMD_REGALLOC=off fallback); MCP 20, 251. |
| 1.0.19 | 扩展 SIMD 算子融合：原生 x86_64 融合链最多三个 binop，可带可选 cmp/select_zero 过滤器，以 reduce_sum 或向量结果结尾，裸 filter-reduce、map-reduce、独立 AVX2 cmp/select/select_zero；修复融合尾部 -0.0；无新操作码，二进制格式 1.2 不变，MCP 20 个工具，246 个测试。 |
| 1.0.18 | 自有 `vec<f64>` 缓冲区的版本化内存所有权（`own`/`own_snapshot`/`own_mutate`，代次令牌静态验证，运行时代次检查始终启用；仅限主代码，无新操作码，二进制格式 1.2 不变，`pmd ownership`）；MCP 增至 20 个工具。 |
| 1.0.17 | 硬件调度提示（`schedule` 指令、`--schedule`、`PMD_SCHEDULE`；仅为建议，结果逐位一致，二进制格式 1.2 不变）与自动硬件调优（`pmd autotune`，候选经验证，按 CPU 缓存）；MCP 增至 19 个工具。 |
| 1.0.16 | 差分测试引擎（`pmd difftest`，10,000 个带种子的程序与 oracle 对照 + 原生子集）、证明证书中的静态边界证据（常量 + 区间分析）、可选的逐指令遥测（`pmd telemetry`）；MCP 增至 18 个工具。 |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Windows 修复（PE SIB 编码、通过 winsqlite3.dll 使用 SQLite）、`.well-known` 静态服务、解释器/原生性能。 |
| 1.0.13 | 证明包：干净源码构建、由 Pmd 提供网站服务、Pmd + SQLite API、已记录的 HTTP 负载测试；修复 macOS/Windows CI。 |
| 1.0.12 | 原生性能：x86_64 代码生成与字符串/JSON 操作内联；同会话测量中 fib、字符串、JSON 与小数组均更快。 |
| 1.0.11 | AI 智能体基准测试框架（50 个任务）、公平的 vector 基准与定位文档。 |
| 1.0.10 | 跨平台修复：测试中按平台选择 FFI 库、生成的 `.pds` 中转义 Windows 路径、文档版本标签。 |
| 1.0.9 | 修复 macOS HTTP（阻塞套接字）；Windows 上的 FFI；Windows 版 Lambda `bootstrap.cmd`。 |
| 1.0.8 | CI 修复：ARM/macOS/Windows 上 clippy 无警告（x86_64-Linux 测试辅助代码加 cfg 门控）。 |
| 1.0.7 | Windows/macOS 后端（59 opcode 核心）、SQLite opcode（共 116 个）、WebSocket echo、TLS 终止。 |
| | vector/JSON/小数组性能：AVX2 分发与循环融合、JSON 字符串零拷贝、数组原地更新。 |
|  | 11 种语言基准与 HTTP 对比 Go；修复文件 I/O、数组扫描与 fib 性能。 |
| 1.0.4 | 证明证书（`certify`/`verify-cert`）与确定性 record/replay；MCP 增至 16 个工具。 |
| 1.0.3 | 智能体分析工具：`repair`、`audit`、`diff`、`budget`（CLI + MCP）。 |

每个版本的完整详情见 [CHANGELOG.md](./CHANGELOG.md)。

## 安装

从 [GitHub Releases](https://github.com/PMD-Lang/pmd/releases) 下载 Pmd 1.0.28：Linux x86_64 与 AArch64 的 tar 包，或 Debian 软件包，并用 `SHA256SUMS` 校验。

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

Windows/macOS: `pmd-1.0.28-windows-x86_64.zip`,
`pmd-1.0.28-macos-arm64.tar.gz`, `pmd-1.0.28-macos-x86_64.tar.gz`;
`brew install PMD-Lang/pmd/pmd` (macOS/Linux),
`scoop bucket add pmd https://github.com/PMD-Lang/scoop-pmd` +
`scoop install pmd` (Windows). Details: docs/DISTRIBUTION.md.


当前稳定版本为 1.0.28。完整规范见 [SPEC.md](SPEC.md)（英文）；本页为摘要。

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
