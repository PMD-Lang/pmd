# Pmd proof pack — reproducible end-to-end check

This document is the handover procedure for verifying Pmd the way an
independent evaluator would: build from clean source, serve a website
with Pmd itself, run a new API written in Pmd backed by SQLite, load
test it over real HTTP, and deploy the same way on a fresh Linux VPS.
No step needs a prebuilt binary or a hosted service.

## 1. Build from clean source

```sh
git clone https://github.com/PMD-Lang/pmd.git
cd pmd
cargo build --release
./target/release/pmd --version
cargo test --offline
```

Recorded 2026-12-12 on the development VM (shared host, 4 vCPU):
a clean `git archive` export built in **41.6 s** wall clock and the
binary reported its version correctly. The crate has no external
dependencies, so the build works offline once a Rust toolchain exists.

## 2. Serve a website with Pmd

```sh
./target/release/pmd serve /path/to/website --port 18080
curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:18080/
```

Recorded against the real pmdlang.com website tree: `/`, `/vi/`,
`/llms.txt`, and `/health` all returned **200** from `pmd serve`
(static files, gzip, traversal protection, and the reserved
`/health` + `/metrics` endpoints are in the host runtime).

## 3. API written in Pmd + SQLite

[`examples/proof_pack/api.pds`](../examples/proof_pack/api.pds) is a
JSON API written in Pmd (`cap net, stdio, db` — least privilege,
checked by `pmd audit` and by `tests/proof_pack.rs`):

- `GET /api/hello` — fixed JSON greeting
- `GET /api/items` — rows from a SQLite file (`proof_pack.db` in the
  server's working directory, created and seeded on first use)
- `POST /api/items` with `{"name":"..."}` — validated insert, `201`;
  invalid JSON or a name containing a quote/semicolon/backslash is a
  `400`, never reaching SQL
- everything else falls through to static files

```sh
./target/release/pmd serve examples/proof_pack/api.pds --port 18080 \
    --docroot examples/proof_pack/public
curl http://127.0.0.1:18080/api/items
curl -X POST http://127.0.0.1:18080/api/items \
     -H 'Content-Type: application/json' -d '{"name":"proof-pack"}'
```

## 4. HTTP load test (real, reproducible)

```sh
python3 benchmarks/proof_pack.py --requests 2000 --concurrency 16 \
    --website-dir /path/to/website
```

The script smoke-tests every route (including the SQLite write and
the rejection cases), then load-tests each route with 16 concurrent
keep-alive connections and prints JSON with req/s and p50/p95/p99.
It uses only the Python standard library.

Recorded 2026-12-12 on a shared VM (loopback, zero errors):
`/api/items` 1973 req/s (p50 3.849 ms, p99 55.827 ms),
`/api/hello` 7985 req/s (p50 1.632 ms), `/` 6607 req/s
(p50 1.762 ms). Also in `benchmarks/RESULTS.md`. Absolute values
move between hosts; the point of the script is that anyone can
re-measure on their own machine. Two real
defects were found and fixed by this exercise: SQLite connections
now set a 10 s busy timeout on open (concurrent handlers previously
failed with `SQLITE_BUSY` under write contention), and the load
script must not leave the server's stdout on an undrained pipe.

## 5. Deploy on a fresh Linux VPS

1. Install a Rust toolchain (or copy a release tarball from GitHub
   Releases) and `libsqlite3` if the API uses SQLite.
2. Build as in step 1, or unpack the release tarball.
3. Run under systemd as an unprivileged user, loopback only:

   ```ini
   [Service]
   User=pmd
   WorkingDirectory=/srv/pmd
   ExecStart=/srv/pmd/pmd serve /srv/pmd/website --port 18080
   Restart=on-failure
   NoNewPrivileges=true
   PrivateTmp=true
   ```

   For the API example, `ExecStart` points at
   `pmd serve /srv/pmd/api.pds --port 18080 --docroot /srv/pmd/public`
   and the working directory holds `proof_pack.db`.
4. Put the existing web server / reverse proxy in front for TLS and
   public ports, proxying only the Pmd site's vhost to
   `127.0.0.1:18080`; keep a one-step rollback to static hosting.
5. Verify: `curl https://your-domain/health`, `/`, and one API route;
   re-run step 4 against the deployed port.

## Limits, stated plainly

- HTTP handlers run interpreted per request (thread-per-connection);
  this is a correctness and operability proof, not a claim to beat
  Go/Rust HTTP stacks.
- SQLite is the system `libsqlite3` via dlopen (Windows:
  `winsqlite3.dll`/`sqlite3.dll` via LoadLibraryA in the
  interpreter; native Windows AOT remains the 59-opcode core
  subset without SQLite).
- The load numbers are single-host loopback measurements on a shared
  VM. Re-run the script on the target machine before quoting them.
