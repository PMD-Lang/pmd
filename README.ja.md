# Pmd — 日本語

![Pmd](assets/pmd-mark.svg)

Pmd は AI エージェント向けの固定フレーム・バイナリプログラミング言語で、ゼロから設計・実装されています。プログラムは 16 バイト命令フレームのグラフであり、静的ベリファイアが実行前に SSA 順序、境界、型レーン、関数シグネチャ、呼び出し制限、ケイパビリティ付与を検査します。

Copyright (c) 2026 Pham Van Thuong <thuong@pmdlang.com> · https://pmdlang.com

[en](README.md) · [vi](README.vi.md) · [zh](README.zh.md) · [ja](README.ja.md) · [ko](README.ko.md) · [ru](README.ru.md) · [de](README.de.md) · [fr](README.fr.md) · [es](README.es.md) · [pt](README.pt.md) · [it](README.it.md) · [nl](README.nl.md)

## インストール

リリース tarball、.deb パッケージ、または Cargo によるソースビルド（外部クレートなし）からインストールできます。

```sh
# release tarball / .deb: see GitHub Releases (PMD-Lang/pmd)
./install.sh            # from an unpacked tarball (default prefix ~/.local)
cargo build --release   # or build from source
```

## クイックスタート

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

## 機能

- 112 オペコード、ベリファイア、アセンブラ (.pds)、インタプリタ、デコンパイラ
- Linux x86_64 / AArch64 向け AOT ネイティブコンパイラ（全 112 オペコード、SIMD ベクトル生成）
- Pmd Web：ハンドラを Pmd 自身で書く HTTP/1.1 サーバ（keep-alive、chunked、gzip）
- パッケージマネージャ：パス／レジストリディレクトリ／git 依存とチェックサム付きロックファイル
- MCP サーバ（tools/resources/prompts）、LSP（補完/ホバー/定義）、フレームデバッガ
- AWS Lambda カスタムランタイム

## ステータス

バージョン 0.9.0（フェーズ 9）。完全な仕様は SPEC.md（英語）です。本ページは要約です。

## 既知の制限

TLS 内蔵なし（リバースプロキシを使用）、HTTP/2/WebSocket なし、クロージャは fn(i64) -> i64 固定、パッケージは完全一致ピン、レジストリはディレクトリ（ホスト型サービスは未提供）。

完全なドキュメント：リポジトリ直下の SPEC.md と README.md。

注：本ページは機械翻訳の要約で、ネイティブレビューは未実施です。
