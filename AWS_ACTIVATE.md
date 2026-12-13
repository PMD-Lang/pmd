# AWS Activate Founders — Application Draft for Pmd

> Draft application content for the AWS Activate Founders program, prepared
> for Pmd 1.0.17. Fill in the bracketed fields before submitting.
> **Pmd is not an AWS partner** and has no existing AWS partnership,
> endorsement, or credits; this document is an application draft only.
> Nothing in it claims customers, revenue, or traction that does not exist.

[Tiếng Việt](AWS_ACTIVATE.vi.md)

## Applicant

| Field | Value |
| --- | --- |
| Project / product | Pmd (`.pd`) — a binary programming language for AI agents |
| Founder | Pham Van Thuong |
| Contact email | thuong@pmdlang.com |
| Website | https://pmdlang.com |
| Source code | https://github.com/PMD-Lang/pmd |
| Current version | 1.0.17 |
| Legal entity / founding date | [to fill in before submitting] |
| Country | Vietnam |
| AWS account | [to fill in — Activate Founders requires an AWS account on a Paid Tier plan] |

## What Pmd is

Pmd is an open-source (MIT) programming language designed for AI agents to
write, verify, and run. Programs are graphs of fixed 16-byte (128-bit)
instruction frames — 116 opcodes in one canonical encoding, so there is no
parsing ambiguity between agents and tools. A static verifier checks
structure, bounds, types, call limits, and capability grants (file, network,
FFI, console) before anything executes, so an agent-generated program carries
its own permission manifest and cannot touch resources it was not granted. A
symbolic assembler (`.pds`) keeps every program readable and auditable by
humans, and an AOT compiler emits native Linux executables for x86_64 and
AArch64, including SIMD vector code (SSE2 / NEON).

The whole toolchain ships as a single `pmd` binary with no external crate
dependencies: verifier, interpreter, AOT compiler, package manager, MCP and
LSP servers, formatter, and frame debugger.

## Why Pmd runs on AWS

Pmd already targets AWS workloads directly:

- **AWS Lambda custom runtime** — `pmd new --lambda` scaffolds a Lambda
  custom-runtime project: a bootstrap speaking the Lambda Runtime API plus a
  handler written in Pmd that receives the event as JSON. Agent-generated,
  statically verified handlers are a natural fit for short-lived,
  least-privilege Lambda functions.
- **Graviton / AArch64** — the AOT compiler emits native AArch64 Linux
  executables and the 1.0.17 release ships an aarch64 tarball
  (`pmd-1.0.17-linux-aarch64.tar.gz`), so Pmd programs and the toolchain itself
  run natively on Graviton-based EC2 and Lambda (arm64) without emulation.
- **Web server** — Pmd Web is a built-in HTTP/1.1 server (`pmd serve`) with
  handlers written in Pmd, static-file serving, and built-in `/health` and
  `/metrics` (Prometheus-style) endpoints, ready to run behind a load
  balancer on EC2/ECS or as a container image (a Dockerfile and
  docker-compose setup are included in the repository).
- **Observability** — the built-in `/metrics` endpoint and structured server
  output are designed to feed CloudWatch dashboards and alarms.

## How the credits would be used

Activate credits would fund building, testing, and hosting Pmd's cloud
surface — not general business expenses. Planned use, in priority order:

1. **Lambda** — continuous integration and smoke tests of the Pmd Lambda
   custom runtime on both x86_64 and arm64, plus a public demo function
   showing a verified agent-written handler.
2. **EC2 (including Graviton)** — CI runners and release builds for the
   x86_64 and aarch64 tarballs and `.deb` package, benchmark instances, and
   testing the AOT compiler's native output on real Graviton hardware.
3. **ECS / Fargate** — running the Pmd Web server as a container for the
   project website's dynamic parts and public demos, validating the
   Dockerfile/compose deployment path end to end.
4. **S3 + CloudFront** — hosting release artifacts (tarballs, `.deb`,
   checksums) and the static website/docs at pmdlang.com with a CDN in front.
5. **CloudWatch** — logs, metrics, and alarms for the demo and website
   workloads above.

## Stage and traction (stated honestly)

Pmd is an early-stage, founder-led open-source project. Version 1.0.17 is
released with a public website (pmdlang.com), a public GitHub repository
(PMD-Lang/pmd), documentation in 12 languages, and downloadable Linux
packages for x86_64 and AArch64. The project does **not** yet claim paying
customers, revenue, or significant adoption numbers, and none are claimed in
this application. The near-term goal is developer adoption: making it trivial
for AI-agent builders to run verified Pmd programs on Lambda and Graviton,
and publishing reproducible benchmarks and deployment guides for AWS.

## What we are asking for

Admission to AWS Activate Founders and the associated credits, to be spent
as described above on Lambda, EC2/Graviton, ECS/Fargate, S3, CloudFront, and
CloudWatch while Pmd's AWS deployment story is built out and validated in
public.

## Links

- Website: https://pmdlang.com
- GitHub: https://github.com/PMD-Lang/pmd
- Releases (v1.0.17): https://github.com/PMD-Lang/pmd/releases/tag/v1.0.17
- Contact: Pham Van Thuong <thuong@pmdlang.com>
