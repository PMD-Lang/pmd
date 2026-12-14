[English](README.md) | [Tiếng Việt](README.vi.md) | [中文](README.zh.md) | [日本語](README.ja.md) | [한국어](README.ko.md) | [Русский](README.ru.md) | [Deutsch](README.de.md) | [Français](README.fr.md) | [Español](README.es.md) | [Português](README.pt.md) | [Italiano](README.it.md) | [Nederlands](README.nl.md)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="./assets/pmd-banner-dark.svg">
    <source media="(prefers-color-scheme: light)" srcset="./assets/pmd-banner-light.svg">
    <img alt="Pmd (.pd) — AI-Native 128-Bit Binary Programming Language" src="./assets/pmd-banner-dark.svg" width="100%">
  </picture>
</p>

# Pmd (`.pd`) — AI エージェントのための 128 ビットバイナリプログラミング言語

**Pmd は、AI エージェントが書き、検証し、実行するために設計されたバイナリプログラミング言語です。** プログラムは固定 16 バイトの命令フレームのグラフです。静的検証器が実行前に構造、境界、型、呼び出し制限、能力の許可を検査し、シンボリックアセンブリ形式（`.pds`）により人間にもエージェントにも読みやすくなっています。

[![License: MIT OR Apache-2.0](https://img.shields.io/badge/License-MIT%20OR%20Apache--2.0-blue.svg)](./LICENSE-APACHE)
[![Version: 1.0.28](https://img.shields.io/badge/Version-1.0.28-informational.svg)](./CHANGELOG.md)
[![Spec: 116 opcodes](https://img.shields.io/badge/Spec-116%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## 主な機能

- 112 個のオペコード、統一された固定フレーム形式（`.pd`, バイナリ形式バージョン 1.2）、実行前の検証
- Linux x86_64 と AArch64 を完全にカバーするネイティブ AOT コンパイラ、SIMD ベクトルコード生成
- Pmd Web：ハンドラを Pmd 自体で書く HTTP/1.1 サーバー
- AWS Lambda カスタムランタイム、パッケージマネージャ、MCP・LSP サーバー、フォーマッタ、フレーム単位のデバッガ
- **AI エージェント拡張** — Claude Code プラグイン + 自己ホスト型マーケットプレイス（`claude plugin marketplace add PMD-Lang/pmd`）、Codex プラグイン/スキル、Cursor ルール、VS Code 拡張（`.vsix`、LSP クライアントと MCP プロバイダ付き）、Gemini CLI 拡張、Cline ルール、ポータブルスキル `skills/pmd/`。MCP 設定は常に `command: "pmd"` + `args: ["mcp"]` で、ツールには読み取り専用分析と実行を区別する annotations 付き。ガイド：`docs/AGENT_EXTENSIONS.md`。
- 外部クレートなし。ビルドには Cargo のみが必要
- **拡張 SIMD 演算子融合** — ネイティブ x86_64 の融合ベクトルチェーンは、最大 3 つの連鎖した f64 binop に任意の cmp/select_zero フィルタを組み合わせ、reduce_sum または格納されるベクトルで終わる形に加え、裸の filter-reduce と 1 binop の map-reduce をカバーします。単独の vec cmp/select/select_zero は AVX2 を生成します（SSE2/スカラーフォールバックは不変、width cap は引き続き SSE2 を強制し、fusion=off はチェーン融合を無効化して同一の結果を返します）。新規オペコードなし（116）、バイナリ形式 1.2 は不変、MCP は 20 ツールのまま、246 テスト。AArch64 NEON 生成とインタプリタは不変で、packed reduce_sum は従来どおり再結合します。
- **リニアスキャンレジスタ割り当て** — ネイティブ x86_64 AOT は SSA 生存区間のリニアスキャンでスカラー i64/bool/f64 を r8..r11 に割り当てます。フレームスロットがスピル先、区間は呼び出し/マージ/ループ境界で終了、`PMD_REGALLOC=off` で純フレームスロット生成に戻ります。AArch64 とインタプリタ不変。新オペコードなし (116)、バイナリ形式 1.2 不変、MCP 20 ツール、251 テスト。
- **1.0.24** — Application hardening + example apps: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
- **形式的健全性検証** — 21個の i64/bool コアオペコード断片は型導出の証明オブジェクトを持ち、独立したチェッカーがプログラムから再導出します。偽造・編集・再封印・別プログラムの証明は拒否されます。定理 `core-soundness/1`：参照セマンティクスでの評価は決して行き詰まらず、通常終了するか定義済みエラー（オーバーフロー、ゼロ除算、呼び出し深さ、呼び出し予算）で `(call_budget + 1) * frames` ステップ以内に終わります。定義性/支配性が必須で、他の95オペコード、ネイティブAOTコード生成、ホストのメモリ安全性は明示的に対象外です（`docs/FORMAL.md`）。`pmd formal`、MCP `formal` ツール、証明書の `formalEvidence` 経由。新規オペコードなし（116）、バイナリ形式 1.2 不変、MCP は22ツールに、273テスト。
- **カラム型実行** — ホスト側の型付きカラムエンジンが行形式データ（JSONオブジェクト配列、`sqlite_query` の形、またはプログラムの arena/owned バッファ）を、妥当性ビットマップとブロックごとの zone-map メタデータを持つ f64/i64/bool/辞書エンコード文字列カラムに変換します。比較フィルタ1つ＋`count`/`sum`/`min`/`max`/`avg` 集計1つを1024行バッチでブロックスキップ付きで実行し、`pmd columnar` と MCP `columnar` ツールから使えます。null はフィルタに一致せず集計でスキップされ、合計は行スキャンとビット同一、`PMD_COLUMNAR=off` がその行フォールバックです。変換には実時間がかかります：100万行では新規データへの単一クエリは行スキャンに負け（初回クエリ比 約0.19x）、約5回の繰り返しクエリで損益分岐します。新規オペコードなし（116）、バイナリ形式 1.2 不変、MCP は21ツールに、265テスト。
- **ZoneMap ブロックスキップ** — インタプリタは arena/owned `vec<f64>` バッファのブロックごと min/max メタデータをキャッシュし（所有権 generation 単位）、cmp+select_zero+reduce_sum または cmp+reduce_count パターンに一致し得ないブロックをスキップします。結果はビット同一、`PMD_ZONEMAP=off` で無効化、`pmd zonemap` でメタデータを報告。musl 静的版に加え glibc 動的 Linux 版も提供（musl は dlopen 不可のためインタプリタの SQLite/FFI/TLS には glibc/.deb が必要）、ネイティブコンパイラの空 main panic も修正。新規オペコードなし（116）、バイナリ形式 1.2 不変、MCP 20 ツール、258 テスト。

**ベンチマークと AI サポート：**同じワークロードを 11 言語で測定（Pmd インタプリタ/ネイティブ、Rust、Go、C、C++、Java、Zig、Node、Deno、Bun、Python；起動込み best of 5、起動行は best of 20、出力は一致を相互確認；完全な手法・表・制限は `benchmarks/RESULTS.md`、`python3 benchmarks/bench.py` で再現可能）。今回は  の記録とは別の、より混雑した共有ホスト（AMD EPYC 9D64）で測定したため、絶対値はリリース間で直接比較できない；`benchmarks/RESULTS.md` には同一セッションでの最適化前後の測定も記録している。~20% 未満の差は同等とみなす。Pmd ネイティブは vector（7.5 ms）、起動（0.6 ms）、配列スキャン（1.3 ms）で最速、ファイル書き込み+読み取りは Zig と同等（93.6 対 94.0 ms）；fib（8.0 ms）は C/C++/Zig/Rust/Go に負け、Bun/Java/Node/Deno/Python に勝つ；文字列（18.8 ms）は Go/C/Zig/Bun に負け、Rust/C++/Java/Node/Deno/Python に勝つ；JSON（201.5 ms）は Go/Zig/Java/Node/Deno/Python に勝ち、Bun と手書き Rust/C/C++ パーサに負ける（同条件ではない——RESULTS.md 参照）；arrays（7.1 ms）は Rust/Go/C/Zig に負ける。単一 keep-alive 接続の HTTP：Pmd `/api/hello` 4964 req/s 対 Go `net/http` 4893（`/health` 5790 対 4996、`/` 3713 対 4649）。検証器は 100k フレームのプログラムを 171.4 ms で検査した。MCP サーバは **22 ツール** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`, `columnar`, `formal`) を構造化診断（安定したエラーコード、フレーム/行位置、修正ヒント）とともに提供し、`llms.txt`、`llms-full.txt`、`AGENTS.md`、実行可能な `examples/agent/` プログラムも AI エージェント向けに備える。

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

## バージョン履歴

| バージョン | 主な変更点 |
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
| 1.0.19 | 拡張 SIMD 演算子融合：ネイティブ x86_64 融合チェーンは最大 3 つの binop と任意の cmp/select_zero フィルタを持ち、reduce_sum またはベクトル結果で終わる形、裸の filter-reduce、map-reduce、単独 AVX2 cmp/select/select_zero。融合テールの -0.0 修正。新規オペコードなし、バイナリ形式 1.2 は不変、MCP 20 ツール、246 テスト。 |
| 1.0.18 | 所有 `vec<f64>` バッファのバージョン付きメモリ所有権（`own`/`own_snapshot`/`own_mutate`、世代トークンを静的に検証、実行時の世代チェックは常時有効。メインコードのみ、新規オペコードなし、バイナリ形式 1.2 は不変、`pmd ownership`）。MCP は 20 ツールに。 |
| 1.0.17 | ハードウェア・スケジュール・ヒント（`schedule` ディレクティブ、`--schedule`、`PMD_SCHEDULE`。助言のみ、結果はビット単位で同一、バイナリ形式 1.2 は不変）と自動ハードウェア・チューニング（`pmd autotune`、検証済み候補、CPU 別キャッシュ）。MCP は 19 ツールに。 |
| 1.0.16 | 差分テストエンジン（`pmd difftest`、シード付き 10,000 プログラムを oracle + ネイティブ部分集合と比較）、証明書の静的境界証拠（定数 + 区間解析）、オプトインの命令単位テレメトリ（`pmd telemetry`）。MCP は 18 ツールに。 |
| 1.0.15 | Technical-review fixes (PMD-001..013): repair capability policy + audit trail, static bounds analysis, type-aware verified repair, certificate scope/tamper tests, SQLite loader diagnostics, seeded differential/fuzz tests, honest limitations doc (`docs/LIMITATIONS.md`). |
| 1.0.14 | Windows 修正（PE の SIB エンコーディング、winsqlite3.dll 経由の SQLite）、`.well-known` 静的配信、インタープリタ/ネイティブ性能。 |
| 1.0.13 | プルーフパック：クリーンソースからのビルド、Pmd による Web サイト配信、Pmd + SQLite API、記録済み HTTP 負荷テスト；macOS/Windows CI 修正。 |
| 1.0.12 | ネイティブ性能：x86_64 コード生成と文字列/JSON 操作のインライン化。同一セッション測定で fib、文字列、JSON、小配列がすべて高速化。 |
| 1.0.11 | AI エージェント用ベンチマークハーネス（50 タスク）、公平な vector ベンチマーク、ポジショニング文書。 |
| 1.0.10 | クロスプラットフォーム修正：テストでのプラットフォーム別 FFI ライブラリ、生成 `.pds` での Windows パスのエスケープ、ドキュメントのバージョン表記。 |
| 1.0.9 | macOS HTTP の修正（ブロッキングソケット）、Windows での FFI、Windows 用 Lambda `bootstrap.cmd`。 |
| 1.0.8 | CI 修正：ARM/macOS/Windows で clippy クリーン（x86_64-Linux 専用テストヘルパーを cfg ゲート）。 |
| 1.0.7 | Windows/macOS バックエンド（59 opcode コア）、SQLite opcode（計 116）、WebSocket echo、TLS 終端。 |
| | vector/JSON/小配列の性能：AVX2 ディスパッチとループ融合、JSON 文字列のゼロコピー、配列のインプレース更新。 |
|  | 11 言語ベンチマークと Go との HTTP 比較。ファイル I/O、配列スキャン、fib の性能修正。 |
| 1.0.4 | 証明書（`certify`/`verify-cert`）と決定的な record/replay。MCP は 16 ツールに。 |
| 1.0.3 | エージェント分析ツール：`repair`、`audit`、`diff`、`budget`（CLI + MCP）。 |

各リリースの詳細は [CHANGELOG.md](./CHANGELOG.md) を参照してください。

## インストール

[GitHub Releases](https://github.com/PMD-Lang/pmd/releases) から Pmd 1.0.28 をダウンロードしてください。Linux x86_64 / AArch64 向け tarball と Debian パッケージがあり、`SHA256SUMS` で検証できます。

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


現在の安定版は 1.0.28 です。完全な仕様は [SPEC.md](SPEC.md)（英語）をご覧ください。本ページは要約です。

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
