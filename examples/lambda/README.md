# pmd-lambda-example — Pmd Lambda project

An AWS Lambda function whose handler is written in Pmd and executed by
the Pmd interpreter as a custom runtime (`provided.al2023`).

Layout:

- `src/handler.pds` — `fn handle(event, context) -> str`: both
  arguments and the return value are JSON text. Edit this file.
- `bootstrap` — executable entry point Lambda runs; it execs
  `./pmd lambda-run src/handler.pds`.
- `pmd.toml` — project manifest; local-path dependencies go under
  `[dependencies]` and are imported with `use <name>` in the handler.
- `event.json` — sample invocation event.

## Deploy

The deployment package (zip) must contain `bootstrap` (executable),
the `pmd` binary built for the Lambda architecture (x86_64 or arm64,
Linux), and `src/handler.pds` — plus any dependency directories the
handler `use`s and a `pmd.lock` (`pmd install` writes one; checksums
are verified at startup when present).

```sh
cp /path/to/pmd ./pmd          # Linux binary for the Lambda arch
chmod +x bootstrap pmd
zip -r function.zip bootstrap pmd src pmd.toml
aws lambda create-function --function-name pmd-lambda-example \
  --runtime provided.al2023 --handler src/handler.pds \
  --role <execution-role-arn> --zip-file fileb://function.zip
aws lambda invoke --function-name pmd-lambda-example \
  --payload fileb://event.json response.json
```

Alternatively copy the `pmd` binary itself to `bootstrap`: invoked
under that name with no arguments, it runs the runtime directly.

## Local testing

Point the runtime at any mock of the Lambda Runtime API:

```sh
AWS_LAMBDA_RUNTIME_API=127.0.0.1:9001 PMD_LAMBDA_MAX_INVOCATIONS=1 \
  ./bootstrap
```

`PMD_LAMBDA_MAX_INVOCATIONS` exits cleanly after N invocations (a
local-testing aid; do not set it in production). The mock must serve
`GET /2018-06-01/runtime/invocation/next` (with a
`Lambda-Runtime-Aws-Request-Id` header) and accept
`POST /2018-06-01/runtime/invocation/{id}/response`.

Limits: event/response payloads up to 6 MiB (Lambda's synchronous
limit), JSON text only (no binary or streaming responses), one
invocation at a time per process. Handler errors are reported to the
Runtime API error endpoint as `Pmd.HandlerError`; startup failures as
`Pmd.InitError`.
