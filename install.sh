#!/bin/sh
# Install Pmd.
#
#   ./install.sh [prefix]              install from this directory
#                                      (expects ./pmd next to the script,
#                                      as in the release tarball, or a
#                                      built target/release/pmd)
#   PMD_TARBALL=path ./install.sh      install from a local tarball
#   PMD_DOWNLOAD=1 ./install.sh        download from GitHub Releases
#                                      (PMD-Lang/pmd; set PMD_VERSION to
#                                      pin a version, default: latest
#                                      known release placeholder below;
#                                      PMD_LIBC=glibc|musl picks the
#                                      build, default glibc on x86_64
#                                      so interpreter SQLite/FFI/TLS
#                                      can dlopen, musl elsewhere)
#
# Default prefix: $HOME/.local (binary lands in $prefix/bin/pmd).
set -eu
PREFIX=${1:-"$HOME/.local"}
VERSION=${PMD_VERSION:-1.0.28}
SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)

case "$(uname -m)" in
    x86_64|amd64) ARCH=x86_64 ;;
    aarch64|arm64) ARCH=aarch64 ;;
    *) echo "unsupported architecture: $(uname -m)" >&2; exit 1 ;;
esac

TMP=""
cleanup() {
    if [ -n "$TMP" ]; then rm -rf "$TMP"; fi
}
trap cleanup EXIT

BIN=""
if [ -n "${PMD_TARBALL:-}" ]; then
    TMP=$(mktemp -d)
    tar -xzf "$PMD_TARBALL" -C "$TMP"
    BIN=$(find "$TMP" -maxdepth 2 -name pmd -type f | head -n 1)
elif [ -n "${PMD_DOWNLOAD:-}" ]; then
    # Release assets are published at github.com/PMD-Lang/pmd releases
    # as pmd-<version>-linux-<arch>[-glibc].tar.gz and
    # pmd-<version>-macos-<arch>.tar.gz (see
    # scripts/package-release.sh). The plain Linux name is the musl
    # static build, which cannot dlopen (no interpreter FFI/TLS).
    case "$(uname -s)" in
        Darwin) OS=macos; SUFFIX="" ;;
        Linux)
            OS=linux
            LIBC=${PMD_LIBC:-}
            if [ -z "$LIBC" ]; then
                if [ "$ARCH" = x86_64 ]; then LIBC=glibc; else LIBC=musl; fi
            fi
            case "$LIBC" in
                glibc) SUFFIX="-glibc" ;;
                musl) SUFFIX="" ;;
                *) echo "PMD_LIBC must be glibc or musl" >&2; exit 1 ;;
            esac
            ;;
        *) echo "unsupported OS: $(uname -s) (Windows: use install.ps1)" >&2; exit 1 ;;
    esac
    if [ "$OS" = macos ] && [ "$ARCH" = aarch64 ]; then ARCH=arm64; fi
    ASSET="pmd-$VERSION-$OS-$ARCH$SUFFIX.tar.gz"
    URL="https://github.com/PMD-Lang/pmd/releases/download/v$VERSION/$ASSET"
    TMP=$(mktemp -d)
    echo "downloading $URL"
    if command -v curl >/dev/null 2>&1; then
        curl -fL "$URL" -o "$TMP/pmd.tar.gz"
    elif command -v wget >/dev/null 2>&1; then
        wget -q "$URL" -O "$TMP/pmd.tar.gz"
    else
        echo "need curl or wget for PMD_DOWNLOAD mode" >&2
        exit 1
    fi
    # Verify against the published SHA256SUMS when a checker exists.
    if command -v curl >/dev/null 2>&1; then
        curl -fsL "https://github.com/PMD-Lang/pmd/releases/download/v$VERSION/SHA256SUMS" -o "$TMP/SHA256SUMS" || true
    fi
    if [ -s "$TMP/SHA256SUMS" ]; then
        EXPECTED=$(grep " $ASSET\$" "$TMP/SHA256SUMS" | awk '{print $1}')
        if [ -n "$EXPECTED" ]; then
            if command -v sha256sum >/dev/null 2>&1; then
                ACTUAL=$(sha256sum "$TMP/pmd.tar.gz" | awk '{print $1}')
            else
                ACTUAL=$(shasum -a 256 "$TMP/pmd.tar.gz" | awk '{print $1}')
            fi
            if [ "$ACTUAL" != "$EXPECTED" ]; then
                echo "checksum mismatch for $ASSET" >&2; exit 1
            fi
            echo "checksum ok: $ASSET"
        fi
    fi
    tar -xzf "$TMP/pmd.tar.gz" -C "$TMP"
    BIN=$(find "$TMP" -maxdepth 2 -name pmd -type f | head -n 1)
elif [ -x "$SCRIPT_DIR/pmd" ]; then
    BIN="$SCRIPT_DIR/pmd"
elif [ -x "$SCRIPT_DIR/target/release/pmd" ]; then
    BIN="$SCRIPT_DIR/target/release/pmd"
else
    echo "no pmd binary found next to install.sh;" >&2
    echo "build first (cargo build --release), set PMD_TARBALL=<tarball>," >&2
    echo "or PMD_DOWNLOAD=1 to fetch from GitHub Releases." >&2
    exit 1
fi

if [ -z "$BIN" ] || [ ! -f "$BIN" ]; then
    echo "could not locate pmd binary in the selected source" >&2
    exit 1
fi

mkdir -p "$PREFIX/bin"
cp "$BIN" "$PREFIX/bin/pmd"
chmod 755 "$PREFIX/bin/pmd"
echo "installed $("$PREFIX/bin/pmd" --version) -> $PREFIX/bin/pmd"
case ":$PATH:" in
    *":$PREFIX/bin:"*) ;;
    *) echo "note: $PREFIX/bin is not on your PATH" ;;
esac
