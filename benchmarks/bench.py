#!/usr/bin/env python3
"""Interpreter vs AOT benchmark (Phase 6).

Builds each program with the release `pmd` binary, then times
`pmd run` (interpreter) against the native x86_64 binary.
Reports the best of N runs. Run from the repo root after
`cargo build --release`:

    python3 benchmarks/bench.py
"""

import os
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PMD = os.path.join(ROOT, "target", "release", "pmd")
RUNS = 5

PROGRAMS = {
    "vector (arena 1M, 10 passes)": """
cap stdio
arena a0 f64 1000000 gen seq_mod 1000
%data = load_arena a0
%one = const_f64 1.0
%limit = const_f64 500000.0
%n = const_i64 10
loop %n {
  %sq = mul_f %data %data
  %shifted = add_f %sq %one
  %mask = cmp_gt_f %shifted %limit
  %kept = select_zero %mask %shifted
  %sum = reduce_sum %kept
}
%p = print_f %sum
""",
    "fib(27) recursion": """
cap stdio
limit call_depth 64
limit call_budget 1000000
fn fib(i64) -> i64 {
  %n = param 0
  %two = const_i64 2
  %is_base = cmp_lt_i %n %two
  %j = jump_if_false %is_base recurse
  %r = return %n
  label recurse:
  %one = const_i64 1
  %n1 = sub_i %n %one
  %a = call fib %n1
  %n2 = sub_i %n %two
  %b = call fib %n2
  %res = add_i %a %b
  %out = return %res
}
%x = const_i64 27
%f = call fib %x
%p = print_i %f
""",
    "json parse/get/stringify x200k": """
cap stdio
%text = const_str "{\\"name\\":\\"Pmd\\",\\"scores\\":[10,20,30,40],\\"stable\\":true}"
%scores_key = const_str "scores"
%n = const_i64 200000
loop %n {
  %doc = json_parse %text
  %scores = json_get %doc %scores_key
  %count = json_len %scores
  %out = json_stringify %doc
  %len = str_len %out
}
%p = print_i %len
%p2 = print_i %count
""",
    "string concat/slice x200k": """
cap stdio
%base = const_str "hello, Pmd native runtime"
%zero = const_i64 0
%five = const_i64 5
%n = const_i64 200000
loop %n {
  %head = str_slice %base %zero %five
  %joined = str_concat %head %base
  %len = str_len %joined
  %at = str_index_of %joined %head
}
%p = print_i %len
%p2 = print_i %at
""",
}


def time_best(cmd):
    best = None
    out = None
    for _ in range(RUNS):
        t0 = time.perf_counter()
        proc = subprocess.run(cmd, capture_output=True, text=True)
        dt = time.perf_counter() - t0
        assert proc.returncode == 0, (cmd, proc.stderr)
        out = proc.stdout
        best = dt if best is None else min(best, dt)
    return best, out


def main():
    if not os.path.exists(PMD):
        sys.exit("build first: cargo build --release")
    print(f"best of {RUNS} runs, wall clock including process start")
    print(f"{'program':38} {'interpreter':>12} {'AOT native':>12} {'speedup':>8}")
    with tempfile.TemporaryDirectory() as tmp:
        for name, src in PROGRAMS.items():
            src_path = os.path.join(tmp, "bench.pds")
            bin_path = os.path.join(tmp, "bench_native")
            with open(src_path, "w") as f:
                f.write(src)
            subprocess.run(
                [PMD, "build", src_path, "--target", "x86_64", "-o", bin_path],
                check=True, capture_output=True,
            )
            t_interp, out_interp = time_best([PMD, "run", src_path])
            t_native, out_native = time_best([bin_path])
            assert out_interp == out_native, (name, out_interp, out_native)
            print(
                f"{name:38} {t_interp * 1000:10.1f}ms {t_native * 1000:10.1f}ms "
                f"{t_interp / t_native:7.1f}x"
            )


if __name__ == "__main__":
    main()
