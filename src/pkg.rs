//! Package manager (Phase 5 path dependencies; Phase 8 registry + git).
//! Written from scratch; no external crates. Git dependencies are
//! fetched with the system `git` CLI.
//!
//! A project declares dependencies in `pmd.toml`:
//!
//! ```toml
//! name = "app"
//! version = "0.1.0"
//! entry = "src/main.pds"
//! registry = "../registry"   # default registry for version deps
//!
//! [dependencies]
//! mathlib = { path = "../mathlib" }                  # local path
//! strlib  = { version = "0.1.0" }                    # registry, exact pin
//! gitlib  = { git = "file:///srv/gitlib.git", rev = "main" }
//! # flat form also works:  mathlib = "../mathlib"
//! # an exact version may be pinned on path/git deps too:
//! #   mathlib = { path = "../mathlib", version = "0.1.0" }
//! ```
//!
//! Registry format (a plain directory, so it can live on disk, on a
//! file share, or in a git checkout): `index.toml` at the registry
//! root holds one `[[package]]` entry per published version —
//! `name`, `version`, `checksum` (`sha256:<hex>` over the payload,
//! same algorithm as the lockfile), and `path` (payload directory
//! relative to the registry root, conventionally
//! `packages/<name>/<version>`). `pmd publish --registry <dir>`
//! copies a package into that layout and updates the index; a
//! published version is immutable (re-publishing different contents
//! under the same name+version is an error). Registry dependencies
//! must pin an exact version; there are no version ranges. The
//! registry location comes from the dependency's `registry` key, else
//! the declaring manifest's `registry`, else the project root's
//! `registry`, else `$PMD_REGISTRY`.
//!
//! Git dependencies are cloned with the system git into
//! `<project>/.pmd/packages/<name>` (registry payloads are copied
//! there too, after their checksum is verified against the index).
//! `.pmd/` is a managed cache: do not edit it. `rev` may be a branch,
//! tag, or commit; the lockfile records the resolved commit
//! (`source = "git+<url>#<commit>"`), registry deps record
//! `source = "registry+<name>@<version>"`, path deps
//! `source = "path+<relative path>"`.
//!
//! `pmd install` resolves the graph (transitive deps included),
//! fetches/refreshes git and registry copies, and writes `pmd.lock`
//! with name, version, path, source, and checksum per package.
//! `pmd install --locked` never fetches when the materialized copy
//! exists: it verifies checksums against the lock (a tampered
//! `.pmd/` copy, a changed path dependency, or a registry index whose
//! checksum no longer matches the lock is an error). If a locked
//! git/registry copy is missing it is re-fetched at exactly the
//! locked commit/version and then checksum-verified. When a lockfile
//! exists, `pmd check` / `run` / `build` of a program that uses
//! packages verify it the same way before assembling.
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
//! `pmd.toml`. Registry/git packages should declare registry/git
//! dependencies of their own (a relative path dependency only makes
//! sense inside the same payload/repository).
//!
//! Safety: registry index paths and package entry paths must stay
//! inside their root (path traversal and escaping symlinks are
//! rejected), package copies reject symlinks, git URLs may not start
//! with `-` or use the `ext::` transport, and checksums cover every
//! regular file under the dependency directory (sorted by relative
//! path) except `.git/`, `target/`, the root `.pmd/` cache,
//! symlinked directories, `pmd.lock`, and the `.pmd-source` marker.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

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
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) = (
            state[0], state[1], state[2], state[3], state[4], state[5], state[6], state[7],
        );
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

/// Where a dependency comes from (Phase 8: path, git, or registry).
#[derive(Clone, Debug, PartialEq)]
pub enum DepSource {
    /// Local directory, relative to the declaring package.
    Path(String),
    /// Git repository cloned with the system git. `rev` is a branch,
    /// tag, or commit; `None` means the remote HEAD at install time
    /// (the resolved commit is pinned in the lockfile).
    Git { url: String, rev: Option<String> },
    /// A published version from a registry directory. `registry`
    /// overrides the manifest/project/`$PMD_REGISTRY` location.
    Registry { registry: Option<String> },
}

impl DepSource {
    /// Human-readable form for errors.
    pub fn describe(&self) -> String {
        match self {
            DepSource::Path(path) => format!("path {path:?}"),
            DepSource::Git { url, rev } => match rev {
                Some(rev) => format!("git {url:?} rev {rev:?}"),
                None => format!("git {url:?}"),
            },
            DepSource::Registry { .. } => "registry".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dependency {
    /// Import name used by `use <name>` and recorded in the lockfile.
    pub name: String,
    pub source: DepSource,
    /// Exact version pin. Required for registry dependencies,
    /// optional (checked) for path/git dependencies.
    pub version_req: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub name: Option<String>,
    pub version: Option<String>,
    pub entry: Option<String>,
    /// Default registry directory for version dependencies.
    pub registry: Option<String>,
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
                "registry" => {
                    manifest.registry = Some(parse_toml_string(
                        value,
                        &format!("pmd.toml line {line_no} (registry)"),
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
            source: DepSource::Path(parse_toml_string(value, &ctx)?),
            version_req: None,
        });
    }
    let inner = value
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .ok_or_else(|| {
            format!(
                "{ctx}: expected a path string or inline table like \
                 {{ path = \"../lib\" }}, {{ version = \"0.1.0\" }} (registry), or \
                 {{ git = \"file:///srv/lib.git\", rev = \"main\" }}"
            )
        })?;
    let mut path: Option<String> = None;
    let mut git: Option<String> = None;
    let mut rev: Option<String> = None;
    let mut registry: Option<String> = None;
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
            "git" => git = Some(parse_toml_string(v, &ctx)?),
            "rev" => rev = Some(parse_toml_string(v, &ctx)?),
            "registry" => registry = Some(parse_toml_string(v, &ctx)?),
            "version" => version_req = Some(parse_toml_string(v, &ctx)?),
            other => {
                return Err(format!(
                    "{ctx}: unsupported key {other:?} \
                     (supported: path, git, rev, registry, version)"
                ))
            }
        }
    }
    let source = match (path, git) {
        (Some(path), None) => {
            if rev.is_some() || registry.is_some() {
                return Err(format!(
                    "{ctx}: rev/registry only apply to git/registry dependencies, not path"
                ));
            }
            DepSource::Path(path)
        }
        (None, Some(url)) => {
            if registry.is_some() {
                return Err(format!(
                    "{ctx}: registry does not apply to a git dependency"
                ));
            }
            // Canonicalize file:// URLs once, at parse time, so the
            // lockfile source, cache marker, dependency identity,
            // and the URL handed to `git clone` are the same string
            // even when the manifest spelled a Windows path as
            // `file://C:\...` or `file://\\?\C:\...`.
            let url = normalize_git_url(&url);
            validate_git_url(&url).map_err(|e| format!("{ctx}: {e}"))?;
            if let Some(rev) = &rev {
                validate_rev(rev).map_err(|e| format!("{ctx}: {e}"))?;
            }
            DepSource::Git { url, rev }
        }
        (Some(_), Some(_)) => {
            return Err(format!(
                "{ctx}: give exactly one of path / git / version (registry)"
            ))
        }
        (None, None) => {
            if rev.is_some() {
                return Err(format!("{ctx}: rev needs a git dependency"));
            }
            if version_req.is_none() {
                return Err(format!(
                    "{ctx}: registry dependencies must pin an exact version, \
                     e.g. {{ version = \"0.1.0\" }} (no version ranges)"
                ));
            }
            DepSource::Registry { registry }
        }
    };
    if let Some(version) = &version_req {
        validate_version(version).map_err(|e| format!("{ctx}: {e}"))?;
    }
    Ok(Dependency {
        name: name.to_string(),
        source,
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
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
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
    /// path exists). Git/registry packages live under `.pmd/packages/`.
    pub path: String,
    /// `path+<rel>`, `git+<url>#<commit>`, or `registry+<name>@<version>`.
    pub source: String,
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
                pkg.source,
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
                    source: String::new(),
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
                        "source" => pkg.source = parse_toml_string(value, &ctx)?,
                        other => {
                            return Err(format!("pmd.lock line {line_no}: unknown key {other:?}"))
                        }
                    }
                }
            }
        }
        if let Some(pkg) = current.take() {
            lock.packages.push(pkg);
        }
        for pkg in &mut lock.packages {
            // Lockfiles written before Phase 8 have no source field
            // value recorded separately from the path.
            if pkg.source.is_empty() {
                pkg.source = format!("path+{}", pkg.path);
            }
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
    /// Lockfile `source` value.
    source: String,
    /// Identity for same-name conflict detection (before fetching).
    identity: String,
}

/// A resolved package's entry file, for tooling (LSP definition /
/// completion). Only already-materialized git/registry packages are
/// reported; this never fetches.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedPackageInfo {
    pub name: String,
    pub version: String,
    pub dir: PathBuf,
    pub entry: PathBuf,
    pub source: String,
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
        let meta =
            fs::metadata(file).map_err(|e| format!("cannot stat {}: {e}", file.display()))?;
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
        let bytes = fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
        hasher.update(rel.as_bytes());
        hasher.update(&[0]);
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
        hasher.update(&[0]);
    }
    Ok(format!("sha256:{}", hex(&hasher.finish())))
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("cannot list {}: {e}", dir.display()))?;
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
            if name == ".git" || name == "target" || (dir == root && name == ".pmd") {
                continue;
            }
            collect_files(root, &path, out)?;
        } else if file_type.is_file() {
            if dir == root && (name == "pmd.lock" || name == ".pmd-source") {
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

// ---------------------------------------------------------------------
// Registry index, git fetching, and materialization (Phase 8)
// ---------------------------------------------------------------------

/// Versions are exact pins: a conservative charset, never a path.
pub fn validate_version(version: &str) -> Result<(), String> {
    if version.is_empty()
        || version.starts_with('.')
        || version.contains("..")
        || !version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
    {
        return Err(format!(
            "invalid version {version:?} (letters, digits, '.', '-', '+', '_'; no '..')"
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------
// file:// URL <-> filesystem path conversion (shared with the LSP).
//
// Windows paths reach here in forms that are not valid URLs:
// `C:\...`, and canonicalized paths with the verbatim prefix
// `\\?\C:\...` (or `\\?\UNC\server\share\...`). Percent-encoding
// those raw (the old LSP behaviour) produced URIs like
// `file://%5C%5C%3F%5CC%3A%5C...` that no client can open, and
// `git clone file://C:\...` fails because git reads `C:` as a host.
// The canonical forms produced here are `file:///C:/...` for drive
// paths, `file://server/share/...` for UNC paths, and
// `file:///srv/...` for POSIX paths. All logic is string-based and
// cfg-independent so it is unit-testable on every host.
// ---------------------------------------------------------------------

fn is_drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2
        && b[0].is_ascii_alphabetic()
        && (b[1] == b':' || b[1] == b'|')
        && (b.len() == 2 || b[2] == b'/' || b[2] == b'\\')
}

fn looks_like_windows_path(s: &str) -> bool {
    is_drive_prefix(s)
        || s.starts_with("\\\\?\\")
        || s.starts_with("//?/")
        || s.starts_with("\\\\.\\")
        || s.starts_with("//./")
        || (s.starts_with("\\\\") && s[2..].contains('\\'))
}

/// Strip a Windows verbatim/device prefix from a forward-slash path:
/// `//?/C:/x` -> `C:/x`, `//?/UNC/server/share` -> `//server/share`.
fn strip_verbatim_prefix(s: &str) -> String {
    if let Some(rest) = s
        .strip_prefix("//?/UNC/")
        .or_else(|| s.strip_prefix("//?/unc/"))
    {
        format!("//{rest}")
    } else if let Some(rest) = s.strip_prefix("//?/").or_else(|| s.strip_prefix("//./")) {
        rest.to_string()
    } else {
        s.to_string()
    }
}

/// Strip the verbatim prefix from a filesystem path string,
/// keeping native separators: for handing a canonicalized Windows
/// path to an external tool (the git CLI) whose path handling does
/// not accept the verbatim form Rust std produces.
pub(crate) fn strip_verbatim_path(path: &str) -> String {
    if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path
        .strip_prefix(r"\\?\")
        .or_else(|| path.strip_prefix(r"\\.\"))
    {
        rest.to_string()
    } else {
        path.to_string()
    }
}

fn percent_decode(s: &str) -> String {
    let raw = s.as_bytes();
    let mut bytes: Vec<u8> = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%'
            && i + 2 < raw.len()
            && (raw[i + 1] as char).is_ascii_hexdigit()
            && (raw[i + 2] as char).is_ascii_hexdigit()
        {
            let hex = std::str::from_utf8(&raw[i + 1..i + 3]).unwrap_or("0");
            bytes.push(u8::from_str_radix(hex, 16).unwrap_or(b'%'));
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn percent_encode_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for byte in s.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Filesystem path string (any host's spelling) -> canonical
/// `file://` URL. Backslashes are separators only for Windows-shaped
/// paths (or on Windows itself), so a POSIX filename containing a
/// literal backslash still percent-encodes it.
pub(crate) fn path_string_to_file_url(path: &str) -> String {
    let slashed = if cfg!(windows) || looks_like_windows_path(path) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    };
    let path = strip_verbatim_prefix(&slashed);
    if is_drive_prefix(&path) {
        // C:/x (or legacy C|/x) -> file:///C:/x, colon unencoded.
        let drive = &path[..1];
        let rest = &path[2..];
        format!("file:///{drive}:{}", percent_encode_path(rest))
    } else if let Some(unc) = path.strip_prefix("//") {
        if unc.starts_with('/') {
            // ///x is a POSIX absolute path spelled with extra slashes.
            format!("file://{}", percent_encode_path(&path[2..]))
        } else {
            format!("file://{}", percent_encode_path(unc))
        }
    } else {
        // POSIX absolute (/srv/x -> file:///srv/x) and relative
        // paths share the file:// + encoded-path form.
        format!("file://{}", percent_encode_path(&path))
    }
}

/// `file:` URL -> filesystem path string with forward slashes
/// (`C:/x`, `//server/share/x`, or `/srv/x`). Accepts the malformed
/// Windows spellings users and older tools produce
/// (`file://C:\x`, `file://\\?\C:\x`, `file:/C:/x`,
/// `file://localhost/C:/x`) as well as canonical URLs. Returns
/// `None` for non-`file:` input.
pub(crate) fn file_url_to_path_string(url: &str) -> Option<String> {
    let rest = url
        .get(..5)
        .filter(|scheme| scheme.eq_ignore_ascii_case("file:"))
        .map(|_| &url[5..])?;
    // A backslash is never valid in a URL; in a file URL it can only
    // be a Windows separator that was not converted.
    let rest = rest.replace('\\', "/");
    let path = if let Some(after) = rest.strip_prefix("//") {
        if after.starts_with('/') {
            // file:///x -> /x
            after.to_string()
        } else {
            let authority_end = after.find('/').unwrap_or(after.len());
            let authority = &after[..authority_end];
            if authority.eq_ignore_ascii_case("localhost") {
                after[authority_end..].to_string()
            } else if is_drive_prefix(after) || after.starts_with("?/") || after.starts_with("./") {
                // file://C:/x or file://?/C:/x (verbatim, slashes
                // already normalized): the "authority" is really
                // the start of the path.
                format!("/{after}")
            } else {
                // file://server/share/x -> //server/share/x (UNC)
                rest.clone()
            }
        }
    } else {
        rest
    };
    let decoded = percent_decode(&path);
    let decoded = strip_verbatim_prefix(&decoded);
    // /C:/x -> C:/x (a leading slash before a drive letter is URL
    // syntax, not part of the filesystem path).
    if decoded.len() >= 3 && decoded.starts_with('/') && is_drive_prefix(&decoded[1..]) {
        let mut out = decoded[1..].to_string();
        if out.as_bytes()[1] == b'|' {
            out.replace_range(1..2, ":");
        }
        Some(out)
    } else {
        Some(decoded)
    }
}

/// Canonicalize a git dependency URL. Only `file:` URLs are
/// rewritten (to the canonical form above, so the lockfile, the
/// cache marker, and `git clone` all see the same string); https /
/// ssh / scp-like / local-path URLs pass through untouched.
pub(crate) fn normalize_git_url(url: &str) -> String {
    match file_url_to_path_string(url) {
        Some(path) if is_drive_prefix(&path) || path.starts_with('/') => {
            path_string_to_file_url(&path)
        }
        _ => url.to_string(),
    }
}

fn validate_git_url(url: &str) -> Result<(), String> {
    if url.is_empty() || url.starts_with('-') {
        return Err(format!("invalid git url {url:?}"));
    }
    if url.contains(char::is_control) {
        return Err(format!("invalid git url {url:?} (control characters)"));
    }
    if let Some((scheme, _)) = url.split_once("://") {
        if !matches!(scheme, "file" | "https" | "http" | "ssh" | "git") {
            return Err(format!(
                "unsupported git url scheme {scheme:?} in {url:?} \
                 (allowed: file, https, http, ssh, git, scp-like git@host:path, local path)"
            ));
        }
    } else if url.contains("::") {
        // git's ext:: transport runs an arbitrary command.
        return Err(format!(
            "git url {url:?} uses a '::' transport, which is not allowed"
        ));
    }
    Ok(())
}

fn validate_rev(rev: &str) -> Result<(), String> {
    if rev.is_empty()
        || rev.starts_with('-')
        || rev.contains("..")
        || rev.contains(char::is_control)
        || rev.contains(char::is_whitespace)
        || rev.contains(':')
    {
        return Err(format!("invalid git rev {rev:?}"));
    }
    Ok(())
}

fn is_commit_sha(s: &str) -> bool {
    (40..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// One `[[package]]` entry of a registry `index.toml`.
#[derive(Clone, Debug, PartialEq)]
pub struct RegistryEntry {
    pub name: String,
    pub version: String,
    /// `sha256:<hex>` over the payload directory.
    pub checksum: String,
    /// Payload directory relative to the registry root.
    pub path: String,
}

/// Parse a registry index. Format: `version = 1` plus one
/// `[[package]]` table per published name+version with `name`,
/// `version`, `checksum`, and `path` string keys.
pub fn parse_registry_index(text: &str) -> Result<Vec<RegistryEntry>, String> {
    let mut entries: Vec<RegistryEntry> = Vec::new();
    let mut current: Option<RegistryEntry> = None;
    for (ln, raw) in text.lines().enumerate() {
        let line_no = ln + 1;
        let line = strip_toml_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line == "[[package]]" {
            if let Some(entry) = current.take() {
                entries.push(entry);
            }
            current = Some(RegistryEntry {
                name: String::new(),
                version: String::new(),
                checksum: String::new(),
                path: String::new(),
            });
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("registry index line {line_no}: expected key = value"))?;
        let key = key.trim();
        let value = value.trim();
        match &mut current {
            None => {
                if key != "version" {
                    return Err(format!(
                        "registry index line {line_no}: unexpected key {key:?} outside [[package]]"
                    ));
                }
            }
            Some(entry) => {
                let ctx = format!("registry index line {line_no} ({key})");
                match key {
                    "name" => entry.name = parse_toml_string(value, &ctx)?,
                    "version" => entry.version = parse_toml_string(value, &ctx)?,
                    "checksum" => entry.checksum = parse_toml_string(value, &ctx)?,
                    "path" => entry.path = parse_toml_string(value, &ctx)?,
                    other => {
                        return Err(format!(
                            "registry index line {line_no}: unknown key {other:?}"
                        ))
                    }
                }
            }
        }
    }
    if let Some(entry) = current.take() {
        entries.push(entry);
    }
    for entry in &entries {
        if !is_import_name(&entry.name) {
            return Err(format!(
                "registry index: package name {:?} is not a valid import name",
                entry.name
            ));
        }
        validate_version(&entry.version)
            .map_err(|e| format!("registry index ({}): {e}", entry.name))?;
        let hex_ok = entry
            .checksum
            .strip_prefix("sha256:")
            .map(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()))
            .unwrap_or(false);
        if !hex_ok {
            return Err(format!(
                "registry index: {} {} has a malformed checksum {:?} (want sha256:<64 hex>)",
                entry.name, entry.version, entry.checksum
            ));
        }
        if entry.path.is_empty() {
            return Err(format!(
                "registry index: {} {} is missing its payload path",
                entry.name, entry.version
            ));
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.version.cmp(&b.version)));
    for pair in entries.windows(2) {
        if pair[0].name == pair[1].name && pair[0].version == pair[1].version {
            return Err(format!(
                "registry index: duplicate entry for {} {}",
                pair[0].name, pair[0].version
            ));
        }
    }
    Ok(entries)
}

fn render_registry_index(entries: &[RegistryEntry]) -> String {
    let mut out = String::from(
        "# Pmd registry index. One [[package]] per published version;\n\
         # payloads live under packages/<name>/<version>. Published\n\
         # versions are immutable: `pmd publish` refuses to replace one.\n\
         version = 1\n",
    );
    for entry in entries {
        out.push_str(&format!(
            "\n[[package]]\nname = {:?}\nversion = {:?}\nchecksum = {:?}\npath = {:?}\n",
            entry.name, entry.version, entry.checksum, entry.path
        ));
    }
    out
}

pub fn read_registry_index(registry_dir: &Path) -> Result<Vec<RegistryEntry>, String> {
    let path = registry_dir.join("index.toml");
    if !path.is_file() {
        return Err(format!(
            "no registry index at {} (a registry is a directory with index.toml; \
             create one with `pmd publish --registry {}`)",
            path.display(),
            registry_dir.display()
        ));
    }
    let text =
        fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    parse_registry_index(&text)
}

/// Join `rel` onto `base`, rejecting absolute paths, `..`, and
/// symlinks that escape `base` (path-traversal guard).
fn safe_join(base: &Path, rel: &str, what: &str) -> Result<PathBuf, String> {
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err(format!("{what}: path {rel:?} must be relative"));
    }
    for comp in rel_path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(format!(
                    "{what}: path {rel:?} escapes its root (path traversal is rejected)"
                ))
            }
        }
    }
    let base_abs = fs::canonicalize(base)
        .map_err(|e| format!("{what}: cannot resolve {}: {e}", base.display()))?;
    let joined = base_abs.join(rel_path);
    let canon = fs::canonicalize(&joined)
        .map_err(|_| format!("{what}: {} does not exist", joined.display()))?;
    if !canon.starts_with(&base_abs) {
        return Err(format!(
            "{what}: path {rel:?} escapes {} (path traversal is rejected)",
            base_abs.display()
        ));
    }
    Ok(canon)
}

/// Copy a package directory, rejecting symlinks and special files and
/// skipping `.git/`, `target/`, the root `.pmd/` cache, `pmd.lock`,
/// and `.pmd-source`.
fn copy_package_dir(src: &Path, dst: &Path) -> Result<(), String> {
    fn copy_inner(root: &Path, src: &Path, dst: &Path) -> Result<(), String> {
        fs::create_dir_all(dst).map_err(|e| format!("cannot create {}: {e}", dst.display()))?;
        let entries =
            fs::read_dir(src).map_err(|e| format!("cannot list {}: {e}", src.display()))?;
        let mut paths: Vec<PathBuf> = Vec::new();
        for entry in entries {
            paths.push(
                entry
                    .map_err(|e| format!("cannot list {}: {e}", src.display()))?
                    .path(),
            );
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
            if file_type.is_symlink() {
                return Err(format!(
                    "package at {} contains a symlink ({}); symlinks are not copied",
                    root.display(),
                    path.display()
                ));
            }
            if file_type.is_dir() {
                if name == ".git" || name == "target" || (src == root && name == ".pmd") {
                    continue;
                }
                copy_inner(root, &path, &dst.join(&name))?;
            } else if file_type.is_file() {
                if src == root && (name == "pmd.lock" || name == ".pmd-source") {
                    continue;
                }
                fs::copy(&path, dst.join(&name)).map_err(|e| {
                    format!("cannot copy {} to {}: {e}", path.display(), dst.display())
                })?;
            } else {
                return Err(format!(
                    "package at {} contains a non-regular file ({})",
                    root.display(),
                    path.display()
                ));
            }
        }
        Ok(())
    }
    copy_inner(src, src, dst)
}

fn write_marker(dir: &Path, pairs: &[(&str, &str)]) -> Result<(), String> {
    let mut text = String::from("# Managed by pmd install; do not edit .pmd/ by hand.\n");
    for (k, v) in pairs {
        text.push_str(&format!("{k} = {v:?}\n"));
    }
    let path = dir.join(".pmd-source");
    fs::write(&path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn read_marker(dir: &Path) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if let Ok(text) = fs::read_to_string(dir.join(".pmd-source")) {
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                if let Ok(value) = parse_toml_string(v.trim(), "marker") {
                    out.insert(k.trim().to_string(), value);
                }
            }
        }
    }
    out
}

/// Replace `dest` with the already-built `tmp` directory.
fn replace_dir(tmp: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        fs::remove_dir_all(dest).map_err(|e| format!("cannot remove {}: {e}", dest.display()))?;
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    fs::rename(tmp, dest)
        .map_err(|e| format!("cannot move {} to {}: {e}", tmp.display(), dest.display()))
}

fn tmp_sibling(dest: &Path, tag: &str) -> PathBuf {
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    dest.with_file_name(format!(".tmp-{name}-{tag}-{}", std::process::id()))
}

fn run_git(args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| format!("cannot run the system git CLI: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(4).collect();
        return Err(format!(
            "git {} failed: {}",
            args.first().copied().unwrap_or(""),
            tail.into_iter().rev().collect::<Vec<_>>().join("; ")
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Publish the package at `project` into the registry directory:
/// copy its files to `packages/<name>/<version>` and add an index
/// entry with the payload checksum. Published versions are immutable.
pub fn publish_package(project: &Path, registry: &Path) -> Result<RegistryEntry, String> {
    let project_abs = fs::canonicalize(project)
        .map_err(|e| format!("project directory {}: {e}", project.display()))?;
    let manifest = read_manifest(&project_abs)?.ok_or_else(|| {
        format!(
            "no pmd.toml in {} (publishing needs name and version)",
            project_abs.display()
        )
    })?;
    let name = manifest
        .name
        .clone()
        .ok_or("publishing needs a name in pmd.toml")?;
    if !is_import_name(&name) {
        return Err(format!(
            "package name {name:?} is not a valid import name (letters, digits, underscore)"
        ));
    }
    let version = manifest
        .version
        .clone()
        .ok_or("publishing needs a version in pmd.toml")?;
    validate_version(&version)?;
    // The entry must exist and stay inside the package.
    dependency_entry(&project_abs, &manifest, &name)?;
    let checksum = checksum_dir(&project_abs)?;

    fs::create_dir_all(registry)
        .map_err(|e| format!("cannot create registry {}: {e}", registry.display()))?;
    let registry_abs = fs::canonicalize(registry)
        .map_err(|e| format!("registry directory {}: {e}", registry.display()))?;
    if registry_abs.starts_with(&project_abs) {
        return Err("the registry directory must not be inside the package being published".into());
    }
    let rel_path = format!("packages/{name}/{version}");
    let dest = registry_abs.join(&rel_path);
    let mut entries = if registry_abs.join("index.toml").is_file() {
        read_registry_index(&registry_abs)?
    } else {
        Vec::new()
    };
    if let Some(existing) = entries
        .iter()
        .find(|e| e.name == name && e.version == version)
    {
        if existing.checksum != checksum {
            return Err(format!(
                "{name} {version} is already published with different contents \
                 (index checksum {}, this package {}); published versions are \
                 immutable — bump the version",
                existing.checksum, checksum
            ));
        }
        // Idempotent re-publish: make sure the payload is intact.
        let payload = safe_join(&registry_abs, &existing.path, "registry payload")?;
        let actual = checksum_dir(&payload)?;
        if actual != existing.checksum {
            return Err(format!(
                "registry payload for {name} {version} at {} does not match the \
                 index checksum ({} vs {}); the registry is corrupted or tampered",
                payload.display(),
                actual,
                existing.checksum
            ));
        }
        return Ok(existing.clone());
    }
    if dest.exists() {
        return Err(format!(
            "{} already exists but is not in the registry index; refusing to overwrite",
            dest.display()
        ));
    }
    let tmp = tmp_sibling(&dest, "publish");
    let _ = fs::remove_dir_all(&tmp);
    let copied = copy_package_dir(&project_abs, &tmp).and_then(|_| {
        let actual = checksum_dir(&tmp)?;
        if actual != checksum {
            return Err(format!(
                "published copy checksum {actual} does not match the package checksum {checksum}"
            ));
        }
        replace_dir(&tmp, &dest)
    });
    if let Err(e) = copied {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    let entry = RegistryEntry {
        name,
        version,
        checksum,
        path: rel_path,
    };
    entries.push(entry.clone());
    entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.version.cmp(&b.version)));
    let index_path = registry_abs.join("index.toml");
    fs::write(&index_path, render_registry_index(&entries))
        .map_err(|e| format!("cannot write {}: {e}", index_path.display()))?;
    Ok(entry)
}

#[derive(Clone, Copy, PartialEq)]
enum ResolveMode {
    /// `pmd install`: fetch/refresh git and registry copies.
    Install,
    /// Resolve/verify: use materialized copies as-is (tampering is an
    /// error, not silently repaired); fetch only when a copy is
    /// missing, at the locked commit/version when a lock hint exists.
    FetchMissing,
    /// Tooling (LSP): never fetch; a missing copy is an error.
    NoFetch,
}

struct ResolveCtx {
    root: PathBuf, // canonical project root
    root_registry: Option<String>,
    mode: ResolveMode,
    locked: HashMap<String, LockedPackage>,
}

impl ResolveCtx {
    fn packages_dir(&self) -> PathBuf {
        self.root.join(".pmd").join("packages")
    }
}

/// Materialize a git dependency into `.pmd/packages/<name>`; returns
/// (dir, resolved commit).
fn materialize_git(
    ctx: &ResolveCtx,
    dep: &Dependency,
    url: &str,
    rev: Option<&str>,
) -> Result<(PathBuf, String), String> {
    // Defensive: manifests are normalized at parse time, but a
    // Dependency can also be constructed by other callers. Lock and
    // marker URLs written by older versions are compared after the
    // same normalization so an uncanonical spelling still matches.
    let normalized = normalize_git_url(url);
    let url = normalized.as_str();
    let dest = ctx.packages_dir().join(&dep.name);
    let locked_commit = ctx.locked.get(&dep.name).and_then(|pkg| {
        pkg.source
            .strip_prefix("git+")
            .and_then(|rest| rest.rsplit_once('#'))
            .filter(|(locked_url, _)| normalize_git_url(locked_url) == url)
            .map(|(_, commit)| commit.to_string())
    });
    if dest.is_dir() {
        let marker = read_marker(&dest);
        let marker_url = marker.get("url").cloned().unwrap_or_default();
        let marker_commit = marker.get("commit").cloned().unwrap_or_default();
        if normalize_git_url(&marker_url) == url && is_commit_sha(&marker_commit) {
            match ctx.mode {
                ResolveMode::Install => {
                    // Fetch and move to the requested rev (or the
                    // remote HEAD), discarding local edits: .pmd/ is
                    // a managed cache.
                    let dest_s = strip_verbatim_path(&dest.to_string_lossy());
                    run_git(&["-C", &dest_s, "remote", "set-url", "origin", url])?;
                    run_git(&["-C", &dest_s, "fetch", "--quiet", "--tags", "origin"])?;
                    let target = match rev {
                        Some(rev) => {
                            let remote_ref = format!("origin/{rev}");
                            let probe = format!("{remote_ref}^{{commit}}");
                            if run_git(&["-C", &dest_s, "rev-parse", "--verify", "--quiet", &probe])
                                .is_ok()
                            {
                                remote_ref
                            } else {
                                rev.to_string()
                            }
                        }
                        None => "origin/HEAD".to_string(),
                    };
                    run_git(&["-C", &dest_s, "checkout", "--quiet", "-f", &target]).map_err(
                        |e| {
                            format!(
                                "dependency {:?}: cannot check out {} from {url}: {e}",
                                dep.name,
                                rev.unwrap_or("HEAD")
                            )
                        },
                    )?;
                    run_git(&["-C", &dest_s, "reset", "--quiet", "--hard", "HEAD"])?;
                    let commit = run_git(&["-C", &dest_s, "rev-parse", "HEAD"])?;
                    write_marker(&dest, &[("kind", "git"), ("url", url), ("commit", &commit)])?;
                    return Ok((dest, commit));
                }
                ResolveMode::FetchMissing | ResolveMode::NoFetch => {
                    if let Some(rev) = rev {
                        if is_commit_sha(rev) && rev != marker_commit {
                            return Err(format!(
                                "dependency {:?} is checked out at {marker_commit} but \
                                 pmd.toml pins rev {rev}; run `pmd install` to update",
                                dep.name
                            ));
                        }
                    }
                    return Ok((dest, marker_commit));
                }
            }
        }
        if ctx.mode != ResolveMode::Install {
            return Err(format!(
                "dependency {:?}: {} is not a checkout of {url} (stale or tampered \
                 cache); run `pmd install` to refresh it",
                dep.name,
                dest.display()
            ));
        }
        // Install with a stale cache: fall through to a fresh clone.
    } else if ctx.mode == ResolveMode::NoFetch {
        return Err(format!(
            "dependency {:?} is not installed ({} missing); run `pmd install`",
            dep.name,
            dest.display()
        ));
    }
    // Fresh clone into a temp sibling, then move into place.
    let checkout = match (ctx.mode, &locked_commit, rev) {
        (ResolveMode::FetchMissing, Some(commit), _) => Some(commit.as_str()),
        (_, _, rev) => rev,
    };
    fs::create_dir_all(ctx.packages_dir())
        .map_err(|e| format!("cannot create {}: {e}", ctx.packages_dir().display()))?;
    let tmp = tmp_sibling(&dest, "git");
    let _ = fs::remove_dir_all(&tmp);
    let tmp_s = strip_verbatim_path(&tmp.to_string_lossy());
    let cloned = (|| -> Result<String, String> {
        run_git(&["clone", "--quiet", url, &tmp_s])
            .map_err(|e| format!("dependency {:?}: cannot clone {url}: {e}", dep.name))?;
        if let Some(rev) = checkout {
            run_git(&["-C", &tmp_s, "checkout", "--quiet", rev]).map_err(|e| {
                format!(
                    "dependency {:?}: cannot check out rev {rev:?} from {url}: {e}",
                    dep.name
                )
            })?;
        }
        run_git(&["-C", &tmp_s, "rev-parse", "HEAD"])
    })();
    let commit = match cloned {
        Ok(commit) => commit,
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            return Err(e);
        }
    };
    replace_dir(&tmp, &dest)?;
    write_marker(&dest, &[("kind", "git"), ("url", url), ("commit", &commit)])?;
    Ok((dest, commit))
}

/// Materialize a registry dependency into `.pmd/packages/<name>`
/// after verifying the payload against the index checksum; returns
/// (dir, index entry).
fn materialize_registry(
    ctx: &ResolveCtx,
    dep: &Dependency,
    registry_loc: &str,
    registry_base: &Path,
) -> Result<(PathBuf, RegistryEntry), String> {
    let version = dep.version_req.clone().ok_or_else(|| {
        format!(
            "dependency {:?}: registry dependencies must pin an exact version",
            dep.name
        )
    })?;
    let registry_dir = match file_url_to_path_string(registry_loc) {
        // file:///C:/reg, file://C:\reg, file:///srv/reg, UNC, ...
        Some(path) if is_drive_prefix(&path) || path.starts_with('/') => PathBuf::from(path),
        Some(path) => registry_base.join(path),
        None => registry_base.join(registry_loc),
    };
    let registry_abs = fs::canonicalize(&registry_dir).map_err(|_| {
        format!(
            "dependency {:?}: registry {} not found (looked in {})",
            dep.name,
            registry_loc,
            registry_dir.display()
        )
    })?;
    let entries = read_registry_index(&registry_abs)?;
    let entry = entries
        .iter()
        .find(|e| e.name == dep.name && e.version == version)
        .cloned()
        .ok_or_else(|| {
            let available: Vec<&str> = entries
                .iter()
                .filter(|e| e.name == dep.name)
                .map(|e| e.version.as_str())
                .collect();
            if available.is_empty() {
                format!(
                    "dependency {:?}: package not found in registry {}",
                    dep.name,
                    registry_abs.display()
                )
            } else {
                format!(
                    "dependency {:?}: version {version} not in registry {} \
                     (available: {}; exact pins only)",
                    dep.name,
                    registry_abs.display(),
                    available.join(", ")
                )
            }
        })?;
    let payload = safe_join(
        &registry_abs,
        &entry.path,
        &format!("registry payload for {} {}", entry.name, entry.version),
    )?;
    let payload_checksum = checksum_dir(&payload)?;
    if payload_checksum != entry.checksum {
        return Err(format!(
            "registry checksum mismatch for {} {}: index has {}, payload at {} \
             hashes to {} (the registry is corrupted or tampered)",
            entry.name,
            entry.version,
            entry.checksum,
            payload.display(),
            payload_checksum
        ));
    }
    let dest = ctx.packages_dir().join(&dep.name);
    if dest.is_dir() {
        let actual = checksum_dir(&dest)?;
        if actual == entry.checksum {
            return Ok((dest, entry));
        }
        if ctx.mode != ResolveMode::Install {
            return Err(format!(
                "checksum mismatch for dependency {:?} at {}: registry {} {} is {}, \
                 installed copy hashes to {} (tampered or stale cache; \
                 run `pmd install` to refresh it)",
                dep.name,
                dest.display(),
                entry.name,
                entry.version,
                entry.checksum,
                actual
            ));
        }
        // Install refreshes a stale/tampered copy below.
    } else if ctx.mode == ResolveMode::NoFetch {
        return Err(format!(
            "dependency {:?} is not installed ({} missing); run `pmd install`",
            dep.name,
            dest.display()
        ));
    }
    fs::create_dir_all(ctx.packages_dir())
        .map_err(|e| format!("cannot create {}: {e}", ctx.packages_dir().display()))?;
    let tmp = tmp_sibling(&dest, "registry");
    let _ = fs::remove_dir_all(&tmp);
    let copied = copy_package_dir(&payload, &tmp).and_then(|_| {
        let actual = checksum_dir(&tmp)?;
        if actual != entry.checksum {
            return Err(format!(
                "installed copy of {} {} hashes to {actual}, index says {}",
                entry.name, entry.version, entry.checksum
            ));
        }
        replace_dir(&tmp, &dest)
    });
    if let Err(e) = copied {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    write_marker(
        &dest,
        &[
            ("kind", "registry"),
            ("name", &entry.name),
            ("version", &entry.version),
            ("checksum", &entry.checksum),
        ],
    )?;
    Ok((dest, entry))
}

fn resolve_internal(
    root: &Path,
    mode: ResolveMode,
    locked: HashMap<String, LockedPackage>,
) -> Result<Vec<Resolved>, String> {
    let root_abs =
        fs::canonicalize(root).map_err(|e| format!("project directory {}: {e}", root.display()))?;
    let root_manifest = read_manifest(&root_abs)?.ok_or_else(|| {
        format!(
            "no pmd.toml in {} (run `pmd new` or create one with a [dependencies] table)",
            root_abs.display()
        )
    })?;
    let ctx = ResolveCtx {
        root: root_abs.clone(),
        root_registry: root_manifest.registry.clone(),
        mode,
        locked,
    };
    let mut resolved: HashMap<String, Resolved> = HashMap::new();
    let mut stack: Vec<(String, PathBuf)> = Vec::new();
    for dep in &root_manifest.dependencies {
        resolve_dep(
            dep,
            &root_abs,
            root_manifest.registry.as_deref(),
            "the project",
            &ctx,
            &mut resolved,
            &mut stack,
        )?;
    }
    let mut out: Vec<Resolved> = resolved.into_values().collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Identity of a dependency declaration, for same-name conflicts.
/// `None` when it cannot be known without fetching (path deps are
/// canonicalized by the caller instead).
fn dep_identity(dep: &Dependency) -> Option<String> {
    match &dep.source {
        DepSource::Path(_) => None,
        DepSource::Git { url, rev } => Some(format!("git:{url}@{}", rev.as_deref().unwrap_or("*"))),
        DepSource::Registry { .. } => Some(format!(
            "registry:{}@{}",
            dep.name,
            dep.version_req.as_deref().unwrap_or("")
        )),
    }
}

fn identities_compatible(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    // git:<url>@* is compatible with git:<url>@<rev>.
    let strip = |s: &str| s.rsplit_once('@').map(|(head, _)| head.to_string());
    match (strip(a), strip(b)) {
        (Some(ha), Some(hb)) => {
            ha == hb && ha.starts_with("git:") && (a.ends_with("@*") || b.ends_with("@*"))
        }
        _ => false,
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_dep(
    dep: &Dependency,
    declaring_dir: &Path,
    declaring_registry: Option<&str>,
    declared_by: &str,
    ctx: &ResolveCtx,
    resolved: &mut HashMap<String, Resolved>,
    stack: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    if stack.iter().any(|(name, _)| name == &dep.name) {
        let mut chain: Vec<String> = stack.iter().map(|(n, _)| n.clone()).collect();
        chain.push(dep.name.clone());
        return Err(format!("dependency cycle detected: {}", chain.join(" -> ")));
    }
    // Same-name check before any fetching, so a conflicting second
    // declaration cannot overwrite the first one's materialized copy.
    if let Some(existing) = resolved.get(&dep.name) {
        let compatible = match (&dep.source, dep_identity(dep)) {
            (DepSource::Path(path), _) => {
                let joined = declaring_dir.join(path);
                match fs::canonicalize(&joined) {
                    Ok(dir) => dir == existing.dir,
                    Err(_) => false,
                }
            }
            (_, Some(identity)) => identities_compatible(&identity, &existing.identity),
            _ => false,
        };
        if !compatible {
            return Err(format!(
                "dependency name conflict: {:?} is already resolved from {} \
                 and cannot also come from {} (declared by {declared_by})",
                dep.name,
                existing.source,
                dep.source.describe()
            ));
        }
        check_version_req(dep, &existing.version)?;
        return Ok(());
    }

    let (dir, source, identity, expected_checksum) = match &dep.source {
        DepSource::Path(path) => {
            let joined = declaring_dir.join(path);
            let dir = fs::canonicalize(&joined).map_err(|_| {
                format!(
                    "dependency {:?} not found: {} (path {:?} declared by {declared_by} in {})",
                    dep.name,
                    joined.display(),
                    path,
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
            let source = format!("path+{}", relative_path(&ctx.root, &dir));
            let identity = format!("path:{}", dir.display());
            (dir, source, identity, None)
        }
        DepSource::Git { url, rev } => {
            let (dir, commit) = materialize_git(ctx, dep, url, rev.as_deref())?;
            let dir = fs::canonicalize(&dir)
                .map_err(|e| format!("dependency {:?}: {}: {e}", dep.name, dir.display()))?;
            let source = format!("git+{url}#{commit}");
            let identity = dep_identity(dep).unwrap_or_default();
            (dir, source, identity, None)
        }
        DepSource::Registry { registry } => {
            // Location precedence: dependency key, declaring
            // manifest, project root manifest, $PMD_REGISTRY.
            let (loc, base) = if let Some(loc) = registry {
                (loc.clone(), declaring_dir.to_path_buf())
            } else if let Some(loc) = declaring_registry {
                (loc.to_string(), declaring_dir.to_path_buf())
            } else if let Some(loc) = &ctx.root_registry {
                (loc.clone(), ctx.root.clone())
            } else if let Ok(loc) = std::env::var("PMD_REGISTRY") {
                if loc.is_empty() {
                    return Err(format!(
                        "dependency {:?}: no registry configured (set registry in \
                         pmd.toml, on the dependency, or $PMD_REGISTRY)",
                        dep.name
                    ));
                }
                (loc, PathBuf::from("."))
            } else {
                return Err(format!(
                    "dependency {:?}: no registry configured (set registry in \
                     pmd.toml, on the dependency, or $PMD_REGISTRY)",
                    dep.name
                ));
            };
            let (dir, entry) = materialize_registry(ctx, dep, &loc, &base)?;
            let dir = fs::canonicalize(&dir)
                .map_err(|e| format!("dependency {:?}: {}: {e}", dep.name, dir.display()))?;
            let source = format!("registry+{}@{}", entry.name, entry.version);
            let identity = dep_identity(dep).unwrap_or_default();
            (dir, source, identity, Some(entry.checksum))
        }
    };
    if stack.iter().any(|(_, d)| *d == dir) {
        let mut chain: Vec<String> = stack.iter().map(|(n, _)| n.clone()).collect();
        chain.push(dep.name.clone());
        return Err(format!("dependency cycle detected: {}", chain.join(" -> ")));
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
    if let Some(expected) = &expected_checksum {
        if &checksum != expected {
            return Err(format!(
                "checksum mismatch for dependency {:?} at {}: registry index has {}, \
                 installed copy hashes to {}",
                dep.name,
                dir.display(),
                expected,
                checksum
            ));
        }
    }
    stack.push((dep.name.clone(), dir.clone()));
    let transitive = manifest.dependencies.clone();
    let sub_registry = manifest.registry.clone();
    for sub in &transitive {
        resolve_dep(
            sub,
            &dir,
            sub_registry.as_deref(),
            &format!("dependency {:?}", dep.name),
            ctx,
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
            source,
            identity,
        },
    );
    Ok(())
}

fn check_version_req(dep: &Dependency, actual: &str) -> Result<(), String> {
    if let Some(req) = &dep.version_req {
        if req != actual {
            return Err(format!(
                "dependency {:?} pins version {req:?} but the package from {} is \
                 version {actual:?} (only exact version pins are supported)",
                dep.name,
                dep.source.describe()
            ));
        }
    }
    Ok(())
}

/// The entry file of a dependency package. The entry must stay inside
/// the package directory (no `../` escapes, no escaping symlinks).
pub fn dependency_entry(dir: &Path, manifest: &Manifest, name: &str) -> Result<PathBuf, String> {
    let dir_abs = fs::canonicalize(dir)
        .map_err(|e| format!("dependency {name:?}: {}: {e}", dir.display()))?;
    let check_inside = |path: &Path, what: &str| -> Result<PathBuf, String> {
        let canon = fs::canonicalize(path)
            .map_err(|_| format!("dependency {name:?}: {what} does not exist"))?;
        if !canon.starts_with(&dir_abs) {
            return Err(format!(
                "dependency {name:?}: {what} escapes the package directory {} \
                 (path traversal is rejected)",
                dir_abs.display()
            ));
        }
        Ok(canon)
    };
    if let Some(entry) = &manifest.entry {
        let path = dir_abs.join(entry);
        if !path.is_file() {
            return Err(format!(
                "dependency {name:?}: entry {:?} from its pmd.toml does not exist at {}",
                entry,
                path.display()
            ));
        }
        return check_inside(&path, &format!("entry {entry:?}"));
    }
    for candidate in ["src/lib.pds", "lib.pds", "src/main.pds", "main.pds"] {
        let path = dir_abs.join(candidate);
        if path.is_file() {
            return check_inside(&path, &format!("entry {candidate:?}"));
        }
    }
    Err(format!(
        "dependency {name:?} at {} has no entry file \
         (set entry in its pmd.toml, or add src/lib.pds)",
        dir.display()
    ))
}

fn lockfile_of(root_abs: &Path, resolved: &[Resolved]) -> Lockfile {
    Lockfile {
        packages: resolved
            .iter()
            .map(|r| LockedPackage {
                name: r.name.clone(),
                version: r.version.clone(),
                path: relative_path(root_abs, &r.dir),
                source: r.source.clone(),
                checksum: r.checksum.clone(),
            })
            .collect(),
    }
}

/// Resolve the project's dependency graph into a lockfile (in
/// memory). Materialized git/registry copies under `.pmd/packages/`
/// are used as-is; a missing copy is fetched (git at the declared
/// rev, registry at the pinned version). Use `install_project` to
/// refresh copies and write `pmd.lock`.
pub fn resolve_project(root: &Path) -> Result<Lockfile, String> {
    let root_abs =
        fs::canonicalize(root).map_err(|e| format!("project directory {}: {e}", root.display()))?;
    let resolved = resolve_internal(root, ResolveMode::FetchMissing, HashMap::new())?;
    Ok(lockfile_of(&root_abs, &resolved))
}

/// Resolved packages with entry files, without fetching anything
/// (tooling: LSP completion/hover/definition). Git/registry packages
/// that are not installed yet make this an error; callers that only
/// want best-effort info can ignore it.
pub fn resolved_package_entries(root: &Path) -> Result<Vec<ResolvedPackageInfo>, String> {
    let resolved = resolve_internal(root, ResolveMode::NoFetch, HashMap::new())?;
    let mut out = Vec::new();
    for r in &resolved {
        out.push(ResolvedPackageInfo {
            name: r.name.clone(),
            version: r.version.clone(),
            dir: r.dir.clone(),
            entry: dependency_entry(&r.dir, &r.manifest, &r.name)?,
            source: r.source.clone(),
        });
    }
    Ok(out)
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

/// Verify `pmd.lock` against the current graph. Any difference —
/// missing/extra package, version, path, or source change, checksum
/// mismatch — is an error naming the package. Existing git/registry
/// copies are never refreshed here (tampering is reported); a missing
/// copy is re-fetched at exactly the locked commit/version and then
/// checksum-verified against the lock.
pub fn verify_lock(root: &Path) -> Result<Lockfile, String> {
    let locked = read_lock(root)?.ok_or_else(|| {
        format!(
            "no pmd.lock in {} (run `pmd install` first)",
            root.display()
        )
    })?;
    let root_abs =
        fs::canonicalize(root).map_err(|e| format!("project directory {}: {e}", root.display()))?;
    let hints: HashMap<String, LockedPackage> = locked
        .packages
        .iter()
        .map(|p| (p.name.clone(), p.clone()))
        .collect();
    let resolved = resolve_internal(root, ResolveMode::FetchMissing, hints)?;
    let fresh = lockfile_of(&root_abs, &resolved);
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
                if now.version != pkg.version || now.path != pkg.path || now.source != pkg.source {
                    return Err(format!(
                        "pmd.lock is out of date for dependency {:?}: locked {} from {} at {}, \
                         now {} from {} at {} (run `pmd install` to update the lockfile)",
                        pkg.name,
                        pkg.version,
                        pkg.source,
                        pkg.path,
                        now.version,
                        now.source,
                        now.path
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

/// `pmd install`: resolve (fetching/refreshing git and registry
/// copies under `.pmd/packages/`) and write `pmd.lock`. With
/// `locked`, verify the existing lockfile and write nothing.
pub fn install_project(root: &Path, locked: bool) -> Result<Lockfile, String> {
    if locked {
        return verify_lock(root);
    }
    let root_abs =
        fs::canonicalize(root).map_err(|e| format!("project directory {}: {e}", root.display()))?;
    let resolved = resolve_internal(root, ResolveMode::Install, HashMap::new())?;
    let lock = lockfile_of(&root_abs, &resolved);
    let path = root.join("pmd.lock");
    fs::write(&path, lock.render()).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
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
            let expanded =
                self.expand(&lib_source, &sub_allowed, &format!("dependency {name:?}"))?;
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
    let locked = read_lock(root)?;
    if locked.is_some() {
        verify_lock(root)?;
    }
    let root_abs =
        fs::canonicalize(root).map_err(|e| format!("project directory {}: {e}", root.display()))?;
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
    let hints: HashMap<String, LockedPackage> = locked
        .map(|lock| {
            lock.packages
                .into_iter()
                .map(|p| (p.name.clone(), p))
                .collect()
        })
        .unwrap_or_default();
    let resolved: HashMap<String, Resolved> =
        resolve_internal(root, ResolveMode::FetchMissing, hints)?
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
    let bytes = fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if path.extension().map(|e| e == "pd").unwrap_or(false) {
        return Program::decode(&bytes);
    }
    let text = String::from_utf8(bytes).map_err(|_| "source is not valid UTF-8".to_string())?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paths_become_canonical_file_urls() {
        for (path, url) in [
            (r"C:\Users\runner\gitlib", "file:///C:/Users/runner/gitlib"),
            (
                r"\\?\C:\Users\runner\gitlib",
                "file:///C:/Users/runner/gitlib",
            ),
            (r"C:\a b\lib", "file:///C:/a%20b/lib"),
            (r"\\?\UNC\server\share\lib", "file://server/share/lib"),
            (r"\\server\share\lib", "file://server/share/lib"),
            ("/srv/gitlib.git", "file:///srv/gitlib.git"),
            ("/srv/a b", "file:///srv/a%20b"),
        ] {
            assert_eq!(path_string_to_file_url(path), url, "path {path:?}");
        }
    }

    #[test]
    fn file_urls_decode_to_paths() {
        for (url, path) in [
            ("file:///C:/Users/runner/lib.pds", "C:/Users/runner/lib.pds"),
            ("file:///C:/a%20b/lib.pds", "C:/a b/lib.pds"),
            (r"file://C:\Users\runner\lib.pds", "C:/Users/runner/lib.pds"),
            (
                r"file://\\?\C:\Users\runner\lib.pds",
                "C:/Users/runner/lib.pds",
            ),
            ("file:/C:/x", "C:/x"),
            ("file://localhost/C:/x", "C:/x"),
            ("file://server/share/x", "//server/share/x"),
            ("file:///srv/lib.git", "/srv/lib.git"),
            ("file://localhost/srv/lib.git", "/srv/lib.git"),
        ] {
            assert_eq!(
                file_url_to_path_string(url).as_deref(),
                Some(path),
                "url {url:?}"
            );
        }
        assert_eq!(file_url_to_path_string("https://example.com/x"), None);
        assert_eq!(strip_verbatim_path(r"\\?\C:\x"), r"C:\x");
        assert_eq!(strip_verbatim_path(r"\\?\UNC\srv\share"), r"\\srv\share");
        assert_eq!(strip_verbatim_path("/srv/x"), "/srv/x");
    }

    #[test]
    fn git_file_urls_are_normalized_others_untouched() {
        for (url, want) in [
            (
                r"file://C:\Users\runner\gitlib",
                "file:///C:/Users/runner/gitlib",
            ),
            (
                r"file://\\?\C:\Users\runner\gitlib",
                "file:///C:/Users/runner/gitlib",
            ),
            (
                "file:///C:/Users/runner/gitlib",
                "file:///C:/Users/runner/gitlib",
            ),
            ("file:///srv/gitlib.git", "file:///srv/gitlib.git"),
            ("file:///srv/a%20b.git", "file:///srv/a%20b.git"),
            (
                "https://github.com/PMD-Lang/pmd.git",
                "https://github.com/PMD-Lang/pmd.git",
            ),
            (
                "git@github.com:PMD-Lang/pmd.git",
                "git@github.com:PMD-Lang/pmd.git",
            ),
        ] {
            assert_eq!(normalize_git_url(url), want, "url {url:?}");
        }
        // A manifest spelling the Windows form parses to the
        // canonical URL (so lock/marker/clone agree).
        let manifest = parse_manifest(
            "name = \"app\"\n\n[dependencies]\ngitlib = { git = \"file://C:\\\\Users\\\\runner\\\\gitlib\", rev = \"main\" }\n",
        )
        .unwrap();
        assert!(matches!(
            &manifest.dependencies[0].source,
            DepSource::Git { url, .. } if url == "file:///C:/Users/runner/gitlib"
        ));
    }
}
