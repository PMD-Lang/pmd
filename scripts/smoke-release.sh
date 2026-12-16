#!/bin/sh
# Smoke-test packaged release binaries.
#
# Usage: scripts/smoke-release.sh [dist-dir]
#
# For each tarball in dist/ matching the host architecture, extract
# it and run the packaged binary against examples/sqlite.pds and
# examples/ffi.pds:
#   - sqlite.pds must pass in every flavour (SQLite is linked
#     statically);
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
    root=$(dirname "$bin")
    # Packaged-content gate (1.0.28): both licences present,
    # install.sh default version matches, docs readable.
    for f in LICENSE-MIT LICENSE-APACHE NOTICE install.sh README.md SPEC.md CHANGELOG.md llms.txt llms-full.txt AGENTS.md .mcp.json gemini-extension.json GEMINI.md skills/pmd/SKILL.md .claude/skills/pmd/SKILL.md .agents/skills/pmd/SKILL.md .claude-plugin/plugin.json .claude-plugin/marketplace.json .codex-plugin/plugin.json .cursor/rules/pmd.mdc .cursor/mcp.json .vscode/mcp.json editors/vscode/package.json editors/vscode/extension.js docs/AGENT_EXTENSIONS.md; do
        if [ ! -f "$root/$f" ]; then
            echo "FAIL $name: missing $f in tarball"; fail=1
        fi
    done
    if ! grep -q "PMD_VERSION:-$VERSION" "$root/install.sh"; then
        echo "FAIL $name: install.sh default version != $VERSION"; fail=1
    fi
    # Permission gate: no group-only/world-unreadable entries.
    if tar -tzvf "$tarball" | grep -E '^[-d][rwx-]{6}---' >/dev/null; then
        echo "FAIL $name: tarball contains entries unreadable by others"; fail=1
        tar -tzvf "$tarball" | grep -E '^[-d][rwx-]{6}---' | head -5
    fi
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
    for f in LICENSE-MIT LICENSE-APACHE NOTICE README.md SPEC.md CHANGELOG.md llms.txt llms-full.txt AGENTS.md; do
        if [ ! -f "$TMP/deb/usr/share/doc/pmd/$f" ]; then
            echo "FAIL deb: missing usr/share/doc/pmd/$f"; fail=1
        fi
    done
    if dpkg-deb -c "$deb" | grep -E '^[-d][rwx-]{6}---' >/dev/null; then
        echo "FAIL deb: contains entries unreadable by others"; fail=1
        dpkg-deb -c "$deb" | grep -E '^[-d][rwx-]{6}---' | head -5
    fi
    check "deb" "$TMP/deb/usr/bin/pmd" glibc
fi

vsix="$DIST/pmd-$VERSION.vsix"
if [ -f "$vsix" ]; then
    if python3 - "$vsix" "$VERSION" <<'PYEOF'
import json, sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
pkg = json.loads(z.read("extension/package.json"))
assert pkg["version"] == sys.argv[2], pkg["version"]
assert "extension/extension.js" in z.namelist()
assert "extension.vsixmanifest" in z.namelist()
PYEOF
    then
        echo "ok   vsix package.json version $VERSION"
    else
        echo "FAIL vsix: bad contents or version"; fail=1
    fi
else
    echo "FAIL vsix: $vsix missing"; fail=1
fi

# Windows/macOS assets (1.0.28): cannot execute on this host, so
# verify archive contents + binary format magic. Native execution
# is covered by the windows-2025 / blacksmith-6vcpu-macos-15 CI legs.
if python3 - "$DIST" "$VERSION" <<'PYEOF'
import sys, tarfile, zipfile, os
dist, ver = sys.argv[1], sys.argv[2]
ok = True
win = os.path.join(dist, f"pmd-{ver}-windows-x86_64.zip")
if os.path.exists(win):
    z = zipfile.ZipFile(win)
    names = z.namelist()
    exe = [n for n in names if n.endswith("/pmd.exe")]
    assert exe, "pmd.exe missing in windows zip"
    assert z.read(exe[0])[:2] == b"MZ", "pmd.exe is not a PE binary"
    assert any(n.endswith("/install.ps1") for n in names)
    assert any(n.endswith("/docs/DISTRIBUTION.md") for n in names)
    print("ok   windows zip: PE pmd.exe + install.ps1 + docs")
else:
    print("FAIL windows zip missing"); ok = False
for label, magic in [("macos-arm64", None), ("macos-x86_64", None)]:
    path = os.path.join(dist, f"pmd-{ver}-{label}.tar.gz")
    if os.path.exists(path):
        t = tarfile.open(path)
        names = t.getnames()
        bins = [n for n in names if n.endswith("/pmd")]
        assert bins, f"pmd binary missing in {label}"
        data = t.extractfile(bins[0]).read(4)
        assert data in (b"\xcf\xfa\xed\xfe", b"\xce\xfa\xed\xfe"), \
            f"{label} binary is not Mach-O: {data!r}"
        assert any(n.endswith("/docs/DISTRIBUTION.md") for n in names)
        print(f"ok   {label} tarball: Mach-O binary + docs")
    else:
        print(f"FAIL {label} tarball missing"); ok = False
sys.exit(0 if ok else 1)
PYEOF
then :; else fail=1; fi

[ "$fail" -eq 0 ] && echo "smoke-release: all checks passed" || echo "smoke-release: FAILURES"
exit "$fail"
