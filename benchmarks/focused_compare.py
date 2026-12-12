#!/usr/bin/env python3
"""Interleaved before/after comparison of two Pmd toolchains.

Usage:
    python3 benchmarks/focused_compare.py OLD_PMD NEW_PMD [--runs 9]

Measures the bench.py workloads (fib, strings, JSON, vector, arrays,
startup) for the interpreter (`pmd run`) and native x86_64 AOT,
alternating old/new on every repetition so shared-host drift hits
both sides. Wall clock including process startup; outputs are
asserted identical before timings are trusted. Prints a Markdown
table with best (median) milliseconds. This is a regression gate,
not a cross-language claim: see RESULTS.md for method and caveats.
"""

import argparse
import os
import statistics
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from bench import PMD_PROGRAMS  # noqa: E402

WORKLOADS = [
    "fib(27) recursion",
    "strings slice/concat/len/index x200k",
    "json parse/get/stringify x200k",
    "vector arena 1M f64, 10 passes",
    "arrays create/set/get x200k (size 16)",
    "arrays scan get x100k (size 100k)",
    "startup (print hello)",
]


def timed(cmd, cwd):
    start = time.perf_counter()
    out = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True)
    elapsed = (time.perf_counter() - start) * 1000.0
    if out.returncode != 0:
        raise SystemExit(f"command failed {cmd}: {out.stderr.strip()}")
    return elapsed, out.stdout


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("old")
    parser.add_argument("new")
    parser.add_argument("--runs", type=int, default=9)
    parser.add_argument("--old-label", default="before")
    parser.add_argument("--new-label", default="after")
    args = parser.parse_args()
    old = os.path.abspath(args.old)
    new = os.path.abspath(args.new)

    rows = []
    with tempfile.TemporaryDirectory() as tmp:
        for name in WORKLOADS:
            src = os.path.join(tmp, "prog.pds")
            with open(src, "w") as fh:
                fh.write(PMD_PROGRAMS[name])
            # Native binaries per toolchain.
            natives = {}
            for label, pmd in (("old", old), ("new", new)):
                native = os.path.join(tmp, f"native_{label}")
                subprocess.run(
                    [pmd, "build", src, "-o", native, "--target", "x86_64"],
                    check=True,
                    capture_output=True,
                    text=True,
                )
                natives[label] = native
            commands = {
                "interp_old": [old, "run", src],
                "interp_new": [new, "run", src],
                "native_old": [natives["old"]],
                "native_new": [natives["new"]],
            }
            runs = 20 if name.startswith("startup") else args.runs
            times = {key: [] for key in commands}
            outputs = {}
            for _ in range(runs):
                for key, cmd in commands.items():
                    elapsed, stdout = timed(cmd, tmp)
                    times[key].append(elapsed)
                    outputs.setdefault(key, stdout)
                    if outputs[key] != stdout:
                        raise SystemExit(f"{name}: {key} output changed between runs")
            if len(set(outputs.values())) != 1:
                raise SystemExit(f"{name}: outputs differ: {outputs}")
            rows.append((name, times))

    def fmt(values):
        return f"{min(values):.1f} ({statistics.median(values):.1f})"

    print(
        f"| Workload | Interp {args.old_label} | Interp {args.new_label} "
        f"| Native {args.old_label} | Native {args.new_label} |"
    )
    print("|---|---:|---:|---:|---:|")
    for name, times in rows:
        print(
            f"| {name} | {fmt(times['interp_old'])} | {fmt(times['interp_new'])} "
            f"| {fmt(times['native_old'])} | {fmt(times['native_new'])} |"
        )


if __name__ == "__main__":
    main()
