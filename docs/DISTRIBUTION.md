# Distribution channels

Pmd 1.0.28 ships release assets for Linux (x86_64/AArch64,
musl + glibc tarballs and an amd64 `.deb`), Windows x86_64
(`pmd-1.0.28-windows-x86_64.zip`, `pmd.exe`), and macOS
(`pmd-1.0.28-macos-arm64.tar.gz`,
`pmd-1.0.28-macos-x86_64.tar.gz`), plus the VS Code `.vsix`.
Verify downloads against `SHA256SUMS` in the same release.

Scope, honestly: the interpreter, MCP/LSP servers, verifier,
repair, and web server run on all three systems. Native AOT
output covers all 116 opcodes on Linux x86_64/AArch64; on
Windows/macOS the AOT backends cover the 59-opcode inline core
subset and reject host-operation opcodes by name. The Windows
and macOS binaries are not code-signed/notarized yet (see
"Pending" below), so SmartScreen/Gatekeeper may warn on
browser downloads; package-manager installs below avoid most
of that.

## Install today (self-hosted, no third-party review)

### Linux

```sh
# Debian/Ubuntu amd64
sudo apt install ./pmd_1.0.28_amd64.deb
# any distro, tarball + installer
PMD_DOWNLOAD=1 ./install.sh
# Homebrew on Linux (tap, see macOS)
brew install PMD-Lang/pmd/pmd
```

Pmd is not in the official Debian/Ubuntu archive yet, and
`sudo apt install pmd` does not install this project.

### macOS (Homebrew tap)

```sh
brew install PMD-Lang/pmd/pmd
```

The tap formula (`packaging/homebrew/pmd.rb`, mirrored to the
`PMD-Lang/homebrew-pmd` repository) installs the release
binary for your architecture with a pinned SHA-256. Homebrew
downloads are not quarantined, so the unsigned binary runs
without a Gatekeeper prompt. A tarball downloaded in a
browser is quarantined; either install via Homebrew/curl or
allow it under System Settings → Privacy & Security.

### Windows (Scoop bucket / winget manifest / installer)

```powershell
scoop bucket add pmd https://github.com/PMD-Lang/scoop-pmd
scoop install pmd
# or, from a checkout / the release zip:
.\install.ps1
```

The Scoop manifest lives in `packaging/scoop/pmd.json`
(mirrored to `PMD-Lang/scoop-pmd`). A winget manifest set is
prepared in `packaging/winget/` for submission to
`microsoft/winget-pkgs`; until it is merged, `winget install`
does not know Pmd yet.

## Prepared, pending external review/accounts

| Channel | State | What it needs |
|---|---|---|
| winget | Manifest ready in `packaging/winget/` | PR to microsoft/winget-pkgs from the project account, Microsoft CLA, validation + moderator merge (no fee) |
| Chocolatey | `pmd-lang` package ready in `packaging/chocolatey/` (the name `pmd` belongs to an unrelated static analyzer on Chocolatey, so the package id is `pmd-lang`; the binary is still `pmd.exe`) | chocolatey.org account, human moderation of every version (no fee) |
| AUR | `pmd-lang-bin` PKGBUILD ready in `packaging/aur/` (the name `pmd` belongs to an unrelated static analyzer on AUR/homebrew-core/nixpkgs, so registry packages use `pmd-lang`; the binary is still `pmd`) | AUR account + SSH key, push to aur.archlinux.org (no fee, no review) |
| Snap | `packaging/snap/snapcraft.yaml` ready | Ubuntu One/Snapcraft account, register name, classic-confinement review (compiler category) |
| nixpkgs | `packaging/nix/` derivation ready | PR to NixOS/nixpkgs, maintainer review (no fee) |
| Homebrew core | Tap ships today | Notability: self-submission needs 225 stars / 90 forks / 90 watchers and a repo older than 30 days |
| Scoop main bucket | Bucket ships today | "Well-known" bar, e.g. 500 stars + 150 forks |
| Debian/Ubuntu archive, PPA | `.deb` ships today | Debian sponsorship/ITP or a Launchpad PPA account + GPG signing |
| Flathub | Not planned | Console software is not accepted |
| crates.io | Not yet | `cargo install --git` works today; publishing as `pmd-lang` needs a name-availability check, the 10 MB .crate limit checked against the vendored SQLite amalgamation, and an account token (free, no review, publish is permanent) |
| macOS notarized .pkg | Tarball + tap ship today; signing workflow prepared in `.github/workflows/sign-release.yml` (skipped until secrets exist) | Apple Developer Program, 99 USD/year, Developer ID signing + notarization in CI; see `docs/SIGNING.md` |
| Windows code signing | Unsigned zip ships today; SignPath workflow prepared (skipped until approved) | SignPath Foundation free OSS signing first (application + MFA + code-signing policy in `docs/SIGNING.md`); fallback OV certificate with cloud HSM (Azure Artifact Signing public trust does not cover Vietnam); EV does not bypass SmartScreen |
| Microsoft Store MSIX | Not started | Partner Center account (free), MSIX packaging + certification per version |

## Maintainer checklist per release

1. Build assets (`scripts/package-release.sh`, plus the
   Windows/macOS cross builds) and smoke-test each asset.
2. Update the pinned version + SHA-256 in
   `packaging/homebrew/pmd.rb`, `packaging/scoop/pmd.json`,
   `packaging/winget/`, `packaging/chocolatey/`,
   `packaging/aur/PKGBUILD`, and mirror the tap/bucket repos.
3. Run `python3 scripts/audit-versions.py --github .` — it
   covers the packaging manifests too.
