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
[![Version: 1.0.1](https://img.shields.io/badge/Version-1.0.1-informational.svg)](./CHANGELOG.md)
[![Spec: 112 opcodes](https://img.shields.io/badge/Spec-112%20opcodes-success.svg)](./SPEC.md)
[![Website: pmdlang.com](https://img.shields.io/badge/Website-pmdlang.com-blue.svg)](https://pmdlang.com)


## 主な機能

- 112 個のオペコード、統一された固定フレーム形式（`.pd` v1.2）、実行前の検証
- Linux x86_64 と AArch64 を完全にカバーするネイティブ AOT コンパイラ、SIMD ベクトルコード生成
- Pmd Web：ハンドラを Pmd 自体で書く HTTP/1.1 サーバー
- AWS Lambda カスタムランタイム、パッケージマネージャ、MCP・LSP サーバー、フォーマッタ、フレーム単位のデバッガ
- 外部クレートなし。ビルドには Cargo のみが必要

## インストール

[GitHub Releases](https://github.com/PMD-Lang/pmd/releases) から Pmd 1.0.1 をダウンロードしてください。Linux x86_64 / AArch64 向け tarball と Debian パッケージがあり、`SHA256SUMS` で検証できます。

```sh
./install.sh
pmd --version
pmd run examples/functions.pds
pmd new --web myweb
pmd serve myweb
```

現在の安定版は 1.0.1 です。完全な仕様は [SPEC.md](SPEC.md)（英語）をご覧ください。本ページは要約です。

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com
