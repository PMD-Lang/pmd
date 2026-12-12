# Pmd — 日本語 (summary)

Pmd は AI エージェント向けの固定フレーム・バイナリプログラミング言語で、ゼロから設計・実装されています。プログラムは 16 バイト命令フレームのグラフであり、静的ベリファイアが実行前に SSA 順序、境界、型レーン、関数シグネチャ、呼び出し制限、ケイパビリティ付与を検査します。

## インストール

リリース tarball、.deb パッケージ、または Cargo によるソースビルド（外部クレートなし）からインストールできます。

```sh
./install.sh
cargo build --release
./target/release/pmd --version
```

## 機能

- 112 オペコード、ベリファイア、アセンブラ (.pds)、インタプリタ、デコンパイラ
- Linux x86_64 / AArch64 向け AOT ネイティブコンパイラ（全 112 オペコード、SIMD ベクトル生成）
- Pmd Web：ハンドラを Pmd 自身で書く HTTP/1.1 サーバ（keep-alive、chunked、gzip）
- パッケージマネージャ：パス／レジストリディレクトリ／git 依存とチェックサム付きロックファイル
- MCP サーバ（tools/resources/prompts）、LSP（補完/ホバー/定義）、フレームデバッガ
- AWS Lambda カスタムランタイム

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**ベンチマークと AI サポート：**ネイティブとインタプリタの実測比較（5 回の最良値、起動時間込み。手法と限界の詳細は `benchmarks/RESULTS.md`、再現は `python3 benchmarks/bench.py`）：fib(27) **22.4x**、文字列 **10.7x**、JSON **2.1x**、ベクトル **1.8x**、ファイル I/O ではネイティブが**負け**（**0.4x**）。Pmd Web は `/api/hello` で **2,948 req/s**、検証器は 100k フレームのプログラムを **246 ms** で検査しました。MCP サーバーは **12 ツール**（`check`、`run`、`inspect`、`fmt`、`decompile`、`new`、`benchmark`、`explain`、`repair`、`audit`、`diff`、`budget`）を提供し、構造化診断（安定したエラーコード、フレーム/行位置、修正ヒント）に加え、AI エージェント向けに `llms.txt`、`llms-full.txt`、`AGENTS.md`、実行可能な `examples/agent/` を備えます。

**Pmd 1.0.3 — エージェント向け分析ツール:** `pmd repair` は壊れたプログラムを構造化診断と機械可読なパッチに変え、安全な修正（不足した capability、曖昧でない opcode/capability のタイプミス）を検証が通るまで繰り返し適用します。`pmd audit` は宣言済みと実際に使う capability と全ての副作用箇所を報告し、CI 向けに allow/deny ポリシーの判定を返します。`pmd diff` は正規化 SHA-256 フィンガープリント（コメントや SSA 名の変更は不可視）で2つのプログラムを比較し、opcode/capability/シグネチャの変更と挙動リスクを示します。`pmd budget` は実行フレーム数（定数ループを畳み込み）、呼び出し深度/回数、arena メモリを予算と比較します。4つとも MCP ツール（合計12）でもあり、`--json` と CI 向け終了コードに対応し、分析対象を実行しません。

## ステータス

バージョン 1.0.3（フェーズ 9）。完全な仕様は SPEC.md（英語）です。本ページは要約です。

## 既知の制限

TLS 内蔵なし（リバースプロキシを使用）、HTTP/2/WebSocket なし、クロージャは fn(i64) -> i64 固定、パッケージは完全一致ピン、レジストリはディレクトリ（ホスト型サービスは未提供）。

完全なドキュメント：リポジトリ直下の SPEC.md と README.md。

注：本ページは機械翻訳の要約で、ネイティブレビューは未実施です。
