#!/usr/bin/env python3
"""Acceptance tests for the Pmd data-pipeline / analysis-tools app.

Usage:  python3 acceptance.py [path-to-pmd]     (or set PMD_BIN)
Default binary: $PMD_BIN or the repo target/release/pmd

Everything generated (JSON rows, SQLite db, certs, proofs, native
binaries) goes to a temp dir inside this folder and is removed after.
Exit 0 iff every check passes. Timings are wall-clock medians of the
whole CLI invocation (process start + conversion + query); the
columnar CLI exposes no conversion/query split, so none is claimed.
"""
import json, os, shutil, sqlite3, statistics, subprocess, sys, tempfile, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
PMD = sys.argv[1] if len(sys.argv) > 1 else os.environ.get(
    "PMD_BIN", str(HERE.parents[2] / "target" / "release" / "pmd"))

RESULTS = []          # (name, ok, detail)
TIMINGS = {}          # label -> median ms

def check(name, ok, detail=""):
    RESULTS.append((name, bool(ok), str(detail)))
    print(f"{'PASS' if ok else 'FAIL'}  {name}" + (f"  [{detail}]" if detail else ""))

def run(args, env=None, timeout=300):
    e = dict(os.environ); e.update(env or {})
    t0 = time.perf_counter()
    p = subprocess.run([PMD] + [str(a) for a in args],
                       capture_output=True, text=True, env=e, timeout=timeout)
    return p, (time.perf_counter() - t0) * 1000

def run_bin(path, env=None):
    e = dict(os.environ); e.update(env or {})
    t0 = time.perf_counter()
    p = subprocess.run([str(path)], capture_output=True, text=True, env=e, timeout=300)
    return p, (time.perf_counter() - t0) * 1000

def median_ms(fn, reps=5):
    return statistics.median(fn()[1] for _ in range(reps))

def jout(p):
    return json.loads(p.stdout)

# ---------- Python oracles (exact arithmetic) ----------
N = 262144
SORTED = [str(sum(x for x in range(N) if x > 200000)),
          str(sum(1 for x in range(N) if x > 250000)),
          str(int(sum(x + 1.5 for x in range(N) if x > 199999)))]
RAND = [i % 1000 for i in range(N)]
RANDOM = [str(sum(x for x in RAND if x > 990)),
          str(sum(1 for x in RAND if x > 995)),
          str(int(sum(x + 1.5 for x in RAND if x > 990)))]
OWN = [str(sum(x + 10 for x in range(65536) if x + 10 > 65000)),
       str(sum(range(65536))),
       str(sum(1 for x in range(65536) if x + 10 > 65500))]

def lines(p):
    return p.stdout.strip().splitlines()

def main():
    work = Path(tempfile.mkdtemp(prefix=".work-", dir=HERE))
    try:
        apps = {"pipeline_sorted.pds": SORTED, "pipeline_random.pds": RANDOM,
                "ownership_pipeline.pds": OWN, "formal_core.pds": ["85", "true"]}
        base = {}
        for f, oracle in apps.items():
            p, _ = run(["check", HERE / f])
            check(f"check {f}", p.returncode == 0, p.stdout.strip())
            p, _ = run(["run", HERE / f])
            base[f] = p.stdout
            check(f"run {f} == Python oracle", p.returncode == 0 and lines(p) == oracle,
                  " ".join(lines(p)))

        # ---- (1) ZoneMap / fusion / schedule: bit-identical stdout ----
        for f in ("pipeline_sorted.pds", "pipeline_random.pds", "ownership_pipeline.pds"):
            variants = [
                ("PMD_ZONEMAP=off", ["run", HERE / f], {"PMD_ZONEMAP": "off"}),
                ("PMD_ZONEMAP=on", ["run", HERE / f], {"PMD_ZONEMAP": "on"}),
                ("--schedule fusion=off", ["run", HERE / f, "--schedule", "fusion=off"], None),
                ("--schedule fusion=on,width=2", ["run", HERE / f, "--schedule", "fusion=on,width=2"], None),
                ("--schedule chunk=1024,workers=4", ["run", HERE / f, "--schedule", "chunk=1024,workers=4"], None),
                ("--no-schedule", ["run", HERE / f, "--no-schedule"], None),
                ("PMD_SCHEDULE=fusion=off", ["run", HERE / f], {"PMD_SCHEDULE": "fusion=off"}),
            ]
            for label, args, env in variants:
                p, _ = run(args, env)
                check(f"{f} {label} bit-identical",
                      p.returncode == 0 and p.stdout == base[f])

        # zonemap static evidence
        p, _ = run(["zonemap", HERE / "pipeline_sorted.pds", "--json"])
        z = jout(p)["zonemap"]; buf = z["buffers"][0]
        check("zonemap sorted: 256 blocks, sites>=2, block0=[0,1023]",
              len(buf["blocks"]) == 256 and len(z["sites"]) >= 2
              and buf["blocks"][0]["min"] == 0 and buf["blocks"][0]["max"] == 1023
              and buf["blocks"][-1]["max"] == N - 1,
              f"sites={[(s['kind'], s['predicate']) for s in z['sites']]}")
        p, _ = run(["zonemap", HERE / "pipeline_random.pds", "--json"])
        zr = jout(p)["zonemap"]["buffers"][0]
        check("zonemap random: every block spans ~full range (nothing prunable)",
              all(b["min"] <= 24 and b["max"] >= 975 for b in zr["blocks"]),
              f"block0=[{zr['blocks'][0]['min']},{zr['blocks'][0]['max']}]")
        p, _ = run(["zonemap", HERE / "ownership_pipeline.pds", "--json"])
        zo = jout(p)["zonemap"]
        check("zonemap ownership: owned buffer + prunable sites",
              zo["buffers"][0]["owned"] is True and len(zo["sites"]) >= 1,
              f"sites={len(zo['sites'])}")

        # A derived-vector filter-reduce AFTER a ZoneMap pattern
        # must not drop the earlier site from `pmd zonemap`
        # (regression: detection once treated constant-pool
        # indices as frame references; fixed in 1.0.24).
        repro = work / "zonemap_site_drop.pds"
        repro.write_text(
            "cap stdio\narena a f64 262144 gen seq\n%v = load_arena a\n"
            "%t1 = const_f64 200000\n%m1 = cmp_gt_f %v %t1\n"
            "%s1 = select_zero %m1 %v\n%r1 = reduce_sum %s1\n"
            "%two = const_f64 2\n%t3 = const_f64 400000\n"
            "%a = mul_f %v %two\n%m3 = cmp_gt_f %a %t3\n"
            "%s3 = select_zero %m3 %a\n%r3 = reduce_sum %s3\n"
            "%p1 = print_f %r1\n%p3 = print_f %r3\n")
        p, _ = run(["zonemap", repro, "--json"])
        sites = jout(p)["zonemap"]["sites"]
        p2, _ = run(["run", repro])
        check("zonemap site survives later derived filter-reduce",
              len(sites) == 1 and sites[0]["kind"] == "filter_reduce_sum"
              and lines(p2) == [SORTED[0], str(2 * int(SORTED[0]))],
              f"sites={sites}")

        # ---- (2) columnar over program arenas ----
        def columnar(src, where, agg, env=None, extra=()):
            p, ms = run(["columnar", src, "--where", where, "--agg", agg, "--json", *extra], env)
            assert p.returncode == 0, p.stderr
            return jout(p)["columnar"]["queries"][0], ms
        q, _ = columnar(HERE / "pipeline_sorted.pds", "a0>200000", "sum:a0")
        check("columnar sorted arena == oracle, blocks skipped",
              q["result"] == int(SORTED[0]) and q["stats"]["blocksSkipped"] == 195,
              f"skipped={q['stats']['blocksSkipped']}/{q['stats']['blocksTotal']} scanned={q['stats']['rowsScanned']}")
        q2, _ = columnar(HERE / "pipeline_sorted.pds", "a0>200000", "sum:a0",
                         env={"PMD_COLUMNAR": "off"})
        check("columnar sorted PMD_COLUMNAR=off row-fallback identical",
              q2["result"] == q["result"] and q2["path"] == "row-fallback")
        q3, _ = columnar(HERE / "pipeline_sorted.pds", "a0>200000", "sum:a0",
                         extra=("--no-zonemap",))
        check("columnar sorted --no-zonemap identical, 0 skipped",
              q3["result"] == q["result"] and q3["stats"]["blocksSkipped"] == 0)
        q, _ = columnar(HERE / "pipeline_random.pds", "a0>990", "sum:a0")
        check("columnar random arena == oracle, 0 blocks skipped",
              q["result"] == int(RANDOM[0]) and q["stats"]["blocksSkipped"] == 0,
              f"scanned={q['stats']['rowsScanned']}")

        # ---- (2) columnar over generated JSON / SQLite-shaped rows ----
        # 100k rows via a real SQLite db, dumped in sqlite_query shape.
        cats = ["alpha", "beta", "gamma", "delta"]
        db = work / "rows.db"
        con = sqlite3.connect(db)
        con.execute("CREATE TABLE t(id INTEGER, amount REAL, qty INTEGER,"
                    " category TEXT, active INTEGER, score REAL)")
        rows100k = [(i, i * 0.25, i % 97, cats[i % 4], i % 3 != 0,
                     None if i % 997 == 0 else (i % 1000) * 0.5)
                    for i in range(100_000)]
        con.executemany("INSERT INTO t VALUES (?,?,?,?,?,?)", rows100k)
        con.commit()
        cur = con.execute("SELECT id, amount, qty, category, active, score FROM t ORDER BY id")
        cols = [d[0] for d in cur.description]
        shaped = [dict(zip(cols, r)) for r in cur.fetchall()]
        con.close()
        for r in shaped:
            r["active"] = bool(r["active"])
        f100 = work / "rows100k.json"; f100.write_text(json.dumps(shaped))

        def oracle(rows, pred, agg_col=None, agg="sum"):
            sel = [r for r in rows if pred(r)]
            if agg == "count":
                return len(sel), len(sel)
            vals = [r[agg_col] for r in sel if r[agg_col] is not None]
            if agg == "sum": return sum(vals), len(sel)
            if agg == "avg": return sum(vals) / len(vals), len(sel)
            if agg == "min": return min(vals), len(sel)
            if agg == "max": return max(vals), len(sel)

        queries100k = [
            ("amount>24000", "sum:amount", lambda r: r["amount"] > 24000, "amount", "sum"),
            ("category=beta", "sum:qty", lambda r: r["category"] == "beta", "qty", "sum"),
            ("active=true", "avg:score", lambda r: r["active"], "score", "avg"),
            ("qty>90", "count", lambda r: r["qty"] > 90, None, "count"),
            ("amount<100", "max:amount", lambda r: r["amount"] < 100, "amount", "max"),
        ]
        for where, agg, pred, col, kind in queries100k:
            exp, matched = oracle(shaped, pred, col, kind)
            q, _ = columnar(f100, where, agg)
            qoff, _ = columnar(f100, where, agg, env={"PMD_COLUMNAR": "off"})
            ok = (abs(q["result"] - exp) <= 1e-9 * max(1, abs(exp))
                  and q["stats"]["rowsMatched"] == matched
                  and qoff["result"] == q["result"] and qoff["path"] == "row-fallback")
            check(f"columnar 100k sqlite-shaped {where} {agg} == oracle == row-fallback",
                  ok, f"result={q['result']} oracle={exp} matched={matched} "
                      f"skipped={q['stats']['blocksSkipped']}/{q['stats']['blocksTotal']}")

        # 1M rows as compact JSON {"a": i} (sorted ascending).
        # Rich 1M-row JSON cannot be used: the JSON parser rejects
        # input over ~16 MiB (measured: 15.96 MB ok, 18.19 MB rejected),
        # so 1M rows only fit with a one-column compact shape.
        f1m = work / "rows1m.json"
        exp_sum = sum(i for i in range(1_000_000) if i > 960000)
        exp_cnt = sum(1 for i in range(1_000_000) if i > 960000)
        with open(f1m, "w") as fh:
            fh.write("[")
            for i in range(1_000_000):
                fh.write(("," if i else "") + '{"a":%d}' % i)
            fh.write("]")
        q, _ = columnar(f1m, "a>960000", "sum:a")
        check("columnar 1M compact JSON a>960000 sum == oracle, blocks skipped",
              q["result"] == exp_sum and q["stats"]["rowsMatched"] == exp_cnt
              and q["stats"]["blocksSkipped"] > 900,
              f"result={q['result']} fileMB={f1m.stat().st_size/1e6:.1f} "
              f"skipped={q['stats']['blocksSkipped']}/{q['stats']['blocksTotal']} "
              f"scanned={q['stats']['rowsScanned']}")
        qoff, _ = columnar(f1m, "a>960000", "sum:a", env={"PMD_COLUMNAR": "off"})
        check("columnar 1M PMD_COLUMNAR=off identical",
              qoff["result"] == exp_sum and qoff["path"] == "row-fallback")
        # Oversized JSON (>16 MiB) is rejected, not truncated.
        fbig = work / "toobig.json"
        with open(fbig, "w") as fh:
            fh.write("[")
            for i in range(900_000):
                fh.write(("," if i else "") + '{"amount":%s}' % (i * 0.25))
            fh.write("]")
        p, _ = run(["columnar", fbig, "--where", "amount>1",
                    "--agg", "sum:amount", "--json"])
        check("columnar rejects JSON over size limit (~16 MiB)",
              p.returncode != 0 and "size limit" in (p.stdout + p.stderr),
              f"fileMB={fbig.stat().st_size/1e6:.1f} err={(p.stdout+p.stderr).strip()[:80]}")
        # 1M via program arena (no JSON size cap on this path).
        arena1m = work / "arena1m.pds"
        arena1m.write_text(
            "cap stdio\nschedule chunk 8192 workers 2\n"
            "arena a f64 1000000 gen seq\n%v = load_arena a\n"
            "%t = const_f64 960000\n%m = cmp_gt_f %v %t\n"
            "%s = select_zero %m %v\n%r = reduce_sum %s\n%p = print_f %r\n")
        q, _ = columnar(arena1m, "a0>960000", "sum:a0")
        p, _ = run(["run", arena1m])
        check("columnar 1M arena == oracle == interpreter run",
              q["result"] == exp_sum and lines(p) == [str(exp_sum)]
              and q["stats"]["blocksSkipped"] > 900,
              f"skipped={q['stats']['blocksSkipped']}/{q['stats']['blocksTotal']}")
        TIMINGS["columnar 1M JSON (convert+query, zonemap)"] = median_ms(
            lambda: run(["columnar", f1m, "--where", "a>960000",
                         "--agg", "sum:a", "--json"]), 3)
        TIMINGS["columnar 1M JSON PMD_COLUMNAR=off (row fallback)"] = median_ms(
            lambda: run(["columnar", f1m, "--where", "a>960000",
                         "--agg", "sum:a", "--json"],
                        {"PMD_COLUMNAR": "off"}), 3)
        TIMINGS["columnar 1M JSON --no-zonemap"] = median_ms(
            lambda: run(["columnar", f1m, "--where", "a>960000",
                         "--agg", "sum:a", "--json", "--no-zonemap"]), 3)
        TIMINGS["columnar 1M arena (convert+query)"] = median_ms(
            lambda: run(["columnar", arena1m, "--where", "a0>960000",
                         "--agg", "sum:a0", "--json"]), 3)
        TIMINGS["columnar 100k rich JSON (convert+query)"] = median_ms(
            lambda: run(["columnar", f100, "--where", "amount>24000",
                         "--agg", "sum:amount", "--json"]), 3)

        # ---- (3) autotune: deterministic + off, really run ----
        p, _ = run(["autotune", "--deterministic", "--sizes", "4096,65536",
                    "--budget-ms", "5000", "--no-cache",
                    "--cache-dir", work / "tune-cache", "--json"])
        at = jout(p)
        check("autotune --deterministic: winners verified vs oracle",
              p.returncode == 0 and at["deterministic"] is True
              and all(s["best"] and s["best"]["verified"] for s in at["sizes"])
              and all(c["verified"] for s in at["sizes"] for c in s["candidates"]),
              "; ".join(f"{s['size']}: best={s['best']['schedule'] or 'baseline'} "
                        f"speedup={s['speedupVsBaseline']:.2f}x breakEven={s['breakEvenRuns']}"
                        for s in at["sizes"]) + f" tuningMs={at['tuningMs']:.1f}")
        p, _ = run(["autotune", "--off", "--sizes", "4096,65536", "--json"])
        at = jout(p)
        check("autotune --off: no candidates, speedup 1, baseline measured",
              p.returncode == 0 and at["off"] is True
              and all(s["best"] is None and s["candidates"] == []
                      and s["speedupVsBaseline"] == 1 and s["baselineMedianMs"] > 0
                      for s in at["sizes"]))

        # ---- (4) certify / verify-cert + tamper rejection ----
        for f, formal_status in (("pipeline_sorted.pds", "not_in_core_fragment"),
                                 ("formal_core.pds", "proven_core")):
            cert = work / (f + ".cert.json")
            p, _ = run(["certify", HERE / f, "--out", cert, "--json"])
            c = json.loads(cert.read_text())
            p2, _ = run(["verify-cert", HERE / f, cert, "--json"])
            check(f"certify+verify-cert {f} (formalEvidence={formal_status})",
                  p.returncode == 0 and p2.returncode == 0
                  and c["formalEvidence"]["status"] == formal_status
                  and "boundsEvidence" in c and c["pmdVersion"] == "1.0.24")
            bad = json.loads(cert.read_text()); bad["frames"] += 1
            badf = work / (f + ".bad.cert.json"); badf.write_text(json.dumps(bad))
            p3, _ = run(["verify-cert", HERE / f, badf, "--json"])
            check(f"verify-cert rejects tampered cert {f}", p3.returncode == 1,
                  (p3.stdout + p3.stderr).strip()[:160])
            bad2 = json.loads(cert.read_text())
            bad2["capabilitiesDeclared"] = ["stdio", "ffi"]
            badf2 = work / (f + ".bad2.cert.json"); badf2.write_text(json.dumps(bad2))
            p4, _ = run(["verify-cert", HERE / f, badf2, "--json"])
            check(f"verify-cert rejects capability-inflated cert {f}", p4.returncode == 1)

        # ---- (4) formal proof + forged proof rejection ----
        proof = work / "formal.proof.json"
        p, _ = run(["formal", HERE / "formal_core.pds", "--proof-out", proof,
                    "--eval", "--json"])
        fo = jout(p)
        check("formal formal_core proven_core + --eval lines",
              p.returncode == 0 and fo["status"] == "proven_core"
              and fo["evaluation"]["lines"] == ["85", "true"]
              and fo["evaluation"]["error"] is None,
              f"stepBound={fo['stepBound']} digest={fo['proofDigest'][:12]}…")
        p, _ = run(["formal", HERE / "formal_core.pds", "--check-proof", proof, "--json"])
        check("formal --check-proof accepts genuine proof", p.returncode == 0)
        forged = json.loads(proof.read_text())
        forged["steps"][0]["rule"] = "T-Forged"
        ff = work / "forged.proof.json"; ff.write_text(json.dumps(forged))
        p, _ = run(["formal", HERE / "formal_core.pds", "--check-proof", ff, "--json"])
        check("formal --check-proof rejects forged step rule", p.returncode == 1,
              (p.stdout + p.stderr).strip()[:160])
        forged2 = json.loads(proof.read_text())
        forged2["steps"] = forged2["steps"][:-1]
        ff2 = work / "forged2.proof.json"; ff2.write_text(json.dumps(forged2))
        p, _ = run(["formal", HERE / "formal_core.pds", "--check-proof", ff2, "--json"])
        check("formal --check-proof rejects truncated proof", p.returncode == 1)
        p, _ = run(["formal", HERE / "pipeline_sorted.pds", "--check-proof", proof, "--json"])
        check("formal --check-proof rejects proof for another program", p.returncode == 1)
        p, _ = run(["formal", HERE / "pipeline_sorted.pds", "--json"])
        check("formal pipeline_sorted: outside fragment, precise reason, exit 1",
              p.returncode == 1 and jout(p)["status"] == "not_in_core_fragment",
              jout(p).get("reason", ""))

        # ---- (4) ownership report + stale-token rejection ----
        p, _ = run(["ownership", HERE / "ownership_pipeline.pds", "--json"])
        ow = jout(p)["ownership"]
        check("ownership report: 1 buffer, 1 snapshot, 1 mutation",
              ow["buffers"] == [0] and ow["snapshots"] == 1 and ow["mutations"] == 1
              and [s["op"] for s in ow["sites"]] == ["own_snapshot", "own_mutate"])
        stale = work / "stale.pds"
        stale.write_text(
            "cap stdio\nown buf vec_f64 4 gen seq\n%snap = own_snapshot buf\n"
            "%ten = const_f64 10\n%next = add_f %snap %ten\n"
            "%tok2 = own_mutate %snap %next\n%tok3 = own_mutate %snap %next\n"
            "%r = reduce_sum %tok3\n%p = print_f %r\n")
        p, _ = run(["check", stale])
        check("verifier rejects stale ownership token (double mutate)",
              p.returncode != 0, (p.stdout + p.stderr).strip()[:200])

        # ---- (4) telemetry counts ----
        p, _ = run(["telemetry", HERE / "pipeline_sorted.pds", "--json"])
        t = jout(p); counts = t["telemetry"]["opcodeCounts"]
        check("telemetry pipeline_sorted: exact counts, lines == run",
              t["lines"] == SORTED
              and t["telemetry"]["totalExecuted"] == sum(counts.values()) == 21
              and counts.get("reduce_sum") == 2 and counts.get("reduce_count") == 1
              and counts.get("cmp_gt_f") == 3 and counts.get("select_zero") == 2
              and counts.get("load_arena") == 1,
              str(counts))

        # ---- (4) difftest, small seed, incl. native ----
        p, _ = run(["difftest", "--seed", "123", "--count", "200",
                    "--native", "10", "--json"])
        d = jout(p)
        check("difftest seed=123 count=200 native=10",
              p.returncode == 0 and d["passed"] == 200 and d["failed"] == 0
              and d["nativeRun"] == 10, f"elapsedMs={d['elapsedMs']}")

        # ---- (5) native AOT vs interpreter ----
        for f in ("pipeline_sorted.pds", "pipeline_random.pds",
                  "ownership_pipeline.pds", "formal_core.pds"):
            exe = work / (f + ".native")
            p, _ = run(["build", HERE / f, "--target", "x86_64", "-o", exe])
            pn, _ = run_bin(exe)
            check(f"native AOT {f} == interpreter stdout",
                  p.returncode == 0 and pn.returncode == 0 and pn.stdout == base[f])
            exe2 = work / (f + ".native-nofusion")
            p, _ = run(["build", HERE / f, "--target", "x86_64",
                        "--schedule", "fusion=off", "-o", exe2])
            pn2, _ = run_bin(exe2)
            check(f"native AOT fusion=off {f} bit-identical",
                  p.returncode == 0 and pn2.stdout == base[f])
            pn3, _ = run_bin(exe, {"PMD_ZONEMAP": "off"})
            check(f"native AOT {f} PMD_ZONEMAP=off identical", pn3.stdout == base[f])

        # ---- timings (reported, not gated: shared noisy host) ----
        TIMINGS["interpreter pipeline_sorted"] = median_ms(
            lambda: run(["run", HERE / "pipeline_sorted.pds"]))
        TIMINGS["interpreter pipeline_sorted PMD_ZONEMAP=off"] = median_ms(
            lambda: run(["run", HERE / "pipeline_sorted.pds"], {"PMD_ZONEMAP": "off"}))
        TIMINGS["interpreter pipeline_random"] = median_ms(
            lambda: run(["run", HERE / "pipeline_random.pds"]))
        exe = work / "pipeline_sorted.pds.native"
        TIMINGS["native pipeline_sorted"] = median_ms(lambda: run_bin(exe))
        exe = work / "pipeline_sorted.pds.native-nofusion"
        TIMINGS["native pipeline_sorted fusion=off"] = median_ms(lambda: run_bin(exe))
    finally:
        shutil.rmtree(work, ignore_errors=True)

    print("\n--- timings (median wall ms, whole CLI invocation) ---")
    for k, v in TIMINGS.items():
        print(f"{v:10.2f} ms  {k}")
    passed = sum(1 for _, ok, _ in RESULTS if ok)
    print(f"\n{passed}/{len(RESULTS)} checks passed, {len(RESULTS) - passed} failed")
    for name, ok, detail in RESULTS:
        if not ok:
            print(f"FAILED: {name} [{detail}]")
    return 0 if passed == len(RESULTS) else 1

if __name__ == "__main__":
    sys.exit(main())
