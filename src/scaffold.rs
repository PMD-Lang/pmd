//! Project scaffolds shared by `pmd new [--web|--lambda]` and the MCP
//! `new` tool, so the CLI and agents generate identical projects.
//! [`scaffold_files`] is pure: it returns the files (relative path +
//! content) and writes nothing; callers decide whether/where to write.

use crate::http::{DEFAULT_BIND, DEFAULT_PORT};

/// Which project template to generate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Template {
    /// `pmd new <dir>`: main.pds + pmd.toml + README.md.
    Hello,
    /// `pmd new --web <dir>`: Pmd Web handler + static site.
    Web,
    /// `pmd new --lambda <dir>`: Lambda custom-runtime handler.
    Lambda,
}

impl Template {
    pub fn parse(name: &str) -> Option<Template> {
        match name {
            "hello" | "default" | "basic" => Some(Template::Hello),
            "web" => Some(Template::Web),
            "lambda" => Some(Template::Lambda),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Template::Hello => "hello",
            Template::Web => "web",
            Template::Lambda => "lambda",
        }
    }

    /// Project name used when the caller does not supply one.
    pub fn default_project_name(self) -> &'static str {
        match self {
            Template::Hello => "pmd-project",
            Template::Web => "pmd-web",
            Template::Lambda => "pmd-lambda",
        }
    }
}

/// One file of a scaffolded project.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ScaffoldFile {
    /// Path relative to the project root, `/`-separated.
    pub path: &'static str,
    pub content: String,
    /// Whether the file must be executable (the Lambda `bootstrap`).
    pub executable: bool,
}

fn file(path: &'static str, content: String) -> ScaffoldFile {
    ScaffoldFile {
        path,
        content,
        executable: false,
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const HELLO: &str = "\
# Pmd clean-room example: a function, a string, and vector dataflow.
cap stdio

fn greet(str) -> str {
  %name = param 0
  %prefix = const_str \"hello, \"
  %msg = str_concat %prefix %name
  %out = return %msg
}

%who = const_str \"Pmd\"
%msg = call greet %who
%printed = print_str %msg
arena a0 f64 4096 gen seq_mod 200
%data = load_arena a0
%limit = const_f64 100.0
%mask = cmp_gt %data %limit
%sq = mul_f %data %data
%kept = select_zero %mask %sq
%total = reduce_sum %kept
%ok = assert_finite %total
%out = print_f %ok
";

const WEB_MAIN: &str = r##"# Pmd Web handler. The host runtime owns sockets, static files, and
# the reserved /health + /metrics endpoints; routing and handler logic
# live here, in Pmd.
#
# Contract: fn handle(method, path, query, body, headers) -> str
#   method  "GET" / "POST" / ... (HEAD arrives as GET; body suppressed)
#   path    percent-decoded, query removed, e.g. "/api/hello"
#   query   raw query string, not decoded ("" when absent)
#   body    request body as UTF-8 text ("" when absent)
#   headers "name: value" lines, names lower-cased
# Return "<status>\n<content-type>\n<body>". Status 0 means "pass":
# fall through to static files in the docroot, then 404.
cap net, stdio, clock

fn hello_body() -> str {
  %empty = json_null
  %k1 = const_str "message"
  %v1s = const_str "hello from Pmd"
  %v1 = json_from_str %v1s
  %o1 = json_set %empty %k1 %v1
  %k2 = const_str "service"
  %v2s = const_str "pmd-web"
  %v2 = json_from_str %v2s
  %o2 = json_set %o1 %k2 %v2
  %out_s = json_stringify %o2
  %out = return %out_s
}

fn handle(str, str, str, str, str) -> str {
  %method = param 0
  %path = param 1
  %query = param 2
  %body = param 3
  %headers = param 4
  %get = const_str "GET"
  %is_get = str_eq %method %get
  %post = const_str "POST"
  %is_post = str_eq %method %post
  %json_head = const_str "200\napplication/json; charset=utf-8\n"

  # GET /api/hello -> JSON greeting built with the JSON stdlib.
  %hello_path = const_str "/api/hello"
  %is_hello = str_eq %path %hello_path
  %hello_get = and_bool %is_hello %is_get
  %j_hello = jump_if_false %hello_get check_hello_method
  %hello = call hello_body
  %hello_resp = str_concat %json_head %hello
  %out_hello = return %hello_resp
  label check_hello_method:
  %j_hello_m = jump_if_false %is_hello check_echo
  %hello_405 = const_str "405\napplication/json; charset=utf-8\n{\"error\":\"method not allowed\",\"allow\":\"GET\"}"
  %out_hello_405 = return %hello_405

  # POST /api/echo -> validate the JSON body, then echo it back.
  label check_echo:
  %echo_path = const_str "/api/echo"
  %is_echo = str_eq %path %echo_path
  %echo_post = and_bool %is_echo %is_post
  %j_echo = jump_if_false %echo_post check_echo_method
  %valid = json_valid %body
  %j_valid = jump_if_false %valid echo_bad_json
  %echo_resp = str_concat %json_head %body
  %out_echo = return %echo_resp
  label echo_bad_json:
  %echo_400 = const_str "400\napplication/json; charset=utf-8\n{\"error\":\"request body is not valid JSON\"}"
  %out_echo_400 = return %echo_400
  label check_echo_method:
  %j_echo_m = jump_if_false %is_echo check_time
  %echo_405 = const_str "405\napplication/json; charset=utf-8\n{\"error\":\"method not allowed\",\"allow\":\"POST\"}"
  %out_echo_405 = return %echo_405

  # GET /api/time -> current Unix time in milliseconds (cap clock).
  label check_time:
  %time_path = const_str "/api/time"
  %is_time = str_eq %path %time_path
  %time_get = and_bool %is_time %is_get
  %j_time = jump_if_false %time_get check_api_prefix
  %now = time_now_ms
  %now_s = i64_to_str %now
  %time_open = const_str "200\napplication/json; charset=utf-8\n{\"now_ms\":"
  %time_mid = str_concat %time_open %now_s
  %time_close = const_str "}"
  %time_resp = str_concat %time_mid %time_close
  %out_time = return %time_resp

  # Any other /api/* route is a JSON 404, decided here in Pmd.
  label check_api_prefix:
  %api_prefix = const_str "/api/"
  %is_api = str_starts_with %path %api_prefix
  %j_api = jump_if_false %is_api pass
  %api_404 = const_str "404\napplication/json; charset=utf-8\n{\"error\":\"not found\"}"
  %out_api_404 = return %api_404

  # Everything else: static files / 404 page from the docroot.
  label pass:
  %pass_resp = const_str "0\ntext/plain; charset=utf-8\n"
  %out_pass = return %pass_resp
}

# Main runs only under `pmd run`; `pmd serve` calls handle() per request
# and does not execute main.
%hint = const_str "Pmd Web handler. Start the server with: pmd serve ."
%printed = print_str %hint
"##;

const WEB_INDEX: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{{name}} — Pmd Web</title>
<link rel="stylesheet" href="/style.css">
</head>
<body>
<main>
<h1>{{name}}</h1>
<p>Served by Pmd Web: static files from <code>public/</code>, routing and
the JSON API in <code>src/main.pds</code>.</p>
<p>API says: <code id="api">loading…</code></p>
<ul>
<li><a href="/api/hello">/api/hello</a> — JSON from the Pmd handler</li>
<li><a href="/api/time">/api/time</a> — Unix time from the Pmd handler</li>
<li><a href="/health">/health</a> — host health endpoint</li>
<li><a href="/metrics">/metrics</a> — Prometheus metrics</li>
</ul>
</main>
<script src="/app.js"></script>
</body>
</html>
"##;

const WEB_STYLE: &str = r##"body {
  font-family: system-ui, sans-serif;
  margin: 2rem auto;
  max-width: 42rem;
  padding: 0 1rem;
  line-height: 1.5;
}
code { background: #f0f0f0; padding: 0.1em 0.3em; border-radius: 0.25em; }
"##;

const WEB_APP_JS: &str = r##"fetch("/api/hello")
  .then((r) => r.json())
  .then((data) => {
    document.getElementById("api").textContent = JSON.stringify(data);
  })
  .catch((err) => {
    document.getElementById("api").textContent = "error: " + err;
  });
"##;

const WEB_404: &str = r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>404 — {{name}}</title>
<link rel="stylesheet" href="/style.css">
</head>
<body>
<main>
<h1>404 Not Found</h1>
<p>That page does not exist. <a href="/">Back to the home page</a>.</p>
</main>
</body>
</html>
"##;

const WEB_README: &str = r##"# {{name}} — Pmd Web project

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

Notes: HTTP/1.1 with keep-alive, chunked request/response bodies,
gzip, and custom handler headers (`@header Name: value` lines after
the content-type line); no built-in TLS — terminate it at a reverse
proxy (samples in examples/tls-proxy/ of the Pmd repository) and keep
this server on loopback. Request bodies must be UTF-8 text for the
handler; the handler runs in the interpreter with the program's
declared call limits. See SPEC.md in the Pmd repository.
"##;

const LAMBDA_BOOTSTRAP: &str = r##"#!/bin/sh
# Pmd Lambda custom runtime bootstrap.
# The deployment package must contain this file, the `pmd` binary for
# the Lambda architecture (next to this script), and src/handler.pds.
set -eu
DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ -x "$DIR/pmd" ]; then
  exec "$DIR/pmd" lambda-run "$DIR/src/handler.pds"
fi
# Fall back to a pmd installed on PATH (local testing).
exec pmd lambda-run "$DIR/src/handler.pds"
"##;

/// Windows local-testing entry point: Lambda itself runs the POSIX
/// `bootstrap` on Linux, but Windows cannot execute a `#!/bin/sh`
/// script (OS error 193), so scaffolds also ship this batch file.
const LAMBDA_BOOTSTRAP_CMD: &str = "@echo off\r\nrem Pmd Lambda local testing on Windows (deploy uses the POSIX bootstrap).\r\nsetlocal\r\nset DIR=%~dp0\r\nif exist \"%DIR%pmd.exe\" (\r\n  \"%DIR%pmd.exe\" lambda-run \"%DIR%src\\handler.pds\"\r\n) else (\r\n  pmd lambda-run \"%DIR%src\\handler.pds\"\r\n)\r\nexit /b %ERRORLEVEL%\r\n";

const LAMBDA_HANDLER: &str = r##"# Pmd Lambda handler.
#
# Contract: fn handle(event, context) -> str
#   event    invocation event as JSON text
#   context  {"request_id": "...", "deadline_ms": ..., ...} JSON text
#   return   response as JSON text
# The one-argument form fn handle(str) -> str is also accepted.
# Print output needs cap stdio and goes to the Lambda log (stderr).
cap stdio

fn handle(str, str) -> str {
  %event = param 0
  %context = param 1

  # A malformed event is a normal JSON error response, not a crash.
  %valid = json_valid %event
  %j_valid = jump_if_false %valid bad_event
  %parsed = json_parse %event

  # name = event.name when it is a string, else "world". The select
  # picks a safe fallback before json_as_str can fail; non-object
  # events read as an empty object.
  %event_type = json_type %parsed
  %object_type = const_str "object"
  %is_object = str_eq %event_type %object_type
  %empty_text = const_str "{}"
  %empty_obj = json_parse %empty_text
  %event_obj = select %is_object %parsed %empty_obj
  %name_key = const_str "name"
  %name_json = json_get %event_obj %name_key
  %name_type = json_type %name_json
  %string_type = const_str "string"
  %name_is_string = str_eq %name_type %string_type
  %world = const_str "world"
  %world_json = json_from_str %world
  %name_or_world = select %name_is_string %name_json %world_json
  %name = json_as_str %name_or_world

  %hello = const_str "hello, "
  %greeting_head = str_concat %hello %name
  %bang = const_str "!"
  %greeting = str_concat %greeting_head %bang

  # request_id from the context object, "" when absent.
  %ctx = json_parse %context
  %rid_key = const_str "request_id"
  %rid_json = json_get %ctx %rid_key
  %rid_type = json_type %rid_json
  %rid_is_string = str_eq %rid_type %string_type
  %empty = const_str ""
  %empty_json = json_from_str %empty
  %rid_or_empty = select %rid_is_string %rid_json %empty_json

  # Response: {"message": ..., "request_id": ..., "input": <event>}
  %resp0 = json_null
  %message_key = const_str "message"
  %message_json = json_from_str %greeting
  %resp1 = json_set %resp0 %message_key %message_json
  %resp2 = json_set %resp1 %rid_key %rid_or_empty
  %input_key = const_str "input"
  %resp3 = json_set %resp2 %input_key %parsed
  %response = json_stringify %resp3
  %out = return %response

  label bad_event:
  %error = const_str "{\"error\":\"event is not valid JSON\"}"
  %out_error = return %error
}

# Main runs only under `pmd run`; the Lambda runtime calls handle()
# per invocation and does not execute main.
%hint = const_str "Pmd Lambda handler. Deploy with bootstrap + pmd binary; see README.md."
%printed = print_str %hint
"##;

const LAMBDA_README: &str = r##"# {{name}} — Pmd Lambda project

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
aws lambda create-function --function-name {{name}} \
  --runtime provided.al2023 --handler src/handler.pds \
  --role <execution-role-arn> --zip-file fileb://function.zip
aws lambda invoke --function-name {{name}} \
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
"##;

/// Agent instructions shipped in every scaffold (1.0.28), so a
/// coding agent opening a fresh Pmd project knows the workflow
/// without fetching anything. Kept short on purpose: the full
/// manual is AGENTS.md / llms-full.txt in the Pmd repository, and
/// the MCP resources (`pmd://agents`, `pmd://opcodes`) when the
/// `pmd` MCP server from `.mcp.json` is connected.
const AGENT_AGENTS_MD: &str = r##"# AGENTS.md — working in this Pmd project

Pmd (`.pd`) is a binary programming language designed for AI agents
to write software in. Humans and agents write the symbolic text
form (`.pds`): flat SSA, one `%name = opcode operands` per line,
fresh name per value, operands defined by earlier lines.

## Workflow

1. Declare capabilities first (`cap stdio`, `cap fs_read`, ...).
   Least privilege: only what the program uses. Capabilities:
   `stdio`, `fs_read`, `fs_write`, `net`, `clock`, `random`,
   `ffi`, `db`.
2. Write flat SSA. No variables to mutate, no `if`/`while`
   keywords, no method calls, no implicit conversions. If an
   opcode is not in the table, it does not exist — do not invent
   opcodes or syntax from other languages.
3. Check after every edit: `pmd check <file.pds>`. Fix errors
   using the frame/line position and the `; hint:` suffix. A
   program that fails verification never runs.
4. Run: `pmd run <file.pds>` and compare output with intent.
5. Format: `pmd fmt <file.pds>` (idempotent).
6. Broken program? `pmd repair <file.pds>` returns
   machine-readable, verified patches and applies safe fixes.
   It never adds a capability by default — that needs explicit
   approval (`--allow-capability-escalation` / `--allow`;
   `--deny` always wins).
7. Before shipping untrusted/agent-written code:
   `pmd audit <file.pds> --deny ffi,fs_write` (capability
   policy) and optionally `pmd certify` / `pmd verify-cert`.
8. Build: `pmd build <file.pds> -o <file.pd>`, or
   `--target x86_64` / `--target aarch64` for a standalone
   native Linux executable (all 116 opcodes);
   `--target windows-x86_64` / `--target macos-arm64` cover
   the 59-opcode inline core subset only.

## MCP

`.mcp.json` in this project registers the Pmd MCP server
(`pmd mcp`, stdio). Prefer it when available: read the
`pmd://agents` and `pmd://opcodes` resources first, then loop
`check` → `explain` → `run`. Analysis tools (`repair`, `audit`,
`diff`, `budget`, `certify`, `verify_cert`, `ownership`,
`formal`) never execute the program; `run` / `benchmark` /
`record` / `telemetry` execute it with its declared
capabilities — treat untrusted source accordingly. Tool
annotations (`readOnlyHint` etc.) say which is which.

Full reference: https://pmdlang.com (llms.txt / llms-full.txt),
https://github.com/PMD-Lang/pmd (AGENTS.md, SPEC.md, examples/).
"##;

/// Portable MCP client config shipped in every scaffold (1.0.28).
/// `command` is the executable and `args` its arguments — writing
/// `"command": "pmd mcp"` does not work in MCP clients.
const AGENT_MCP_JSON: &str = "{\n  \"mcpServers\": {\n    \"pmd\": {\n      \"command\": \"pmd\",\n      \"args\": [\"mcp\"]\n    }\n  }\n}\n";

/// The two agent files every template gets, appended to its own.
fn agent_files() -> Vec<ScaffoldFile> {
    vec![
        file("AGENTS.md", AGENT_AGENTS_MD.to_string()),
        file(".mcp.json", AGENT_MCP_JSON.to_string()),
    ]
}

/// The files of a new project of `template` kind named `name`
/// (used in `pmd.toml`, page titles, and READMEs). Pure: writes
/// nothing to disk.
pub fn scaffold_files(template: Template, name: &str) -> Vec<ScaffoldFile> {
    let mut files = match template {
        Template::Hello => vec![
            file("main.pds", HELLO.to_string()),
            file(
                "pmd.toml",
                format!(
                    "# Pmd project. Declare local-path dependencies under [dependencies].\nname = {:?}\nversion = \"0.1.0\"\nentry = \"main.pds\"\n\n[dependencies]\n",
                    name
                ),
            ),
            file(
                "README.md",
                "# Pmd project\n\nRun it:\n\n```sh\npmd check main.pds\npmd run main.pds\npmd build main.pds -o main.pd\npmd run main.pd\npmd build main.pds --target x86_64 -o main\n./main\n```\n"
                    .to_string(),
            ),
        ],
        Template::Web => vec![
            file("src/main.pds", WEB_MAIN.to_string()),
            file(
                "public/index.html",
                WEB_INDEX.replace("{{name}}", &escape_html(name)),
            ),
            file("public/style.css", WEB_STYLE.to_string()),
            file("public/app.js", WEB_APP_JS.to_string()),
            file(
                "public/404.html",
                WEB_404.replace("{{name}}", &escape_html(name)),
            ),
            file(
                "pmd.toml",
                format!(
                    "# Pmd Web project settings. CLI flags override these values.\nname = \"{}\"\nport = {DEFAULT_PORT}\nhost = \"{DEFAULT_BIND}\"\ndocroot = \"public\"\nentry = \"src/main.pds\"\n",
                    name.replace('\\', "\\\\").replace('"', "\\\"")
                ),
            ),
            file("README.md", WEB_README.replace("{{name}}", name)),
        ],
        Template::Lambda => vec![
            file("src/handler.pds", LAMBDA_HANDLER.to_string()),
            ScaffoldFile {
                path: "bootstrap",
                content: LAMBDA_BOOTSTRAP.to_string(),
                executable: true,
            },
            ScaffoldFile {
                path: "bootstrap.cmd",
                content: LAMBDA_BOOTSTRAP_CMD.to_string(),
                executable: false,
            },
            file(
                "pmd.toml",
                format!(
                    "# Pmd Lambda project.\nname = {:?}\nversion = \"0.1.0\"\nentry = \"src/handler.pds\"\n\n[lambda]\nruntime = \"provided.al2023\"\nhandler = \"src/handler.pds\"\n\n[dependencies]\n",
                    name
                ),
            ),
            file("event.json", "{\n  \"name\": \"Pmd\"\n}\n".to_string()),
            file("README.md", LAMBDA_README.replace("{{name}}", name)),
        ],
    };
    files.extend(agent_files());
    files
}
