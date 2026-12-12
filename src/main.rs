use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::exit;

use pmd::http::{parse_project_config, HttpServer, ServerConfig, DEFAULT_BIND, DEFAULT_PORT};
use pmd::pkg::load_program_file;
use pmd::scaffold::{scaffold_files, Template};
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
                let template = if web {
                    Template::Web
                } else if lambda {
                    Template::Lambda
                } else {
                    Template::Hello
                };
                let name = root
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| template.default_project_name().to_string());
                write_scaffold(&root, template, &name)?;
                match template {
                    Template::Hello => {
                        println!("Created Pmd project at {}", root.display());
                        println!("  main.pds  (symbolic source)");
                        println!("  pmd.toml  (name / version / entry / [dependencies])");
                        println!("  README.md");
                    }
                    Template::Web => {
                        println!("Created Pmd Web project at {}", root.display());
                        println!(
                            "  src/main.pds     (fn handle: routing + JSON API, written in Pmd)"
                        );
                        println!("  public/          (index.html, style.css, app.js, 404.html)");
                        println!("  pmd.toml         (port / host / docroot / entry)");
                        println!("  README.md");
                        println!(
                            "\nRun it:\n  pmd serve {}\n  # then open http://{DEFAULT_BIND}:{DEFAULT_PORT}/",
                            root.display()
                        );
                    }
                    Template::Lambda => {
                        println!("Created Pmd Lambda project at {}", root.display());
                        println!("  bootstrap          (executable; execs ./pmd lambda-run)");
                        println!(
                            "  src/handler.pds    (fn handle(event, context) -> response JSON)"
                        );
                        println!("  pmd.toml           (name / version / entry / [dependencies])");
                        println!("  event.json         (sample invocation event)");
                        println!("  README.md          (deploy + local mock instructions)");
                        println!(
                            "\nTest the handler logic:\n  pmd check {}/src/handler.pds",
                            root.display()
                        );
                    }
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

/// Write a scaffolded project (see `pmd::scaffold`) under `root`,
/// creating directories as needed.
fn write_scaffold(root: &Path, template: Template, name: &str) -> Result<(), String> {
    for scaffold_file in scaffold_files(template, name) {
        let path = root.join(scaffold_file.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        fs::write(&path, &scaffold_file.content)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        #[cfg(unix)]
        if scaffold_file.executable {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("cannot chmod {}: {e}", path.display()))?;
        }
    }
    Ok(())
}
