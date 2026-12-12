# Pmd packages example

Local-path dependencies with a checksum lockfile:

```text
app ──depends on──▶ mathlib ──depends on──▶ base
```

- `app/pmd.toml` declares `mathlib = { path = "../mathlib" }`.
- `mathlib/pmd.toml` declares `base` with an exact version pin.
- `app/src/main.pds` starts with `use mathlib`; `mathlib/src/lib.pds`
  starts with `use base`. Library entries contain only directives and
  `fn` definitions.

```sh
pmd install examples/packages/app        # resolve + write pmd.lock
pmd install examples/packages/app --locked   # verify checksums
pmd run examples/packages/app/src/main.pds
# 81
# 10
# hello, Pmd packages
```

`pmd.lock` records each package's name, version, path (relative to
the app), and a SHA-256 checksum of its files. Editing a dependency
after locking makes `pmd run` / `pmd install --locked` fail with a
checksum-mismatch error naming the package; `pmd install` re-locks.
There is no network registry in this phase: path dependencies only.
