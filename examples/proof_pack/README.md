# Pmd proof pack

A reproducible end-to-end check that Pmd can build from source, serve a
website, run a JSON API backed by SQLite, and take real HTTP load.
Full procedure and recorded results: [`docs/PROOF_PACK.md`](../../docs/PROOF_PACK.md).

```sh
cargo build --release
python3 benchmarks/proof_pack.py --requests 2000 --concurrency 16
```

The API itself is written in Pmd ([`api.pds`](api.pds)): `GET /api/hello`,
`GET /api/items` and `POST /api/items` over a SQLite file, with the
static page in [`public/`](public/) served by the same Pmd Web server.
