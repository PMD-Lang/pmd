use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::exit;

use pmd::http::{parse_project_config, HttpServer, ServerConfig, DEFAULT_BIND, DEFAULT_PORT};
use pmd::pkg::load_program_file;
use pmd::scaffold::{scaffold_files, Template};
use pmd::{
    compile_aot, decompile, inspect, run_streaming, run_with_schedule_streaming, verify_and_stamp,
    AotTarget, Program, ScheduleHint,
};

const VERSION: &str = concat!(
    "pmd ",
    env!("CARGO_PKG_VERSION"),
    " (clean-room fixed-frame binary language for AI agents)"
);

fn usage() -> ! {
    eprintln!(
        "{VERSION}\n\nUsage:\n  pmd new <dir>            create a new Pmd project\n  pmd new --web <dir>      create a Pmd Web project (handler + static site)\n  pmd serve [dir|.pds] [--port N] [--host IP] [--docroot DIR] [--no-gzip] [--chunked-response] [--tls-cert PEM --tls-key PEM]\n                             run the HTTP server (default: current dir,\n                             127.0.0.1:8080; --host 0.0.0.0 exposes it)\n  pmd dev [dir] [...]      alias for pmd serve\n  pmd check <file.pds|.pd> verify a program\n  pmd build <file.pds|.pd> [-o out]  [--target pd|x86_64|aarch64|windows-x86_64|macos-arm64]\n                             build .pd bytecode (default) or a native\n                             executable (Linux x86_64/aarch64 full;\n                             Windows/macOS core subset)\n  pmd run <file.pds|.pd> [--schedule SPEC|--no-schedule]\n                             verify and run; SPEC is a hardware\n                             schedule hint override (advice only,\n                             e.g. width=4,chunk=8192,workers=2,\n                             align=32,locality=stream,fusion=on);\n                             --no-schedule runs baseline scheduling\n  pmd inspect <file>       show header summary\n  pmd decompile <file.pd>  print symbolic listing\n  pmd install [dir] [--locked]\n                             resolve path/git/registry dependencies,\n                             fetch into .pmd/packages, write pmd.lock\n                             (--locked verifies checksums, no refresh)\n  pmd publish [dir] --registry <dir>\n                             publish this package version into a\n                             registry directory (immutable versions)\n  pmd fmt [file...] [--check]  format .pds source\n  pmd repair <file.pds> [--json] [--max-rounds N] [--write] [--out FILE]
             [--allow-capability-escalation] [--allow a,b] [--deny a,b]
                             repair loop for agents: structured
                             diagnostic + machine-readable, verified
                             patches; safe fixes (unambiguous opcode /
                             value typo) are applied and re-checked
                             until the program verifies. Repair never
                             adds a capability by default: approve it
                             with --allow-capability-escalation or
                             --allow (denylist --deny always wins);
                             every capability decision is in the
                             audit trail (--write saves the repaired
                             source back, --out writes it to FILE;
                             exit 1 when not repaired)
  pmd audit <file> [--json] [--allow a,b] [--deny a,b] [--fail-on-unused]
                             capability audit: declared vs used,
                             effect sites (file/clock/random/FFI),
                             policy verdict for CI (exit 1 on violation)
  pmd diff <a> <b> [--json] [--fail-on-diff]
                             semantic diff: canonical fingerprint,
                             opcode/capability/signature/frame changes,
                             behavior-risk flags
  pmd certify <file> [--out FILE] [--json]
                             proof certificate: fingerprint, .pd
                             SHA-256, capabilities declared/used,
                             effect sites, limits, verifier version,
                             digest-sealed JSON (default out:
                             <file>.cert.json)
  pmd verify-cert <file> <cert.json> [--json]
                             independently check a certificate:
                             re-verify the program and recompute
                             every field (exit 1 when invalid)
  pmd record <file> [--out FILE] [--json]
             [--call FN --arg S ...]
                             run recording every capability effect
                             (clock/random/file/FFI/print) into a
                             hash-chained replay recording (default
                             out: <file>.recording.json; --call
                             records one handler/function call with
                             string arguments)
  pmd replay <file> <recording.json> [--json]
                             deterministic replay: recorded effect
                             outputs are fed back (no clock/RNG/
                             file/FFI access); exit 1 on divergence
  pmd budget <file> [--json] [--max-frames N]
             [--max-executed-frames N] [--max-arena-bytes N]
             [--max-call-depth N] [--max-call-budget N]
             [--strict-unknown]
                             static budget estimate: executed frames
                             (constant loops folded), call depth/calls,
                             arena memory; exit 1 over budget
  pmd difftest [--seed N] [--count N] [--native N] [--json]
                             differential testing engine: generate
                             seeded programs, compare interpreter
                             (and native AOT for the first N) against
                             an independent oracle; JSON diagnostic
                             with reproducing source on mismatch
                             (exit 1 on any mismatch)
  pmd autotune [--budget-ms N] [--sizes a,b,c] [--deterministic]
               [--off] [--no-cache] [--cache-dir DIR] [--json]
                             automatic hardware tuning: measure
                             schedule candidates on this CPU,
                             verify each result against a scalar
                             oracle, cache the winner per CPU +
                             compiler version + workload size
  pmd ownership <file> [--json]
                             versioned memory ownership report:
                             owned buffers, snapshot/mutation
                             sites, live-token verdict (static
                             analysis only, does not run)
  pmd zonemap <file> [--json]
                             zone-map evidence: per-block min/max
                             metadata for arena/owned buffers and
                             prunable filter/reduce sites (static
                             analysis only, does not run)
  pmd columnar <file.json|file.pds> [--json]
               [--where col>value] [--agg count|sum:col|min:col|max:col|avg:col]
               [--batch N] [--workers N] [--no-zonemap]
                             columnar execution: JSON/SQLite rows
                             (or a program's arena buffers as f64
                             columns a0, a1, ...) converted to typed
                             columns, then filter+aggregate in
                             batches with zone-map block skipping;
                             PMD_COLUMNAR=off runs the row fallback
  pmd formal <file> [--json] [--proof-out FILE]
             [--check-proof FILE] [--eval]
                             formal soundness for the 21-opcode
                             i64/bool core fragment: prove, check
                             the proof with the independent checker,
                             and report the never-stuck guarantee
                             with its step bound (exit 1 when the
                             program is outside the fragment or a
                             supplied proof is rejected; --eval also
                             runs the reference semantics, capturing
                             printed lines; does not run the
                             interpreter)
  pmd telemetry <file> [--json]
                             run with opt-in per-instruction
                             telemetry: exact execution counts per
                             opcode/frame as JSON (default) or text;
                             counts only, no operand values
  pmd debug <file>         interactive frame debugger (stdin commands)\n  pmd trace <file>         run and print every frame as it executes\n  pmd mcp                  MCP server over stdio (tools/resources/prompts)\n  pmd lsp                  LSP server over stdio\n  pmd --version"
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
                        println!("  AGENTS.md  (agent workflow) + .mcp.json  (pmd mcp)");
                    }
                    Template::Web => {
                        println!("Created Pmd Web project at {}", root.display());
                        println!(
                            "  src/main.pds     (fn handle: routing + JSON API, written in Pmd)"
                        );
                        println!("  public/          (index.html, style.css, app.js, 404.html)");
                        println!("  pmd.toml         (port / host / docroot / entry)");
                        println!("  README.md");
                        println!("  AGENTS.md  (agent workflow) + .mcp.json  (pmd mcp)");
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
                        println!("  AGENTS.md + .mcp.json  (agent workflow / pmd mcp)");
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
                // pmd build <file> [-o out]  [--target pd|x86_64|aarch64|windows-x86_64|macos-arm64]
                let mut input: Option<PathBuf> = None;
                let mut out: Option<PathBuf> = None;
                let mut target = "pd".to_string();
                let mut schedule_over: Option<ScheduleHint> = None;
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
                            .ok_or("--target needs a value (pd, x86_64, aarch64, windows-x86_64, or macos-arm64)")?
                            .clone();
                    } else if let Some(v) = a.strip_prefix("--target=") {
                        target = v.to_string();
                    } else if a == "--schedule" {
                        i += 1;
                        let v = args.get(i).ok_or("--schedule needs a value")?;
                        schedule_over = Some(ScheduleHint::parse(v)?);
                    } else if let Some(v) = a.strip_prefix("--schedule=") {
                        schedule_over = Some(ScheduleHint::parse(v)?);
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
                    "usage: pmd build <file.pds|.pd> [-o out]  [--target pd|x86_64|aarch64|windows-x86_64|macos-arm64]",
                )?;
                let mut prog = load(&path)?;
                if let Some(over) = &schedule_over {
                    prog.schedule = prog.schedule.overlay(over);
                }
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
                        format!("unknown target {target:?}: use pd, x86_64, aarch64, windows-x86_64, or macos-arm64")
                    })?;
                    let out = out.unwrap_or_else(|| {
                        let stem = path.file_stem().unwrap_or_default();
                        let mut name = stem.to_os_string();
                        if aot == pmd::aot::AotTarget::WindowsX86_64 {
                            name.push(".exe");
                        }
                        match path.parent() {
                            Some(dir) if !dir.as_os_str().is_empty() => dir.join(name),
                            _ => PathBuf::from(name),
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
                let mut input: Option<PathBuf> = None;
                let mut schedule_over: Option<Option<ScheduleHint>> = None;
                let mut i = 1;
                while i < args.len() {
                    let a = &args[i];
                    if a == "--schedule" {
                        i += 1;
                        let v = args.get(i).ok_or("--schedule needs a value")?;
                        schedule_over = Some(Some(ScheduleHint::parse(v)?));
                    } else if let Some(v) = a.strip_prefix("--schedule=") {
                        schedule_over = Some(Some(ScheduleHint::parse(v)?));
                    } else if a == "--no-schedule" {
                        schedule_over = Some(None);
                    } else if a.starts_with('-') {
                        return Err(format!("unknown run option {a}"));
                    } else if input.is_none() {
                        input = Some(PathBuf::from(a));
                    } else {
                        return Err(format!("unexpected argument {a}"));
                    }
                    i += 1;
                }
                let path = input.ok_or("usage: pmd run <file> [--schedule SPEC|--no-schedule]")?;
                let prog = load(&path)?;
                // Stream each printed line to stdout (write +
                // flush) as it executes, like a native binary:
                // output survives a later runtime error or an FFI
                // `exit`, and stays ordered against FFI `write`.
                let sink: pmd::OutputSink = Box::new(|line: &str| {
                    use std::io::Write;
                    let stdout = std::io::stdout();
                    let mut lock = stdout.lock();
                    writeln!(lock, "{line}")
                        .and_then(|()| lock.flush())
                        .map_err(|e| format!("print: cannot write to stdout: {e}"))
                });
                match &schedule_over {
                    None => run_streaming(&prog, sink)?,
                    Some(over) => run_with_schedule_streaming(&prog, over.as_ref(), sink)?,
                };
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
            "repair" => cmd_repair(&args[1..]),
            "audit" => cmd_audit(&args[1..]),
            "diff" => cmd_diff(&args[1..]),
            "budget" => cmd_budget(&args[1..]),
            "certify" => cmd_certify(&args[1..]),
            "verify-cert" => cmd_verify_cert(&args[1..]),
            "record" => cmd_record(&args[1..]),
            "replay" => cmd_replay(&args[1..]),
            "resolve" | "install" => cmd_install(&args[1..], args[0] == "install"),
            "publish" => cmd_publish(&args[1..]),
            "difftest" => cmd_difftest(&args[1..]),
            "telemetry" => cmd_telemetry(&args[1..]),
            "autotune" => cmd_autotune(&args[1..]),
            "ownership" => cmd_ownership(&args[1..]),
            "zonemap" => cmd_zonemap(&args[1..]),
            "columnar" => cmd_columnar(&args[1..]),
            "formal" => cmd_formal(&args[1..]),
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

/// `pmd difftest [--seed N] [--count N] [--native N] [--json]`:
/// differential testing engine (see `difftest`). Exit 1 on any
/// mismatch, so it can gate CI.
fn cmd_difftest(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut config = pmd::difftest::DifftestConfig::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let value = |i: &mut usize, flag: &str| -> Result<u64, String> {
            *i += 1;
            parse_u64_flag(
                args.get(*i)
                    .ok_or_else(|| format!("{flag} needs a value"))?,
                flag,
            )
        };
        if a == "--json" {
            json = true;
        } else if a == "--seed" {
            config.seed = value(&mut i, a)?;
        } else if a == "--count" {
            config.count = value(&mut i, a)? as usize;
        } else if a == "--native" {
            config.native = value(&mut i, a)? as usize;
        } else if let Some((flag, v)) = a.split_once('=') {
            let v = parse_u64_flag(v, flag)?;
            match flag {
                "--seed" => config.seed = v,
                "--count" => config.count = v as usize,
                "--native" => config.native = v as usize,
                _ => return Err(format!("unknown difftest option {a}")),
            }
        } else {
            return Err(format!("unknown difftest option {a}"));
        }
        i += 1;
    }
    let report = pmd::difftest::run_difftest(&config);
    print_report(json, &report.to_json(), &report.to_human())?;
    if report.ok() {
        Ok(())
    } else {
        exit(1);
    }
}

/// `pmd autotune`: automatic hardware tuning (1.0.17, see
/// `pmd::schedule`). Measures schedule candidates on this CPU,
/// verifies each against a scalar oracle, caches the winner.
fn cmd_autotune(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut config = pmd::schedule::AutotuneConfig::default();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let value = |i: &mut usize, flag: &str| -> Result<String, String> {
            *i += 1;
            args.get(*i)
                .cloned()
                .ok_or_else(|| format!("{flag} needs a value"))
        };
        if a == "--json" {
            json = true;
        } else if a == "--deterministic" {
            config.deterministic = true;
        } else if a == "--off" {
            config.off = true;
        } else if a == "--no-cache" {
            config.cache_dir = None;
        } else if a == "--budget-ms" {
            let v = value(&mut i, a)?;
            config.budget = std::time::Duration::from_millis(parse_u64_flag(&v, a)?);
        } else if a == "--sizes" {
            let v = value(&mut i, a)?;
            config.sizes = v
                .split(',')
                .map(|p| {
                    p.trim()
                        .parse::<usize>()
                        .map_err(|_| format!("bad --sizes entry `{p}`"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if config.sizes.is_empty() || config.sizes.contains(&0) {
                return Err("--sizes entries must be positive".into());
            }
        } else if a == "--cache-dir" {
            config.cache_dir = Some(PathBuf::from(value(&mut i, a)?));
        } else if let Some((flag, v)) = a.split_once('=') {
            match flag {
                "--budget-ms" => {
                    config.budget = std::time::Duration::from_millis(parse_u64_flag(v, flag)?)
                }
                "--cache-dir" => config.cache_dir = Some(PathBuf::from(v)),
                _ => return Err(format!("unknown autotune option {a}")),
            }
        } else {
            return Err(format!("unknown autotune option {a}"));
        }
        i += 1;
    }
    let report = pmd::schedule::run_autotune(&config);
    if json {
        println!("{}", pmd::stringify_json(&report.to_json())?);
    } else {
        println!(
            "autotune: cpu {} (width {}), pmd {}, budget {} ms, tuning took {:.1} ms{}",
            report.cpu,
            report.cpu_width,
            report.version,
            report.budget_ms,
            report.tuning_ms,
            if report.off {
                " (off: baseline only)"
            } else {
                ""
            }
        );
        for s in &report.sizes {
            match &s.best {
                Some(best) => println!(
                    "  size {}: baseline {:.3} ms, best [{}] {:.3} ms (median, spread {:.3} ms, verified={}{}), speedup {:.2}x",
                    s.size,
                    s.baseline_median_ms,
                    if best.hint.to_spec().is_empty() {
                        "baseline".to_string()
                    } else {
                        best.hint.to_spec()
                    },
                    best.median_ms,
                    best.spread_ms,
                    best.verified,
                    if s.from_cache { ", from cache" } else { "" },
                    s.baseline_median_ms / best.median_ms
                ),
                None => println!(
                    "  size {}: baseline {:.3} ms (no tuned candidate)",
                    s.size, s.baseline_median_ms
                ),
            }
        }
    }
    Ok(())
}

/// `pmd ownership <file> [--json]`: static versioned-ownership
/// evidence (1.0.18, see `pmd::ownership`). Does not execute the
/// program; verification errors (stale/alias/double mutation)
/// exit 1 through the normal error path.
fn cmd_ownership(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut input: Option<PathBuf> = None;
    for a in args {
        if a == "--json" {
            json = true;
        } else if a == "--text" {
            json = false;
        } else if a.starts_with('-') {
            return Err(format!("unknown ownership option {a}"));
        } else if input.is_none() {
            input = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
    }
    let path = input.ok_or("usage: pmd ownership <file> [--json|--text]")?;
    let prog = load(&path)?;
    let report = pmd::ownership_report(&prog)?;
    if json {
        let document = pmd::JsonValue::Obj(vec![
            ("ok".to_string(), pmd::JsonValue::Bool(true)),
            ("ownership".to_string(), report.to_json()),
        ]);
        println!("{}", pmd::stringify_json(&document)?);
    } else {
        println!(
            "ownership: {} owned buffer(s), {} snapshot(s), {} mutation(s)",
            report.buffers.len(),
            report.snapshots(),
            report.mutations()
        );
        for site in &report.sites {
            match site.token_frame {
                Some(token) => println!(
                    "  frame {}: {} buffer a{} token %{}",
                    site.frame, site.op, site.buffer, token
                ),
                None => println!(
                    "  frame {}: {} buffer a{}",
                    site.frame, site.op, site.buffer
                ),
            }
        }
    }
    Ok(())
}

/// `pmd zonemap <file> [--json]`: static zone-map evidence
/// (1.0.21, see `pmd::zonemap`). Does not execute the program.
fn cmd_zonemap(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut input: Option<PathBuf> = None;
    for a in args {
        if a == "--json" {
            json = true;
        } else if a == "--text" {
            json = false;
        } else if a.starts_with('-') {
            return Err(format!("unknown zonemap option {a}"));
        } else if input.is_none() {
            input = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
    }
    let path = input.ok_or("usage: pmd zonemap <file> [--json|--text]")?;
    let prog = load(&path)?;
    let report = pmd::zonemap_report(&prog)?;
    if json {
        let document = pmd::JsonValue::Obj(vec![
            ("ok".to_string(), pmd::JsonValue::Bool(true)),
            ("zonemap".to_string(), report.to_json()),
        ]);
        println!("{}", pmd::stringify_json(&document)?);
    } else {
        print!("{}", report.to_text());
    }
    Ok(())
}

/// `pmd columnar <file.json|file.pds> [--json] [--where SPEC]
/// [--agg SPEC] [--batch N] [--workers N] [--no-zonemap]`:
/// columnar execution (1.0.22, see `pmd::columnar`). A `.json` file
/// is an array of row objects (the `sqlite_query` shape); a
/// `.pds`/`.pd` program contributes its arena/owned buffers as
/// `f64` columns `a0`, `a1`, ... and its schedule hint sets
/// batch/workers. Without `--agg`, reports the schema plus
/// count/sum/min/max/avg for every numeric column. Executes the
/// query; does not execute the program. `PMD_COLUMNAR=off` runs
/// the row-wise fallback with identical results.
fn cmd_columnar(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut input: Option<PathBuf> = None;
    let mut where_spec: Option<String> = None;
    let mut agg_spec: Option<String> = None;
    let mut batch: Option<usize> = None;
    let mut workers: Option<usize> = None;
    let mut zonemap = true;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let mut value = |name: &str| -> Result<String, String> {
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("columnar: {name} needs a value"))
        };
        match a.as_str() {
            "--json" => json = true,
            "--text" => json = false,
            "--no-zonemap" => zonemap = false,
            "--where" => where_spec = Some(value("--where")?),
            "--agg" => agg_spec = Some(value("--agg")?),
            "--batch" => {
                batch = Some(
                    value("--batch")?
                        .parse()
                        .map_err(|_| "columnar: --batch needs a positive integer".to_string())?,
                )
            }
            "--workers" => {
                workers = Some(
                    value("--workers")?
                        .parse()
                        .map_err(|_| "columnar: --workers needs a positive integer".to_string())?,
                )
            }
            _ if a.starts_with("--where=") => where_spec = Some(a["--where=".len()..].into()),
            _ if a.starts_with("--agg=") => agg_spec = Some(a["--agg=".len()..].into()),
            _ if a.starts_with('-') => return Err(format!("unknown columnar option {a}")),
            _ if input.is_none() => input = Some(PathBuf::from(a)),
            _ => return Err(format!("unexpected argument {a}")),
        }
        i += 1;
    }
    let path = input.ok_or(
        "usage: pmd columnar <file.json|file.pds> [--json] [--where col>value] [--agg sum:col]",
    )?;
    let filter = where_spec
        .as_deref()
        .map(pmd::parse_filter_spec)
        .transpose()?;
    let is_json = path.extension().is_some_and(|e| e == "json");
    let mut config = pmd::ColumnarConfig::from_env();
    config.zonemap = zonemap;
    // (schema, queries) where each query is (filter, aggregate, result).
    let (schema, queries) = if is_json {
        let text = fs::read_to_string(&path)
            .map_err(|e| format!("columnar: cannot read {}: {e}", path.display()))?;
        let rows = pmd::parse_json(&text)?;
        if let Some(b) = batch {
            config.batch_size = b.max(1);
        }
        if let Some(w) = workers {
            config.workers = w.max(1);
        }
        if config.enabled {
            let table = pmd::ColumnTable::from_json_rows(&rows)?;
            let queries = columnar_queries(&table, filter.as_ref(), agg_spec.as_deref(), &config)?;
            (table.schema_json(), queries)
        } else {
            let agg = match &agg_spec {
                Some(spec) => pmd::parse_aggregate_spec(spec)?,
                None => pmd::Aggregate::Count,
            };
            let result = pmd::query_json_rows(&rows, filter.as_ref(), &agg)?;
            (
                pmd::JsonValue::Obj(vec![(
                    "rows".into(),
                    pmd::JsonValue::Num(match &rows {
                        pmd::JsonValue::Arr(items) => items.len() as f64,
                        _ => 0.0,
                    }),
                )]),
                vec![(filter.clone(), agg, result)],
            )
        }
    } else {
        let prog = load(&path)?;
        let hinted = pmd::ColumnarConfig::from_schedule(&prog.schedule);
        config.batch_size = batch.unwrap_or(hinted.batch_size).max(1);
        config.workers = workers.unwrap_or(hinted.workers).max(1);
        let table = pmd::ColumnTable::from_program_arenas(&prog);
        let queries = columnar_queries(&table, filter.as_ref(), agg_spec.as_deref(), &config)?;
        (table.schema_json(), queries)
    };
    if json {
        let document = pmd::JsonValue::Obj(vec![
            ("ok".to_string(), pmd::JsonValue::Bool(true)),
            (
                "columnar".to_string(),
                pmd::JsonValue::Obj(vec![
                    ("schema".into(), schema),
                    (
                        "queries".into(),
                        pmd::JsonValue::Arr(
                            queries
                                .iter()
                                .map(|(f, a, r)| pmd::columnar::query_json(f.as_ref(), a, r))
                                .collect(),
                        ),
                    ),
                ]),
            ),
        ]);
        println!("{}", pmd::stringify_json(&document)?);
    } else {
        if let pmd::JsonValue::Obj(fields) = &schema {
            if let Some(pmd::JsonValue::Num(rows)) =
                fields.iter().find(|(k, _)| k == "rows").map(|(_, v)| v)
            {
                println!("columnar: {} row(s)", *rows as usize);
            }
            if let Some(pmd::JsonValue::Arr(cols)) =
                fields.iter().find(|(k, _)| k == "columns").map(|(_, v)| v)
            {
                for col in cols {
                    if let (Some(pmd::JsonValue::Str(name)), Some(pmd::JsonValue::Str(ty))) =
                        (col.get("name"), col.get("type"))
                    {
                        println!("  column {name} {ty}");
                    }
                }
            }
        }
        for (f, a, r) in &queries {
            print!("{}", pmd::columnar::query_text(f.as_ref(), a, r));
        }
    }
    Ok(())
}

fn columnar_queries(
    table: &pmd::ColumnTable,
    filter: Option<&pmd::Filter>,
    agg_spec: Option<&str>,
    config: &pmd::ColumnarConfig,
) -> Result<Vec<(Option<pmd::Filter>, pmd::Aggregate, pmd::QueryResult)>, String> {
    let aggregates: Vec<pmd::Aggregate> = match agg_spec {
        Some(spec) => vec![pmd::parse_aggregate_spec(spec)?],
        None => {
            let mut all = vec![pmd::Aggregate::Count];
            for name in table.column_names() {
                if matches!(
                    table.column_type(name),
                    Some(pmd::ColumnType::F64 | pmd::ColumnType::I64)
                ) {
                    all.push(pmd::Aggregate::Sum(name.to_string()));
                    all.push(pmd::Aggregate::Min(name.to_string()));
                    all.push(pmd::Aggregate::Max(name.to_string()));
                    all.push(pmd::Aggregate::Avg(name.to_string()));
                }
            }
            all
        }
    };
    aggregates
        .into_iter()
        .map(|agg| {
            let result = table.query_with_config(filter, &agg, config)?;
            Ok((filter.cloned(), agg, result))
        })
        .collect()
}

/// `pmd telemetry <file> [--json]`: run with opt-in
/// per-instruction telemetry (see `run_with_telemetry`). JSON is
/// the default output (counts + printed lines + error); `--text`
/// prints a compact table. Exit 1 when the program errors.
fn cmd_telemetry(args: &[String]) -> Result<(), String> {
    let mut json = true;
    let mut input: Option<PathBuf> = None;
    for a in args {
        if a == "--json" {
            json = true;
        } else if a == "--text" {
            json = false;
        } else if a.starts_with('-') {
            return Err(format!("unknown telemetry option {a}"));
        } else if input.is_none() {
            input = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
    }
    let path = input.ok_or("usage: pmd telemetry <file> [--json|--text]")?;
    let prog = load(&path)?;
    let run = pmd::run_with_telemetry(&prog);
    if json {
        let document = pmd::JsonValue::Obj(vec![
            ("ok".to_string(), pmd::JsonValue::Bool(run.error.is_none())),
            (
                "lines".to_string(),
                pmd::JsonValue::Arr(run.lines.iter().cloned().map(pmd::JsonValue::Str).collect()),
            ),
            (
                "error".to_string(),
                run.error
                    .clone()
                    .map(pmd::JsonValue::Str)
                    .unwrap_or(pmd::JsonValue::Null),
            ),
            ("telemetry".to_string(), run.telemetry.to_json(&prog)),
        ]);
        println!("{}", pmd::stringify_json(&document)?);
    } else {
        for line in &run.lines {
            println!("{line}");
        }
        println!(
            "telemetry: {} frame(s) executed",
            run.telemetry.total_executed
        );
        for (op, count) in &run.telemetry.opcode_counts {
            println!("  {op}: {count}");
        }
        if let Some(error) = &run.error {
            eprintln!("error: {error}");
        }
    }
    if run.error.is_none() {
        Ok(())
    } else {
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
    let mut tls_cert: Option<PathBuf> = None;
    let mut tls_key: Option<PathBuf> = None;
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
        } else if a == "--tls-cert" {
            tls_cert = Some(PathBuf::from(take_value(&mut i, "--tls-cert")?));
        } else if let Some(v) = a.strip_prefix("--tls-cert=") {
            tls_cert = Some(PathBuf::from(v));
        } else if a == "--tls-key" {
            tls_key = Some(PathBuf::from(take_value(&mut i, "--tls-key")?));
        } else if let Some(v) = a.strip_prefix("--tls-key=") {
            tls_key = Some(PathBuf::from(v));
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
        tls_cert: tls_cert.clone(),
        tls_key: tls_key.clone(),
        ..ServerConfig::default()
    };
    let server = HttpServer::bind(config, program)?;
    let addr = server.local_addr();
    let scheme = if tls_cert.is_some() { "https" } else { "http" };
    println!("Pmd Web listening on {scheme}://{addr}/");
    if tls_cert.is_some() {
        println!("  TLS: system OpenSSL termination");
    }
    println!("  websocket: /ws (echo)");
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

/// Print a report as JSON (one line, for CI/agents) or human text.
fn print_report(json: bool, value: &pmd::JsonValue, human: &str) -> Result<(), String> {
    if json {
        println!("{}", pmd::stringify_json(value)?);
    } else {
        print!("{human}");
    }
    Ok(())
}

fn parse_u64_flag(value: &str, flag: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("{flag} needs a non-negative integer, got {value:?}"))
}

/// `pmd repair <file.pds|.pd> [--json] [--max-rounds N] [--write]
/// [--out FILE] [--allow-capability-escalation] [--allow a,b]
/// [--deny a,b]`: the agent repair loop (see
/// `agent::repair_source_with_policy`). Without an explicit
/// approval flag repair never adds a capability (PMD-002).
/// A `.pd` input is decompiled first. `--write` / `--out` save the
/// repaired source only when it verifies; exit code is 1 when the
/// program could not be repaired automatically (the report still
/// carries the suggested patches).
fn cmd_repair(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut write_back = false;
    let mut out: Option<PathBuf> = None;
    let mut max_rounds = 8usize;
    let mut policy = pmd::agent::RepairPolicy::default();
    let mut input: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--json" {
            json = true;
        } else if a == "--allow-capability-escalation" {
            policy.allow_capability_escalation = true;
        } else if a == "--allow" || a == "--deny" {
            i += 1;
            let value = args
                .get(i)
                .ok_or_else(|| format!("{a} needs a capability list"))?;
            let list = pmd::agent::parse_capability_list(value)?;
            if a == "--allow" {
                policy.allow = Some(list);
            } else {
                policy.deny = list;
            }
        } else if let Some(v) = a.strip_prefix("--allow=") {
            policy.allow = Some(pmd::agent::parse_capability_list(v)?);
        } else if let Some(v) = a.strip_prefix("--deny=") {
            policy.deny = pmd::agent::parse_capability_list(v)?;
        } else if a == "--write" {
            write_back = true;
        } else if a == "--out" {
            i += 1;
            out = Some(PathBuf::from(args.get(i).ok_or("--out needs a path")?));
        } else if let Some(v) = a.strip_prefix("--out=") {
            out = Some(PathBuf::from(v));
        } else if a == "--max-rounds" {
            i += 1;
            max_rounds = parse_u64_flag(
                args.get(i).ok_or("--max-rounds needs a value")?,
                "--max-rounds",
            )? as usize;
        } else if let Some(v) = a.strip_prefix("--max-rounds=") {
            max_rounds = parse_u64_flag(v, "--max-rounds")? as usize;
        } else if a.starts_with('-') {
            return Err(format!("unknown repair option {a}"));
        } else if input.is_none() {
            input = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
        i += 1;
    }
    let path = input.ok_or(
        "usage: pmd repair <file.pds> [--json] [--max-rounds N] [--write] \
             [--out FILE] [--allow-capability-escalation] [--allow a,b] [--deny a,b]",
    )?;
    let source = if path.extension().map(|e| e == "pd").unwrap_or(false) {
        decompile(&load(&path)?)
    } else {
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?
    };
    let report = pmd::agent::repair_source_with_policy(&source, max_rounds, &policy);
    print_report(json, &report.to_json(), &report.to_human())?;
    if !json && (write_back || out.is_some()) && report.ok {
        // Human mode with a save target: the source goes to the file.
    } else if !json && out.is_none() && !write_back {
        println!("--- repaired source ---");
        print!("{}", report.repaired_source);
        if !report.repaired_source.ends_with('\n') {
            println!();
        }
    }
    if report.ok {
        if write_back {
            fs::write(&path, &report.repaired_source)
                .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            if !json {
                println!("Wrote repaired source to {}", path.display());
            }
        }
        if let Some(out) = &out {
            fs::write(out, &report.repaired_source)
                .map_err(|e| format!("cannot write {}: {e}", out.display()))?;
            if !json {
                println!("Wrote repaired source to {}", out.display());
            }
        }
        Ok(())
    } else {
        if write_back || out.is_some() {
            eprintln!("not writing: the program was not repaired to a verifying state");
        }
        exit(1);
    }
}

/// `pmd audit <file> [--json] [--allow a,b] [--deny a,b]
/// [--fail-on-unused]`: capability audit + policy verdict
/// (see `agent::audit_program`). Exit 1 on any violation, so it can
/// gate CI: `pmd audit prog.pds --deny ffi,fs_write`.
fn cmd_audit(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut policy = pmd::agent::AuditPolicy::default();
    let mut input: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--json" {
            json = true;
        } else if a == "--fail-on-unused" {
            policy.fail_on_unused = true;
        } else if a == "--allow" || a == "--deny" {
            i += 1;
            let value = args
                .get(i)
                .ok_or_else(|| format!("{a} needs a capability list"))?;
            let list = pmd::agent::parse_capability_list(value)?;
            if a == "--allow" {
                policy.allow = Some(list);
            } else {
                policy.deny = list;
            }
        } else if let Some(v) = a.strip_prefix("--allow=") {
            policy.allow = Some(pmd::agent::parse_capability_list(v)?);
        } else if let Some(v) = a.strip_prefix("--deny=") {
            policy.deny = pmd::agent::parse_capability_list(v)?;
        } else if a.starts_with('-') {
            return Err(format!("unknown audit option {a}"));
        } else if input.is_none() {
            input = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
        i += 1;
    }
    let path = input
        .ok_or("usage: pmd audit <file> [--json] [--allow a,b] [--deny a,b] [--fail-on-unused]")?;
    let prog = load(&path)?;
    let report = pmd::agent::audit_program(&prog, &policy);
    print_report(json, &report.to_json(), &report.to_human())?;
    if report.passed() {
        Ok(())
    } else {
        exit(1);
    }
}

/// `pmd diff <a> <b> [--json] [--fail-on-diff]`: semantic diff
/// (see `agent::diff_programs`). Exit 0 unless `--fail-on-diff` is
/// given and the fingerprints differ.
fn cmd_diff(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut fail_on_diff = false;
    let mut inputs: Vec<PathBuf> = Vec::new();
    for a in args {
        if a == "--json" {
            json = true;
        } else if a == "--fail-on-diff" {
            fail_on_diff = true;
        } else if a.starts_with('-') {
            return Err(format!("unknown diff option {a}"));
        } else {
            inputs.push(PathBuf::from(a));
        }
    }
    if inputs.len() != 2 {
        return Err("usage: pmd diff <a.pds|.pd> <b.pds|.pd> [--json] [--fail-on-diff]".into());
    }
    let prog_a = load(&inputs[0])?;
    let prog_b = load(&inputs[1])?;
    let report = pmd::agent::diff_programs(&prog_a, &prog_b);
    print_report(json, &report.to_json(), &report.to_human())?;
    if fail_on_diff && !report.identical {
        exit(1);
    }
    Ok(())
}

/// `pmd budget <file> [--json] [--max-* N] [--strict-unknown]`:
/// static budget estimate + verdict (see `agent::estimate_budget`).
/// Exit 1 when a set budget is exceeded (or, with
/// `--strict-unknown`, when a needed estimate is unknown).
fn cmd_budget(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut limits = pmd::agent::BudgetLimits::default();
    let mut input: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        let flag_value = |i: &mut usize, flag: &str| -> Result<u64, String> {
            *i += 1;
            parse_u64_flag(
                args.get(*i)
                    .ok_or_else(|| format!("{flag} needs a value"))?,
                flag,
            )
        };
        if a == "--json" {
            json = true;
        } else if a == "--strict-unknown" {
            limits.strict_unknown = true;
        } else if a == "--max-frames" {
            limits.max_frames = Some(flag_value(&mut i, a)?);
        } else if a == "--max-executed-frames" {
            limits.max_executed_frames = Some(flag_value(&mut i, a)?);
        } else if a == "--max-arena-bytes" {
            limits.max_arena_bytes = Some(flag_value(&mut i, a)?);
        } else if a == "--max-call-depth" {
            limits.max_call_depth = Some(flag_value(&mut i, a)?);
        } else if a == "--max-call-budget" {
            limits.max_call_budget = Some(flag_value(&mut i, a)?);
        } else if let Some((flag, value)) = a.split_once('=') {
            let value = parse_u64_flag(value, flag)?;
            match flag {
                "--max-frames" => limits.max_frames = Some(value),
                "--max-executed-frames" => limits.max_executed_frames = Some(value),
                "--max-arena-bytes" => limits.max_arena_bytes = Some(value),
                "--max-call-depth" => limits.max_call_depth = Some(value),
                "--max-call-budget" => limits.max_call_budget = Some(value),
                _ => return Err(format!("unknown budget option {a}")),
            }
        } else if a.starts_with('-') {
            return Err(format!("unknown budget option {a}"));
        } else if input.is_none() {
            input = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
        i += 1;
    }
    let path = input.ok_or("usage: pmd budget <file> [--json] [--max-frames N] [--max-executed-frames N] [--max-arena-bytes N] [--max-call-depth N] [--max-call-budget N] [--strict-unknown]")?;
    let prog = load(&path)?;
    let report = pmd::agent::estimate_budget(&prog, &limits);
    print_report(json, &report.to_json(), &report.to_human())?;
    if report.passed() {
        Ok(())
    } else {
        exit(1);
    }
}

/// `pmd formal <file> [--json] [--proof-out FILE]
/// [--check-proof FILE] [--eval]`: formal soundness verification
/// for the 21-opcode i64/bool core fragment (1.0.23, see
/// `pmd::formal` and `docs/FORMAL.md`). Without `--check-proof`,
/// a typing-derivation proof is generated and re-validated by the
/// independent checker; with it, the supplied proof document is
/// checked against the program and never trusted. `--eval` also
/// evaluates the reference semantics (printed lines captured, the
/// interpreter is not run). Exit 1 when the program is outside
/// the fragment or a supplied proof is rejected.
fn cmd_formal(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut eval = false;
    let mut proof_out: Option<PathBuf> = None;
    let mut check_proof: Option<PathBuf> = None;
    let mut input: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--json" {
            json = true;
        } else if a == "--eval" {
            eval = true;
        } else if a == "--proof-out" {
            i += 1;
            proof_out = Some(PathBuf::from(
                args.get(i).ok_or("--proof-out needs a path")?,
            ));
        } else if let Some(v) = a.strip_prefix("--proof-out=") {
            proof_out = Some(PathBuf::from(v));
        } else if a == "--check-proof" {
            i += 1;
            check_proof = Some(PathBuf::from(
                args.get(i).ok_or("--check-proof needs a path")?,
            ));
        } else if let Some(v) = a.strip_prefix("--check-proof=") {
            check_proof = Some(PathBuf::from(v));
        } else if a.starts_with('-') {
            return Err(format!("unknown formal option {a}"));
        } else if input.is_none() {
            input = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
        i += 1;
    }
    let path = input.ok_or(
        "usage: pmd formal <file> [--json] [--proof-out FILE] [--check-proof FILE] [--eval]",
    )?;
    let prog = load(&path)?;

    if let Some(proof_path) = &check_proof {
        let text = fs::read_to_string(proof_path)
            .map_err(|e| format!("cannot read {}: {e}", proof_path.display()))?;
        let document = pmd::proof::parse_document(&text)
            .map_err(|e| format!("{}: {e}", proof_path.display()))?;
        let verdict = pmd::formal::FormalProof::from_json(&document)
            .and_then(|proof| pmd::formal::check_proof(&prog, &proof));
        match verdict {
            Ok(mut report) => {
                report.progress_cases_checked = pmd::formal::check_progress_lemmas()?;
                let mut human = report.to_text();
                human.push_str("  supplied proof: ACCEPTED by the independent checker\n");
                print_report(json, &report.to_json(), &human)?;
                return Ok(());
            }
            Err(e) => {
                let document = pmd::JsonValue::Obj(vec![
                    ("ok".to_string(), pmd::JsonValue::Bool(false)),
                    ("eligible".to_string(), pmd::JsonValue::Bool(false)),
                    (
                        "status".to_string(),
                        pmd::JsonValue::Str("proof_rejected".into()),
                    ),
                    ("reason".to_string(), pmd::JsonValue::Str(e.clone())),
                ]);
                print_report(
                    json,
                    &document,
                    &format!("formal: supplied proof REJECTED\n  reason: {e}\n"),
                )?;
                exit(1);
            }
        }
    }

    let assessment = pmd::formal::assess(&prog);
    if let (Some(out), Some(proof)) = (&proof_out, &assessment.proof) {
        let document = pmd::stringify_json(&proof.to_json())?;
        fs::write(out, format!("{document}\n"))
            .map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    }
    let evaluation = if eval && assessment.eligible {
        Some(pmd::formal::eval_core(&prog)?)
    } else {
        None
    };
    if json {
        let mut document = assessment.to_json();
        if let pmd::JsonValue::Obj(pairs) = &mut document {
            pairs.insert(
                0,
                ("ok".to_string(), pmd::JsonValue::Bool(assessment.eligible)),
            );
            if let Some(outcome) = &evaluation {
                pairs.push(("evaluation".to_string(), outcome.to_json()));
            }
            if let Some(out) = &proof_out {
                if assessment.eligible {
                    pairs.push((
                        "proofOut".to_string(),
                        pmd::JsonValue::Str(out.display().to_string()),
                    ));
                }
            }
        }
        println!("{}", pmd::stringify_json(&document)?);
    } else {
        print!("{}", assessment.to_text());
        if let Some(outcome) = &evaluation {
            println!(
                "  reference-semantics evaluation ({} step(s)):",
                outcome.steps
            );
            for line in &outcome.lines {
                println!("    {line}");
            }
            if let Some(error) = &outcome.error {
                println!("    defined error: {error}");
            }
        }
        if let Some(out) = &proof_out {
            if assessment.eligible {
                println!("  proof written to {}", out.display());
            }
        }
    }
    if assessment.eligible {
        Ok(())
    } else {
        exit(1);
    }
}

/// `pmd certify <file> [--out FILE] [--json]`: issue a proof
/// certificate (see `proof::certify`). The JSON document is the
/// artifact; `--json` prints it instead of writing the default file.
fn cmd_certify(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut out: Option<PathBuf> = None;
    let mut input: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--json" {
            json = true;
        } else if a == "--out" {
            i += 1;
            out = Some(PathBuf::from(args.get(i).ok_or("--out needs a path")?));
        } else if let Some(v) = a.strip_prefix("--out=") {
            out = Some(PathBuf::from(v));
        } else if a.starts_with('-') {
            return Err(format!("unknown certify option {a}"));
        } else if input.is_none() {
            input = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
        i += 1;
    }
    let path = input.ok_or("usage: pmd certify <file> [--out FILE] [--json]")?;
    let prog = load(&path)?;
    let certificate = pmd::proof::certify(&prog)?;
    let document = pmd::stringify_json(&certificate)?;
    if json && out.is_none() {
        println!("{document}");
        return Ok(());
    }
    let out = out.unwrap_or_else(|| {
        let mut name = path.as_os_str().to_os_string();
        name.push(".cert.json");
        PathBuf::from(name)
    });
    fs::write(&out, format!("{document}\n"))
        .map_err(|e| format!("cannot write {}: {e}", out.display()))?;
    print!("{}", pmd::proof::certificate_human(&certificate));
    println!("Wrote {}", out.display());
    Ok(())
}

/// `pmd verify-cert <file> <cert.json> [--json]`: independently
/// check a proof certificate against the program (exit 1 invalid).
fn cmd_verify_cert(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut inputs: Vec<PathBuf> = Vec::new();
    for a in args {
        if a == "--json" {
            json = true;
        } else if a.starts_with('-') {
            return Err(format!("unknown verify-cert option {a}"));
        } else {
            inputs.push(PathBuf::from(a));
        }
    }
    if inputs.len() != 2 {
        return Err("usage: pmd verify-cert <file> <cert.json> [--json]".into());
    }
    let prog = load(&inputs[0])?;
    let text = fs::read_to_string(&inputs[1])
        .map_err(|e| format!("cannot read {}: {e}", inputs[1].display()))?;
    let certificate =
        pmd::proof::parse_document(&text).map_err(|e| format!("{}: {e}", inputs[1].display()))?;
    let check = pmd::proof::verify_certificate(&prog, &certificate);
    print_report(json, &check.to_json(), &check.to_human())?;
    if check.ok {
        Ok(())
    } else {
        exit(1);
    }
}

/// `pmd record <file> [--out FILE] [--json] [--call FN --arg S ...]`:
/// run recording every capability effect into a replay recording.
/// The program's printed lines go to stdout; the recording document
/// goes to `--out` (default `<file>.recording.json`), or to stdout
/// with `--json` and no `--out`. Exit 1 when the program itself
/// errored (the recording of the failing run is still written).
fn cmd_record(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut out: Option<PathBuf> = None;
    let mut call: Option<String> = None;
    let mut call_args: Vec<pmd::Value> = Vec::new();
    let mut input: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--json" {
            json = true;
        } else if a == "--out" {
            i += 1;
            out = Some(PathBuf::from(args.get(i).ok_or("--out needs a path")?));
        } else if let Some(v) = a.strip_prefix("--out=") {
            out = Some(PathBuf::from(v));
        } else if a == "--call" {
            i += 1;
            call = Some(args.get(i).ok_or("--call needs a function name")?.clone());
        } else if let Some(v) = a.strip_prefix("--call=") {
            call = Some(v.to_string());
        } else if a == "--arg" {
            i += 1;
            call_args.push(pmd::Value::Str(
                args.get(i).ok_or("--arg needs a value")?.clone(),
            ));
        } else if let Some(v) = a.strip_prefix("--arg=") {
            call_args.push(pmd::Value::Str(v.to_string()));
        } else if a.starts_with('-') {
            return Err(format!("unknown record option {a}"));
        } else if input.is_none() {
            input = Some(PathBuf::from(a));
        } else {
            return Err(format!("unexpected argument {a}"));
        }
        i += 1;
    }
    let path =
        input.ok_or("usage: pmd record <file> [--out FILE] [--json] [--call FN --arg S ...]")?;
    if call.is_none() && !call_args.is_empty() {
        return Err("--arg belongs to `pmd record --call FN --arg S ...`".into());
    }
    let prog = load(&path)?;
    let (document, run) = match &call {
        Some(function) => pmd::proof::make_call_recording(&prog, function, &call_args),
        None => pmd::proof::make_recording(&prog),
    };
    let document_text = pmd::stringify_json(&document)?;
    if json && out.is_none() {
        println!("{document_text}");
    } else {
        for line in &run.lines {
            println!("{line}");
        }
        let out = out.unwrap_or_else(|| {
            let mut name = path.as_os_str().to_os_string();
            name.push(".recording.json");
            PathBuf::from(name)
        });
        fs::write(&out, format!("{document_text}\n"))
            .map_err(|e| format!("cannot write {}: {e}", out.display()))?;
        eprintln!(
            "recorded {} effect(s) to {}",
            run.events.len(),
            out.display()
        );
    }
    match run.error {
        None => Ok(()),
        Some(e) => Err(e),
    }
}

/// `pmd replay <file> <recording.json> [--json]`: deterministic
/// replay of a recording (exit 1 on divergence). Reproduced output
/// lines go to stdout in human mode.
fn cmd_replay(args: &[String]) -> Result<(), String> {
    let mut json = false;
    let mut inputs: Vec<PathBuf> = Vec::new();
    for a in args {
        if a == "--json" {
            json = true;
        } else if a.starts_with('-') {
            return Err(format!("unknown replay option {a}"));
        } else {
            inputs.push(PathBuf::from(a));
        }
    }
    if inputs.len() != 2 {
        return Err("usage: pmd replay <file> <recording.json> [--json]".into());
    }
    let prog = load(&inputs[0])?;
    let text = fs::read_to_string(&inputs[1])
        .map_err(|e| format!("cannot read {}: {e}", inputs[1].display()))?;
    let recording =
        pmd::proof::parse_document(&text).map_err(|e| format!("{}: {e}", inputs[1].display()))?;
    let check = pmd::proof::replay_recording(&prog, &recording);
    if json {
        println!("{}", pmd::stringify_json(&check.to_json())?);
    } else {
        for line in &check.lines {
            println!("{line}");
        }
        eprint!("{}", check.to_human());
    }
    if check.ok {
        Ok(())
    } else {
        exit(1);
    }
}
