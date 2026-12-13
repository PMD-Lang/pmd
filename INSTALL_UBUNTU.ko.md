# Ubuntu에 Pmd 1.0.25 설치하기

[en](INSTALL_UBUNTU.md) · [vi](INSTALL_UBUNTU.vi.md) · [zh](INSTALL_UBUNTU.zh.md) · [ja](INSTALL_UBUNTU.ja.md) · **ko** · [ru](INSTALL_UBUNTU.ru.md) · [de](INSTALL_UBUNTU.de.md) · [fr](INSTALL_UBUNTU.fr.md) · [es](INSTALL_UBUNTU.es.md) · [pt](INSTALL_UBUNTU.pt.md) · [it](INSTALL_UBUNTU.it.md) · [nl](INSTALL_UBUNTU.nl.md)

Pmd 1.0.25은 단일 `pmd` 바이너리로 배포됩니다. 이 가이드에서는 Ubuntu(및 기타 Debian 기반 배포판)에 설치하는 네 가지 방법, 즉 `.deb` 패키지, 릴리스 tarball, 함께 제공되는 `install.sh` 스크립트, Cargo로 소스에서 빌드하는 방법을 설명합니다.

> **참고:** Pmd는 **아직 Ubuntu/Debian 공식 apt 저장소에 없으므로** `apt install pmd`는 동작하지 않습니다. 아래 패키지를 GitHub 릴리스에서 다운로드하세요: <https://github.com/PMD-Lang/pmd/releases/tag/v1.0.25>.

> **glibc와 musl:** 일반 tarball은 musl 정적 빌드라 dlopen할 수 없어 FFI와 TLS가 "Dynamic loading not supported"로 실패합니다. SQLite는 1.0.25부터 정적 링크되어 모든 빌드에서 동작합니다. FFI/TLS에는 `pmd-1.0.25-linux-x86_64-glibc.tar.gz`, `pmd-1.0.25-linux-aarch64-glibc.tar.gz` 또는 `.deb`(glibc, `Depends: libc6 (>= 2.34)`)를 사용하세요. 네이티브 AOT 출력에는 영향이 없습니다.

## 요구 사항

- Ubuntu 20.04 이상(또는 기타 Debian 기반 배포판), x86_64 또는 AArch64(arm64).
- `.deb` 방식에는 `sudo` 권한이 필요합니다. tarball과 `install.sh` 방식은 홈 디렉터리에 sudo 없이 설치할 수 있습니다.
- 소스 빌드 시에만: Cargo가 포함된 Rust 툴체인(<https://rustup.rs>). Pmd는 외부 crate 의존성이 없습니다.

## 방법 1 — .deb 패키지(x86_64, 권장)

v1.0.25 릴리스에서 `pmd_1.0.25_amd64.deb`를 다운로드한 뒤, 의존성이 자동 해결되도록 apt로 설치합니다:

```bash
sudo apt install ./pmd_1.0.25_amd64.deb
```

(동등한 명령: `sudo dpkg -i pmd_1.0.25_amd64.deb`.) 바이너리는 `/usr/bin/pmd`에 설치됩니다. `.deb`는 현재 amd64용만 제공되며, arm64에서는 아래 tarball이나 `install.sh`를 사용하세요.

## 방법 2 — 릴리스 tarball(x86_64 또는 AArch64)

아키텍처에 맞는 tarball(`pmd-1.0.25-linux-x86_64.tar.gz` 또는 `pmd-1.0.25-linux-aarch64.tar.gz`)을 다운로드한 뒤 압축을 풀고 바이너리를 설치합니다:

```bash
tar -xzf pmd-1.0.25-linux-x86_64.tar.gz   # 또는 ...-aarch64.tar.gz
sudo install -m 755 pmd /usr/local/bin/pmd
```

sudo가 없다면 홈 디렉터리에 설치하고 `~/.local/bin`이 `PATH`에 있는지 확인하세요:

```bash
mkdir -p ~/.local/bin
install -m 755 pmd ~/.local/bin/pmd
```

## 방법 3 — install.sh 스크립트

릴리스에는 `install.sh` 스크립트가 포함되어 있습니다. 기본적으로 `$HOME/.local`에 설치되며(바이너리는 `$HOME/.local/bin/pmd`), 접두사를 전달하면 변경할 수 있습니다(예: `./install.sh /usr/local`).

GitHub Releases에서 고정된 릴리스(1.0.25)를 다운로드해 설치:

```bash
PMD_DOWNLOAD=1 ./install.sh
```

이미 다운로드한 tarball에서 설치:

```bash
PMD_TARBALL=./pmd-1.0.25-linux-x86_64.tar.gz ./install.sh
```

`PMD_VERSION`을 설정하면 다른 버전으로 고정할 수 있습니다. 스크립트는 x86_64와 AArch64를 자동 감지하고, 설치 디렉터리가 `PATH`에 없으면 경고합니다.

## 방법 4 — Cargo로 소스에서 빌드

```bash
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
sudo install -m 755 target/release/pmd /usr/local/bin/pmd
```

빌드에는 Cargo만 있으면 됩니다. Pmd는 외부 crate 의존성이 없습니다. 소스 체크아웃에서는 `cargo build --release` 후 `./install.sh`를 실행해도 되며, `target/release/pmd`를 자동으로 사용합니다.

## 설치 확인

```bash
pmd --version
# pmd 1.0.25
```

선택 사항으로 내장 웹 서버(현재 디렉터리와 `/health`, `/metrics` 제공)를 간단히 테스트할 수 있습니다:

```bash
pmd serve --host 127.0.0.1 --port 8080
curl http://127.0.0.1:8080/health
```

## 제거

- **.deb:** `sudo apt remove pmd`
- **tarball / 소스 빌드:** `sudo rm /usr/local/bin/pmd`(홈 디렉터리 설치는 `rm ~/.local/bin/pmd`).
- **install.sh:** `rm ~/.local/bin/pmd`(사용자 지정 접두사를 전달했다면 그에 맞게 조정).

## 문제 해결

- `pmd: command not found` — 설치 디렉터리(보통 `~/.local/bin`)가 `PATH`에 없습니다. `export PATH="$HOME/.local/bin:$PATH"`를 `~/.bashrc`에 추가하고 새 터미널을 여세요.
- 아키텍처 불일치 — `uname -m`으로 확인하세요. `x86_64`에서는 `x86_64`/`amd64` 패키지, `aarch64`/`arm64`에서는 `aarch64` tarball을 사용합니다.

## 링크

- Website: <https://pmdlang.com>
- Source & releases: <https://github.com/PMD-Lang/pmd>
- Maintainer: Pham Van Thuong <thuong@pmdlang.com>
