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
- **AI 代理扩展** — Claude Code 插件 + 自托管 marketplace（`claude plugin marketplace add PMD-Lang/pmd`）、Codex 插件/技能、Cursor 规则、VS Code 扩展（`.vsix`，含 LSP 客户端与 MCP 提供程序）、Gemini CLI 扩展、Cline 规则，以及可移植技能 `skills/pmd/`；MCP 配置始终为 `command: "pmd"` + `args: ["mcp"]`，工具带 annotations 区分只读分析与执行。指南：`docs/AGENT_EXTENSIONS.md`。
- AWS Lambda 自定义运行时

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**基准测试与 AI 支持：**相同工作负载在 11 种语言中测量（Pmd 解释器/原生、Rust、Go、C、C++、Java、Zig、Node、Deno、Bun、Python；5 次取最佳含启动，启动行 20 次取最佳，输出已交叉核对一致；完整方法、表格与限制见 `benchmarks/RESULTS.md`，可用 `python3 benchmarks/bench.py` 复现）。本次运行在另一台更繁忙的共享主机（AMD EPYC 9D64）上，绝对数字不能与  记录直接比较；`benchmarks/RESULTS.md` 还记录了同一会话内的优化前后测量。小于 ~20% 的差异视为平局。Pmd 原生在 vector（7.5 ms）、启动（0.6 ms）和数组扫描（1.3 ms）最快，文件写入+读取与 Zig 平局（93.6 对 94.0 ms）；fib（8.0 ms）输给 C/C++/Zig/Rust/Go，胜 Bun/Java/Node/Deno/Python；字符串（18.8 ms）输给 Go/C/Zig/Bun，胜 Rust/C++/Java/Node/Deno/Python；JSON（201.5 ms）胜 Go/Zig/Java/Node/Deno/Python，输给 Bun 和手写的 Rust/C/C++ 解析器（不可比——见 RESULTS.md）；arrays（7.1 ms）输给 Rust/Go/C/Zig。单条 keep-alive 连接 HTTP：Pmd `/api/hello` 4964 req/s 对 Go `net/http` 4893（`/health` 5790 对 4996，`/` 3713 对 4649）。验证器在 171.4 ms 内检查了 100k 帧程序。MCP 服务器提供 **20 个工具** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`)，带结构化诊断（稳定错误码、帧/行位置、修复提示），以及 `llms.txt`、`llms-full.txt`、`AGENTS.md` 和可运行的 `examples/agent/` 程序，供 AI 代理使用。 (Details: CHANGELOG.md.)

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

**Pmd 1.0.27——智能体分析工具：** `pmd repair` 将出错程序转化为结构化诊断和机器可读的补丁，自动应用安全修复（缺失能力声明、无歧义的操作码/能力名拼写错误）并循环至验证通过；`pmd audit` 报告声明与实际使用的能力及每个副作用点，并给出 allow/deny 策略判定供 CI 使用；`pmd diff` 用规范化 SHA-256 指纹（注释与 SSA 重命名不可见）比较两个程序，列出操作码/能力/签名变化与行为风险标记；`pmd budget` 估算执行帧数（折叠常量循环）、调用深度/次数与 arena 内存并与调用方预算比较。四者也都是 MCP 工具（共 12 个），支持 `--json` 与 CI 退出码，且从不执行被分析的程序。

**Pmd 1.0.27——证明证书与确定性重放：** `pmd certify` 为通过验证的程序签发 JSON 证明证书（`pmd-proof-certificate/1`），包含语义指纹、声明与实际使用的 capability、副作用点、调用限制和预算摘要，并以 SHA-256 摘要封存；`pmd verify-cert` 独立地重新验证程序并重算每个字段（无效时退出码为 1），因此证书无法为其他程序、更宽的 capability 或更高的限制背书。它不是密码学签名：任何人都能为真正以这些 capability 通过验证的程序签发证书。`pmd record` 在解释器中运行程序，按顺序记录每个 capability 副作用（时钟、随机、文件、FFI、打印）并以哈希链相连；`pmd replay` 回放记录的输出重新运行，不读取时钟或随机数、不触碰文件、不调用 FFI，出现任何偏离时退出码为 1。记录包含副作用返回的数据，应视为敏感信息。四者也都是 MCP 工具（`certify`、`verify_cert`、`record`、`replay`；共 16 个）。

**Pmd 1.0.5 — 扩展基准与性能修复：**基准套件扩展到 11 种语言并加入与 Go `net/http` 的 HTTP 对比，包含两轮实测优化。第一轮：原生文件 I/O 按 `fstat` 精确大小读取，路径缓冲区在栈上（此前：预留 64 KiB 再翻倍，每次小读取堆增长 ~192 KiB），44B 写入+读取 x2000 原生 81.1 ms（1.0.2，慢于解释器）→ 30.2 ms；解释器的 `array_len`/`array_i64_get`/`array_f64_get` 借用槽位而非每次读取克隆整个数组，x100k 数组扫描解释器 2508.5 → 17.2 ms（~146x）；AOT 对已证明操作数省略有效性检查（x86_64 + AArch64）。第二轮：参数列表在每次调用时分配在栈上而非堆上——与省略有效性检查一起，fib(27) 原生 20.4 ms（1.0.2）→ 4.9 ms；HTTP 处理程序直接在连接线程上调用，不再启动 256 MB 栈线程、也不再每请求重新验证——`/api/hello` 提升 ~2.9x 至 9564 req/s，`/` 提升 ~2.3x 至 7991 req/s，接近 Go 的 10531/11139；数组 copy-on-write 使用 `rep movsb`；向量循环展开 4 对 SSE2（8 f64/迭代）——后两项不声称收益，共享 VM 噪声将其淹没。vector/JSON/arrays 仍落后原生组的原因：vector 是 SSE2 2-wide 而非 AVX2，且 4 个独立 pass 未融合；JSON 按节点分配；数组每次 set 都 copy-on-write。`.pd` 二进制格式版本 1.2、112 个操作码和 16 个 MCP 工具不变。

**Pmd 1.0.6 — vector、JSON 与小数组性能：**AVX2 运行时分发（CPUID/OSXSAVE/XCR0）带 SSE2 回退，并融合 binop/binop/cmp/select_zero/reduce_sum 链（单循环、无中间向量；AArch64 用 NEON），同一会话内 vector 原生 220.5 → 7.8 ms，以 7.5 ms 为 11 语言表中最快。JSON 在原生运行时获得零拷贝字符串切片、分块 stringify、整数快速路径和 O(1) 存储深度，解释器获得 Arc 共享值与死源移动（JSON 解释器同一会话 575.8 → ~290 ms）。源可证明已死时数组原地 set，小型非逃逸数组使用 128 字节栈 scratch（arrays 原生同一会话 12.2 → 7.1 ms）。独立 AVX2 cmp/select_zero 尚未单独发出。`.pd` 二进制格式版本 1.2、112 个 opcode 和 16 个 MCP 工具不变。

**Pmd 1.0.7 — Windows/macOS 后端、SQLite、WebSocket 与 TLS：** `pmd build --target windows-x86_64` 生成 PE32+ 控制台可执行文件（kernel32 导入：VirtualAlloc、GetStdHandle、WriteFile、ExitProcess），`--target macos-arm64` 生成 Mach-O arm64 可执行文件（libSystem `_mmap`/`_write`/`_exit`，ad-hoc 代码签名）。两者在 1.0.7 中仅覆盖 59 个内联核心 opcode；宿主操作 opcode（字符串、JSON、文件 I/O、FFI、SQLite、`print_str`/`print_f`）会被按名称拒绝，因此这还不是完整的 Windows/macOS 对等支持——Linux x86_64/AArch64 仍是完整的 116 opcode 目标。四个新的 SQLite opcode（`sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close`，0xd3–0xd6，capability `db`）在解释器和 Linux 原生二进制中通过 dlopen 使用系统 `libsqlite3`；查询结果为对象组成的 JSON 数组（上限 100,000 行）。Pmd Web 新增 RFC 6455 WebSocket echo 端点 `/ws`（文本/二进制回显、ping→pong、关闭握手；不是可编程 pub/sub 总线），并通过系统 OpenSSL 提供内置 TLS 终止（`pmd serve --tls-cert PEM --tls-key PEM`；缺少 libssl 是启动错误，绝不静默回退明文）。GitHub Actions 现在运行 macOS/Windows/Ubuntu（x86_64 + ARM64）矩阵，原生执行 PE/Mach-O/ELF 输出。`.pd` 二进制格式版本 1.2 不变；ISA 增至 116 个 opcode，MCP 仍为 16 个工具。 (Details: CHANGELOG.md.)

**Pmd 1.0.12 — 原生性能：** x86_64 代码生成改为步数预算倒计数、在 rax 缓存上一帧结果、将 const_i64 操作数折叠为立即数、用 SSE 填充小 scratch 数组，并内联 const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len（错误路径仍走嵌入运行时，消息不变）。同会话 best-of-9 含启动：fib(27) 5.14→3.57 ms、strings x200k 10.41→6.32 ms、JSON x200k 130.03→74.24 ms、小数组 x200k 7.34→1.75 ms（共享 VM，有噪声；见 benchmarks/RESULTS.md）。二进制格式 1.2、116 opcode、16 MCP 工具不变。

## 状态

版本 1.0.27（第 9 阶段）。完整规范见 SPEC.md（英文）；本页为摘要。

## 已知限制

无内置 TLS（请使用反向代理），无 HTTP/2/WebSocket，闭包签名固定为 fn(i64) -> i64，包版本为精确锁定，注册表为目录（尚无托管服务）。

完整文档：仓库根目录的 SPEC.md 与 README.md。

注：本文为机器翻译摘要，尚未经母语者审校。

## 定位

Pmd 面向 AI 原生安全执行运行时：人设定需求与限制，智能体生成程序，验证器在执行前检查，能力限定副作用。诚实的 WebAssembly/eBPF/LLVM IR/PCC 对比与验证器限制见 `docs/POSITIONING.md`。智能体与公平基准工具位于 `benchmarks/agent_harness.py` 与 `benchmarks/fair_vector.py`；模拟智能体结果仅验证流水线，不是模型证据。

## 证明包

`docs/PROOF_PACK.md` 记录可复现的端到端检查：干净源码构建、由 Pmd 提供网站服务、Pmd + SQLite API（`examples/proof_pack/`），以及真实 HTTP 负载测试（`benchmarks/proof_pack.py`，2000 请求、并发 16，2026-12-12 在共享 VM 上记录为零错误）。

## Windows 修复、`.well-known` 与性能

Windows PE 写入器现在为 `write_all` 辅助函数中的 `[rsp+disp]` 局部变量发出 SIB 字节（缺少它时位移会被解码为错误的 SIB），核心子集阶乘测试在跳转前定义 `%one` 并在每个主机上断言解释器输出，解释器在 Windows 上通过 `LoadLibraryA` 加载 SQLite（`winsqlite3.dll`，然后 `sqlite3.dll`；缺少库仍是具名错误 `libsqlite3 not found`）。`pmd serve` 提供第一个路径段恰为 `.well-known` 的文件（例如 `/.well-known/mcp.json`）；其他所有点段仍返回 403。解释器不再为每次调用分配段名/调用栈条目或槽缓冲区，按段索引 dead-source 缓存，并 peek 字符串/JSON/向量操作数而非克隆；x86_64 原生代码跳过物化所有用途都折叠为立即数的 `const_i64`，并通过 `arg`/`arg_push`/`call` 在 rax 中缓存参数列表指针。二进制格式 1.2、116 个 opcode、16 个 MCP 工具不变。Windows 原生执行仍需 windows-2025 CI 任务确认。

## 技术评审修复

Repair 默认绝不添加 capability：用 `--allow-capability-escalation` 或 `--allow a,b` 批准（`--deny` 始终优先），每个 capability 决策都记录在审计轨迹中。Repair 补丁是类型感知的，返回前会重新汇编验证（i64+str 的 `add_i` 不再建议 `add_f`）；未定义变量仅在候选唯一且已验证时自动修复。Verifier 现在拒绝静态证明越界的数组索引（常量索引+已知长度、负索引、空数组）；动态索引保留运行时检查。Proof certificate 内嵌其范围/TCB，并拒绝旧版本、被修改的字节、被更改的 capability、未知字段和不匹配的程序。SQLite 加载失败会列出每个尝试的候选、操作系统加载器错误以及缺失的 `sqlite3_*` 符号（`PMD_SQLITE_LIBRARY` 可固定库）。带种子的差分/模糊测试对比解释器、oracle 与原生代码。诚实的限制（语法冗长、大型程序、未经证明的 token 节省、原生 HTTP、repair 不理解意图）记录在 `docs/LIMITATIONS.md` 中——不宣称任何 token 节省数字。二进制格式 1.2、116 个 opcode、16 个 MCP 工具不变。

## 差分测试、边界证据与遥测

差分测试引擎（`pmd difftest`，10,000 个带种子的程序与 oracle 对照 + 原生子集）、证明证书中的静态边界证据（常量 + 区间分析）、可选的逐指令遥测（`pmd telemetry`）；MCP 增至 18 个工具。

## 版本化内存所有权

主代码中自有 `vec<f64>` 缓冲区的版本化内存所有权：`own NAME vec_f64 COUNT gen KIND [PARAM]` 声明缓冲区，`%s = own_snapshot NAME` 取得不可变快照和代次令牌，`%n = own_mutate %token %vec` 消耗当前令牌、安装新向量并返回下一代。验证器跟踪每个缓冲区的当前令牌，拒绝过期令牌、别名冲突、双重变更、变更后快照、计数循环内变更、条件变更后再变更以及函数内所有权；旧快照仍可作为普通向量读取。运行时代次检查永不禁用。无新操作码（仍为 116），二进制格式 1.2 不变（自有缓冲区使用 arena descriptor kind=1，旧验证器以 fail-closed 方式拒绝，另加 `load_arena` 帧上的 flags 字节）。`pmd ownership <file> [--json]` 和 MCP 工具 `ownership` 报告证据；MCP 增至 20 个工具。

## 扩展 SIMD 算子融合

原生 x86_64 融合向量链现在涵盖最多三个串联的 f64 binop，可带可选的 cmp/select_zero 过滤器，以 reduce_sum 或存储的向量结尾，外加裸 filter-reduce 和单 binop map-reduce。独立的 vec cmp/select/select_zero 发出 AVX2，而 SSE2/标量回退不变，width cap 仍强制 SSE2，fusion=off 禁用链融合且结果完全相同。无新操作码（116），二进制格式 1.2 不变，MCP 仍为 20 个工具，共 246 个测试。AArch64 NEON 发射与解释器不变，packed reduce_sum 仍像以前一样重结合。

## 线性扫描寄存器分配

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
