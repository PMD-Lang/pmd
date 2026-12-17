#!/usr/bin/env python3
"""Regenerate packaging manifests from dist/SHA256SUMS.

Writes packaging/homebrew/pmd.rb, packaging/scoop/pmd.json,
packaging/winget/*.yaml, packaging/chocolatey/*,
packaging/aur/PKGBUILD with the canonical version (Cargo.toml)
and the real SHA-256 of each release asset. Run after
scripts/package-release.sh. The homebrew/scoop files are
mirrored to PMD-Lang/homebrew-pmd and PMD-Lang/scoop-pmd.
"""
import json, os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
os.chdir(ROOT)
VERSION = re.search(r'^version = "([^"]+)"',
                    open("Cargo.toml").read(), re.M).group(1)
sums = {}
for line in open("dist/SHA256SUMS"):
    parts = line.split()
    if len(parts) == 2:
        sums[parts[1].lstrip("*")] = parts[0]
def sha(name):
    if name not in sums:
        sys.exit(f"dist/SHA256SUMS has no {name}; run package-release.sh first")
    return sums[name]
BASE = f"https://github.com/PMD-Lang/pmd/releases/download/v{VERSION}"
DESC = "128-bit binary programming language designed for AI agents"

os.makedirs("packaging/homebrew", exist_ok=True)
open("packaging/homebrew/pmd.rb", "w").write(f'''class Pmd < Formula
  desc "{DESC}"
  homepage "https://pmdlang.com"
  version "{VERSION}"
  license "MIT OR Apache-2.0"

  on_macos do
    on_arm do
      url "{BASE}/pmd-{VERSION}-macos-arm64.tar.gz"
      sha256 "{sha(f"pmd-{VERSION}-macos-arm64.tar.gz")}"
    end
    on_intel do
      url "{BASE}/pmd-{VERSION}-macos-x86_64.tar.gz"
      sha256 "{sha(f"pmd-{VERSION}-macos-x86_64.tar.gz")}"
    end
  end

  on_linux do
    on_arm do
      url "{BASE}/pmd-{VERSION}-linux-aarch64-glibc.tar.gz"
      sha256 "{sha(f"pmd-{VERSION}-linux-aarch64-glibc.tar.gz")}"
    end
    on_intel do
      url "{BASE}/pmd-{VERSION}-linux-x86_64-glibc.tar.gz"
      sha256 "{sha(f"pmd-{VERSION}-linux-x86_64-glibc.tar.gz")}"
    end
  end

  def install
    bin.install "pmd"
    doc.install "README.md", "SPEC.md", "CHANGELOG.md",
                "docs/AGENT_EXTENSIONS.md", "docs/DISTRIBUTION.md"
    pkgshare.install "examples", "skills", "agents"
  end

  test do
    assert_match "pmd {VERSION}", shell_output("#{{bin}}/pmd --version")
    (testpath/"hello.pds").write <<~PDS
      cap stdio
      %msg = const_str "hello"
      %p = print_str %msg
    PDS
    assert_match "hello", shell_output("#{{bin}}/pmd run #{{testpath}}/hello.pds")
  end
end
''')

os.makedirs("packaging/scoop", exist_ok=True)
scoop = {
    "version": VERSION,
    "description": DESC,
    "homepage": "https://pmdlang.com",
    "license": "MIT OR Apache-2.0",
    "architecture": {"64bit": {
        "url": f"{BASE}/pmd-{VERSION}-windows-x86_64.zip",
        "hash": sha(f"pmd-{VERSION}-windows-x86_64.zip"),
        "extract_dir": f"pmd-{VERSION}-windows-x86_64",
    }},
    "bin": "pmd.exe",
    "checkver": {"github": "https://github.com/PMD-Lang/pmd"},
    "autoupdate": {"architecture": {"64bit": {
        "url": "https://github.com/PMD-Lang/pmd/releases/download/"
               "v$version/pmd-$version-windows-x86_64.zip",
        "extract_dir": "pmd-$version-windows-x86_64",
    }}},
}
open("packaging/scoop/pmd.json", "w").write(
    json.dumps(scoop, indent=4) + "\n")

os.makedirs("packaging/winget", exist_ok=True)
win_sha = sha(f"pmd-{VERSION}-windows-x86_64.zip").upper()
open("packaging/winget/PMD-Lang.Pmd.yaml", "w").write(f'''PackageIdentifier: PMD-Lang.Pmd
PackageVersion: {VERSION}
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.9.0
''')
open("packaging/winget/PMD-Lang.Pmd.installer.yaml", "w").write(f'''PackageIdentifier: PMD-Lang.Pmd
PackageVersion: {VERSION}
InstallerType: zip
NestedInstallerType: portable
NestedInstallerFiles:
- RelativeFilePath: pmd-{VERSION}-windows-x86_64\\pmd.exe
  PortableCommandAlias: pmd
Installers:
- Architecture: x64
  InstallerUrl: {BASE}/pmd-{VERSION}-windows-x86_64.zip
  InstallerSha256: {win_sha}
ManifestType: installer
ManifestVersion: 1.9.0
''')
open("packaging/winget/PMD-Lang.Pmd.locale.en-US.yaml", "w").write(f'''PackageIdentifier: PMD-Lang.Pmd
PackageVersion: {VERSION}
PackageLocale: en-US
Publisher: PMD-Lang
PublisherUrl: https://pmdlang.com
PublisherSupportUrl: https://github.com/PMD-Lang/pmd/issues
PackageName: Pmd
PackageUrl: https://pmdlang.com
License: MIT OR Apache-2.0
LicenseUrl: https://github.com/PMD-Lang/pmd/blob/main/LICENSE-MIT
ShortDescription: {DESC}
Description: >-
  Pmd (.pd) is a 128-bit binary programming language designed for
  AI agents to write software in: fixed 16-byte SSA frames,
  declared capabilities, static verification, an interpreter,
  native AOT compilation (59-opcode core subset on Windows) and
  a built-in MCP server.
Moniker: pmd
Tags:
- programming-language
- ai-agents
- compiler
- mcp
ReleaseNotesUrl: https://github.com/PMD-Lang/pmd/releases/tag/v{VERSION}
ManifestType: defaultLocale
ManifestVersion: 1.9.0
''')

os.makedirs("packaging/chocolatey/tools", exist_ok=True)
open("packaging/chocolatey/pmd-lang.nuspec", "w").write(f'''<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://schemas.microsoft.com/packaging/2015/06/nuspec.xsd">
  <metadata>
    <id>pmd-lang</id>
    <version>{VERSION}</version>
    <packageSourceUrl>https://github.com/PMD-Lang/pmd/tree/main/packaging/chocolatey</packageSourceUrl>
    <owners>PMD-Lang</owners>
    <title>Pmd Language (Install)</title>
    <authors>Pham Van Thuong</authors>
    <projectUrl>https://pmdlang.com</projectUrl>
    <copyright>Copyright (c) Pham Van Thuong</copyright>
    <licenseUrl>https://github.com/PMD-Lang/pmd/blob/main/LICENSE-MIT</licenseUrl>
    <requireLicenseAcceptance>false</requireLicenseAcceptance>
    <projectSourceUrl>https://github.com/PMD-Lang/pmd</projectSourceUrl>
    <docsUrl>https://pmdlang.com/install/</docsUrl>
    <bugTrackerUrl>https://github.com/PMD-Lang/pmd/issues</bugTrackerUrl>
    <tags>programming-language ai-agents compiler mcp</tags>
    <summary>{DESC}</summary>
    <description>Pmd (.pd) is a 128-bit binary programming language designed for AI agents to write software in: fixed 16-byte SSA frames, declared capabilities, static verification, an interpreter, native AOT compilation (59-opcode core subset on Windows) and a built-in MCP server.</description>
    <releaseNotes>https://github.com/PMD-Lang/pmd/releases/tag/v{VERSION}</releaseNotes>
  </metadata>
  <files>
    <file src="tools\\**" target="tools" />
  </files>
</package>
''')
open("packaging/chocolatey/tools/chocolateyinstall.ps1", "w").write(f'''$ErrorActionPreference = 'Stop'
$toolsDir = Split-Path -Parent $MyInvocation.MyCommand.Definition
$packageArgs = @{{
  packageName    = 'pmd-lang'
  unzipLocation  = $toolsDir
  url64bit       = '{BASE}/pmd-{VERSION}-windows-x86_64.zip'
  checksum64     = '{sha(f"pmd-{VERSION}-windows-x86_64.zip")}'
  checksumType64 = 'sha256'
}}
Install-ChocolateyZipPackage @packageArgs
''')

os.makedirs("packaging/aur", exist_ok=True)
open("packaging/aur/PKGBUILD", "w").write(f'''# Maintainer: Pham Van Thuong <thuong at pmdlang dot com>
pkgname=pmd-lang-bin
pkgver={VERSION}
pkgrel=1
pkgdesc="{DESC}"
arch=('x86_64' 'aarch64')
url="https://pmdlang.com"
license=('MIT' 'Apache-2.0')
depends=('glibc')
provides=('pmd')
conflicts=('pmd')
source_x86_64=("{BASE}/pmd-$pkgver-linux-x86_64-glibc.tar.gz")
source_aarch64=("{BASE}/pmd-$pkgver-linux-aarch64-glibc.tar.gz")
sha256sums_x86_64=('{sha(f"pmd-{VERSION}-linux-x86_64-glibc.tar.gz")}')
sha256sums_aarch64=('{sha(f"pmd-{VERSION}-linux-aarch64-glibc.tar.gz")}')

package() {{
  cd "$srcdir/pmd-$pkgver-linux-$CARCH-glibc"
  install -Dm755 pmd "$pkgdir/usr/bin/pmd"
  install -Dm644 README.md SPEC.md CHANGELOG.md \\
    -t "$pkgdir/usr/share/doc/pmd"
  install -Dm644 LICENSE-MIT LICENSE-APACHE \\
    -t "$pkgdir/usr/share/licenses/pmd"
  cp -r examples "$pkgdir/usr/share/doc/pmd/examples"
}}
''')
print(f"packaging manifests regenerated for {VERSION}")
