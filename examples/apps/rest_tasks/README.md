# rest_tasks — REST API + SQLite + web app in Pmd

A task-list app: the HTTP handler and all API logic are written in Pmd
(`src/main.pds`, capabilities `net, stdio, db`), data lives in SQLite,
and `public/` is a static HTML/CSS/JS page that calls the API.

## Run

```sh
pmd serve . --port 8080     # http://127.0.0.1:8080/
```

Use a glibc build of Pmd (the musl static build cannot dlopen
`libsqlite3`). The database file `rest_tasks.db` is created in the
server's working directory on first use (WAL mode, `busy_timeout`
10 s), so run the server from a directory you want the data in.

## API

All `/api/*` routes require a demo token header — this is a fixed demo
credential, not real authentication:

```sh
curl -H 'x-api-token: demo-token' http://127.0.0.1:8080/api/tasks
# or:  -H 'Authorization: Bearer demo-token'
```

| Route | Body / query | Result |
| --- | --- | --- |
| `GET /api/tasks?limit=50&offset=0` | `limit` 1–100, `offset` ≥ 0 | `200 {"tasks":[...],"total":N,"limit":L,"offset":O}` |
| `POST /api/tasks` | `{"title":"...","done":false}` (`done` optional) | `201 {"task":{...}}` |
| `GET /api/tasks/<id>` | | `200 {"task":{...}}` or `404` |
| `PUT /api/tasks/<id>` | `{"title":"...","done":true}` (both required) | `200` or `404` |
| `PATCH /api/tasks/<id>` | `title` and/or `done` | `200` or `404` |
| `DELETE /api/tasks/<id>` | | `200 {"deleted":true,"id":N}` or `404` |

A task is `{"id":1,"title":"...","done":false}`. Errors are
`{"error":"..."}` with status `400` (invalid JSON, wrong types, empty
or >120-byte title, bad pagination), `401` (missing/wrong token),
`404` (unknown route or id), or `405` (wrong method on a known route).
Unknown JSON fields are ignored; request `Content-Type` is not enforced.

## SQL safety without prepared statements

Pmd has no prepared statements, so nothing reaches SQL unvalidated:
ids, `limit`, and `offset` must be digits-only and are re-rendered from
parsed integers; `done` becomes `0`/`1` from a JSON bool; `title` is
escaped by doubling single quotes (the SQLite string-literal rule —
backslash and semicolon are inert inside a quoted literal). Writes use
single `INSERT/UPDATE/DELETE ... RETURNING` statements, so each write
is atomic and existence checks cannot race a concurrent delete.

## Test

```sh
python3 tests/acceptance_test.py            # PMD_BIN=/path/to/pmd to override
```

The independent Python test starts the server on a free loopback port
with the database in a temp directory (nothing is written into this
directory), then checks static files, auth, CRUD, pagination,
validation, 400/401/404/405, Unicode/quote/injection-shaped titles,
persistence across a restart, and 40 concurrent POSTs from 8 workers
(unique ids, exact payloads, no lost rows). It also verifies the
handler with `pmd check` and builds it natively.

## Native AOT

`pmd build src/main.pds --target x86_64` succeeds and the resulting
binary runs `main` (a hint line). HTTP serving itself is done by the
`pmd serve` host running the handler in the interpreter per request —
the native binary is not a standalone web server. SQLite opcodes do
work in a native binary (verified with a small probe program).

## Limits

- Fixed demo token, compared as a whole header line; no users, no
  expiry, no TLS in this app (serve behind a TLS terminator if needed).
- Title length is capped at 120 **bytes** (multibyte characters count
  by their UTF-8 length); request bodies over ~4 KiB are rejected.
- The list `total` and page rows come from two queries, so under
  concurrent writes they may describe slightly different instants.
- One SQLite file in the server's working directory; no migrations
  beyond `CREATE TABLE IF NOT EXISTS`.
