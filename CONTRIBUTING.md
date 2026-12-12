# Contributing to Pmd Language

Thanks for your interest in Pmd. This document explains how to build the
toolchain, run the tests, and propose changes. Pmd is maintained by
Pham Van Thuong (&lt;thuong@pmdlang.com&gt;); the website is
<https://pmdlang.com> and the repository is
<https://github.com/PMD-Lang/pmd>.

By participating you agree to the [Code of Conduct](CODE_OF_CONDUCT.md).
Contributions are accepted under the project's dual license,
MIT OR Apache-2.0 (see `LICENSE-MIT` and `LICENSE-APACHE`); by submitting
a change you agree that it may be distributed under those terms.

## Ground rules that keep Pmd trustworthy

Pmd programs are verified before they run, so the verifier and the binary
format are the project's contract with its users. Please keep these
invariants in mind for every change:

- **The format is a promise.** Changes to the `.pd` layout, opcode
  numbering, or verifier rules change what a verified program means.
  Discuss such changes in an issue before writing code, update `SPEC.md`
  in the same change, and say explicitly whether older `.pd` files still
  decode and verify.
- **Verified means safe to run.** A program that passes `pmd check` must
  not read out of bounds, exceed its call budget, or touch a resource it
  was not granted. New effects need a capability grant, not a side door.
- **Both native targets.** The AOT compiler covers all 112 opcodes on
  Linux x86_64 and AArch64. A change to code generation should keep both
  targets working, or clearly document why one cannot support it yet.
- **No new dependencies by default.** The toolchain builds with Cargo
  alone and has no external crates. Adding a dependency needs a strong
  justification in the pull request.
- **One binary.** Everything ships as the single `pmd` executable
  (`pmd run`, `pmd build`, `pmd serve`, `pmd mcp`, `pmd lsp`, and so on).
  Please do not add companion binaries.

## Building from source

You need a Rust toolchain with Cargo. Then:

```sh
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
./target/release/pmd --version
```

Try the examples to sanity-check your build:

```sh
./target/release/pmd check examples/hello.pds
./target/release/pmd run examples/functions.pds
./target/release/pmd build examples/functions.pds --target x86_64 -o functions
./functions
```

## Running the tests

```sh
cargo test
```

Please run the full suite before opening a pull request, and add tests
for new behavior: a `.pds` example or a Rust test that fails without your
change and passes with it. Changes to the verifier especially need
negative tests — programs that must be rejected, not only programs that
must run. If you touch AOT code generation, check the affected examples
as native executables as well as under the interpreter, on every target
you can run.

Formatting and lints:

```sh
cargo fmt --check
cargo clippy --all-targets
```

For `.pds` sources in the repository, `pmd fmt --check` should pass.

## Reporting bugs

Open an issue at <https://github.com/PMD-Lang/pmd/issues> with:

- `pmd --version` output and your operating system and architecture;
- the smallest `.pds` program (or command line) that reproduces the
  problem;
- what you expected, what actually happened, and the full error output;
- whether the problem occurs under the interpreter (`pmd run`), in a
  native build (`pmd build --target ...`), or both.

Security problems do **not** belong in a public issue — see
[SECURITY.md](SECURITY.md).

## Proposing features

Open an issue describing the problem you want to solve before building a
large feature. For anything that touches the format, the opcode set, or
the verifier, include how existing `.pd` programs are affected and how
the change would be specified in `SPEC.md`. Small, focused proposals get
reviewed fastest.

## Pull requests

- Keep each pull request to one logical change, with a description that
  explains the motivation and how you tested it.
- Update `SPEC.md`, the examples, and the documentation when behavior
  changes; add a `CHANGELOG.md` entry under **Unreleased**.
- Documentation is maintained in 12 languages. If you change user-facing
  docs, update the English text and note in the pull request which
  translations still need the same change.
- Do not change the Pmd name, logo, or file magic in a contribution; see
  [TRADEMARK.md](TRADEMARK.md).

## Questions

For usage questions, see [SUPPORT.md](SUPPORT.md). For anything else,
email &lt;thuong@pmdlang.com&gt;.
