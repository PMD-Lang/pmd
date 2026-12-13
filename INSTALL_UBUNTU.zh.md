# 在 Ubuntu 上安装 Pmd 1.0.25

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · **zh** · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.25 以单个 `pmd` 二进制文件形式分发。本指南介绍在 Ubuntu（及其他基于 Debian 的发行版）上的四种安装方式：`.deb` 软件包、发布版 tarball、随附的 `install.sh` 脚本，以及使用 Cargo 从源码构建。

> **注意：** Pmd **尚未进入 Ubuntu/Debian 官方 apt 仓库**，因此 `apt install pmd` 无法使用。请从 GitHub 发布页下载下面的软件包：<https://github.com/PMD-Lang/pmd/releases/tag/v1.0.25>。

> **glibc 与 musl：**普通 tarball 是 musl 静态构建，无法 dlopen，因此 FFI 和 TLS 会以 "Dynamic loading not supported" 失败。SQLite 自 1.0.25 起静态链接，在所有构建中均可运行。FFI/TLS 请使用 `pmd-1.0.25-linux-x86_64-glibc.tar.gz`、`pmd-1.0.25-linux-aarch64-glibc.tar.gz` 或 `.deb`（glibc，`Depends: libc6 (>= 2.34)`）。原生 AOT 输出不受影响。

## 系统要求

- Ubuntu 20.04 或更高版本（或其他基于 Debian 的发行版），架构为 x86_64 或 AArch64 (arm64)。
- `.deb` 方式需要 `sudo` 权限；tarball 和 `install.sh` 方式可安装到主目录，无需 sudo。
- 仅源码构建需要：带 Cargo 的 Rust 工具链（<https://rustup.rs>）。Pmd 没有外部 crate 依赖。

## 方式 1 — .deb 软件包（x86_64，推荐）

从 v1.0.26 发布页下载 `pmd_1.0.26_amd64.deb`，然后用 apt 安装以自动解决依赖：

```bash
sudo apt install ./pmd_1.0.26_amd64.deb
```

（等效命令：`sudo dpkg -i pmd_1.0.26_amd64.deb`。）二进制文件将安装到 `/usr/bin/pmd`。`.deb` 目前仅提供 amd64 版；arm64 请使用下面的 tarball 或 `install.sh`。

## 方式 2 — 发布版 tarball（x86_64 或 AArch64）

下载与你的架构匹配的 tarball——`pmd-1.0.26-linux-x86_64.tar.gz` 或 `pmd-1.0.26-linux-aarch64.tar.gz`——然后解压并安装二进制文件：

```bash
tar -xzf pmd-1.0.26-linux-x86_64.tar.gz   # 或 ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

没有 sudo？可以安装到主目录，并确保 `~/.local/bin` 在 `PATH` 中：

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## 方式 3 — install.sh 脚本

发布版附带 `install.sh` 脚本。默认安装到 `$HOME/.local`（二进制文件位于 `$HOME/.local/bin/pmd`）；传入前缀可更改位置，例如 `./install.sh /usr/local`。

从 GitHub Releases 下载并安装固定的发布版（1.0.26）：

```bash
PMD_DOWNLOAD=1 ./install.sh
```

或从已下载的 tarball 安装：

```bash
PMD_TARBALL=./pmd-1.0.26-linux-x86_64.tar.gz ./install.sh
```

设置 `PMD_VERSION` 可固定其他版本。脚本会自动检测 x86_64 与 AArch64，并在安装目录不在 `PATH` 中时给出警告。

## 方式 4 — 使用 Cargo 从源码构建

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

构建只需要 Cargo——Pmd 没有外部 crate 依赖。在源码目录中，`cargo build --release` 之后也可以运行 `./install.sh`，它会自动使用 `target/release/pmd`。

## 验证安装

```bash
pmd --version
# pmd 1.0.25
```

可选：快速测试内置 Web 服务器（提供当前目录以及 `/health` 和 `/metrics`）：

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## 卸载

- **.deb：** `sudo apt remove pmd`
- **tarball / 源码构建：** `sudo rm /usr/local/bin/pmd`（主目录安装则用 `rm ~/.local/bin/pmd`）。
- **install.sh：** `rm ~/.local/bin/pmd`（若传入了自定义前缀，请相应调整）。

## 故障排查

- `pmd: command not found`——安装目录（通常是 `~/.local/bin`）不在 `PATH` 中。将 `export PATH="$HOME/.local/bin:$PATH"` 加入 `~/.bashrc` 并打开新终端。
- 架构不匹配——用 `uname -m` 检查：`x86_64` 使用 `x86_64`/`amd64` 包，`aarch64`/`arm64` 使用 `aarch64` tarball。

## 链接

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
