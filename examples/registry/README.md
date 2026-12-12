# Pmd registry example (Phase 8)

A registry is a plain directory: `index.toml` (one `[[package]]`
entry per published version: name, version, `sha256:` checksum of
the payload, payload path) plus payloads under
`packages/<name>/<version>/`. This example registry contains
`strlib 0.1.0`, published with:

```sh
pmd publish <strlib-dir> --registry examples/registry
```

Published versions are immutable: re-publishing the same
name+version with different contents is an error.

`examples/packages/registry-app` depends on it with an exact pin:

```toml
registry = "../../registry"

[dependencies]
strlib = { version = "0.1.0" }
```

```sh
pmd install examples/packages/registry-app
# verifies the payload checksum against index.toml, copies strlib
# into registry-app/.pmd/packages/strlib, writes pmd.lock with
# source = "registry+strlib@0.1.0"
pmd install examples/packages/registry-app --locked
pmd run examples/packages/registry-app/src/main.pds
# hello, Pmd registry
# 42
```

Git dependencies work the same way with
`gitlib = { git = "file:///path/to/repo", rev = "main" }` in
`[dependencies]`; the lockfile pins the resolved commit.
