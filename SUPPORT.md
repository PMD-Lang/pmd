# Support

Pmd Language is maintained by Pham Van Thuong
(&lt;thuong@pmdlang.com&gt;). This page explains where to get help, and
what information makes a question easy to answer.

## Start here

- **Website:** <https://pmdlang.com> — overview, installation, and
  documentation in 12 languages.
- **Specification:** [`SPEC.md`](SPEC.md) is the normative reference for
  the `.pd` format, the 116 opcodes, and the verifier rules. If the
  documentation and `SPEC.md` ever disagree, `SPEC.md` wins — and please
  file an issue so we can fix the documentation.
- **Examples:** the [`examples/`](examples/) directory contains runnable
  `.pds` programs (functions, closures, strings, arrays, JSON, file I/O,
  FFI, a web server, a Lambda handler, packages, and more). Most "how do
  I…?" questions are answered by the closest example:

  ```sh
  pmd check examples/hello.pds
  pmd run examples/functions.pds
  ```

- **Built-in help:** `pmd --help` lists every command of the single
  `pmd` binary, including `pmd new`, `pmd serve`, `pmd build`,
  `pmd install`, `pmd fmt`, `pmd debug`, `pmd mcp`, and `pmd lsp`.

## Asking a question or reporting a bug

Open an issue at <https://github.com/PMD-Lang/pmd/issues>. To get a
useful answer quickly, include:

- `pmd --version` output;
- your operating system and architecture (x86_64 or AArch64);
- the smallest `.pds` program and the exact command that shows the
  problem;
- the full error message, and what you expected instead;
- whether it happens under the interpreter (`pmd run`), in a native
  build (`pmd build --target x86_64` / `--target aarch64`), in Pmd Web
  (`pmd serve`), or through the MCP server (`pmd mcp`).

For feature ideas, describe the problem you are trying to solve first;
see [CONTRIBUTING.md](CONTRIBUTING.md) for how changes are proposed,
especially anything touching the binary format, opcodes, or verifier.

## Security issues

Do not report vulnerabilities in a public issue. Email
&lt;thuong@pmdlang.com&gt; instead, following [SECURITY.md](SECURITY.md).

## Commercial and other enquiries

For partnership, licensing, trademark, or other enquiries that do not
belong in a public issue, email &lt;thuong@pmdlang.com&gt;. Trademark
questions are covered by [TRADEMARK.md](TRADEMARK.md).

## What support covers

Pmd 1.0.21 is provided under the MIT OR Apache-2.0 license, without
warranty. We do our best to answer questions and fix bugs in the current
release, but response times are not guaranteed. Known limits are
documented honestly in `SPEC.md` and summarized in
[ROADMAP.md](ROADMAP.md) — checking there first may save you a round
trip.
