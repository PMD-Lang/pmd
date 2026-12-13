#!/bin/sh
# Build Pmd release artifacts into dist/:
#   pmd-<version>-linux-x86_64.tar.gz         musl static-pie
#   pmd-<version>-linux-x86_64-glibc.tar.gz   glibc dynamic
#   pmd-<version>-linux-aarch64.tar.gz        musl static
#   pmd-<version>-linux-aarch64-glibc.tar.gz  glibc dynamic, only
#       when an aarch64 glibc cross toolchain is available
#   pmd_<version>_amd64.deb                   glibc binary,
#       Depends: libc6 (>= 2.34), libsqlite3-0
#   SHA256SUMS
#
# Why two libc flavours (1.0.21): the musl static-pie binary has no
# dynamic loader, so interpreter features that dlopen system
# libraries — SQLite (libsqlite3), FFI, and TLS (system OpenSSL) —
# fail with "Dynamic loading not supported" in that build. The
# glibc dynamic build dlopens normally and is the one to use for
# SQLite/FFI/TLS from the interpreter; the musl build remains for
# environments without a suitable glibc and for native AOT output
# (compiled programs do not depend on the toolchain's libc).
set -eu
cd "$(dirname "$0")/.."
VERSION=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)
DIST=dist
mkdir -p "$DIST"
export PATH="$HOME/.cargo/bin:$PATH"

stage() {
    # stage <tarball-name> <binary-path>
    name=$1
    bin=$2
    dir="$DIST/$name"
    rm -rf "$dir"
    mkdir -p "$dir"
    cp "$bin" "$dir/pmd"
    chmod 755 "$dir/pmd"
    cp README.md SPEC.md CHANGELOG.md LICENSE-MIT NOTICE install.sh llms.txt llms-full.txt AGENTS.md "$dir/"
    cp -r examples "$dir/examples"
    tar --owner=0 --group=0 --numeric-owner -czf "$DIST/$name.tar.gz" -C "$DIST" "$name"
    rm -rf "$dir"
    echo "built $DIST/$name.tar.gz"
}

# --- linux x86_64, musl static ---
if rustup target list --installed 2>/dev/null | grep -qx 'x86_64-unknown-linux-musl'; then
    cargo build --release --target x86_64-unknown-linux-musl
    X86_MUSL_BIN=target/x86_64-unknown-linux-musl/release/pmd
    stage "pmd-$VERSION-linux-x86_64" "$X86_MUSL_BIN"
else
    echo "WARNING: x86_64-unknown-linux-musl not installed; skipping musl x86_64 tarball" >&2
fi

# --- linux x86_64, glibc dynamic ---
cargo build --release --target x86_64-unknown-linux-gnu
X86_GLIBC_BIN=target/x86_64-unknown-linux-gnu/release/pmd
stage "pmd-$VERSION-linux-x86_64-glibc" "$X86_GLIBC_BIN"

# --- linux aarch64, musl static ---
if rustup target list --installed 2>/dev/null | grep -qx 'aarch64-unknown-linux-musl'; then
    # rust-lld is self-contained for musl targets; no cross gcc needed.
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
        cargo build --release --target aarch64-unknown-linux-musl
    stage "pmd-$VERSION-linux-aarch64" \
        target/aarch64-unknown-linux-musl/release/pmd
else
    echo "WARNING: aarch64-unknown-linux-musl target not installed;" >&2
    echo "skipping aarch64 tarball. Install with:" >&2
    echo "  rustup target add aarch64-unknown-linux-musl" >&2
fi

# --- linux aarch64, glibc dynamic (needs a cross sysroot) ---
if command -v aarch64-linux-gnu-gcc >/dev/null 2>&1 && \
   rustup target list --installed 2>/dev/null | grep -qx 'aarch64-unknown-linux-gnu'; then
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
        cargo build --release --target aarch64-unknown-linux-gnu
    stage "pmd-$VERSION-linux-aarch64-glibc" \
        target/aarch64-unknown-linux-gnu/release/pmd
else
    echo "note: no aarch64 glibc cross toolchain (aarch64-linux-gnu-gcc" >&2
    echo "+ aarch64-unknown-linux-gnu target); skipping aarch64-glibc" >&2
    echo "tarball. The aarch64 musl build has the dlopen limitation" >&2
    echo "documented in INSTALL_UBUNTU.md." >&2
fi

# --- .deb amd64 (glibc binary: dlopen works) ---
if command -v dpkg-deb >/dev/null 2>&1; then
    DEBROOT="$DIST/debroot"
    rm -rf "$DEBROOT"
    mkdir -p "$DEBROOT/DEBIAN" "$DEBROOT/usr/bin" \
        "$DEBROOT/usr/share/doc/pmd" "$DEBROOT/usr/share/pmd/examples"
    cp "$X86_GLIBC_BIN" "$DEBROOT/usr/bin/pmd"
    chmod 755 "$DEBROOT/usr/bin/pmd"
    cp README.md SPEC.md CHANGELOG.md LICENSE-MIT NOTICE llms.txt llms-full.txt AGENTS.md "$DEBROOT/usr/share/doc/pmd/"
    cp -r examples/. "$DEBROOT/usr/share/pmd/examples/"
    cat > "$DEBROOT/DEBIAN/control" <<CONTROL
Package: pmd
Version: $VERSION
Section: devel
Priority: optional
Architecture: amd64
Depends: libc6 (>= 2.34), libsqlite3-0
Maintainer: Pham Van Thuong <thuong@pmdlang.com>
Homepage: https://pmdlang.com
Description: Pmd fixed-frame binary language for AI agents
 Verifier, assembler, interpreter, AOT native compiler
 (x86_64/AArch64), Pmd Web HTTP server, package manager,
 MCP/LSP servers and a frame debugger. No external crates.
 This package ships the glibc dynamic build, so interpreter
 SQLite, FFI, and TLS can dlopen system libraries.
CONTROL
    chmod 755 "$DEBROOT" "$DEBROOT/DEBIAN" "$DEBROOT/usr" "$DEBROOT/usr/bin" \
        "$DEBROOT/usr/share" "$DEBROOT/usr/share/doc" "$DEBROOT/usr/share/doc/pmd" \
        "$DEBROOT/usr/share/pmd" "$DEBROOT/usr/share/pmd/examples"
    dpkg-deb --build --root-owner-group "$DEBROOT" \
        "$DIST/pmd_${VERSION}_amd64.deb" >/dev/null
    rm -rf "$DEBROOT"
    echo "built $DIST/pmd_${VERSION}_amd64.deb"
else
    echo "WARNING: dpkg-deb not found; skipping .deb" >&2
fi

# --- checksums ---
cd "$DIST"
# shellcheck disable=SC2035
sha256sum pmd-*.tar.gz pmd_*.deb > SHA256SUMS 2>/dev/null || \
    sha256sum pmd-*.tar.gz > SHA256SUMS
cat SHA256SUMS
