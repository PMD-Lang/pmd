# Pmd — 中文 (summary)

Pmd 是一种面向 AI 智能体的定长帧二进制编程语言，从零设计与实现。程序由 16 字节指令帧组成的图构成；静态验证器在执行前检查 SSA 顺序、边界、类型通道、函数签名、调用限制与能力授权。

## 安装

可从发布 tarball、.deb 包安装，或使用 Cargo 从源码构建（无外部 crate）。

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## 功能

- 112 条操作码、验证器、汇编器 (.pds)、解释器、反编译器
- 面向 Linux x86_64 与 AArch64 的 AOT 原生编译器（全部 112 条操作码，SIMD 向量代码生成）
- Pmd Web：处理程序用 Pmd 本身编写的 HTTP/1.1 服务器（keep-alive、分块、gzip）
- 包管理器：路径、注册表目录与 git 依赖，带校验和锁文件
- MCP 服务器（tools/resources/prompts）、LSP（补全/悬停/定义）、帧调试器
- AWS Lambda 自定义运行时

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**基准测试与 AI 支持：**实测原生代码与解释器对比（5 次运行取最佳，含启动时间；完整方法与局限见 `benchmarks/RESULTS.md`，可用 `python3 benchmarks/bench.py` 复现）：fib(27) **22.4x**、字符串 **10.7x**、JSON **2.1x**、向量 **1.8x**，而原生代码在文件 I/O 上**落败**（**0.4x**）；Pmd Web 的 `/api/hello` 达到 **2,948 req/s**，验证器在 **246 ms** 内检查了 100k 帧程序。MCP 服务器现提供 **16 个工具**（`check`、`run`、`inspect`、`fmt`、`decompile`、`new`、`benchmark`、`explain`、`repair`、`audit`、`diff`、`budget`、`certify`、`verify_cert`、`record`、`replay`），带结构化诊断（稳定的错误代码、帧/行位置、修复提示），另有 `llms.txt`、`llms-full.txt`、`AGENTS.md` 以及可运行的 `examples/agent/` 示例，供 AI 智能体使用。

**Pmd 1.0.3——智能体分析工具：** `pmd repair` 将出错程序转化为结构化诊断和机器可读的补丁，自动应用安全修复（缺失能力声明、无歧义的操作码/能力名拼写错误）并循环至验证通过；`pmd audit` 报告声明与实际使用的能力及每个副作用点，并给出 allow/deny 策略判定供 CI 使用；`pmd diff` 用规范化 SHA-256 指纹（注释与 SSA 重命名不可见）比较两个程序，列出操作码/能力/签名变化与行为风险标记；`pmd budget` 估算执行帧数（折叠常量循环）、调用深度/次数与 arena 内存并与调用方预算比较。四者也都是 MCP 工具（共 12 个），支持 `--json` 与 CI 退出码，且从不执行被分析的程序。

**Pmd 1.0.4——证明证书与确定性重放：** `pmd certify` 为通过验证的程序签发 JSON 证明证书（`pmd-proof-certificate/1`），包含语义指纹、声明与实际使用的 capability、副作用点、调用限制和预算摘要，并以 SHA-256 摘要封存；`pmd verify-cert` 独立地重新验证程序并重算每个字段（无效时退出码为 1），因此证书无法为其他程序、更宽的 capability 或更高的限制背书。它不是密码学签名：任何人都能为真正以这些 capability 通过验证的程序签发证书。`pmd record` 在解释器中运行程序，按顺序记录每个 capability 副作用（时钟、随机、文件、FFI、打印）并以哈希链相连；`pmd replay` 回放记录的输出重新运行，不读取时钟或随机数、不触碰文件、不调用 FFI，出现任何偏离时退出码为 1。记录包含副作用返回的数据，应视为敏感信息。四者也都是 MCP 工具（`certify`、`verify_cert`、`record`、`replay`；共 16 个）。

## 状态

版本 1.0.4（第 9 阶段）。完整规范见 SPEC.md（英文）；本页为摘要。

## 已知限制

无内置 TLS（请使用反向代理），无 HTTP/2/WebSocket，闭包签名固定为 fn(i64) -> i64，包版本为精确锁定，注册表为目录（尚无托管服务）。

完整文档：仓库根目录的 SPEC.md 与 README.md。

注：本文为机器翻译摘要，尚未经母语者审校。
