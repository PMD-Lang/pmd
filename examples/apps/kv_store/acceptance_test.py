#!/usr/bin/env python3
"""kv_store acceptance: run interpreter + native (host arch), check
stdout exactly and verify the database file independently with
Python's sqlite3 (rollback invisibility, upsert version bump)."""
import json, os, sqlite3, subprocess, sys, tempfile

ROOT = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(ROOT, "..", "..", ".."))
PMD = os.environ.get("PMD_BIN") or os.path.join(REPO, "target", "release", "pmd")

EXPECTED_STDOUT = (
    '[{"key":"alpha","value":"one-updated","version":2},'
    '{"key":"beta","value":"two","version":1}]\n'
    '[{"n":2}]\ntrue\n'
)
# Second run on the same DB: alpha upserts twice per run (v2 -> v4),
# beta once (v1 -> v2).
EXPECTED_SECOND = (EXPECTED_STDOUT.replace('"version":2', '"version":4')
                   .replace('"version":1', '"version":2'))

def check(label, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + label + (f" {detail}" if detail and not cond else ""))
    return 0 if cond else 1

def run_once(argv, cwd):
    return subprocess.run(argv, cwd=cwd, capture_output=True, text=True)

def main():
    fails = 0
    with tempfile.TemporaryDirectory() as td:
        src = os.path.join(ROOT, "kv_store.pds")
        r = run_once([PMD, "run", src], td)
        fails += check("interpreter rc", r.returncode == 0, r.stderr)
        fails += check("interpreter stdout", r.stdout == EXPECTED_STDOUT, repr(r.stdout))
        r2 = run_once([PMD, "run", src], td)
        fails += check("interpreter second run upsert", r2.stdout == EXPECTED_SECOND, repr(r2.stdout))
        db = sqlite3.connect(os.path.join(td, "kv.db"))
        rows = db.execute("SELECT key, value, version FROM kv ORDER BY key").fetchall()
        fails += check("db rows independent", rows == [("alpha", "one-updated", 4), ("beta", "two", 2)], repr(rows))
        fails += check("rollback invisible", db.execute(
            "SELECT COUNT(*) FROM kv WHERE key='gamma'").fetchone()[0] == 0)
        db.close()
        # Config-file db path.
        with open(os.path.join(td, "kv_store.config.json"), "w") as f:
            json.dump({"db": "custom.db"}, f)
        r3 = run_once([PMD, "run", src], td)
        fails += check("config db path", r3.stdout == EXPECTED_STDOUT
                       and os.path.isfile(os.path.join(td, "custom.db")), repr(r3.stdout))
        os.remove(os.path.join(td, "kv_store.config.json"))
        # Native binary for the host architecture, fresh DB.
        arch = os.uname().machine
        target = {"x86_64": "x86_64", "aarch64": "aarch64"}.get(arch)
        if target:
            native = os.path.join(td, "kv_native")
            b = run_once([PMD, "build", src, "--target", target, "-o", native], td)
            fails += check("native build", b.returncode == 0, b.stderr)
            nd = os.path.join(td, "native_run"); os.mkdir(nd)
            rn = run_once([native], nd)
            fails += check("native stdout", rn.returncode == 0 and rn.stdout == EXPECTED_STDOUT,
                           f"rc={rn.returncode} {rn.stdout!r} {rn.stderr!r}")
    print("kv_store acceptance:", "ALL PASS" if fails == 0 else f"{fails} FAIL")
    return 1 if fails else 0

if __name__ == "__main__":
    sys.exit(main())
