# Ubuntu に Pmd 1.0.25 をインストールする

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · **ja** · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.25 は単一の `pmd` バイナリとして配布されます。このガイドでは、Ubuntu（および他の Debian 系ディストリビューション）への4つのインストール方法を説明します：`.deb` パッケージ、リリース tarball、同梱の `install.sh` スクリプト、Cargo によるソースビルドです。

> **注意：** Pmd は**まだ Ubuntu/Debian の公式 apt リポジトリに含まれていない**ため、`apt install pmd` は使えません。以下のパッケージを GitHub リリースからダウンロードしてください：<https://github.com/PMD-Lang/pmd/releases/tag/v1.0.25>。

> **glibc と musl:** 通常の tarball は musl 静的ビルドで dlopen できないため、FFI と TLS は "Dynamic loading not supported" で失敗します。SQLite は 1.0.25 から静的リンクされ、すべてのビルドで動作します。FFI/TLS には `pmd-1.0.25-linux-x86_64-glibc.tar.gz`、`pmd-1.0.25-linux-aarch64-glibc.tar.gz`、または `.deb`（glibc、`Depends: libc6 (>= 2.34)`）を使ってください。ネイティブ AOT 出力には影響しません。

## 要件

- Ubuntu 20.04 以降（または他の Debian 系ディストリビューション）、x86_64 または AArch64 (arm64)。
- `.deb` 方式には `sudo` 権限が必要。tarball と `install.sh` 方式はホームディレクトリに sudo なしでインストールできます。
- ソースビルドの場合のみ：Cargo を含む Rust ツールチェーン（<https://rustup.rs>）。Pmd に外部 crate 依存はありません。

## 方法 1 — .deb パッケージ（x86_64、推奨）

v1.0.26 リリースから `pmd_1.0.26_amd64.deb` をダウンロードし、依存関係が自動解決されるよう apt でインストールします：

```bash
sudo apt install ./pmd_1.0.26_amd64.deb
```

（同等：`sudo dpkg -i pmd_1.0.26_amd64.deb`。）バイナリは `/usr/bin/pmd` にインストールされます。`.deb` は現在 amd64 のみ公開されています。arm64 では以下の tarball か `install.sh` を使ってください。

## 方法 2 — リリース tarball（x86_64 または AArch64）

アーキテクチャに合った tarball（`pmd-1.0.26-linux-x86_64.tar.gz` または `pmd-1.0.26-linux-aarch64.tar.gz`）をダウンロードし、展開してバイナリをインストールします：

```bash
tar -xzf pmd-1.0.26-linux-x86_64.tar.gz   # または ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

sudo がない場合はホームディレクトリにインストールし、`~/.local/bin` が `PATH` に含まれていることを確認してください：

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## 方法 3 — install.sh スクリプト

リリースには `install.sh` スクリプトが同梱されています。デフォルトでは `$HOME/.local` にインストールされます（バイナリは `$HOME/.local/bin/pmd`）。プレフィックスを渡すと変更できます（例：`./install.sh /usr/local`）。

GitHub Releases から固定リリース（1.0.26）をダウンロードしてインストール：

```bash
PMD_DOWNLOAD=1 ./install.sh
```

ダウンロード済みの tarball からインストール：

```bash
PMD_TARBALL=./pmd-1.0.26-linux-x86_64.tar.gz ./install.sh
```

`PMD_VERSION` を設定すると別のバージョンに固定できます。スクリプトは x86_64 と AArch64 を自動判定し、インストール先が `PATH` にない場合は警告します。

## 方法 4 — Cargo でソースからビルド

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

ビルドに必要なのは Cargo のみです。Pmd に外部 crate 依存はありません。ソースチェックアウト内では `cargo build --release` の後に `./install.sh` を実行することもでき、`target/release/pmd` を自動で使います。

## インストールの確認

```bash
pmd --version
# pmd 1.0.25
```

任意で、内蔵 Web サーバー（カレントディレクトリと `/health`、`/metrics` を配信）を簡単にテストできます：

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## アンインストール

- **.deb：** `sudo apt remove pmd`
- **tarball / ソースビルド：** `sudo rm /usr/local/bin/pmd`（ホームディレクトリへのインストールは `rm ~/.local/bin/pmd`）。
- **install.sh：** `rm ~/.local/bin/pmd`（カスタムプレフィックスを渡した場合は調整してください）。

## トラブルシューティング

- `pmd: command not found` — インストール先（通常 `~/.local/bin`）が `PATH` にありません。`export PATH="$HOME/.local/bin:$PATH"` を `~/.bashrc` に追加し、新しいターミナルを開いてください。
- アーキテクチャ違い — `uname -m` で確認：`x86_64` では `x86_64`/`amd64` パッケージ、`aarch64`/`arm64` では `aarch64` tarball を使います。

## リンク

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
