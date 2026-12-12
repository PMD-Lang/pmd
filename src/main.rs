use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::exit;

use pmd::{assemble, decompile, inspect, run, verify_and_stamp, Program};

const VERSION: &str = "pmd 0.2.0 (clean-room fixed-frame binary language for AI agents)";

fn usage() -> ! {
    eprintln!(
        "{VERSION}\n\nUsage:\n  pmd new <dir>            create a new Pmd project\n  pmd check <file.pds|.pd> verify a program\n  pmd build <file.pds> [-o out.pd]\n  pmd run <file.pds|.pd>   verify and run\n  pmd inspect <file>       show header summary\n  pmd decompile <file.pd>  print symbolic listing\n  pmd --version"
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
                    "# Pmd project\n\nRun it:\n\n```sh\npmd check main.pds\npmd run main.pds\npmd build main.pds -o main.pd\npmd run main.pd\n```\n",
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
                let path = Path::new(args.get(1).ok_or("usage: pmd build <file.pds> [-o out.pd]")?);
                let mut out = path.with_extension("pd");
                if let Some(pos) = args.iter().position(|a| a == "-o") {
                    out = PathBuf::from(args.get(pos + 1).ok_or("-o needs a path")?);
                }
                let mut prog = load(path)?;
                verify_and_stamp(&mut prog)?;
                let bytes = prog.encode();
                fs::write(&out, &bytes).map_err(|e| e.to_string())?;
                println!("Built {} ({} bytes, {} frames)", out.display(), bytes.len(), prog.frames.len());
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
