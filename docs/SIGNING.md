# Code signing policy and status

Current status (Pmd 1.0.28): the Windows and macOS release
binaries are **not code-signed or notarized yet**. SmartScreen
(Windows) and Gatekeeper (macOS) may warn on browser
downloads. Package-manager installs (Homebrew tap, Scoop
bucket) avoid most of that, and every release asset can be
verified against the published `SHA256SUMS`.

## Code signing policy

- Only binaries built from this repository's own source by the
  project's CI are ever signed; no third-party binaries are
  redistributed under a Pmd signature.
- Roles: author, reviewer and approver are the project
  maintainer (Pham Van Thuong) until the team grows; every
  signed release requires explicit human approval before the
  signature is applied.
- The project does not collect telemetry by default; see the
  privacy notes on https://pmdlang.com.

## Windows path (free first)

1. **SignPath Foundation** (free for qualifying open-source
   projects): OSI-approved license, public repository,
   automated GitHub Actions builds, MFA on GitHub and
   SignPath, a published code-signing policy (this file) and
   the attribution "Free code signing provided by
   SignPath.io, certificate by SignPath Foundation" once
   approved. The workflow
   `.github/workflows/sign-release.yml` is already wired and
   stays skipped until the SignPath organization/project
   variables and the `SIGNPATH_API_TOKEN` secret exist.
2. Fallback: an OV certificate from a CA with a cloud HSM
   (roughly 150-300 USD/year for the certificate plus cloud
   signing/token costs; prices checked 2026-12-16). Azure
   Artifact Signing public trust does not cover Vietnam, and
   EV certificates no longer bypass SmartScreen reputation.

## macOS path

Notarization requires the Apple Developer Program
(99 USD/year), a Developer ID Application certificate,
hardened runtime, a secure timestamp, submission with
`xcrun notarytool`, and stapling. The same
`sign-release.yml` workflow contains the macOS job, gated on
the Apple secrets (`MACOS_CERTIFICATE_P12`,
`MACOS_CERTIFICATE_PASSWORD`, `APPLE_ID`,
`APPLE_APP_PASSWORD`, `APPLE_TEAM_ID`); it stays skipped
until those exist. There is no free notarization route.

## What signing changes

Signing does not change program behavior, capabilities or
the verifier. It only removes the SmartScreen/Gatekeeper
first-run warnings once reputation/notarization is in place.
Until then this page must keep saying the binaries are
unsigned.
