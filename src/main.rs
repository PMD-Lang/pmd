use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::exit;

use pmd::{assemble, compile_aot, decompile, inspect, run, verify_and_stamp, AotTarget, Program};

const VERSION: &str = "pmd 0.3.0 (clean-room fixed-frame binary language for AI agents)";

fn usage() -> ! {
    eprintln!(
        "{VERSION}\n\nUsage:\n  pmd new <dir>            create a new Pmd project\n  pmd check <file.pds|.pd> verify a program\n  pmd build <file.pds|.pd> [-o out] [--target pd|x86_64|aarch64]\n                             build .pd bytecode (default) or a native\n                             Linux executable (x86_64 / aarch64)\n  pmd run <file.pds|.pd>   verify and run\n  pmd inspect <file>       show header summary\n  pmd decompile <file.pd>  print symbolic listing\n  pmd --version"
    );
    exit(2);
}

fn load(path: &Path) -> Result<Program, String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if path.extension().map(|e| e == "pd").unwrap_or(false) {
        Program::decode(&bytes)
    } else {
        let text = String::from_utf8(bytes).map_err(|_| "source is not valid UTF-8".to_string())?;
        assemble(&text)
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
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
                let dir = args.get(1).ok_or("usage: pmd new <dir>")?;
                let root = PathBuf::from(dir);
                if root.exists() {
                    return Err(format!("{} already exists", root.display()));
                }
                fs::create_dir_all(&root).map_err(|e| e.to_string())?;
                fs::write(root.join("main.pds"), HELLO).map_err(|e| e.to_string())?;
                fs::write(
                    root.join("README.md"),
                    "# Pmd project\n\nRun it:\n\n```sh\npmd check main.pds\npmd run main.pds\npmd build main.pds -o main.pd\npmd run main.pd\npmd build main.pds --target x86_64 -o main\n./main\n```\n",
                )
                .map_err(|e| e.to_string())?;
                println!("Created Pmd project at {}", root.display());
                println!("  main.pds  (symbolic source)");
                println!("  README.md");
                Ok(())
            }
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
                        target = args.get(i).ok_or("--target needs a value (pd, x86_64, or aarch64)")?.clone();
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
                let path = input.ok_or("usage: pmd build <file.pds|.pd> [-o out] [--target pd|x86_64|aarch64]")?;
                let mut prog = load(&path)?;
                verify_and_stamp(&mut prog)?;
                if target == "pd" || target == "bytecode" {
                    let out = out.unwrap_or_else(|| path.with_extension("pd"));
                    let bytes = prog.encode();
                    fs::write(&out, &bytes).map_err(|e| e.to_string())?;
                    println!("Built {} ({} bytes, {} frames, target pd)", out.display(), bytes.len(), prog.frames.len());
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
                    println!("Built {} ({} bytes, {} frames, target {})", out.display(), bytes.len(), prog.frames.len(), aot.name());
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
