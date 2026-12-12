# TLS termination for Pmd Web (Phase 7)

`pmd serve` speaks plain HTTP/1.1 and has no built-in TLS (adding a
TLS stack would mean a large external dependency; the toolchain is
dependency-free by design). Terminate TLS at a reverse proxy on the
same host and keep Pmd bound to loopback:

```sh
pmd serve . --host 127.0.0.1 --port 8080
```

Then put one of these in front, with your real domain and certificate:

- `nginx.conf` — Nginx `server` block (certbot/Let's Encrypt paths).
- `caddyfile` — Caddy site block (automatic HTTPS).
- `litespeed.conf` — LiteSpeed/OpenLiteSpeed external-app + context
  proxy snippet (also configurable in WebAdmin; verify against your
  version's docs before production use).

Notes:

- The proxy should forward `Host`, `X-Forwarded-For`, and
  `X-Forwarded-Proto`; Pmd handlers see them in the headers argument.
- Keep-alive works end to end: Pmd reuses connections from the proxy
  (bounded by `max_requests_per_connection`, default 100).
- gzip: Pmd already gzips compressible responses when the client
  accepts it; leave proxy compression off for this upstream to avoid
  double work, or disable Pmd's with `pmd serve --no-gzip` and let
  the proxy do it.
- Chunked request bodies and chunked responses pass through Nginx
  and Caddy proxies unchanged.
