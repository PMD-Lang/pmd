#!/bin/sh
# Build Pmd release artifacts into dist/:
#   pmd-<version>-linux-x86_64.tar.gz         musl static-pie
#   pmd-<version>-linux-x86_64-glibc.tar.gz   glibc dynamic
#   pmd-<version>-linux-aarch64.tar.gz        musl static
#   pmd-<version>-linux-aarch64-glibc.tar.gz  glibc dynamic, only
#       when an aarch64 glibc cross toolchain is available
#   pmd_<version>_amd64.deb                   glibc binary,
#       Depends: libc6 (>= 2.34)
#   pmd-<version>.vsix                        VS Code extension
#   SHA256SUMS
#
# Why two libc flavours (1.0.21): the musl static-pie binary has no
# dynamic loader, so interpreter features that dlopen system
# libraries — FFI and TLS (system OpenSSL) — fail with "Dynamic
# loading not supported" in that build. The glibc dynamic build
# dlopens normally and is the one to use for FFI/TLS from the
# interpreter; the musl build remains for environments without a
# suitable glibc and for native AOT output (compiled programs do
# not depend on the toolchain's libc).
#
# SQLite: every release binary links the vendored
# public-domain amalgamation statically (PMD_STATIC_SQLITE=1), so
# `cap db` works in all flavours including musl. Cross C compiler
# selection: $PMD_SQLITE_CC_<TARGET> wins; then a target gcc
# (musl-gcc / aarch64-linux-musl-gcc / aarch64-linux-gnu-gcc /
# aarch64-none-linux-gnu-gcc); then clang with
# $PMD_MUSL_X86_SYSROOT / $PMD_MUSL_AARCH64_SYSROOT.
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
    cp README.md SPEC.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE NOTICE install.sh llms.txt llms-full.txt AGENTS.md GEMINI.md gemini-extension.json .mcp.json "$dir/"
    cp -r examples "$dir/examples"
    # AI-agent packaging: skill, Claude/Codex plugins, Cursor /
    # Cline rules, Gemini context, VS Code extension source,
    # per-client MCP config samples, install guide.
    cp -r skills .claude .agents .claude-plugin .codex-plugin .cursor .muserules .vscode editors agents "$dir/"
    mkdir -p "$dir/docs"
    cp docs/AGENT_EXTENSIONS.md "$dir/docs/"
    # Normalize permissions (1.0.27): the source tree may carry
    # group-only modes (0660/0770) that make docs/examples
    # unreadable for other users once the tarball is extracted
    # as root. Directories 755, files 644, executables 755.
    find "$dir" -type d -exec chmod 755 {} +
    find "$dir" -type f -exec chmod 644 {} +
    chmod 755 "$dir/pmd" "$dir/install.sh"
    if [ -f "$dir/examples/lambda/bootstrap" ]; then
        chmod 755 "$dir/examples/lambda/bootstrap"
    fi
    tar --owner=0 --group=0 --numeric-owner -czf "$DIST/$name.tar.gz" -C "$DIST" "$name"
    rm -rf "$dir"
    echo "built $DIST/$name.tar.gz"
}

# sqlite_cc <env-name> <gcc-names...> -- sets SQLITE_CC/SQLITE_CFLAGS
sqlite_cc() {
    env_name=$1; shift
    eval "override=\${$env_name:-}"
    if [ -n "$override" ]; then
        SQLITE_CC=$override; SQLITE_CFLAGS=${PMD_SQLITE_CFLAGS:-}; return 0
    fi
    for gcc in "$@"; do
        if command -v "$gcc" >/dev/null 2>&1; then
            SQLITE_CC=$gcc; SQLITE_CFLAGS=""; return 0
        fi
    done
    return 1
}

# --- linux x86_64, musl static ---
if rustup target list --installed 2>/dev/null | grep -qx 'x86_64-unknown-linux-musl'; then
    if sqlite_cc PMD_SQLITE_CC_X86_MUSL musl-gcc x86_64-linux-musl-gcc; then :;
    elif [ -n "${PMD_MUSL_X86_SYSROOT:-}" ] && command -v clang >/dev/null 2>&1; then
        SQLITE_CC=clang
        SQLITE_CFLAGS="--target=x86_64-linux-musl --sysroot=$PMD_MUSL_X86_SYSROOT"
    else
        echo "ERROR: no musl C compiler for static SQLite (install musl-tools" >&2
        echo "or set PMD_SQLITE_CC_X86_MUSL / PMD_MUSL_X86_SYSROOT)" >&2; exit 1
    fi
    PMD_STATIC_SQLITE=1 PMD_SQLITE_CC="$SQLITE_CC" PMD_SQLITE_CFLAGS="$SQLITE_CFLAGS" \
        cargo build --release --target x86_64-unknown-linux-musl
    X86_MUSL_BIN=target/x86_64-unknown-linux-musl/release/pmd
    stage "pmd-$VERSION-linux-x86_64" "$X86_MUSL_BIN"
else
    echo "WARNING: x86_64-unknown-linux-musl not installed; skipping musl x86_64 tarball" >&2
fi

# --- linux x86_64, glibc dynamic ---
PMD_STATIC_SQLITE=1 cargo build --release --target x86_64-unknown-linux-gnu
X86_GLIBC_BIN=target/x86_64-unknown-linux-gnu/release/pmd
stage "pmd-$VERSION-linux-x86_64-glibc" "$X86_GLIBC_BIN"

# --- linux aarch64, musl static ---
if rustup target list --installed 2>/dev/null | grep -qx 'aarch64-unknown-linux-musl'; then
    # rust-lld is self-contained for musl targets; the amalgamation
    # still needs a musl-target C compiler.
    if sqlite_cc PMD_SQLITE_CC_AARCH64_MUSL aarch64-linux-musl-gcc; then :;
    elif [ -n "${PMD_MUSL_AARCH64_SYSROOT:-}" ] && command -v clang >/dev/null 2>&1; then
        SQLITE_CC=clang
        SQLITE_CFLAGS="--target=aarch64-linux-musl --sysroot=$PMD_MUSL_AARCH64_SYSROOT"
    else
        echo "ERROR: no aarch64 musl C compiler for static SQLite" >&2; exit 1
    fi
    PMD_STATIC_SQLITE=1 PMD_SQLITE_CC="$SQLITE_CC" PMD_SQLITE_CFLAGS="$SQLITE_CFLAGS" \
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
AARCH64_GLIBC_GCC=""
for gcc in aarch64-linux-gnu-gcc aarch64-none-linux-gnu-gcc; do
    if command -v "$gcc" >/dev/null 2>&1; then AARCH64_GLIBC_GCC=$gcc; break; fi
done
if [ -n "$AARCH64_GLIBC_GCC" ] && \
   rustup target list --installed 2>/dev/null | grep -qx 'aarch64-unknown-linux-gnu'; then
    PMD_STATIC_SQLITE=1 PMD_SQLITE_CC="$AARCH64_GLIBC_GCC" \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER="$AARCH64_GLIBC_GCC" \
        cargo build --release --target aarch64-unknown-linux-gnu
    stage "pmd-$VERSION-linux-aarch64-glibc" \
        target/aarch64-unknown-linux-gnu/release/pmd
else
    echo "note: no aarch64 glibc cross toolchain; skipping aarch64-glibc" >&2
    echo "tarball (CI builds it natively on the ARM64 runner). The" >&2
    echo "aarch64 musl build still has the FFI/TLS dlopen limitation" >&2
    echo "documented in INSTALL_UBUNTU.md; SQLite is linked statically." >&2
fi

# --- .deb amd64 (glibc binary: dlopen works) ---
if command -v dpkg-deb >/dev/null 2>&1; then
    DEBROOT="$DIST/debroot"
    rm -rf "$DEBROOT"
    mkdir -p "$DEBROOT/DEBIAN" "$DEBROOT/usr/bin" \
        "$DEBROOT/usr/share/doc/pmd" "$DEBROOT/usr/share/pmd/examples"
    cp "$X86_GLIBC_BIN" "$DEBROOT/usr/bin/pmd"
    chmod 755 "$DEBROOT/usr/bin/pmd"
    cp README.md SPEC.md CHANGELOG.md LICENSE-MIT LICENSE-APACHE NOTICE llms.txt llms-full.txt AGENTS.md docs/AGENT_EXTENSIONS.md "$DEBROOT/usr/share/doc/pmd/"
    cp -r examples/. "$DEBROOT/usr/share/pmd/examples/"
    # Normalize permissions as in the tarballs (1.0.27).
    find "$DEBROOT/usr" -type d -exec chmod 755 {} +
    find "$DEBROOT/usr" -type f -exec chmod 644 {} +
    chmod 755 "$DEBROOT/usr/bin/pmd"
    if [ -f "$DEBROOT/usr/share/pmd/examples/lambda/bootstrap" ]; then
        chmod 755 "$DEBROOT/usr/share/pmd/examples/lambda/bootstrap"
    fi
    cat > "$DEBROOT/DEBIAN/control" <<CONTROL
Package: pmd
Version: $VERSION
Section: devel
Priority: optional
Architecture: amd64
Depends: libc6 (>= 2.34)
Maintainer: Pham Van Thuong <thuong@pmdlang.com>
Homepage: https://pmdlang.com
Description: Pmd fixed-frame binary language for AI agents
 Verifier, assembler, interpreter, AOT native compiler
 (x86_64/AArch64), Pmd Web HTTP server, package manager,
 MCP/LSP servers and a frame debugger. No external crates.
 This package ships the glibc dynamic build, so interpreter
 FFI and TLS can dlopen system libraries. SQLite is linked
 statically (vendored public-domain amalgamation).
CONTROL
    chmod 755 "$DEBROOT" "$DEBROOT/DEBIAN" "$DEBROOT/usr" "$DEBROOT/usr/bin" \
        "$DEBROOT/usr/share" "$DEBROOT/usr/share/doc" "$DEBROOT/usr/share/doc/pmd" \
        "$DEBROOT/usr/share/pmd" "$DEBROOT/usr/share/pmd/examples"
    # gzip member compression so scripts/audit-versions.py can
    # inspect the packaged contents with the Python stdlib.
    dpkg-deb --build -Zgzip --root-owner-group "$DEBROOT" \
        "$DIST/pmd_${VERSION}_amd64.deb" >/dev/null
    rm -rf "$DEBROOT"
    echo "built $DIST/pmd_${VERSION}_amd64.deb"
else
    echo "WARNING: dpkg-deb not found; skipping .deb" >&2
fi

# --- VS Code extension (.vsix, stdlib zip; see package-vsix.py) ---
python3 scripts/package-vsix.py "$DIST/pmd-$VERSION.vsix"

# --- checksums ---
cd "$DIST"
# shellcheck disable=SC2035
sha256sum pmd-*.tar.gz pmd_*.deb pmd-*.vsix > SHA256SUMS 2>/dev/null || \
    sha256sum pmd-*.tar.gz pmd-*.vsix > SHA256SUMS
cat SHA256SUMS
