# Cài đặt Pmd 1.0.23 trên Ubuntu

[en](INSTALL_UBUNTU.md) · **vi** · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · [ko](INSTALL_UBUNTU.ko.md) · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.23 được phân phối dưới dạng một binary duy nhất tên `pmd`. Hướng dẫn này gồm bốn cách cài trên Ubuntu (và các bản phân phối dựa trên Debian khác): gói `.deb`, tarball bản phát hành, script `install.sh` đi kèm, và build từ mã nguồn bằng Cargo.

> **Lưu ý:** Pmd **chưa có trong kho apt chính thức của Ubuntu/Debian**, nên `apt install pmd` sẽ không hoạt động. Hãy tải các gói bên dưới từ bản phát hành trên GitHub: <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.23>.

> **glibc và musl (1.0.21):** tarball thường là bản musl static, không dlopen được nên SQLite, FFI và TLS ở interpreter sẽ lỗi "Dynamic loading not supported". Dùng `pmd-1.0.23-linux-x86_64-glibc.tar.gz` hoặc gói `.deb` (bản glibc, `Depends: libc6 (>= 2.34), libsqlite3-0`) cho các tính năng đó. AArch64 hiện chỉ có musl và cùng giới hạn này. Binary native AOT không bị ảnh hưởng.

## Yêu cầu

- Ubuntu 20.04 trở lên (hoặc bản phân phối dựa trên Debian khác) trên x86_64 hoặc AArch64 (arm64).
- Quyền `sudo` cho cách cài `.deb`; cách tarball và `install.sh` có thể cài vào thư mục home mà không cần sudo.
- Chỉ khi build từ mã nguồn: toolchain Rust kèm Cargo (<https://rustup.rs>). Pmd không phụ thuộc crate bên ngoài nào.

## Cách 1 — Gói .deb (x86_64, khuyến nghị)

Tải `pmd_1.0.23_amd64.deb` từ bản phát hành v1.0.23, rồi cài bằng apt để tự xử lý phụ thuộc:

```bash
sudo apt install ./pmd_1.0.23_amd64.deb
```

(Hoặc tương đương: `sudo dpkg -i pmd_1.0.23_amd64.deb`.) Binary sẽ được cài tại `/usr/bin/pmd`. Gói `.deb` hiện chỉ có cho amd64; trên arm64 hãy dùng tarball hoặc `install.sh` bên dưới.

## Cách 2 — Tarball bản phát hành (x86_64 hoặc AArch64)

Tải tarball đúng kiến trúc máy của bạn — `pmd-1.0.23-linux-x86_64.tar.gz` hoặc `pmd-1.0.23-linux-aarch64.tar.gz` — rồi giải nén và cài binary:

```bash
tar -xzf pmd-1.0.23-linux-x86_64.tar.gz   # hoặc ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

Không có sudo? Cài vào thư mục home và đảm bảo `~/.local/bin` nằm trong `PATH`:

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## Cách 3 — Script install.sh

Bản phát hành đi kèm script `install.sh`. Mặc định script cài vào `$HOME/.local` (binary tại `$HOME/.local/bin/pmd`); truyền prefix để đổi, ví dụ `./install.sh /usr/local`.

Tải và cài bản phát hành đã ghim (1.0.23) từ GitHub Releases:

```bash
PMD_DOWNLOAD=1 ./install.sh
```

Hoặc cài từ tarball đã tải sẵn:

```bash
PMD_TARBALL=./pmd-1.0.23-linux-x86_64.tar.gz ./install.sh
```

Đặt `PMD_VERSION` để ghim phiên bản khác. Script tự nhận diện x86_64 hay AArch64 và cảnh báo nếu thư mục cài chưa nằm trong `PATH`.

## Cách 4 — Build từ mã nguồn bằng Cargo

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

Build chỉ cần Cargo — Pmd không phụ thuộc crate bên ngoài. Trong thư mục mã nguồn, sau `cargo build --release` bạn cũng có thể chạy `./install.sh`; script sẽ tự lấy `target/release/pmd`.

## Kiểm chứng cài đặt

```bash
pmd --version
# pmd 1.0.23
```

Tùy chọn, kiểm tra nhanh web server tích hợp (phục vụ thư mục hiện tại cùng `/health` và `/metrics`):

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## Gỡ cài đặt

- **.deb:** `sudo apt remove pmd`
- **Tarball / build từ nguồn:** `sudo rm /usr/local/bin/pmd` (hoặc `rm ~/.local/bin/pmd` nếu cài vào thư mục home).
- **install.sh:** `rm ~/.local/bin/pmd` (điều chỉnh prefix nếu bạn đã truyền prefix tùy chỉnh).

## Xử lý sự cố

- `pmd: command not found` — thư mục cài (thường là `~/.local/bin`) chưa nằm trong `PATH`. Thêm `export PATH="$HOME/.local/bin:$PATH"` vào `~/.bashrc` rồi mở terminal mới.
- Sai kiến trúc — kiểm tra bằng `uname -m`: dùng gói `x86_64`/`amd64` trên `x86_64`, tarball `aarch64` trên `aarch64`/`arm64`.

## Liên kết

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
