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
[![Version: 1.0.5](https://img.shields.io/badge/Version-1.0.5-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## 主な機能

- 112 個のオペコード、統一された固定フレーム形式（`.pd`, バイナリ形式バージョン 1.2）、実行前の検証
- Linux x86_64 と AArch64 を完全にカバーするネイティブ AOT コンパイラ、SIMD ベクトルコード生成
- Pmd Web：ハンドラを Pmd 自体で書く HTTP/1.1 サーバー
- AWS Lambda カスタムランタイム、パッケージマネージャ、MCP・LSP サーバー、フォーマッタ、フレーム単位のデバッガ
- 外部クレートなし。ビルドには Cargo のみが必要

**ベンチマークと AI サポート（1.0.5）：**同じワークロードを 11 言語で測定（Pmd インタプリタ/ネイティブ、Rust、Go、C、C++、Java、Zig、Node、Deno、Bun、Python；起動込み best of 5、起動行は best of 20、出力は一致を相互確認；完全な手法・表・制限は `benchmarks/RESULTS.md`、`python3 benchmarks/bench.py` で再現可能）。共有 VM はノイズが大きい：~20% 未満の差は同等とみなし、vector/strings の数値は共有メモリ帯域/CPU 競合で実行ごとに変動する。Pmd ネイティブは起動（0.2 ms）と配列スキャン（1.0 ms）で最速；ファイル書き込み+読み取り（30.2 ms）は Zig（28.7）に僅差で次ぎ、Rust/C/C++/Go より速い；fib（4.9 ms）は C/C++/Zig/Rust/Go に負け、Bun/Java/Node/Deno/Python に勝つ；文字列（20.9 ms）は Java/Node/Deno/Python に勝ち（Rust 22.5 は同等）、Go/C/Zig/C++/Bun に負ける；JSON（202.7 ms）は Go/Zig/Java/Node/Python に勝ち、Bun/Deno と手書き Rust/C/C++ パーサに負ける（同条件ではない——RESULTS.md 参照）；vector（90.7 ms）と arrays（11.7 ms）はまだネイティブ群に遅れる。単一 keep-alive 接続の HTTP：Pmd `/api/hello` 9564 req/s 対 Go `net/http` 10531（僅差；`/health` 10201 対 11064、`/` 7991 対 11139）。検証器は 100k フレームのプログラムを 133.7 ms で検査した。MCP サーバは **16 ツール** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`) を構造化診断（安定したエラーコード、フレーム/行位置、修正ヒント）とともに提供し、`llms.txt`、`llms-full.txt`、`AGENTS.md`、実行可能な `examples/agent/` プログラムも AI エージェント向けに備える。

| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| fib(27) | 457.0 | 4.9 | 2.1 | 4.2 | 1.3 | 1.5 | 36.2 | 1.9 | 87.1 | 26.6 | 9.8 | 59.6 |
| strings x200k | 109.8 | 20.9 | 22.5 | 8.2 | 6.9 | 13.2 | 108.8 | 7.8 | 97.6 | 53.8 | 11.3 | 112.0 |
| json x200k | 490.2 | 202.7 | 61.2 | 1094.6 | 77.8 | 78.7 | 306.5 | 744.5 | 259.5 | 182.0 | 81.3 | 1328.2 |
| vector 1M f64 x10 | 142.7 | 90.7 | 11.3 | 21.7 | 16.7 | 19.1 | 94.9 | 8.8 | 110.5 | 70.9 | 27.8 | 1281.3 |
| arrays create/set/get x200k | 61.9 | 11.7 | 1.9 | 3.4 | 3.4 | 5.7 | 55.2 | 6.4 | 106.4 | 56.7 | 20.4 | 84.7 |
| arrays scan x100k | 17.2 | 1.0 | 1.1 | 2.7 | 1.4 | 2.6 | 36.1 | 1.1 | 87.0 | 41.1 | 10.0 | 39.1 |
| file write+read 44B x2000 | 38.0 | 30.2 | 31.3 | 53.2 | 34.1 | 33.1 | 127.5 | 28.7 | 118.4 | 85.7 | 37.4 | 93.9 |
| startup | 1.5 | 0.2 | 1.2 | 2.0 | 0.8 | 0.8 | 31.7 | 0.6 | 78.3 | 22.2 | 5.1 | 24.2 |

**Pmd 1.0.3 — エージェント向け分析ツール:** `pmd repair` は壊れたプログラムを構造化診断と機械可読なパッチに変え、安全な修正（不足した capability、曖昧でない opcode/capability のタイプミス）を検証が通るまで繰り返し適用します。`pmd audit` は宣言済みと実際に使う capability と全ての副作用箇所を報告し、CI 向けに allow/deny ポリシーの判定を返します。`pmd diff` は正規化 SHA-256 フィンガープリント（コメントや SSA 名の変更は不可視）で2つのプログラムを比較し、opcode/capability/シグネチャの変更と挙動リスクを示します。`pmd budget` は実行フレーム数（定数ループを畳み込み）、呼び出し深度/回数、arena メモリを予算と比較します。4つとも MCP ツール（合計12）でもあり、`--json` と CI 向け終了コードに対応し、分析対象を実行しません。

**Pmd 1.0.4 — 証明証明書と決定的リプレイ:** `pmd certify` は検証を通ったプログラムに JSON 証明証明書（`pmd-proof-certificate/1`）を発行します。意味的フィンガープリント、宣言済み／使用中の capability、副作用箇所、呼び出し制限、予算の要約を含み、SHA-256 ダイジェストで封印されます。`pmd verify-cert` はプログラムを独立に再検証し全フィールドを再計算するため（無効なら終了コード 1）、証明書が別のプログラム、より広い capability、より高い制限を正当化することはありません。暗号署名ではありません。その capability で実際に検証を通るプログラムには誰でも証明書を発行できます。`pmd record` はインタプリタでプログラムを実行し、全ての capability 副作用（時計、乱数、ファイル、FFI、表示）を順序どおりハッシュチェーン付きで記録します。`pmd replay` は記録された出力を与え直して再実行し、時計や乱数を読まず、ファイルに触れず、FFI も呼ばず、乖離があれば終了コード 1 で終わります。記録には副作用が返したデータが含まれるため、機密として扱ってください。4 つとも MCP ツールでもあります（`certify`、`verify_cert`、`record`、`replay`、合計 16）。

**Pmd 1.0.5 — ベンチマーク拡張と性能修正：**スイートは Go `net/http` との HTTP 比較を含む 11 言語に拡大し、測定済み最適化を 2 ラウンド含む。ラウンド 1：ネイティブファイル I/O は `fstat` サイズちょうどを読み、パスバッファはスタック上（以前：64 KiB 確保して倍増、小さな読み取りごとにヒープ ~192 KiB 増加）、44B 書き込み+読み取り x2000 ネイティブ 81.1 ms（1.0.2、インタプリタより遅い）→ 30.2 ms；インタプリタの `array_len`/`array_i64_get`/`array_f64_get` は読み取りごとに配列全体を複製せずスロットを借用し、x100k 配列スキャン（インタプリタ）2508.5 → 17.2 ms（~146x）；AOT は証明済みオペランドの妥当性検査を省略（x86_64 + AArch64）。ラウンド 2：引数リストは呼び出しごとにヒープではなくスタックに確保——妥当性検査省略と合わせて fib(27) ネイティブ 20.4 ms（1.0.2）→ 4.9 ms；HTTP ハンドラは接続スレッド上で直接呼ばれ、256 MB スタックのスレッド起動もリクエストごとの再検証もない——`/api/hello` は ~2.9x の 9564 req/s、`/` は ~2.3x の 7991 req/s で、Go の 10531/11139 に近い；配列 copy-on-write は `rep movsb` を使用；ベクトルループは SSE2 4 ペアに展開（8 f64/反復）——最後の 2 つは共有 VM ノイズに埋もれるため利得を主張しない。vector/JSON/arrays がネイティブ群に遅れる理由：vector は AVX2 ではなく SSE2 2-wide で、融合なしの 4 パス；JSON はノードごとに確保；配列は set ごとに copy-on-write。`.pd` バイナリ形式バージョン 1.2、112 オペコード、16 MCP ツールは不変。

## インストール

[GitHub Releases](https://github.com/PMD-Lang/pmd/releases) から Pmd 1.0.5 をダウンロードしてください。Linux x86_64 / AArch64 向け tarball と Debian パッケージがあり、`SHA256SUMS` で検証できます。

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

現在の安定版は 1.0.5 です。完全な仕様は [SPEC.md](SPEC.md)（英語）をご覧ください。本ページは要約です。

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
