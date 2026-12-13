# Installing Pmd 1.0.22 on Ubuntu

**en** · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.22 is distributed as a single `pmd` binary. This guide covers four ways to install it on Ubuntu (and other Debian-based distributions): the `.deb` package, a release tarball, the bundled `install.sh` script, and building from source with Cargo.

> **Note:** Pmd is **not yet available in the official Ubuntu/Debian apt repositories**, so `apt install pmd` will not work. Download the packages below from the GitHub release instead: <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.22>.

> **glibc vs musl (1.0.21):** the plain tarballs are musl static builds and cannot dlopen, so interpreter SQLite, FFI, and TLS fail there with "Dynamic loading not supported". Use `pmd-1.0.22-linux-x86_64-glibc.tar.gz` or the `.deb` (which ships the glibc build, `Depends: libc6 (>= 2.34), libsqlite3-0`) for those features. AArch64 is musl-only for now and has the same limitation. Native AOT output is unaffected.

## Requirements

- Ubuntu 20.04 or newer (or another Debian-based distribution) on x86_64 or AArch64 (arm64).
- `sudo` access for the `.deb` method; the tarball and `install.sh` methods can install into your home directory without it.
- For building from source only: a Rust toolchain with Cargo (<https://rustup.rs>). Pmd has no external crate dependencies.

## Option 1 — .deb package (x86_64, recommended)

Download `pmd_1.0.22_amd64.deb` from the v1.0.22 release, then install it with apt so dependencies are resolved automatically:

```bash
sudo apt install ./pmd_1.0.22_amd64.deb
```

(Equivalently: `sudo dpkg -i pmd_1.0.22_amd64.deb`.) This installs the binary as `/usr/bin/pmd`. The `.deb` is currently published for amd64 only; on arm64 use the tarball or `install.sh` below.

## Option 2 — Release tarball (x86_64 or AArch64)

Download the tarball matching your architecture — `pmd-1.0.22-linux-x86_64.tar.gz` or `pmd-1.0.22-linux-aarch64.tar.gz` — then extract and install the binary:

```bash
tar -xzf pmd-1.0.22-linux-x86_64.tar.gz   # or ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

No sudo? Install into your home directory instead and make sure `~/.local/bin` is on your `PATH`:

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## Option 3 — install.sh script

The release ships an `install.sh` script. It installs to `$HOME/.local` by default (binary at `$HOME/.local/bin/pmd`); pass a prefix to change that, e.g. `./install.sh /usr/local`.

Download and install the latest pinned release (1.0.22) from GitHub Releases:

```bash
PMD_DOWNLOAD=1 ./install.sh
```

Or install from a tarball you already downloaded:

```bash
PMD_TARBALL=./pmd-1.0.22-linux-x86_64.tar.gz ./install.sh
```

Set `PMD_VERSION` to pin a different release version. The script detects x86_64 vs AArch64 automatically and warns if the install directory is not on your `PATH`.

## Option 4 — Build from source with Cargo

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

Building needs only Cargo — Pmd has no external crate dependencies. From a source checkout you can also run `./install.sh` after `cargo build --release`; it picks up `target/release/pmd` automatically.

## Verify the installation

```bash
pmd --version
# pmd 1.0.22
```

Optionally, smoke-test the built-in web server (serves the current directory plus `/health` and `/metrics`):

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## Uninstalling

- **.deb:** `sudo apt remove pmd`
- **Tarball / source build:** `sudo rm /usr/local/bin/pmd` (or `rm ~/.local/bin/pmd` for a home-directory install).
- **install.sh:** `rm ~/.local/bin/pmd` (adjust the prefix if you passed a custom one).

## Troubleshooting

- `pmd: command not found` — the install directory (usually `~/.local/bin`) is not on your `PATH`. Add `export PATH="$HOME/.local/bin:$PATH"` to `~/.bashrc` and open a new terminal.
- Wrong architecture — check with `uname -m`: use the `x86_64`/`amd64` packages on `x86_64`, the `aarch64` tarball on `aarch64`/`arm64`.

## Links

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
