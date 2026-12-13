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
- **AI エージェント拡張** — Claude Code プラグイン + 自己ホスト型マーケットプレイス（`claude plugin marketplace add PMD-Lang/pmd`）、Codex プラグイン/スキル、Cursor ルール、VS Code 拡張（`.vsix`、LSP クライアントと MCP プロバイダ付き）、Gemini CLI 拡張、Cline ルール、ポータブルスキル `skills/pmd/`。MCP 設定は常に `command: "pmd"` + `args: ["mcp"]` で、ツールには読み取り専用分析と実行を区別する annotations 付き。ガイド：`docs/AGENT_EXTENSIONS.md`。
- AWS Lambda カスタムランタイム

## Web / Cloud

```sh
./target/release/pmd new --web myweb
./target/release/pmd serve myweb        # http://127.0.0.1:8080/  (/health, /metrics)
./target/release/pmd new --lambda myfn  # AWS Lambda custom runtime scaffold
```

**ベンチマークと AI サポート：**同じワークロードを 11 言語で測定（Pmd インタプリタ/ネイティブ、Rust、Go、C、C++、Java、Zig、Node、Deno、Bun、Python；起動込み best of 5、起動行は best of 20、出力は一致を相互確認；完全な手法・表・制限は `benchmarks/RESULTS.md`、`python3 benchmarks/bench.py` で再現可能）。今回は  の記録とは別の、より混雑した共有ホスト（AMD EPYC 9D64）で測定したため、絶対値はリリース間で直接比較できない；`benchmarks/RESULTS.md` には同一セッションでの最適化前後の測定も記録している。~20% 未満の差は同等とみなす。Pmd ネイティブは vector（7.5 ms）、起動（0.6 ms）、配列スキャン（1.3 ms）で最速、ファイル書き込み+読み取りは Zig と同等（93.6 対 94.0 ms）；fib（8.0 ms）は C/C++/Zig/Rust/Go に負け、Bun/Java/Node/Deno/Python に勝つ；文字列（18.8 ms）は Go/C/Zig/Bun に負け、Rust/C++/Java/Node/Deno/Python に勝つ；JSON（201.5 ms）は Go/Zig/Java/Node/Deno/Python に勝ち、Bun と手書き Rust/C/C++ パーサに負ける（同条件ではない——RESULTS.md 参照）；arrays（7.1 ms）は Rust/Go/C/Zig に負ける。単一 keep-alive 接続の HTTP：Pmd `/api/hello` 4964 req/s 対 Go `net/http` 4893（`/health` 5790 対 4996、`/` 3713 対 4649）。検証器は 100k フレームのプログラムを 171.4 ms で検査した。MCP サーバは **20 ツール** (`check`, `run`, `inspect`, `fmt`, `decompile`, `new`, `benchmark`, `explain`, `repair`, `audit`, `diff`, `budget`, `certify`, `verify_cert`, `record`, `replay`, `difftest`, `telemetry`, `autotune`, `ownership`) を構造化診断（安定したエラーコード、フレーム/行位置、修正ヒント）とともに提供し、`llms.txt`、`llms-full.txt`、`AGENTS.md`、実行可能な `examples/agent/` プログラムも AI エージェント向けに備える。 (Details: CHANGELOG.md.)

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

**Pmd 1.0.3 — エージェント向け分析ツール:** `pmd repair` は壊れたプログラムを構造化診断と機械可読なパッチに変え、安全な修正（不足した capability、曖昧でない opcode/capability のタイプミス）を検証が通るまで繰り返し適用します。`pmd audit` は宣言済みと実際に使う capability と全ての副作用箇所を報告し、CI 向けに allow/deny ポリシーの判定を返します。`pmd diff` は正規化 SHA-256 フィンガープリント（コメントや SSA 名の変更は不可視）で2つのプログラムを比較し、opcode/capability/シグネチャの変更と挙動リスクを示します。`pmd budget` は実行フレーム数（定数ループを畳み込み）、呼び出し深度/回数、arena メモリを予算と比較します。4つとも MCP ツール（合計12）でもあり、`--json` と CI 向け終了コードに対応し、分析対象を実行しません。

**Pmd 1.0.4 — 証明証明書と決定的リプレイ:** `pmd certify` は検証を通ったプログラムに JSON 証明証明書（`pmd-proof-certificate/1`）を発行します。意味的フィンガープリント、宣言済み／使用中の capability、副作用箇所、呼び出し制限、予算の要約を含み、SHA-256 ダイジェストで封印されます。`pmd verify-cert` はプログラムを独立に再検証し全フィールドを再計算するため（無効なら終了コード 1）、証明書が別のプログラム、より広い capability、より高い制限を正当化することはありません。暗号署名ではありません。その capability で実際に検証を通るプログラムには誰でも証明書を発行できます。`pmd record` はインタプリタでプログラムを実行し、全ての capability 副作用（時計、乱数、ファイル、FFI、表示）を順序どおりハッシュチェーン付きで記録します。`pmd replay` は記録された出力を与え直して再実行し、時計や乱数を読まず、ファイルに触れず、FFI も呼ばず、乖離があれば終了コード 1 で終わります。記録には副作用が返したデータが含まれるため、機密として扱ってください。4 つとも MCP ツールでもあります（`certify`、`verify_cert`、`record`、`replay`、合計 16）。

**Pmd 1.0.5 — ベンチマーク拡張と性能修正：**スイートは Go `net/http` との HTTP 比較を含む 11 言語に拡大し、測定済み最適化を 2 ラウンド含む。ラウンド 1：ネイティブファイル I/O は `fstat` サイズちょうどを読み、パスバッファはスタック上（以前：64 KiB 確保して倍増、小さな読み取りごとにヒープ ~192 KiB 増加）、44B 書き込み+読み取り x2000 ネイティブ 81.1 ms（1.0.2、インタプリタより遅い）→ 30.2 ms；インタプリタの `array_len`/`array_i64_get`/`array_f64_get` は読み取りごとに配列全体を複製せずスロットを借用し、x100k 配列スキャン（インタプリタ）2508.5 → 17.2 ms（~146x）；AOT は証明済みオペランドの妥当性検査を省略（x86_64 + AArch64）。ラウンド 2：引数リストは呼び出しごとにヒープではなくスタックに確保——妥当性検査省略と合わせて fib(27) ネイティブ 20.4 ms（1.0.2）→ 4.9 ms；HTTP ハンドラは接続スレッド上で直接呼ばれ、256 MB スタックのスレッド起動もリクエストごとの再検証もない——`/api/hello` は ~2.9x の 9564 req/s、`/` は ~2.3x の 7991 req/s で、Go の 10531/11139 に近い；配列 copy-on-write は `rep movsb` を使用；ベクトルループは SSE2 4 ペアに展開（8 f64/反復）——最後の 2 つは共有 VM ノイズに埋もれるため利得を主張しない。vector/JSON/arrays がネイティブ群に遅れる理由：vector は AVX2 ではなく SSE2 2-wide で、融合なしの 4 パス；JSON はノードごとに確保；配列は set ごとに copy-on-write。`.pd` バイナリ形式バージョン 1.2、112 オペコード、16 MCP ツールは不変。 (Details: CHANGELOG.md.)

**Pmd 1.0.6 — vector、JSON、小配列の性能：**AVX2 ランタイムディスパッチ（CPUID/OSXSAVE/XCR0、SSE2 フォールバック）と binop/binop/cmp/select_zero/reduce_sum チェーンの融合（単一ループ、中間ベクトルなし；AArch64 は NEON）により、同一セッションで vector ネイティブが 220.5 → 7.8 ms、11 言語表で最速の 7.5 ms になった。JSON はネイティブランタイムでゼロコピー文字列スライス、チャンク化 stringify、整数高速パス、O(1) の保存済み深さを得て、インタプリタでは Arc 共有値と死んだソースのムーブを得た（JSON インタプリタ同一セッション 575.8 → ~290 ms）。ソースが死んでいることが証明できる場合は配列をその場で set し、小さな非エスケープ配列は 128 バイトのスタック scratch を使う（arrays ネイティブ同一セッション 12.2 → 7.1 ms）。単独の AVX2 cmp/select_zero はまだ個別に発行されない。`.pd` バイナリ形式バージョン 1.2、112 opcode、16 MCP ツールは不変。

**Pmd 1.0.7 — Windows/macOS バックエンド、SQLite、WebSocket、TLS：** `pmd build --target windows-x86_64` は PE32+ コンソール実行ファイル（kernel32 インポート: VirtualAlloc、GetStdHandle、WriteFile、ExitProcess）を、`--target macos-arm64` は Mach-O arm64 実行ファイル（libSystem `_mmap`/`_write`/`_exit`、アドホック署名）を出力します。どちらも 1.0.7 では 59 opcode のインライン・コア部分集合のみで、ホスト操作 opcode（文字列、JSON、ファイル I/O、FFI、SQLite、`print_str`/`print_f`）は名前付きで拒否されます。つまり Windows/macOS の完全なパリティではなく、Linux x86_64/AArch64 が引き続き全 116 opcode のターゲットです。新しい SQLite opcode 4 つ（`sqlite_open`/`sqlite_exec`/`sqlite_query`/`sqlite_close`、0xd3–0xd6、capability `db`）は、インタープリタと Linux ネイティブバイナリで dlopen 経由でシステム `libsqlite3` を使います。クエリ結果はオブジェクトの JSON 配列です（上限 100,000 行）。Pmd Web には RFC 6455 WebSocket echo エンドポイント `/ws`（テキスト/バイナリのエコー、ping→pong、クローズハンドシェイク。プログラマブルな pub/sub バスではありません）と、システム OpenSSL による組み込み TLS 終端（`pmd serve --tls-cert PEM --tls-key PEM`。libssl がなければ起動エラーで、黙って平文にフォールバックしません）が加わりました。GitHub Actions は macOS/Windows/Ubuntu（x86_64 + ARM64）マトリクスで PE/Mach-O/ELF 出力をネイティブ実行します。`.pd` バイナリ形式バージョン 1.2 は不変、ISA は 116 opcode、MCP は 16 ツールのままです。 (Details: CHANGELOG.md.)

**Pmd 1.0.12 — ネイティブ性能：** x86_64 コード生成はステップ予算をカウントダウンし、前フレーム結果を rax にキャッシュし、const_i64 を即値に畳み込み、小さい scratch 配列を SSE で埋め、const_str/str_len/str_slice/str_concat/str_index_of/json_get/json_at/json_len をインライン化しました（エラー経路は埋め込みランタイムのまま）。同一セッション best-of-9（起動込み）：fib(27) 5.14→3.57 ms、strings x200k 10.41→6.32 ms、JSON x200k 130.03→74.24 ms、小配列 x200k 7.34→1.75 ms（共有 VM、ノイズあり）。バイナリ形式 1.2、116 opcode、16 MCP ツールは不変です。

## ステータス

バージョン 1.0.27（フェーズ 9）。完全な仕様は SPEC.md（英語）です。本ページは要約です。

## 既知の制限

TLS 内蔵なし（リバースプロキシを使用）、HTTP/2/WebSocket なし、クロージャは fn(i64) -> i64 固定、パッケージは完全一致ピン、レジストリはディレクトリ（ホスト型サービスは未提供）。

完全なドキュメント：リポジトリ直下の SPEC.md と README.md。

注：本ページは機械翻訳の要約で、ネイティブレビューは未実施です。

## ポジショニング

Pmd は AI ネイティブな安全実行ランタイムを目指します。人間が要件と制限を定め、エージェントがプログラムを生成し、検証器が実行前に確認し、ケイパビリティが副作用を制限します。WebAssembly/eBPF/LLVM IR/PCC との正直な比較と検証器の限界は `docs/POSITIONING.md` を参照。エージェントと公平ベンチマークは `benchmarks/agent_harness.py` と `benchmarks/fair_vector.py` にあります。模擬エージェント結果はパイプライン確認であり、モデルの証拠ではありません。

## プルーフパック

`docs/PROOF_PACK.md` に再現可能なエンドツーエンド確認を記録：クリーンソースからのビルド、Pmd による Web サイト配信、Pmd + SQLite API（`examples/proof_pack/`）、実 HTTP 負荷テスト（`benchmarks/proof_pack.py`、2000 リクエスト・同時 16、2026-12-12 共有 VM でエラー 0）。

## Windows 修正、`.well-known`、性能

Windows PE ライターは `write_all` ヘルパーの `[rsp+disp]` ローカルに SIB バイトを出すようになり（ないと変位が誤った SIB として解釈された）、コア部分集合の階乗テストはジャンプ前に `%one` を定義して全ホストでインタープリタ出力を検証し、インタープリタは Windows で `LoadLibraryA` 経由で SQLite を読み込む（`winsqlite3.dll`、次に `sqlite3.dll`。ライブラリがなければ従来どおり名前付きエラー `libsqlite3 not found`）。`pmd serve` は最初のパスセグメントがちょうど `.well-known` の場合に配信し（例: `/.well-known/mcp.json`）、他のドットセグメントは 403 のまま。インタープリタは呼び出しごとのセグメント名/コールスタック項目やスロットバッファの割り当てをやめ、dead-source キャッシュをセグメントで索引し、文字列/JSON/ベクトルのオペランドをクローンせず peek する。x86_64 ネイティブコードは、用途がすべて即値に畳まれる `const_i64` の実体化を省き、`arg`/`arg_push`/`call` を通して引数リストポインタを rax にキャッシュする。バイナリ形式 1.2、116 opcode、16 MCP ツールは不変。Windows ネイティブ実行は windows-2025 CI ジョブでの確認が引き続き必要。

## 技術レビュー修正

Repair はデフォルトで capability を追加しません。`--allow-capability-escalation` または `--allow a,b` で承認し（`--deny` が常に優先）、すべての capability 判断は監査証跡に記録されます。Repair パッチは型を認識し、返す前に再アセンブルして検証されます（i64+str の `add_i` が `add_f` を提案することはもうありません）。未定義変数は、候補が一意で検証済みの場合のみ自動修正されます。Verifier は静的に証明できる配列の範囲外インデックス（定数インデックス+既知の長さ、負のインデックス、空配列）を拒否するようになりました。動的インデックスは実行時チェックを維持します。Proof certificate は範囲/TCB を埋め込み、古いバージョン、改変されたバイト、変更された capability、未知のフィールド、不一致のプログラムを拒否します。SQLite ローダーの失敗は、試行したすべての候補、OS ローダーのエラー、不足している `sqlite3_*` シンボルを示します（`PMD_SQLITE_LIBRARY` でライブラリを固定可能）。シード付き差分/ファズテストがインタープリタ、oracle、ネイティブを比較します。正直な制限（構文の冗長さ、大規模プログラム、未証明のトークン節約、ネイティブ HTTP、repair の意図理解）は `docs/LIMITATIONS.md` に記載されています。トークン節約の数値は主張しません。バイナリ形式 1.2、116 opcode、16 MCP ツールは不変です。

## 差分テスト、境界証拠、テレメトリ

差分テストエンジン（`pmd difftest`、シード付き 10,000 プログラムを oracle + ネイティブ部分集合と比較）、証明書の静的境界証拠（定数 + 区間解析）、オプトインの命令単位テレメトリ（`pmd telemetry`）。MCP は 18 ツールに。

## バージョン付きメモリ所有権

メインコード内の所有 `vec<f64>` バッファに対するバージョン付きメモリ所有権：`own NAME vec_f64 COUNT gen KIND [PARAM]` でバッファを宣言し、`%s = own_snapshot NAME` で不変スナップショットと世代トークンを取得、`%n = own_mutate %token %vec` で現在のトークンを消費して新しいベクトルを設置し、次の世代を返します。検証器はバッファごとの現在のトークンを追跡し、古いトークン、エイリアス競合、二重変更、変更後のスナップショット、カウントループ内の変更、条件付き変更の後のさらなる変更、関数内の所有権を拒否します。古いスナップショットは通常のベクトルとして読み続けられます。実行時の世代チェックは決して無効化されません。新規オペコードなし（116 のまま）、バイナリ形式 1.2 は不変です（所有バッファは arena descriptor kind=1 を使い、旧検証器は fail-closed で拒否します。加えて `load_arena` フレームの flags バイト）。`pmd ownership <file> [--json]` と MCP ツール `ownership` が証拠を報告し、MCP は 20 ツールになります。

## 拡張 SIMD 演算子融合

ネイティブ x86_64 の融合ベクトルチェーンは、最大 3 つの連鎖した f64 binop に任意の cmp/select_zero フィルタを組み合わせ、reduce_sum または格納されるベクトルで終わる形に加え、裸の filter-reduce と 1 binop の map-reduce をカバーします。単独の vec cmp/select/select_zero は AVX2 を生成し、SSE2/スカラーフォールバックは不変で、width cap は引き続き SSE2 を強制し、fusion=off はチェーン融合を無効化して同一の結果を返します。新規オペコードはなく（116）、バイナリ形式 1.2 は不変、MCP は 20 ツールのままで、246 テストがあります。AArch64 NEON 生成とインタプリタは不変で、packed reduce_sum は従来どおり再結合します。

## リニアスキャンレジスタ割り当て

Native x86_64 AOT allocates scalar i64/bool/f64 values to r8..r11 by linear scan over SSA live intervals; the frame slot stays the spill home, intervals end at calls/merges/loop boundaries, and `PMD_REGALLOC=off` restores pure frame-slot emission. AArch64 and the interpreter are unchanged. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 251 tests.
ZoneMap block skipping: the interpreter caches per-block min/max metadata over arena/owned vec<f64> buffers (keyed by ownership generation) and skips blocks that provably cannot match cmp+select_zero+reduce_sum or cmp+reduce_count patterns; results are bit-identical, PMD_ZONEMAP=off disables it, `pmd zonemap` reports metadata. A glibc dynamic Linux build ships next to the musl static one (musl cannot dlopen, so interpreter SQLite/FFI/TLS need the glibc build or .deb), and an empty-main native-compiler panic is fixed. No new opcodes (116), binary format 1.2 unchanged, MCP still 20 tools, 258 tests.

Columnar execution: a host-side typed-column engine converts row-shaped data (a JSON array of objects, the `sqlite_query` shape, or a program's arena/owned buffers) into f64/i64/bool/dictionary-encoded string columns with validity bitmaps and per-block zone-map metadata; one comparison filter plus one `count`/`sum`/`min`/`max`/`avg` aggregate runs in 1024-row batches with block skipping, via `pmd columnar <file.json|file.pds> [--where col>value] [--agg sum:col] [--json]` and the MCP `columnar` tool. Nulls never match a filter and are skipped by aggregates; sums are bit-identical to a row scan; `PMD_COLUMNAR=off` is that row fallback. Conversion costs real time: at 1M rows a single query on fresh data loses to the row scan (first-query ratio about 0.19x) and the table breaks even after roughly 5 repeated queries. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 21 tools, 265 tests.
Formal soundness verification: a 21-opcode i64/bool core fragment carries a typing-derivation proof object that an independent checker re-derives from the program; forged, edited, resealed, stale, or wrong-program proofs are rejected. Theorem core-soundness/1: reference-semantics evaluation is never stuck — it completes or ends in a defined error (overflow, division by zero, call depth, call budget) within (call_budget + 1) * frames steps. Definedness/dominance is required; the other 95 opcodes, native AOT codegen, and host memory safety are explicitly not covered (docs/FORMAL.md). Surfaces: `pmd formal`, the MCP `formal` tool, and certificate `formalEvidence`. No new opcodes (116), binary format 1.2 unchanged, MCP grows to 22 tools, 273 tests.

Application hardening and example applications: Application-hardening fixes and example applications: native x86_64 host-effect opcodes inside functions no longer segfault (segment stack alignment), interpreter stdout streams as lines print (survives runtime errors and FFI exit, ordered against FFI write), ZoneMap site detection no longer drops prunable sites after derived-vector filter-reduce, and examples/apps adds a REST+SQLite web app, CLI/JSON/FFI tools, and a data pipeline with independent acceptance suites; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 279 tests.

- 1.0.25: Repair hardening and static SQLite: Repair-loop hardening measured on a 48-program broken-code corpus (oracle-judged, 54/54 with MCP parity): lane fixes apply when downstream lanes disambiguate, opcode typos apply with a clear edit-distance margin, function/label/global/arena name typos repair like value typos, bounds diagnostics classify as PMD_BOUNDS; SQLite linked statically (vendored public-domain amalgamation 3.55.0) so cap db works in musl builds, AArch64 glibc asset added; kv_store and repair_lab example apps; version-consistency audit gate; no new opcodes (116), binary format 1.2 unchanged, MCP still 22 tools, 301 tests.
