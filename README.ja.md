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
[![Version: 1.0.3](https://img.shields.io/badge/Version-1.0.3-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## 主な機能

- 112 個のオペコード、統一された固定フレーム形式（`.pd` v1.2）、実行前の検証
- Linux x86_64 と AArch64 を完全にカバーするネイティブ AOT コンパイラ、SIMD ベクトルコード生成
- Pmd Web：ハンドラを Pmd 自体で書く HTTP/1.1 サーバー
- AWS Lambda カスタムランタイム、パッケージマネージャ、MCP・LSP サーバー、フォーマッタ、フレーム単位のデバッガ
- 外部クレートなし。ビルドには Cargo のみが必要

**ベンチマークと AI サポート：**ネイティブとインタプリタの実測比較（5 回の最良値、起動時間込み。手法と限界の詳細は `benchmarks/RESULTS.md`、再現は `python3 benchmarks/bench.py`）：fib(27) **22.4x**、文字列 **10.7x**、JSON **2.1x**、ベクトル **1.8x**、ファイル I/O ではネイティブが**負け**（**0.4x**）。Pmd Web は `/api/hello` で **2,948 req/s**、検証器は 100k フレームのプログラムを **246 ms** で検査しました。MCP サーバーは **12 ツール**（`check`、`run`、`inspect`、`fmt`、`decompile`、`new`、`benchmark`、`explain`、`repair`、`audit`、`diff`、`budget`）を提供し、構造化診断（安定したエラーコード、フレーム/行位置、修正ヒント）に加え、AI エージェント向けに `llms.txt`、`llms-full.txt`、`AGENTS.md`、実行可能な `examples/agent/` を備えます。

**Pmd 1.0.3 — エージェント向け分析ツール:** `pmd repair` は壊れたプログラムを構造化診断と機械可読なパッチに変え、安全な修正（不足した capability、曖昧でない opcode/capability のタイプミス）を検証が通るまで繰り返し適用します。`pmd audit` は宣言済みと実際に使う capability と全ての副作用箇所を報告し、CI 向けに allow/deny ポリシーの判定を返します。`pmd diff` は正規化 SHA-256 フィンガープリント（コメントや SSA 名の変更は不可視）で2つのプログラムを比較し、opcode/capability/シグネチャの変更と挙動リスクを示します。`pmd budget` は実行フレーム数（定数ループを畳み込み）、呼び出し深度/回数、arena メモリを予算と比較します。4つとも MCP ツール（合計12）でもあり、`--json` と CI 向け終了コードに対応し、分析対象を実行しません。

## インストール

[GitHub Releases](https://github.com/PMD-Lang/pmd/releases) から Pmd 1.0.3 をダウンロードしてください。Linux x86_64 / AArch64 向け tarball と Debian パッケージがあり、`SHA256SUMS` で検証できます。

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

現在の安定版は 1.0.3 です。完全な仕様は [SPEC.md](SPEC.md)（英語）をご覧ください。本ページは要約です。

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
