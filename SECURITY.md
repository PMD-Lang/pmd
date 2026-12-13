# Security Policy

Pmd's core promise is that a program which passes verification cannot
read out of bounds, exceed its call budget, or touch a resource it was
not granted. A bug that breaks that promise is a security bug, and we
want to hear about it privately first.

## Supported versions

| Version | Supported |
| --- | --- |
| 1.0.19 | Expanded SIMD operator fusion (native x86_64 fused chains, standalone AVX2 cmp/select). |
| 1.0.18 | Versioned memory ownership (owned `vec<f64>` buffers, generation tokens). |
| 1.0.17 | Hardware schedule hints, automatic hardware tuning (verified candidates). |
| 1.0.16 | Differential testing engine, bounds evidence in certificates, telemetry. |
| 1.0.15 | Yes |
| 1.0.14 | Yes |
| Older than 1.0.14 | No |

Security fixes are released as new versions of the `pmd` binary. Please
upgrade to the latest release from
<https://github.com/PMD-Lang/pmd/releases> and verify downloads against
the published `SHA256SUMS`.

## Reporting a vulnerability

Email **&lt;thuong@pmdlang.com&gt;** with the subject line starting with
`[security]`. Please do **not** open a public issue, pull request, or
discussion for a suspected vulnerability until a fix is available.

A useful report includes:

- `pmd --version` output, your operating system, and architecture
  (x86_64 or AArch64);
- the smallest `.pds` or `.pd` program that demonstrates the problem,
  and the exact commands you ran (`pmd check`, `pmd run`,
  `pmd build --target ...`, `pmd serve`, `pmd mcp`, and so on);
- what the verifier or runtime should have prevented, and what happened
  instead;
- whether the issue affects the interpreter, native AOT executables, or
  both, and whether a capability grant was involved.

Examples of what we especially want reported:

- a program that passes `pmd check` and then reads or writes out of
  bounds, jumps outside its segment, or exceeds its call depth or call
  budget;
- access to files, network, clock, randomness, or FFI without the
  matching capability grant in the program header;
- a `.pd` file that crashes the verifier, interpreter, decompiler, or
  AOT compiler instead of being rejected cleanly;
- memory-safety problems in native executables produced by `pmd build`;
- request-handling flaws in Pmd Web (`pmd serve`) or in the MCP server
  (`pmd mcp`) that let a client escape the handler's declared
  capabilities;
- package-manager flaws that let a dependency substitute different code
  than the checksum in `pmd.lock` pins.

## What to expect

- We will acknowledge your report and work with you to understand and
  reproduce the issue.
- We will prepare a fix and a new release, then disclose the issue in
  the release notes and `CHANGELOG.md`, crediting you unless you ask
  not to be named.
- Please give us a reasonable window to ship the fix before publishing
  details. If you have a disclosure deadline in mind, say so in your
  first email so we can plan around it.

## Scope notes

Some boundaries are documented design decisions rather than
vulnerabilities; see the "honest limits" in `SPEC.md`. In particular:

- The `ffi` capability is a full native-code trust boundary: a program
  granted `ffi` can call C code with the host process's privileges.
  Only grant it to programs you trust as native code.
- Capabilities gate access but are not a filesystem sandbox; granted
  file access resolves paths with the host process's permissions.
- Pmd Web serves HTTP/1.1 and expects TLS to be terminated by a reverse
  proxy. Exposing `pmd serve --host 0.0.0.0` directly to an untrusted
  network without that proxy is an operational choice, not a supported
  secure configuration.

If you are unsure whether something is in scope, report it anyway —
a false alarm costs far less than a missed verifier bypass.
