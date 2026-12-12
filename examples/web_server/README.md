# web_server — Pmd Web project

```sh
pmd serve .                 # http://127.0.0.1:8080/
pmd serve . --port 3000     # custom port
pmd serve . --host 0.0.0.0  # expose on the LAN (default is loopback)
pmd dev .                   # alias for pmd serve
```

Layout:

- `src/main.pds` — routing and handler logic, written in Pmd:
  `fn handle(method, path, query, body, headers) -> str` returns
  `"<status>\n<content-type>\n<body>"`; status `0` passes the request
  to static files. Edit this file to add routes.
- `public/` — static files (`index.html`, `style.css`, `app.js`,
  `404.html`), also reachable under the `/static/` prefix.
- `pmd.toml` — port / host / docroot / entry (CLI flags override).

Built-in routes: `GET /health` (JSON), `GET /metrics` (Prometheus
text). Sample API routes in the handler: `GET /api/hello`,
`POST /api/echo` (validates and echoes a JSON body), `GET /api/time`;
unknown `/api/*` paths return a JSON 404 from the handler.

Notes: HTTP/1.1 with `Connection: close` (no keep-alive, no TLS, no
chunked request bodies yet); request bodies must be UTF-8 text for the
handler; the handler runs in the interpreter with the program's
declared call limits. See SPEC.md in the Pmd repository.
