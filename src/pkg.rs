//! Package manager (Phase 5): local-path dependencies, a lockfile with
//! content checksums, and `use <package>` imports in `.pds` source.
//! Written from scratch; no network registry in this phase.
//!
//! A project declares dependencies in `pmd.toml`:
//!
//! ```toml
//! name = "app"
//! version = "0.1.0"
//! entry = "src/main.pds"
//!
//! [dependencies]
//! mathlib = { path = "../mathlib" }
//! # flat form also works:  mathlib = "../mathlib"
//! # an exact version may be pinned: { path = "../mathlib", version = "0.1.0" }
//! ```
//!
//! `pmd resolve` / `pmd install` walk the dependency graph (transitive
//! path dependencies included), detect cycles and name conflicts, and
//! write `pmd.lock` with each package's name, version, path (relative
//! to the project root), and a SHA-256 checksum over its files.
//! `pmd install --locked` verifies the existing lockfile instead of
//! rewriting it: a changed dependency (checksum mismatch), a missing
//! dependency, or an out-of-date lock is a clear error. When a
//! lockfile exists, `pmd check` / `run` / `build` of a program that
//! uses packages verify it the same way before assembling.
//!
//! Programs import a dependency with a top-level line:
//!
//! ```text
//! use mathlib
//! ```
//!
//! The dependency's entry file (its manifest `entry`, else
//! `src/lib.pds`, `lib.pds`, `src/main.pds`, `main.pds`) is included
//! textually before the importing program, transitively, each package
//! once. A library entry may contain comments, `cap` / `limit` /
//! `arena` directives, `use` lines for its own declared dependencies,
//! and `fn` definitions — no main code; that is checked and reported.
//! Function names therefore share one namespace: two packages defining
//! the same function is a duplicate-function error from the assembler.
//! A package may only `use` packages it declares in its own
//! `pmd.toml`.
//!
//! Checksums cover every regular file under the dependency directory
//! (sorted by relative path), except `.git/`, `target/`, symlinked
//! directories, and `pmd.lock` itself.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::{assemble, Program};

const MAX_CHECKSUM_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CHECKSUM_TOTAL_BYTES: u64 = 256 * 1024 * 1024;

// ---------------------------------------------------------------------
// SHA-256 (FIPS 180-4), implemented from the public specification.
// ---------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Sha256 {
        Sha256 {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) =
            (state[0], state[1], state[2], state[3], state[4], state[5], state[6], state[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            Self::compress(&mut self.state, &data[..64]);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finish(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buf_len != 56 {
            self.update(&[0]);
        }
        // Append the length without counting it in total_len again:
        // feed it through the buffer manually.
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        Self::compress(&mut self.state, &block);
        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

/// SHA-256 of `data` as lowercase hex.
pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex(&h.finish())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

// ---------------------------------------------------------------------
// Manifest (pmd.toml) parsing
// ---------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dependency {
    /// Import name used by `use <name>` and recorded in the lockfile.
    pub name: String,
    /// Path as written in the manifest, relative to the declaring
    /// package's directory.
    pub path: String,
    /// Optional exact version pin.
    pub version_req: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub name: Option<String>,
    pub version: Option<String>,
    pub entry: Option<String>,
    pub dependencies: Vec<Dependency>,
}

/// Strip a `#` comment that is not inside a quoted string.
fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_str = !in_str,
            b'\\' if in_str => i += 1,
            b'#' if !in_str => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

/// Parse a TOML basic string (`"..."` with `\"` `\\` `\n` `\t` escapes)
/// or literal string (`'...'`).
fn parse_toml_string(value: &str, ctx: &str) -> Result<String, String> {
    let value = value.trim();
    if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return Ok(inner.to_string());
    }
    let inner = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .ok_or_else(|| format!("{ctx}: expected a quoted string, got {value:?}"))?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => return Err(format!("{ctx}: trailing backslash in string")),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn is_import_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Parse the `pmd.toml` subset the package manager understands.
/// Top-level (or `[package]`) `name` / `version` / `entry`, plus a
/// `[dependencies]` table of local-path dependencies. Other sections
/// and keys (web `port`/`host`/`docroot`, `[lambda]`, ...) are ignored
/// so one manifest serves every tool.
pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let mut manifest = Manifest::default();
    let mut section = String::new();
    for (ln, raw) in text.lines().enumerate() {
        let line_no = ln + 1;
        let line = strip_toml_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') && !line.starts_with("[[") {
            section = line[1..line.len() - 1].trim().to_string();
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("pmd.toml line {line_no}: expected key = value"))?;
        let key = key.trim().trim_matches('"').trim_matches('\'');
        let value = value.trim();
        match section.as_str() {
            "" | "package" => match key {
                "name" => {
                    manifest.name = Some(parse_toml_string(
                        value,
                        &format!("pmd.toml line {line_no} (name)"),
                    )?)
                }
                "version" => {
                    manifest.version = Some(parse_toml_string(
                        value,
                        &format!("pmd.toml line {line_no} (version)"),
                    )?)
                }
                "entry" => {
                    manifest.entry = Some(parse_toml_string(
                        value,
                        &format!("pmd.toml line {line_no} (entry)"),
                    )?)
                }
                _ => {}
            },
            "dependencies" => {
                if !is_import_name(key) {
                    return Err(format!(
                        "pmd.toml line {line_no}: dependency name {key:?} is not a valid \
                         import name (letters, digits, underscore; must not start with a digit)"
                    ));
                }
                if manifest.dependencies.iter().any(|d| d.name == key) {
                    return Err(format!(
                        "pmd.toml line {line_no}: duplicate dependency {key:?}"
                    ));
                }
                let dep = parse_dependency(key, value, line_no)?;
                manifest.dependencies.push(dep);
            }
            _ => {}
        }
    }
    Ok(manifest)
}

fn parse_dependency(name: &str, value: &str, line_no: usize) -> Result<Dependency, String> {
    let ctx = format!("pmd.toml line {line_no} (dependency {name})");
    if value.starts_with('"') || value.starts_with('\'') {
        // Flat form: name = "../lib"
        return Ok(Dependency {
            name: name.to_string(),
            path: parse_toml_string(value, &ctx)?,
            version_req: None,
        });
    }
    let inner = value
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .ok_or_else(|| {
            format!(
                "{ctx}: expected a path string or inline table like \
                 {{ path = \"../lib\" }} (only local-path dependencies are supported)"
            )
        })?;
    let mut path: Option<String> = None;
    let mut version_req: Option<String> = None;
    for part in split_inline_table(inner) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (k, v) = part
            .split_once('=')
            .ok_or_else(|| format!("{ctx}: expected key = value in inline table"))?;
        match k.trim() {
            "path" => path = Some(parse_toml_string(v, &ctx)?),
            "version" => version_req = Some(parse_toml_string(v, &ctx)?),
            other => {
                return Err(format!(
                    "{ctx}: unsupported key {other:?} (supported: path, version; \
                     there is no network registry in this phase)"
                ))
            }
        }
    }
    let path = path.ok_or_else(|| {
        format!("{ctx}: missing path (only local-path dependencies are supported)")
    })?;
    Ok(Dependency {
        name: name.to_string(),
        path,
        version_req,
    })
}

/// Split an inline table body on commas that are not inside quotes.
fn split_inline_table(inner: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_str = !in_str;
                cur.push(c);
            }
            '\\' if in_str => {
                cur.push(c);
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            ',' if !in_str => {
                parts.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts
}

pub fn read_manifest(dir: &Path) -> Result<Option<Manifest>, String> {
    let path = dir.join("pmd.toml");
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok(Some(parse_manifest(&text)?))
}

// ---------------------------------------------------------------------
// Resolution + lockfile
// ---------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct LockedPackage {
    pub name: String,
    pub version: String,
    /// Path relative to the project root (or absolute when no relative
    /// path exists).
    pub path: String,
    /// `sha256:<hex>` over the package's files.
    pub checksum: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lockfile {
    pub packages: Vec<LockedPackage>,
}

impl Lockfile {
    pub fn render(&self) -> String {
        let mut out = String::from(
            "# Generated by `pmd install`. Do not edit by hand;\n\
             # run `pmd install` to update, `pmd install --locked` to verify.\n\
             version = 1\n",
        );
        for pkg in &self.packages {
            out.push_str(&format!(
                "\n[[package]]\nname = {:?}\nversion = {:?}\npath = {:?}\nsource = {:?}\nchecksum = {:?}\n",
                pkg.name,
                pkg.version,
                pkg.path,
                format!("path+{}", pkg.path),
                pkg.checksum
            ));
        }
        out
    }

    pub fn parse(text: &str) -> Result<Lockfile, String> {
        let mut lock = Lockfile::default();
        let mut current: Option<LockedPackage> = None;
        for (ln, raw) in text.lines().enumerate() {
            let line_no = ln + 1;
            let line = strip_toml_comment(raw).trim();
            if line.is_empty() {
                continue;
            }
            if line == "[[package]]" {
                if let Some(pkg) = current.take() {
                    lock.packages.push(pkg);
                }
                current = Some(LockedPackage {
                    name: String::new(),
                    version: String::new(),
                    path: String::new(),
                    checksum: String::new(),
                });
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("pmd.lock line {line_no}: expected key = value"))?;
            let key = key.trim();
            let value = value.trim();
            match &mut current {
                None => {
                    if key != "version" {
                        return Err(format!(
                            "pmd.lock line {line_no}: unexpected key {key:?} outside [[package]]"
                        ));
                    }
                }
                Some(pkg) => {
                    let ctx = format!("pmd.lock line {line_no} ({key})");
                    match key {
                        "name" => pkg.name = parse_toml_string(value, &ctx)?,
                        "version" => pkg.version = parse_toml_string(value, &ctx)?,
                        "path" => pkg.path = parse_toml_string(value, &ctx)?,
                        "checksum" => pkg.checksum = parse_toml_string(value, &ctx)?,
                        "source" => {}
                        other => {
                            return Err(format!(
                                "pmd.lock line {line_no}: unknown key {other:?}"
                            ))
                        }
                    }
                }
            }
        }
        if let Some(pkg) = current.take() {
            lock.packages.push(pkg);
        }
        for pkg in &lock.packages {
            if pkg.name.is_empty() || pkg.path.is_empty() || pkg.checksum.is_empty() {
                return Err(format!(
                    "pmd.lock: package entry is missing name/path/checksum: {pkg:?}"
                ));
            }
        }
        lock.packages.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(lock)
    }
}

struct Resolved {
    name: String,
    version: String,
    dir: PathBuf, // canonical
    manifest: Manifest,
    checksum: String,
}

/// Checksum of a package directory: SHA-256 over each regular file's
/// relative path, length, and contents, in sorted path order.
pub fn checksum_dir(dir: &Path) -> Result<String, String> {
    let mut files: Vec<PathBuf> = Vec::new();
    collect_files(dir, dir, &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    for file in &files {
        let rel = file
            .strip_prefix(dir)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let meta = fs::metadata(file)
            .map_err(|e| format!("cannot stat {}: {e}", file.display()))?;
        if meta.len() > MAX_CHECKSUM_FILE_BYTES {
            return Err(format!(
                "{} is {} bytes; package files are capped at {} bytes for checksumming",
                file.display(),
                meta.len(),
                MAX_CHECKSUM_FILE_BYTES
            ));
        }
        total += meta.len();
        if total > MAX_CHECKSUM_TOTAL_BYTES {
            return Err(format!(
                "package at {} exceeds the {}-byte checksum cap",
                dir.display(),
                MAX_CHECKSUM_TOTAL_BYTES
            ));
        }
        let bytes =
            fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        hasher.update(rel.as_bytes());
        hasher.update(&[0]);
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
        hasher.update(&[0]);
    }
    Ok(format!("sha256:{}", hex(&hasher.finish())))
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
        paths.push(entry.path());
    }
    paths.sort();
    for path in paths {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let file_type = fs::symlink_metadata(&path)
            .map_err(|e| format!("cannot stat {}: {e}", path.display()))?
            .file_type();
        if file_type.is_dir() {
            if name == ".git" || name == "target" {
                continue;
            }
            collect_files(root, &path, out)?;
        } else if file_type.is_file() {
            if dir == root && name == "pmd.lock" {
                continue;
            }
            out.push(path);
        }
        // Symlinks are skipped: following them could escape the
        // package or cycle.
    }
    Ok(())
}

fn relative_path(from_dir: &Path, to: &Path) -> String {
    let from: Vec<Component> = from_dir.components().collect();
    let dest: Vec<Component> = to.components().collect();
    let mut common = 0;
    while common < from.len()
        && common < dest.len()
        && from[common].as_os_str() == dest[common].as_os_str()
    {
        common += 1;
    }
    if common == 0 {
        return to.to_string_lossy().to_string();
    }
    let mut parts: Vec<String> = Vec::new();
    for _ in common..from.len() {
        parts.push("..".to_string());
    }
    for comp in &dest[common..] {
        parts.push(comp.as_os_str().to_string_lossy().to_string());
    }
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

fn resolve_internal(root: &Path) -> Result<Vec<Resolved>, String> {
    let root_abs = fs::canonicalize(root)
        .map_err(|e| format!("project directory {}: {e}", root.display()))?;
    let root_manifest = read_manifest(&root_abs)?.ok_or_else(|| {
        format!(
            "no pmd.toml in {} (run `pmd new` or create one with a [dependencies] table)",
            root_abs.display()
        )
    })?;
    let mut resolved: HashMap<String, Resolved> = HashMap::new();
    let mut stack: Vec<(String, PathBuf)> = Vec::new();
    for dep in &root_manifest.dependencies {
        resolve_dep(dep, &root_abs, "the project", &mut resolved, &mut stack)?;
    }
    let mut out: Vec<Resolved> = resolved.into_values().collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn resolve_dep(
    dep: &Dependency,
    declaring_dir: &Path,
    declared_by: &str,
    resolved: &mut HashMap<String, Resolved>,
    stack: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let joined = declaring_dir.join(&dep.path);
    let dir = fs::canonicalize(&joined).map_err(|_| {
        format!(
            "dependency {:?} not found: {} (path {:?} declared by {declared_by} in {})",
            dep.name,
            joined.display(),
            dep.path,
            declaring_dir.join("pmd.toml").display()
        )
    })?;
    if !dir.is_dir() {
        return Err(format!(
            "dependency {:?} at {} is not a directory",
            dep.name,
            dir.display()
        ));
    }
    if let Some(existing) = resolved.get(&dep.name) {
        if existing.dir != dir {
            return Err(format!(
                "dependency name conflict: {:?} resolves to both {} and {}",
                dep.name,
                existing.dir.display(),
                dir.display()
            ));
        }
        check_version_req(dep, &existing.version)?;
        return Ok(());
    }
    if stack.iter().any(|(name, d)| name == &dep.name || *d == dir) {
        let mut chain: Vec<String> = stack.iter().map(|(n, _)| n.clone()).collect();
        chain.push(dep.name.clone());
        return Err(format!(
            "dependency cycle detected: {}",
            chain.join(" -> ")
        ));
    }
    let manifest = read_manifest(&dir)?.unwrap_or_default();
    let version = manifest
        .version
        .clone()
        .unwrap_or_else(|| "0.0.0".to_string());
    check_version_req(dep, &version)?;
    // The entry must exist now, not at first `use`.
    dependency_entry(&dir, &manifest, &dep.name)?;
    let checksum = checksum_dir(&dir)?;
    stack.push((dep.name.clone(), dir.clone()));
    let transitive = manifest.dependencies.clone();
    for sub in &transitive {
        resolve_dep(
            sub,
            &dir,
            &format!("dependency {:?}", dep.name),
            resolved,
            stack,
        )?;
    }
    stack.pop();
    resolved.insert(
        dep.name.clone(),
        Resolved {
            name: dep.name.clone(),
            version,
            dir,
            manifest,
            checksum,
        },
    );
    Ok(())
}

fn check_version_req(dep: &Dependency, actual: &str) -> Result<(), String> {
    if let Some(req) = &dep.version_req {
        if req != actual {
            return Err(format!(
                "dependency {:?} pins version {req:?} but the package at {:?} is version {actual:?} \
                 (only exact version pins are supported)",
                dep.name, dep.path
            ));
        }
    }
    Ok(())
}

/// The entry file of a dependency package.
pub fn dependency_entry(
    dir: &Path,
    manifest: &Manifest,
    name: &str,
) -> Result<PathBuf, String> {
    if let Some(entry) = &manifest.entry {
        let path = dir.join(entry);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "dependency {name:?}: entry {:?} from its pmd.toml does not exist at {}",
            entry,
            path.display()
        ));
    }
    for candidate in ["src/lib.pds", "lib.pds", "src/main.pds", "main.pds"] {
        let path = dir.join(candidate);
        if path.is_file() {
            return Ok(path);
        }
    }
    Err(format!(
        "dependency {name:?} at {} has no entry file \
         (set entry in its pmd.toml, or add src/lib.pds)",
        dir.display()
    ))
}

/// Resolve the project's dependency graph into a lockfile (in memory).
pub fn resolve_project(root: &Path) -> Result<Lockfile, String> {
    let root_abs = fs::canonicalize(root)
        .map_err(|e| format!("project directory {}: {e}", root.display()))?;
    let resolved = resolve_internal(root)?;
    Ok(Lockfile {
        packages: resolved
            .iter()
            .map(|r| LockedPackage {
                name: r.name.clone(),
                version: r.version.clone(),
                path: relative_path(&root_abs, &r.dir),
                checksum: r.checksum.clone(),
            })
            .collect(),
    })
}

pub fn read_lock(root: &Path) -> Result<Option<Lockfile>, String> {
    let path = root.join("pmd.lock");
    if !path.is_file() {
        return Ok(None);
    }
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    Ok(Some(Lockfile::parse(&text)?))
}

/// Verify `pmd.lock` against a fresh resolution. Any difference —
/// missing/extra package, version or path change, checksum mismatch —
/// is an error naming the package.
pub fn verify_lock(root: &Path) -> Result<Lockfile, String> {
    let locked = read_lock(root)?.ok_or_else(|| {
        format!(
            "no pmd.lock in {} (run `pmd install` first)",
            root.display()
        )
    })?;
    let fresh = resolve_project(root)?;
    let fresh_by_name: HashMap<&str, &LockedPackage> = fresh
        .packages
        .iter()
        .map(|p| (p.name.as_str(), p))
        .collect();
    for pkg in &locked.packages {
        match fresh_by_name.get(pkg.name.as_str()) {
            None => {
                return Err(format!(
                    "pmd.lock is out of date: package {:?} is locked but no longer a dependency \
                     (run `pmd install` to update the lockfile)",
                    pkg.name
                ))
            }
            Some(now) => {
                if now.checksum != pkg.checksum {
                    return Err(format!(
                        "checksum mismatch for dependency {:?} at {}: pmd.lock has {}, \
                         current contents hash to {} (the package changed since locking; \
                         run `pmd install` to re-lock)",
                        pkg.name, pkg.path, pkg.checksum, now.checksum
                    ));
                }
                if now.version != pkg.version || now.path != pkg.path {
                    return Err(format!(
                        "pmd.lock is out of date for dependency {:?}: locked {} at {}, \
                         now {} at {} (run `pmd install` to update the lockfile)",
                        pkg.name, pkg.version, pkg.path, now.version, now.path
                    ));
                }
            }
        }
    }
    for pkg in &fresh.packages {
        if !locked.packages.iter().any(|p| p.name == pkg.name) {
            return Err(format!(
                "pmd.lock is out of date: dependency {:?} is not locked \
                 (run `pmd install` to update the lockfile)",
                pkg.name
            ));
        }
    }
    Ok(locked)
}

/// `pmd install`: resolve and write `pmd.lock`. With `locked`, verify
/// the existing lockfile and write nothing. Local-path dependencies
/// need no downloading, so install is resolve + lock + verify.
pub fn install_project(root: &Path, locked: bool) -> Result<Lockfile, String> {
    if locked {
        return verify_lock(root);
    }
    let lock = resolve_project(root)?;
    let path = root.join("pmd.lock");
    fs::write(&path, lock.render())
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(lock)
}

// ---------------------------------------------------------------------
// `use <package>` imports
// ---------------------------------------------------------------------

/// The package named by a top-level `use <name>` line, if this line is
/// one. A trailing comment is allowed.
fn use_line(line: &str) -> Option<Result<String, String>> {
    let code = line.split('#').next().unwrap_or("").trim();
    let mut parts = code.split_whitespace();
    if parts.next() != Some("use") {
        return None;
    }
    match (parts.next(), parts.next()) {
        (Some(name), None) if is_import_name(name) => Some(Ok(name.to_string())),
        _ => Some(Err(format!(
            "expected `use <package>`, got: {}",
            line.trim()
        ))),
    }
}

pub fn has_imports(source: &str) -> bool {
    source.lines().any(|l| use_line(l).is_some())
}


/// Code with comments and string-literal contents removed, for brace
/// counting that strings like `"{"` must not disturb.
fn structural_code(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            if c == '\\' {
                let _ = chars.next();
            } else if c == '"' {
                in_str = false;
                out.push('"');
            }
        } else if c == '"' {
            in_str = true;
            out.push('"');
        } else if c == '#' {
            break;
        } else {
            out.push(c);
        }
    }
    out
}

/// A library entry may only declare directives and functions.
fn check_library_source(source: &str, package: &str, entry: &Path) -> Result<(), String> {
    let mut depth = 0i32;
    for (ln, raw) in source.lines().enumerate() {
        let code = raw.split('#').next().unwrap_or("").trim();
        if code.is_empty() {
            continue;
        }
        if depth == 0 {
            let head = code.split_whitespace().next().unwrap_or("");
            match head {
                "cap" | "limit" | "arena" | "use" | "fn" => {}
                _ => {
                    return Err(format!(
                        "dependency {package:?} entry {} line {}: library entries may only \
                         contain cap/limit/arena/use directives and fn definitions, \
                         not main code: {}",
                        entry.display(),
                        ln + 1,
                        code
                    ))
                }
            }
        }
        let structural = structural_code(raw);
        depth += structural.matches('{').count() as i32;
        depth -= structural.matches('}').count() as i32;
        if depth < 0 {
            depth = 0;
        }
    }
    Ok(())
}

struct Expander {
    resolved: HashMap<String, Resolved>,
    included: HashSet<String>,
}

impl Expander {
    /// Expand `use` lines in `source`. `allowed` is the set of package
    /// names the owning package declares; `owner` names it in errors.
    /// Imported library text is hoisted above the importing source.
    fn expand(
        &mut self,
        source: &str,
        allowed: &HashSet<String>,
        owner: &str,
    ) -> Result<String, String> {
        let mut imports: Vec<String> = Vec::new();
        let mut body = String::new();
        let mut depth = 0i32;
        for raw in source.lines() {
            if depth == 0 {
                if let Some(parsed) = use_line(raw) {
                    let name = parsed?;
                    imports.push(name.clone());
                    body.push_str(&format!("# use {name} (expanded above)\n"));
                    continue;
                }
            } else if use_line(raw).is_some() {
                return Err(format!(
                    "{owner}: `use` is only allowed at the top level, not inside a function or loop"
                ));
            }
            let structural = structural_code(raw);
            depth += structural.matches('{').count() as i32;
            depth -= structural.matches('}').count() as i32;
            if depth < 0 {
                depth = 0;
            }
            body.push_str(raw);
            body.push('\n');
        }

        let mut out = String::new();
        for name in imports {
            if !allowed.contains(&name) {
                return Err(format!(
                    "{owner} uses package {name:?} but does not declare it in pmd.toml \
                     [dependencies]"
                ));
            }
            if self.included.contains(&name) {
                continue;
            }
            let (dir, manifest) = {
                let pkg = self.resolved.get(&name).ok_or_else(|| {
                    format!("{owner} uses package {name:?}, which did not resolve")
                })?;
                (pkg.dir.clone(), pkg.manifest.clone())
            };
            self.included.insert(name.clone());
            let entry = dependency_entry(&dir, &manifest, &name)?;
            let lib_source = fs::read_to_string(&entry)
                .map_err(|e| format!("cannot read {}: {e}", entry.display()))?;
            check_library_source(&lib_source, &name, &entry)?;
            let sub_allowed: HashSet<String> = manifest
                .dependencies
                .iter()
                .map(|d| d.name.clone())
                .collect();
            let expanded = self.expand(
                &lib_source,
                &sub_allowed,
                &format!("dependency {name:?}"),
            )?;
            out.push_str(&format!(
                "# --- begin use {name} ({}) ---\n",
                entry.display()
            ));
            out.push_str(&expanded);
            if !expanded.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&format!("# --- end use {name} ---\n"));
        }
        out.push_str(&body);
        Ok(out)
    }
}

/// Expand all `use` imports in `source` against the project at `root`.
/// If `pmd.lock` exists it is verified first (checksum mismatches are
/// errors); without a lockfile the graph is resolved in memory.
pub fn expand_imports(source: &str, root: &Path) -> Result<String, String> {
    if !has_imports(source) {
        return Ok(source.to_string());
    }
    if read_lock(root)?.is_some() {
        verify_lock(root)?;
    }
    let root_abs = fs::canonicalize(root)
        .map_err(|e| format!("project directory {}: {e}", root.display()))?;
    let root_manifest = read_manifest(&root_abs)?.ok_or_else(|| {
        format!(
            "program uses packages but there is no pmd.toml in {}",
            root_abs.display()
        )
    })?;
    let allowed: HashSet<String> = root_manifest
        .dependencies
        .iter()
        .map(|d| d.name.clone())
        .collect();
    let resolved: HashMap<String, Resolved> = resolve_internal(root)?
        .into_iter()
        .map(|r| (r.name.clone(), r))
        .collect();
    let mut expander = Expander {
        resolved,
        included: HashSet::new(),
    };
    expander.expand(source, &allowed, "the program")
}

/// Assemble `.pds` source, expanding `use` imports against `root` when
/// present. Source with imports but no project root is an error.
pub fn assemble_source(source: &str, root: Option<&Path>) -> Result<Program, String> {
    if has_imports(source) {
        let root = root.ok_or_else(|| {
            "program uses packages (`use <name>`) but no project directory is known; \
             run it from a project with pmd.toml, or pass a file path inside one"
                .to_string()
        })?;
        let expanded = expand_imports(source, root)?;
        assemble(&expanded)
    } else {
        assemble(source)
    }
}

/// Nearest ancestor of `start_dir` (itself included) containing a
/// `pmd.toml`.
pub fn find_project_root(start_dir: &Path) -> Option<PathBuf> {
    let abs = if start_dir.is_absolute() {
        start_dir.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(start_dir)
    };
    let mut dir: Option<&Path> = Some(abs.as_path());
    while let Some(d) = dir {
        if d.join("pmd.toml").is_file() {
            return Some(d.to_path_buf());
        }
        dir = d.parent();
    }
    None
}

/// Load a `.pds` or `.pd` program from disk, expanding package imports
/// for `.pds` source that uses them (project root found by walking up
/// from the file's directory).
pub fn load_program_file(path: &Path) -> Result<Program, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if path.extension().map(|e| e == "pd").unwrap_or(false) {
        return Program::decode(&bytes);
    }
    let text =
        String::from_utf8(bytes).map_err(|_| "source is not valid UTF-8".to_string())?;
    if has_imports(&text) {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let root = find_project_root(&parent).ok_or_else(|| {
            format!(
                "{} uses packages but no pmd.toml was found in {} or any parent directory",
                path.display(),
                parent.display()
            )
        })?;
        assemble_source(&text, Some(&root))
    } else {
        assemble(&text)
    }
}
