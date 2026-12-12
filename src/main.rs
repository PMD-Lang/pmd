use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::exit;

use pmd::http::{parse_project_config, HttpServer, ServerConfig, DEFAULT_BIND, DEFAULT_PORT};
use pmd::pkg::load_program_file;
use pmd::{compile_aot, decompile, inspect, run, verify_and_stamp, AotTarget, Program};

const VERSION: &str = concat!(
    "pmd ",
    env!("CARGO_PKG_VERSION"),
    " (clean-room fixed-frame binary language for AI agents)"
);

fn usage() -> ! {
    eprintln!(
        "{VERSION}\n\nUsage:\n  pmd new <dir>            create a new Pmd project\n  pmd new --web <dir>      create a Pmd Web project (handler + static site)\n  pmd serve [dir|.pds] [--port N] [--host IP] [--docroot DIR] [--no-gzip] [--chunked-response]\n                             run the HTTP server (default: current dir,\n                             127.0.0.1:8080; --host 0.0.0.0 exposes it)\n  pmd dev [dir] [...]      alias for pmd serve\n  pmd check <file.pds|.pd> verify a program\n  pmd build <file.pds|.pd> [-o out] [--target pd|x86_64|aarch64]\n                             build .pd bytecode (default) or a native\n                             Linux executable (x86_64 / aarch64)\n  pmd run <file.pds|.pd>   verify and run\n  pmd inspect <file>       show header summary\n  pmd decompile <file.pd>  print symbolic listing\n  pmd install [dir] [--locked]\n                             resolve path/git/registry dependencies,\n                             fetch into .pmd/packages, write pmd.lock\n                             (--locked verifies checksums, no refresh)\n  pmd publish [dir] --registry <dir>\n                             publish this package version into a\n                             registry directory (immutable versions)\n  pmd fmt [file...] [--check]  format .pds source\n  pmd debug <file>         interactive frame debugger (stdin commands)\n  pmd trace <file>         run and print every frame as it executes\n  pmd mcp                  MCP server over stdio (tools/resources/prompts)\n  pmd lsp                  LSP server over stdio\n  pmd --version"
    );
    exit(2);
}

fn load(path: &Path) -> Result<Program, String> {
    // Expands `use <package>` imports against the nearest pmd.toml and
    // verifies pmd.lock checksums when a lockfile exists.
    load_program_file(path)
}

fn main() {
    let mut args: Vec<String> = env::args().skip(1).collect();
    // Copied to `bootstrap` in a Lambda deployment package, the binary
    // is the custom runtime: no arguments means "run the handler".
    let argv0 = env::args().next().unwrap_or_default();
    let argv0_stem = Path::new(&argv0)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if argv0_stem == "bootstrap" && args.is_empty() {
        args = vec!["lambda-run".to_string()];
    }
    if args.is_empty() {
        usage();
    }
    let result: Result<(), String> = (|| {
        match args[0].as_str() {
            "--version" | "version" => {
                println!("{VERSION}");
                Ok(())
            }
            "new" => {
                let mut web = false;
                let mut lambda = false;
                let mut dir: Option<String> = None;
                for a in &args[1..] {
                    if a == "--web" {
                        web = true;
                    } else if a == "--lambda" {
                        lambda = true;
                    } else if a.starts_with('-') {
                        return Err(format!("unknown new option {a}"));
                    } else if dir.is_none() {
                        dir = Some(a.clone());
                    } else {
                        return Err(format!("unexpected argument {a}"));
                    }
                }
                let dir = dir.ok_or("usage: pmd new [--web|--lambda] <dir>")?;
                if web && lambda {
                    return Err("--web and --lambda cannot be combined".into());
                }
                let root = PathBuf::from(&dir);
                if root.exists() {
                    return Err(format!("{} already exists", root.display()));
                }
                if web {
                    scaffold_web(&root)?;
                } else if lambda {
                    scaffold_lambda(&root)?;
                } else {
                    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
                    fs::write(root.join("main.pds"), HELLO).map_err(|e| e.to_string())?;
                    let name = root
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .filter(|n| !n.is_empty())
                        .unwrap_or_else(|| "pmd-project".to_string());
                    fs::write(
                        root.join("pmd.toml"),
                        format!(
                            "# Pmd project. Declare local-path dependencies under [dependencies].\nname = {:?}\nversion = \"0.1.0\"\nentry = \"main.pds\"\n\n[dependencies]\n",
                            name
                        ),
                    )
                    .map_err(|e| e.to_string())?;
                    fs::write(
                        root.join("README.md"),
                        "# Pmd project\n\nRun it:\n\n```sh\npmd check main.pds\npmd run main.pds\npmd build main.pds -o main.pd\npmd run main.pd\npmd build main.pds --target x86_64 -o main\n./main\n```\n",
                    )
                    .map_err(|e| e.to_string())?;
                    println!("Created Pmd project at {}", root.display());
                    println!("  main.pds  (symbolic source)");
                    println!("  pmd.toml  (name / version / entry / [dependencies])");
                    println!("  README.md");
                }
                Ok(())
            }
            "serve" | "dev" => cmd_serve(&args[1..]),
            "check" | "verify" => {
                let path = Path::new(args.get(1).ok_or("usage: pmd check <file>")?);
                let mut prog = load(path)?;
                let lanes = verify_and_stamp(&mut prog)?;
                println!(
                    "OK {}: {} frames verified, capabilities [{}]",
                    path.display(),
                    lanes.len(),
                    pmd::cap::names(prog.caps).join(",")
                );
                Ok(())
            }
            "build" => {
                // pmd build <file> [-o out] [--target pd|x86_64|aarch64]
                let mut input: Option<PathBuf> = None;
                let mut out: Option<PathBuf> = None;
                let mut target = "pd".to_string();
                let mut i = 1;
                while i < args.len() {
                    let a = &args[i];
                    if a == "-o" {
                        i += 1;
                        out = Some(PathBuf::from(args.get(i).ok_or("-o needs a path")?));
                    } else if a == "--target" {
                        i += 1;
                        target = args
                            .get(i)
                            .ok_or("--target needs a value (pd, x86_64, or aarch64)")?
                            .clone();
                    } else if let Some(v) = a.strip_prefix("--target=") {
                        target = v.to_string();
                    } else if a.starts_with('-') {
                        return Err(format!("unknown build option {a}"));
                    } else if input.is_none() {
                        input = Some(PathBuf::from(a));
                    } else {
                        return Err(format!("unexpected argument {a}"));
                    }
                    i += 1;
                }
                let path = input.ok_or(
                    "usage: pmd build <file.pds|.pd> [-o out] [--target pd|x86_64|aarch64]",
                )?;
                let mut prog = load(&path)?;
                verify_and_stamp(&mut prog)?;
                if target == "pd" || target == "bytecode" {
                    let out = out.unwrap_or_else(|| path.with_extension("pd"));
                    let bytes = prog.encode();
                    fs::write(&out, &bytes).map_err(|e| e.to_string())?;
                    println!(
                        "Built {} ({} bytes, {} frames, target pd)",
                        out.display(),
                        bytes.len(),
                        prog.frames.len()
                    );
                } else {
                    let aot = AotTarget::parse(&target).ok_or_else(|| {
                        format!("unknown target {target:?}: use pd, x86_64, or aarch64")
                    })?;
                    let out = out.unwrap_or_else(|| {
                        let stem = path.file_stem().unwrap_or_default();
                        match path.parent() {
                            Some(dir) if !dir.as_os_str().is_empty() => dir.join(stem),
                            _ => PathBuf::from(stem),
                        }
                    });
                    let bytes = compile_aot(&prog, aot)?;
                    fs::write(&out, &bytes).map_err(|e| e.to_string())?;
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        fs::set_permissions(&out, fs::Permissions::from_mode(0o755))
                            .map_err(|e| e.to_string())?;
                    }
                    println!(
                        "Built {} ({} bytes, {} frames, target {})",
                        out.display(),
                        bytes.len(),
                        prog.frames.len(),
                        aot.name()
                    );
                }
                Ok(())
            }
            "run" => {
                let path = Path::new(args.get(1).ok_or("usage: pmd run <file>")?);
                let prog = load(path)?;
                let output = run(&prog)?;
                for line in &output.lines {
                    println!("{line}");
                }
                Ok(())
            }
            "inspect" => {
                let path = Path::new(args.get(1).ok_or("usage: pmd inspect <file>")?);
                let prog = load(path)?;
                print!("{}", inspect(&prog));
                Ok(())
            }
            "decompile" => {
                let path = Path::new(args.get(1).ok_or("usage: pmd decompile <file.pd>")?);
                let prog = load(path)?;
                print!("{}", decompile(&prog));
                Ok(())
            }
            "fmt" => cmd_fmt(&args[1..]),
            "resolve" | "install" => cmd_install(&args[1..], args[0] == "install"),
            "publish" => cmd_publish(&args[1..]),
            "debug" => cmd_debug(&args[1..], false),
            "trace" => cmd_debug(&args[1..], true),
            "mcp" => {
                if args.len() > 1 {
                    return Err("usage: pmd mcp (stdio transport, no arguments)".into());
                }
                let stdin = std::io::stdin();
                let stdout = std::io::stdout();
                pmd::mcp::serve_stdio(stdin.lock(), stdout.lock())
            }
            "lsp" => {
                if args.len() > 1 {
                    return Err("usage: pmd lsp (stdio transport, no arguments)".into());
                }
                let stdin = std::io::stdin();
                let stdout = std::io::stdout();
                let code = pmd::lsp::serve_stdio(stdin.lock(), stdout.lock())?;
                exit(code);
            }
            "lambda-run" => cmd_lambda_run(&args[1..]),
            _ => usage(),
        }
    })();
    if let Err(e) = result {
        eprintln!("error: {e}");
        exit(1);
    }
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

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `pmd new --web <dir>`: handler in src/main.pds, static site in
/// public/, project settings in pmd.toml.
fn scaffold_web(root: &Path) -> Result<(), String> {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "pmd-web".to_string());
    let src = root.join("src");
    let public = root.join("public");
    fs::create_dir_all(&src).map_err(|e| e.to_string())?;
    fs::create_dir_all(&public).map_err(|e| e.to_string())?;
    let write = |path: PathBuf, content: &str| -> Result<(), String> {
        fs::write(&path, content).map_err(|e| format!("cannot write {}: {e}", path.display()))
    };
    write(src.join("main.pds"), WEB_MAIN)?;
    write(
        public.join("index.html"),
        &WEB_INDEX.replace("{{name}}", &escape_html(&name)),
    )?;
    write(public.join("style.css"), WEB_STYLE)?;
    write(public.join("app.js"), WEB_APP_JS)?;
    write(
        public.join("404.html"),
        &WEB_404.replace("{{name}}", &escape_html(&name)),
    )?;
    write(
        root.join("pmd.toml"),
        &format!(
            "# Pmd Web project settings. CLI flags override these values.\nname = \"{}\"\nport = {DEFAULT_PORT}\nhost = \"{DEFAULT_BIND}\"\ndocroot = \"public\"\nentry = \"src/main.pds\"\n",
            name.replace('\\', "\\\\").replace('"', "\\\"")
        ),
    )?;
    write(
        root.join("README.md"),
        &WEB_README.replace("{{name}}", &name),
    )?;
    println!("Created Pmd Web project at {}", root.display());
    println!("  src/main.pds     (fn handle: routing + JSON API, written in Pmd)");
    println!("  public/          (index.html, style.css, app.js, 404.html)");
    println!("  pmd.toml         (port / host / docroot / entry)");
    println!("  README.md");
    println!(
        "\nRun it:\n  pmd serve {}\n  # then open http://{DEFAULT_BIND}:{DEFAULT_PORT}/",
        root.display()
    );
    Ok(())
}

/// `pmd serve [dir|file.pds] [--port N] [--host IP] [--docroot DIR]`
/// (also `pmd dev`). Defaults: current directory, 127.0.0.1:8080.
/// A project directory may carry pmd.toml (port/host/docroot/entry);
/// CLI flags win. The handler program is src/main.pds (or main.pds);
/// with no program the server is static files + /health + /metrics.
fn cmd_serve(args: &[String]) -> Result<(), String> {
    let mut target: Option<PathBuf> = None;
    let mut port_flag: Option<u16> = None;
    let mut host_flag: Option<String> = None;
    let mut docroot_flag: Option<PathBuf> = None;
    let mut gzip = true;
    let mut chunked_response = false;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let take_value = |i: &mut usize, what: &str| -> Result<String, String> {
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| format!("{what} needs a value"))
        };
        if a == "--port" {
            let v = take_value(&mut i, "--port")?;
            port_flag = Some(v.parse().map_err(|_| format!("invalid --port {v:?}"))?);
        } else if let Some(v) = a.strip_prefix("--port=") {
            port_flag = Some(v.parse().map_err(|_| format!("invalid --port {v:?}"))?);
        } else if a == "--host" {
            host_flag = Some(take_value(&mut i, "--host")?);
        } else if let Some(v) = a.strip_prefix("--host=") {
            host_flag = Some(v.to_string());
        } else if a == "--docroot" {
            docroot_flag = Some(PathBuf::from(take_value(&mut i, "--docroot")?));
        } else if let Some(v) = a.strip_prefix("--docroot=") {
            docroot_flag = Some(PathBuf::from(v));
        } else if a == "--no-gzip" {
            gzip = false;
        } else if a == "--chunked-response" {
            chunked_response = true;
        } else if a.starts_with('-') {
            return Err(format!("unknown serve option {a}"));
        } else if target.is_none() {
            target = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
        i += 1;
    }
    let target = target.unwrap_or_else(|| PathBuf::from("."));

    let (base, entry, project) = if target.is_file() {
        let base = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let project = read_project_config(&base)?;
        (base, Some(target.clone()), project)
    } else if target.is_dir() {
        let project = read_project_config(&target)?;
        let entry = match &project.entry {
            Some(entry) => Some(target.join(entry)),
            None if target.join("src/main.pds").is_file() => Some(target.join("src/main.pds")),
            None if target.join("main.pds").is_file() => Some(target.join("main.pds")),
            None => None,
        };
        (target.clone(), entry, project)
    } else {
        return Err(format!("{} does not exist", target.display()));
    };

    let docroot = match docroot_flag {
        Some(d) => d,
        None => match &project.docroot {
            Some(d) => base.join(d),
            None if base.join("public").is_dir() => base.join("public"),
            None => base.clone(),
        },
    };
    let host = host_flag
        .or_else(|| project.host.clone())
        .unwrap_or_else(|| DEFAULT_BIND.to_string());
    let port = port_flag.or(project.port).unwrap_or(DEFAULT_PORT);

    let program = match &entry {
        Some(path) => Some(load(path)?),
        None => None,
    };
    let config = ServerConfig {
        bind: host.clone(),
        port,
        docroot: docroot.clone(),
        log: true,
        gzip,
        chunked_response,
        ..ServerConfig::default()
    };
    let server = HttpServer::bind(config, program)?;
    let addr = server.local_addr();
    println!("Pmd Web listening on http://{addr}/");
    println!("  docroot: {}", docroot.display());
    match &entry {
        Some(path) => println!(
            "  handler: {} (fn handle, interpreter runtime)",
            path.display()
        ),
        None => println!("  handler: none (static files + /health + /metrics only)"),
    }
    if host == "0.0.0.0" || host == "::" {
        println!("  warning: bound to {host}, reachable from other machines");
    }
    println!("  Ctrl-C to stop");
    use std::io::Write;
    let _ = std::io::stdout().flush();
    server.serve_forever()
}

fn read_project_config(dir: &Path) -> Result<pmd::http::ProjectConfig, String> {
    let path = dir.join("pmd.toml");
    if !path.is_file() {
        return Ok(pmd::http::ProjectConfig::default());
    }
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse_project_config(&text)
}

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

/// `pmd fmt [file...] [--check]`: format in place, or stdin -> stdout
/// when no file is given. `--check` writes nothing and fails when any
/// input is not already formatted.
fn cmd_fmt(args: &[String]) -> Result<(), String> {
    let mut check = false;
    let mut files: Vec<PathBuf> = Vec::new();
    for a in args {
        if a == "--check" {
            check = true;
        } else if a.starts_with('-') {
            return Err(format!("unknown fmt option {a}"));
        } else {
            files.push(PathBuf::from(a));
        }
    }
    if files.is_empty() {
        use std::io::Read;
        let mut source = String::new();
        std::io::stdin()
            .read_to_string(&mut source)
            .map_err(|e| format!("cannot read stdin: {e}"))?;
        let formatted = pmd::formatter::format_source(&source)?;
        if check {
            if formatted != source {
                return Err(
                    "stdin is not formatted (run `pmd fmt` to see the canonical form)".into(),
                );
            }
            println!("OK stdin: already formatted");
        } else {
            print!("{formatted}");
        }
        return Ok(());
    }
    let mut unformatted: Vec<String> = Vec::new();
    for path in &files {
        let source =
            fs::read_to_string(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let formatted = pmd::formatter::format_source(&source)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if formatted == source {
            if !check {
                println!("{}: already formatted", path.display());
            }
        } else if check {
            unformatted.push(path.display().to_string());
        } else {
            fs::write(path, &formatted)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            println!("Formatted {}", path.display());
        }
    }
    if check {
        if unformatted.is_empty() {
            println!("OK: {} file(s) already formatted", files.len());
            Ok(())
        } else {
            Err(format!(
                "not formatted: {} (run `pmd fmt {}`)",
                unformatted.join(", "),
                unformatted.join(" ")
            ))
        }
    } else {
        Ok(())
    }
}

/// `pmd publish [dir] --registry <dir>`: publish this package's
/// name+version into a registry directory (see `pkg::publish_package`).
fn cmd_publish(args: &[String]) -> Result<(), String> {
    let mut registry: Option<PathBuf> = None;
    let mut dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--registry" {
            i += 1;
            registry = Some(PathBuf::from(
                args.get(i).ok_or("--registry needs a directory")?,
            ));
        } else if let Some(v) = a.strip_prefix("--registry=") {
            registry = Some(PathBuf::from(v));
        } else if a.starts_with('-') {
            return Err(format!("unknown publish option {a}"));
        } else if dir.is_none() {
            dir = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
        i += 1;
    }
    let registry = registry.ok_or("usage: pmd publish [dir] --registry <registry-dir>")?;
    let dir = dir.unwrap_or_else(|| PathBuf::from("."));
    let entry = pmd::pkg::publish_package(&dir, &registry)?;
    println!(
        "Published {} {} to {} ({}) {}",
        entry.name,
        entry.version,
        registry.display(),
        entry.path,
        entry.checksum
    );
    Ok(())
}

/// `pmd debug <file>` / `pmd trace <file>`: the frame debugger
/// (see `debug`). Trace prints every frame; debug reads commands
/// from stdin, so both are scriptable.
fn cmd_debug(args: &[String], trace: bool) -> Result<(), String> {
    let path = match args {
        [one] => Path::new(one),
        _ => {
            return Err(format!(
                "usage: pmd {} <file.pds|.pd>",
                if trace { "trace" } else { "debug" }
            ))
        }
    };
    let prog = load(path)?;
    let reader = std::io::BufReader::new(std::io::stdin());
    pmd::debug::run_debugger(&prog, trace, reader, std::io::stdout())
}

/// `pmd resolve [dir]` / `pmd install [dir] [--locked]`: path/git/registry
/// dependencies from pmd.toml, locked into pmd.lock with checksums.
fn cmd_install(args: &[String], is_install: bool) -> Result<(), String> {
    let mut locked = false;
    let mut dir: Option<PathBuf> = None;
    for a in args {
        if a == "--locked" {
            locked = true;
        } else if a.starts_with('-') {
            return Err(format!(
                "unknown {} option {a}",
                if is_install { "install" } else { "resolve" }
            ));
        } else if dir.is_none() {
            dir = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
    }
    if locked && !is_install {
        return Err("--locked belongs to `pmd install --locked`".into());
    }
    let root = dir.unwrap_or_else(|| PathBuf::from("."));
    if !root.is_dir() {
        return Err(format!("{} is not a directory", root.display()));
    }
    let lock = pmd::pkg::install_project(&root, locked)?;
    if locked {
        println!(
            "OK {}: pmd.lock verified ({} package(s), checksums match)",
            root.display(),
            lock.packages.len()
        );
    } else if lock.packages.is_empty() {
        println!(
            "Resolved {}: no dependencies; wrote {}",
            root.display(),
            root.join("pmd.lock").display()
        );
    } else {
        println!(
            "Resolved {} package(s) for {}; wrote {}",
            lock.packages.len(),
            root.display(),
            root.join("pmd.lock").display()
        );
        for pkg in &lock.packages {
            println!(
                "  {} {} ({}) [{}] {}",
                pkg.name, pkg.version, pkg.path, pkg.source, pkg.checksum
            );
        }
    }
    Ok(())
}

/// `pmd lambda-run [handler.pds]`: the AWS Lambda custom-runtime loop.
/// The handler defaults to $PMD_HANDLER, then src/handler.pds.
fn cmd_lambda_run(args: &[String]) -> Result<(), String> {
    let handler = match args {
        [] => pmd::lambda::default_handler_path().ok_or(
            "no handler found: pass a handler .pds file, set PMD_HANDLER, \
             or place one at src/handler.pds",
        )?,
        [one] => PathBuf::from(one),
        _ => return Err("usage: pmd lambda-run [handler.pds]".into()),
    };
    let config = pmd::lambda::LambdaConfig::from_env(handler)?;
    pmd::lambda::run_lambda(&config)
}

/// `pmd new --lambda <dir>`: bootstrap + handler + manifest + sample
/// event. The bootstrap script execs the `pmd` binary shipped next to
/// it in the deployment package (or found on PATH) as the runtime.
fn scaffold_lambda(root: &Path) -> Result<(), String> {
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "pmd-lambda".to_string());
    let src = root.join("src");
    fs::create_dir_all(&src).map_err(|e| e.to_string())?;
    let write = |path: PathBuf, content: &str| -> Result<(), String> {
        fs::write(&path, content).map_err(|e| format!("cannot write {}: {e}", path.display()))
    };
    write(src.join("handler.pds"), LAMBDA_HANDLER)?;
    write(root.join("bootstrap"), LAMBDA_BOOTSTRAP)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join("bootstrap"), fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    write(
        root.join("pmd.toml"),
        &format!(
            "# Pmd Lambda project.\nname = {:?}\nversion = \"0.1.0\"\nentry = \"src/handler.pds\"\n\n[lambda]\nruntime = \"provided.al2023\"\nhandler = \"src/handler.pds\"\n\n[dependencies]\n",
            name
        ),
    )?;
    write(root.join("event.json"), "{\n  \"name\": \"Pmd\"\n}\n")?;
    write(
        root.join("README.md"),
        &LAMBDA_README.replace("{{name}}", &name),
    )?;
    println!("Created Pmd Lambda project at {}", root.display());
    println!("  bootstrap          (executable; execs ./pmd lambda-run)");
    println!("  src/handler.pds    (fn handle(event, context) -> response JSON)");
    println!("  pmd.toml           (name / version / entry / [dependencies])");
    println!("  event.json         (sample invocation event)");
    println!("  README.md          (deploy + local mock instructions)");
    println!(
        "\nTest the handler logic:\n  pmd check {}/src/handler.pds",
        root.display()
    );
    Ok(())
}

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
