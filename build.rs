//! Optional statically linked SQLite (1.0.25).
//!
//! Default builds do nothing here: the interpreter loads the
//! system libsqlite3 at run time. With `PMD_STATIC_SQLITE=1`
//! (release packaging) the vendored public-domain amalgamation
//! in `vendor/sqlite3/` is compiled and linked statically, so
//! `cap db` works in musl static binaries that cannot dlopen.
//!
//! The C compiler is `$PMD_SQLITE_CC` (default `cc`); extra flags
//! come from `$PMD_SQLITE_CFLAGS` (whitespace-split, e.g.
//! `--target=x86_64-linux-musl --sysroot=/path/to/musl` for clang
//! cross builds). The archiver is `$PMD_SQLITE_AR` (default `ar`).

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=PMD_STATIC_SQLITE");
    println!("cargo:rerun-if-env-changed=PMD_SQLITE_CC");
    println!("cargo:rerun-if-env-changed=PMD_SQLITE_CFLAGS");
    println!("cargo:rerun-if-env-changed=PMD_SQLITE_AR");
    println!("cargo:rerun-if-changed=vendor/sqlite3/sqlite3.c");
    // The cfg is always declared so `--cfg` checks stay quiet.
    println!("cargo:rustc-check-cfg=cfg(pmd_static_sqlite)");
    if env::var("PMD_STATIC_SQLITE").as_deref() != Ok("1") {
        return;
    }
    let target = env::var("TARGET").unwrap_or_default();
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let cc = env::var("PMD_SQLITE_CC").unwrap_or_else(|_| "cc".to_string());
    let extra: Vec<String> = env::var("PMD_SQLITE_CFLAGS")
        .unwrap_or_default()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect();
    let obj = out_dir.join("sqlite3.o");
    // Windows MSVC runners have no cc/ar: use cl.exe + lib.exe
    // unless the caller explicitly chose a compiler.
    if target.contains("windows") && env::var("PMD_SQLITE_CC").is_err() {
        let status = Command::new("cl.exe")
            .args([
                "/O2",
                "/DSQLITE_THREADSAFE=1",
                "/DSQLITE_OMIT_LOAD_EXTENSION",
                "/DSQLITE_DEFAULT_MEMSTATUS=0",
                "/DSQLITE_ENABLE_MATH_FUNCTIONS",
                "/c",
                "vendor/sqlite3/sqlite3.c",
            ])
            .arg(format!("/Fo{}", obj.display()))
            .status()
            .unwrap_or_else(|e| panic!("PMD_STATIC_SQLITE: cannot run cl.exe: {e}"));
        assert!(status.success(), "PMD_STATIC_SQLITE: cl.exe failed");
        let lib = out_dir.join("pmd_sqlite3.lib");
        let _ = std::fs::remove_file(&lib);
        let status = Command::new("lib.exe")
            .arg(format!("/OUT:{}", lib.display()))
            .arg(&obj)
            .status()
            .unwrap_or_else(|e| panic!("PMD_STATIC_SQLITE: cannot run lib.exe: {e}"));
        assert!(status.success(), "PMD_STATIC_SQLITE: lib.exe failed");
        println!("cargo:rustc-link-search=native={}", out_dir.display());
        println!("cargo:rustc-link-lib=static=pmd_sqlite3");
        println!("cargo:rustc-cfg=pmd_static_sqlite");
        return;
    }
    let mut cmd = Command::new(&cc);
    cmd.args(&extra).args([
        "-O2",
        "-DSQLITE_THREADSAFE=1",
        "-DSQLITE_OMIT_LOAD_EXTENSION",
        "-DSQLITE_DEFAULT_MEMSTATUS=0",
        "-DSQLITE_ENABLE_MATH_FUNCTIONS",
        "-c",
        "vendor/sqlite3/sqlite3.c",
        "-o",
    ]);
    cmd.arg(&obj);
    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("PMD_STATIC_SQLITE: cannot run C compiler {cc:?}: {e}"));
    assert!(
        status.success(),
        "PMD_STATIC_SQLITE: compiling vendor/sqlite3/sqlite3.c with {cc:?} failed"
    );
    let ar = env::var("PMD_SQLITE_AR").unwrap_or_else(|_| "ar".to_string());
    let lib = out_dir.join("libpmd_sqlite3.a");
    let _ = std::fs::remove_file(&lib);
    let status = Command::new(&ar)
        .arg("crus")
        .arg(&lib)
        .arg(&obj)
        .status()
        .unwrap_or_else(|e| panic!("PMD_STATIC_SQLITE: cannot run archiver {ar:?}: {e}"));
    assert!(status.success(), "PMD_STATIC_SQLITE: archiving failed");
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=pmd_sqlite3");
    if target.contains("linux") && !target.contains("musl") {
        // glibc: SQLite needs libm/libdl/libpthread at link time.
        println!("cargo:rustc-link-lib=m");
        println!("cargo:rustc-link-lib=dl");
        println!("cargo:rustc-link-lib=pthread");
    }
    println!("cargo:rustc-cfg=pmd_static_sqlite");
}
