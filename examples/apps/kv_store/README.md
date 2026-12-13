# kv_store — SQLite key/value store with transactions

`kv_store.pds` demonstrates the `db` capability end to end:
schema creation, `INSERT ... ON CONFLICT` upserts with a version
counter, a committed transaction, a rolled-back transaction
(whose insert and update must be invisible afterwards), and
`sqlite_query` prepared-statement reads returning JSON rows.
Host-effect opcodes (`sqlite_*`, `file_exists`) run inside
functions as well as in main.

The database path comes from `kv_store.config.json`
(`{"db":"kv.db"}`, default `kv.db` in the current directory)
because Pmd has no argv/env opcode.

SQL errors are runtime errors — `sqlite_exec` has no result
lane — so constraint handling is done in SQL (`ON CONFLICT`)
rather than by catching errors. A failed statement aborts the
program; printed output before the error is preserved.

Run it:

```sh
pmd run examples/apps/kv_store/kv_store.pds
python3 examples/apps/kv_store/acceptance_test.py
```

The acceptance test runs the interpreter twice (upsert version
bump), verifies the database file independently with Python's
`sqlite3` (including rollback invisibility), checks the config
path, and runs a native AOT binary for the host architecture.

SQLite availability depends on the build: release binaries with
statically linked SQLite run `cap db` everywhere; builds without
it load the system `libsqlite3` at run time (see LIMITATIONS.md
for which assets are which).
