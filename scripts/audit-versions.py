#!/usr/bin/env python3
"""Version-consistency audit.

Canonical version comes from Cargo.toml. Every old `1.0.N` token in
the scanned trees is classified; anything outside labelled history
fails with file:line.

Allowed (labelled history / internal provenance):
  - CHANGELOG files and changelog pages (incl. their meta list,
    which must lead with the canonical version)
  - per-version history lists/sections: version-history tables and
    bullets, "What's new" lists, "Recent releases", "Shipped in
    <old>" roadmap sections, "Pmd <old> - ..." release sections,
    History sections
  - benchmark measurement history: benchmark pages and
    benchmarks/RESULTS.md, whose numbers stay labelled with the
    version that produced them (never relabelled as current)
  - Rust source/test comments (internal provenance notes)

Failures (stale or unlabelled old-version claims):
  - status/notice boxes, meta descriptions (outside changelog),
    Now/Next roadmap prose, current-release claims, release links,
    install/download versions, citation/toolchain versions
  - provenance prose outside history: "introduced in <old>",
    "since <old>", "shipped in <old>", "added in <old>",
    "new in <old>", feature tags "(<old>)", "the <old> tools"
  - any other old token in prose/docs/search indexes/llms files

Usage:
  scripts/audit-versions.py [repo ...] [--github] [--classify]
  --github also checks public GitHub API descriptions + Latest tag.
  --classify prints per-category counts of allowed old tokens.
Exit 1 on any violation.
"""
import collections, json, os, re, sys, urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TEXT_EXT = {".md", ".html", ".txt", ".json", ".toml", ".cff", ".yml",
            ".yaml", ".sh", ".py", ".rs", ".pds", ".xml", ".js", ".css"}
SKIP_DIRS = {".git", "target", "dist", "node_modules", "__pycache__",
             "vendor"}
TOKEN = re.compile(r"1\.0\.(\d+)")

HISTORY_WORDS = re.compile(
    r"(?i)version history|recent releases|what'?s new|changelog|"
    r"history|historia|histoire|storia|geschichte|geschiedenis|"
    r"hist[oó]ria|история|历史|歴史|역사|lịch sử|"
    r"neu in|novedades|nouveaut|novit|nieuw|novidades|новое|"
    r"có gì mới|新功能|新機能|새로운|"
    r"performance \(|performance update|benchmark|"
    r"measured results")
# A heading that is itself a per-version history entry, e.g.
# "Pmd <old> - MCP: ..." or "Shipped in <old>" (any language: the
# old token is in the heading but not as a parenthetical feature
# tag at the end, which is provenance prose and fails).
FEATURE_TAG_HEADING = re.compile(r"\(\s*1\.0\.\d+[^)]*\)\s*$")
NOW_NEXT = re.compile(
    r"(?i)^(now|next|later|jetzt|ahora|maintenant|ora|nu|agora|"
    r"сейчас|далее|现在|接下来|現在|次|현재|다음|hiện tại|tiếp|"
    r"planned next|project status and roadmap)\b")
PROVENANCE = [
    r"(?i)\b(introduced|since|shipped|added|new|introduced in|"
    r"wurde|eingeführt|introdujo|introduite|introdotta|"
    r"geïntroduceerd|introduzido|представлена|giới thiệu|"
    r"導入|도입|引入)\b[^<]{0,40}{tok}",
    r"(?i){tok}[^<]{0,30}\b(shipped|introduced|added)\b",
    r"\(\s*{tok}\s*\)", r"\(\s*{tok}\s*[,;]",
    r"(?i)\bthe {tok} (tools?|addition|agent|proof|performance|"
    r"platform|cross-platform)",
    r"(?i)\bfrom {tok}\b",
]
CURRENT_CLAIMS = [
    r'class="notice"[^<]{0,300}{tok}',
    r'<meta[^>]+content="[^"]*{tok}',
    r'softwareVersion[^"]*"{tok}"|"version"\s*:\s*"{tok}"',
    r'releases/(tag|download)/v{tok}',
    r'(?i)release v{tok}\b',
    r'(?i)current (release|version|CLI)[^<]{0,40}{tok}',
    r'(?i){tok}[^<]{0,30}is the current|is the current[^<]{0,30}{tok}',
    r'(?i)latest release[^<]{0,40}{tok}|available now[^<]{0,60}{tok}',
    r'Pmd {tok} (is|packages|package|uses|ships|is available)',
    r'Pmd Web {tok} is',
    r'(?i)(install|download) Pmd {tok}|PMD_VERSION={tok}|'
    r'VERSION=\$\{{PMD_VERSION:-{tok}\}}|image: pmd:{tok}',
    r'ver-pill[^>]*>v{tok}|release-pill[^>]*>v{tok}',
    r'(?i)toolchain version {tok}|version = "{tok}"|'
    r'version {tok}, https|note = \{{[^}}]*version {tok}',
    r'--version[^<]{0,60}\({tok}\)|# pmd {tok}\b',
    r'content="Pmd {tok}(?![\d.])',
    r'"description"\s*:\s*"[^"]*{tok}',
    r'pmd[-_]{tok}[-_]|pmd_{tok}_',
    r'\(current: {tok}\)|CLI \({tok}\)',
    r'Older than {tok} \| No|\| {tok} \| Yes \|',
]
HISTORY_LINE = [
    r"^\s*\|[^|]*{tok}[^|]*\|", r"<li>\s*{tok}\s*[:—-]",
    r"^\s*-\s+\*\*{tok}\*\*", r"^\s*-\s+{tok}\s*[:—-]",
    r"^##\s*\[{tok}\]", r"^\s*-\s+{tok}\s*/",
    r"<strong>Pmd {tok} ", r"\*\*Pmd {tok} —", r"^Pmd {tok} —",
    r"Shipped in {tok}:", r'changelog:[^"]*1\.0\.25;[^"]*{tok}',
]


def headings(text):
    """(offset, heading_text) for HTML h1-h3 and Markdown headings."""
    out = []
    for m in re.finditer(r"<h[123][^>]*>(.*?)</h[123]>", text, re.S):
        out.append((m.start(), re.sub(r"<[^>]+>", " ", m.group(1)).strip()))
    for m in re.finditer(r"^#{1,3}\s+(.*)$", text, re.M):
        out.append((m.start(), m.group(1).strip()))
    return sorted(out)


def segment_heading(heads, pos):
    cur = ""
    for off, h in heads:
        if off > pos:
            break
        cur = h
    return cur


def is_history_heading(h, canon):
    if not h:
        return False
    if NOW_NEXT.search(h):
        return False
    if HISTORY_WORDS.search(h):
        return True
    olds = [t for t in TOKEN.findall(h)]
    if olds and not FEATURE_TAG_HEADING.search(h):
        # per-version entry heading ("Pmd <old> - ...",
        # "Shipped in <old>" in any language)
        return True
    return False


def classify(path, text, pos, token, canon, heads):
    """Return category string if allowed, else None (violation)."""
    base = os.path.basename(path)
    line_start = text.rfind("\n", 0, pos) + 1
    line_end = text.find("\n", pos)
    line = text[line_start:line_end if line_end >= 0 else len(text)]
    window = text[max(0, pos - 320):pos + 320]
    tok = re.escape(token)
    is_changelog = base.startswith("CHANGELOG") or "/changelog/" in path
    # Meta descriptions: old versions fail outside the changelog
    # page, whose meta is a history list that must lead with canon.
    for meta in re.finditer(r'<meta[^>]+content="([^"]*)"', text):
        if meta.start(1) <= pos < meta.end(1):
            first_old = re.search(r"1\.0\.(?!25\b)\d+", meta.group(1))
            if is_changelog and 0 <= meta.group(1).find(canon) and \
                    first_old and meta.group(1).find(canon) < first_old.start():
                return "changelog-meta"
            return None
    if is_changelog:
        return "changelog"
    if "/benchmark/" in path or path.endswith("benchmarks/RESULTS.md"):
        return "benchmark-history"
    heading = segment_heading(heads, pos)
    # Status boxes and Now/Next prose: never history.
    if re.search(r'class="notice"[^<]{0,300}' + tok, window):
        return None
    if NOW_NEXT.search(heading or ""):
        return None
    if is_history_heading(heading, canon):
        return "version-history"
    for pat in CURRENT_CLAIMS:
        if re.search(pat.replace("{tok}", tok), window):
            return None
    if re.search(r"\*\*Pmd 1\.0\.\d+ —", line) or \
            re.search(r"Shipped in 1\.0\.\d+:", line):
        return "version-history"  # bold-card / shipped list entry
    for pat in HISTORY_LINE:
        if re.search(pat.replace("{tok}", tok), line):
            return "version-history"
    # Rust comments: internal provenance.
    if path.endswith(".rs"):
        before = line[:pos - line_start]
        if "//" in before:
            return "code-comment"
        if "/tests/" in path:
            return "test-fixture"
        return None
    for pat in PROVENANCE:
        if re.search(pat.replace("{tok}", tok), window):
            return None
    return None


def canonical():
    with open(os.path.join(ROOT, "Cargo.toml")) as f:
        m = re.search(r'^version = "([^"]+)"', f.read(), re.M)
    return m.group(1)


def scan(repo, canon):
    violations, counts = [], collections.Counter()
    for dirpath, dirnames, filenames in os.walk(repo):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        for name in filenames:
            if os.path.splitext(name)[1] not in TEXT_EXT:
                continue
            path = os.path.join(dirpath, name)
            if os.path.abspath(path) == os.path.abspath(__file__):
                continue
            try:
                with open(path, encoding="utf-8") as f:
                    text = f.read()
            except (UnicodeDecodeError, OSError):
                continue
            heads = headings(text)
            for m in TOKEN.finditer(text):
                token = m.group(0)
                if token == canon:
                    continue
                cat = classify(path, text, m.start(), token, canon, heads)
                if cat:
                    counts[cat] += 1
                else:
                    line_no = text.count("\n", 0, m.start()) + 1
                    ls = text.rfind("\n", 0, m.start()) + 1
                    le = text.find("\n", m.start())
                    snippet = text[ls:le if le >= 0 else len(text)].strip()
                    # show context around the token, not line start
                    rel = m.start() - ls
                    snippet = snippet[max(0, rel - 90):rel + 90]
                    violations.append(
                        f"{path}:{line_no}: old version {token} outside "
                        f"labelled history (canonical {canon}): {snippet}")
    return violations, counts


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
    except Exception as e:
        problems.append(f"github check failed: {e}")
    return problems


def main(argv):
    canon = canonical()
    repos = [a for a in argv if not a.startswith("--")] or [ROOT]
    violations, counts = [], collections.Counter()
    for repo in repos:
        v, c = scan(os.path.abspath(repo), canon)
        violations += v
        counts += c
    if "--github" in argv:
        violations += github_check(canon)
    if "--classify" in argv:
        print("allowed old-version tokens by category:")
        for cat, n in sorted(counts.items()):
            print(f"  {cat}: {n}")
    if violations:
        print(f"version audit FAILED (canonical {canon}), "
              f"{len(violations)} violation(s) outside labelled history:")
        for v in violations:
            print(" ", v)
        return 1
    print(f"version audit OK: canonical {canon}, {len(repos)} repo(s), "
          f"0 old-version tokens outside labelled history "
          f"({sum(counts.values())} allowed in history/comments)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
