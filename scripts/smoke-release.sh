#!/bin/sh
# Smoke-test packaged release binaries (1.0.25).
#
# Usage: scripts/smoke-release.sh [dist-dir]
#
# For each tarball in dist/ matching the host architecture, extract
# it and run the packaged binary against examples/sqlite.pds and
# examples/ffi.pds:
#   - sqlite.pds must pass in every flavour (SQLite is linked
#     statically since 1.0.25);
#   - ffi.pds must pass in the glibc build (dlopen works) and
#     fail in the musl build with the documented "Dynamic
#     loading not supported" limitation, not crash.
# Also checks `pmd --version` and the .deb control Depends line.
set -eu
cd "$(dirname "$0")/.."
DIST=${1:-dist}
VERSION=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)
case "$(uname -m)" in
    x86_64|amd64) ARCH=x86_64 ;;
    aarch64|arm64) ARCH=aarch64 ;;
    *) echo "unsupported host arch $(uname -m)"; exit 1 ;;
esac
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
fail=0

check() {
    # check <label> <binary> <glibc|musl>
    label=$1; bin=$2; flavour=$3
    ver=$("$bin" --version)
    case "$ver" in
        *"$VERSION"*) ;;
        *) echo "FAIL $label: --version '$ver' != $VERSION"; fail=1 ;;
    esac
    for ex in sqlite ffi; do
        if out=$("$bin" run "examples/$ex.pds" 2>&1); then
            if [ "$flavour" = glibc ] || [ "$ex" = sqlite ]; then
                echo "ok   $label $ex.pds passes"
            else
                echo "FAIL $label $ex.pds passed but musl build cannot dlopen"
                fail=1
            fi
        else
            if [ "$flavour" = musl ] && [ "$ex" = ffi ]; then
                case "$out" in
                    *"Dynamic loading not supported"*)
                        echo "ok   $label $ex.pds fails with documented dlopen limitation" ;;
                    *)
                        echo "FAIL $label $ex.pds failed unexpectedly: $out"; fail=1 ;;
                esac
            else
                echo "FAIL $label $ex.pds should pass on glibc build: $out"
                fail=1
            fi
        fi
    done
}

for tarball in "$DIST"/pmd-"$VERSION"-linux-"$ARCH"*.tar.gz; do
    [ -f "$tarball" ] || continue
    name=$(basename "$tarball" .tar.gz)
    mkdir -p "$TMP/$name"
    tar -xzf "$tarball" -C "$TMP/$name"
    bin=$(find "$TMP/$name" -maxdepth 2 -name pmd -type f | head -n 1)
    case "$name" in
        *-glibc) check "$name" "$bin" glibc ;;
        *) check "$name" "$bin" musl ;;
    esac
done

deb="$DIST/pmd_${VERSION}_amd64.deb"
if [ "$ARCH" = x86_64 ] && [ -f "$deb" ] && command -v dpkg-deb >/dev/null 2>&1; then
    depends=$(dpkg-deb -f "$deb" Depends)
    case "$depends" in
        *libc6*) echo "ok   .deb Depends: $depends" ;;
        *) echo "FAIL .deb Depends '$depends' lacks libc6"; fail=1 ;;
    esac
    mkdir -p "$TMP/deb"
    dpkg-deb -x "$deb" "$TMP/deb"
    check "deb" "$TMP/deb/usr/bin/pmd" glibc
fi

[ "$fail" -eq 0 ] && echo "smoke-release: all checks passed" || echo "smoke-release: FAILURES"
exit "$fail"
