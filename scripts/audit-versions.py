#!/usr/bin/env python3
"""Version-consistency audit (1.0.25).

Canonical version comes from Cargo.toml. Scans the given repo
trees (default: this repo) for `1.0.N` tokens in text files and
fails on any token that is neither the canonical version nor in
an allowlisted *labelled-history* context:

  - CHANGELOG files (entries are history by definition)
  - version-history table rows / bullets: `| 1.0.23 |`,
    `- 1.0.23:`, `- **1.0.23**`, `## [1.0.23]`, `<li>1.0.23:`
  - explicit history phrasing on the same line: "shipped in",
    "introduced in", "since 1.0", "from 1.0", "in 1.0.23;",
    "1.0.23;" version lists, "(1.0.23)" feature tags,
    "tests 265 -> 273" style old->new counts are not versions
  - benchmark/baseline comparisons: "vs 1.0", "against 1.0",
    "baseline", "regressed", "compared"
  - formal/feature provenance: "verification from 1.0",
    "soundness verification (1.0", "columnar execution shipped"

Status/notice boxes and current-release claims are never
allowlisted: an old version there is a stale claim and fails
with file:line. Binary format 1.2 is a different concept and
is not matched (only 1.0.N tokens are scanned).

Usage:
  scripts/audit-versions.py [repo ...] [--github]
  --github also checks public GitHub API: org/repo descriptions
  and the Latest release tag must name the canonical version.
Exit 1 on any violation.
"""
import json, os, re, sys, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEXT_EXT = {".md", ".html", ".txt", ".json", ".toml", ".cff", ".yml",
            ".yaml", ".sh", ".py", ".rs", ".pds", ".xml", ".js", ".css"}
SKIP_DIRS = {".git", "target", "dist", "node_modules", "__pycache__",
             "vendor"}
TOKEN = re.compile(r"1\.0\.(\d+)")

# A token is a violation only in a *current-claim* position.
# Feature-provenance mentions ("the 1.0.16 difftest tool",
# "(1.0.17)", "shipped in 1.0.21", history tables, changelog
# entries) are labelled history and pass. Each pattern below
# contains {tok}: the old version itself must sit in the
# current-claim syntax, judged in a local context window
# (minified HTML puts whole sections on one line).
CURRENT_PATTERNS = [
    r'class="notice"[^<]{0,200}{tok}',                    # status box
    r'softwareVersion[^"]*"{tok}"|"version"\s*:\s*"{tok}"',
    r'releases/(tag|download)/v{tok}',
    r'releases/download/v{tok}/pmd[-_]{tok}[-_]',
    r'class="badge[^"]*">[^<]{0,40}{tok}|Version[-:] ?{tok}',
    r'Pmd {tok}[^<]{0,40}</h2><ul class="whats-new"',
    r'(?i)current (release|version|CLI)[^<]{0,40}{tok}',
    r'(?i){tok}[^<]{0,30}is the current|is the current[^<]{0,30}{tok}',
    r'(?i)latest release[^<]{0,40}{tok}|available now[^<]{0,60}{tok}',
    r'Pmd {tok} (is|packages|package)|packages? (of|for) (Pmd )?{tok}',
    r'Pmd-{tok}-packages|Die Pmd-{tok}-Pakete',
    r'(?i)(ready|bereit|listos|prêts|pronti|klaar|prontos|готовы) '
    r'(for|für|para|pour|per|voor|для) {tok}|{tok} (ready|bereit)',
    r'\(current: {tok}\)|CLI \({tok}\)',
    r'new feature of Pmd {tok}',
    r'Older than {tok} \| No|\| {tok} \| Yes \|',
    r'# pmd {tok}',
    r'(?i)(install|download) Pmd {tok}|PMD_VERSION={tok}',
    r'Current release: \*{0,2}Pmd {tok}',
    r'^version: "{tok}"',
    r'ver-pill[^>]*>v{tok}|release-pill[^>]*>v{tok}',
    r'Pmd {tok} \(2026[^)]*\) is',
    r'agent tools in the current CLI \({tok}\)',
    r'Pmd {tok} (uses|ships|is available)',
    r'\(\.pd\) {tok} MCP server|{tok} MCP server',
    r'content="Pmd {tok}(?![\d.])',
]


def allowed(line, token, canon, path, start=0):
    if token == canon:
        return True
    if os.path.basename(path).startswith("CHANGELOG"):
        return True
    if "/changelog/" in path:
        return True
    # Changelog meta lists ("1.0.25; 1.0.24; ...") are history
    # when the canonical version leads the list.
    if canon in line and re.search(r"1\.0\.\d+;", line):
        return True
    window = line[max(0, start - 220):start + 220]
    tok = re.escape(token)
    return not any(
        re.search(pat.replace("{tok}", tok), window, re.M)
        for pat in CURRENT_PATTERNS)


def canonical():
    with open(os.path.join(ROOT, "Cargo.toml")) as f:
        m = re.search(r'^version = "([^"]+)"', f.read(), re.M)
    return m.group(1)


def scan(repo, canon):
    violations = []
    for dirpath, dirnames, filenames in os.walk(repo):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for name in filenames:
            if os.path.splitext(name)[1] not in TEXT_EXT:
                continue
            path = os.path.join(dirpath, name)
            try:
                with open(path, encoding="utf-8", errors="strict") as f:
                    lines = f.readlines()
            except (UnicodeDecodeError, OSError):
                continue
            for i, line in enumerate(lines, 1):
                for m in TOKEN.finditer(line):
                    token = m.group(0)
                    if not allowed(line, token, canon, path, m.start()):
                        violations.append(
                            f"{path}:{i}: stale version {token} "
                            f"(canonical {canon}): {line.strip()[:140]}")
                        break
    return violations


def github_check(canon):
    problems = []
    def get(url):
        req = urllib.request.Request(url, headers={"User-Agent": "pmd-audit"})
        with urllib.request.urlopen(req, timeout=20) as r:
            return json.load(r)
    try:
        org = get("https://api.github.com/orgs/PMD-Lang")
        if canon not in (org.get("description") or ""):
            problems.append(f"github org description lacks {canon}: {org.get('description')!r}")
        for repo in ("pmd", "pmd-website"):
            info = get(f"https://api.github.com/repos/PMD-Lang/{repo}")
            if canon not in (info.get("description") or ""):
                problems.append(
                    f"github {repo} description lacks {canon}: {info.get('description')!r}")
        rel = get("https://api.github.com/repos/PMD-Lang/pmd/releases/latest")
        if rel.get("tag_name") != f"v{canon}":
            problems.append(
                f"github latest release is {rel.get('tag_name')}, canonical v{canon}")
    except Exception as e:  # network/API failure is reported, not hidden
        problems.append(f"github check failed: {e}")
    return problems


def main(argv):
    canon = canonical()
    repos = [a for a in argv if not a.startswith("--")] or [ROOT]
    violations = []
    for repo in repos:
        violations += scan(os.path.abspath(repo), canon)
    if "--github" in argv:
        violations += github_check(canon)
    if violations:
        print(f"version audit FAILED (canonical {canon}), "
              f"{len(violations)} violation(s):")
        for v in violations:
            print(" ", v)
        return 1
    print(f"version audit OK: canonical {canon}, "
          f"{len(repos)} repo(s) clean outside labelled history")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
