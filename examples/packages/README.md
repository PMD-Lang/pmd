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
Phase 8 adds registry and git dependencies: `registry-app/` depends
on `strlib` from the local registry in `../registry/` (exact version
pin, index checksum verified, copied into `.pmd/packages/`), and a
dependency may also be `{ git = "file://...", rev = "..." }`, cloned
with the system git and pinned by commit in `pmd.lock`. See
`../registry/README.md`.
