#!/usr/bin/env python3
"""AI-agent task harness for Pmd.

Runs 50 deterministic tasks through a *simulated* agent (template
emitter, not an LLM) so the pipeline is reproducible offline:
prompt -> emit .pds -> check -> repair loop -> run -> compare output.

Metrics per task: success, wall time, repair rounds, and a token
*proxy* (ceil(chars/4) over prompt + emitted source + diagnostics).
The proxy is NOT an LLM token count and these results must not be
quoted as Codex/Claude/model results. To benchmark a real model,
replace `simulate_agent` with a model call that returns .pds source
and reports the provider's real token usage; keep tasks, budgets,
and the independent expected outputs unchanged.

Usage: python3 benchmarks/agent_harness.py [--pmd PATH] [--json OUT]
"""
import argparse, json, math, subprocess, tempfile, time
from pathlib import Path

def tasks():
    out = []
    for i in range(50):
        a, b = i + 3, i * 2 + 5
        kind = i % 5
        if kind == 0:
            prompt, expected = f"Print {a} + {b} * 2", str(a + b * 2)
            src = f"cap stdio\n%a = const_i64 {a}\n%b = const_i64 {b}\n%two = const_i64 2\n%m = mul_i %b %two\n%r = add_i %a %m\n%p = print_i %r\n"
        elif kind == 1:  # missing capability: repair loop should fix
            prompt, expected = f"Print {a} squared", str(a * a)
            src = f"%a = const_i64 {a}\n%r = mul_i %a %a\n%p = print_i %r\n"
        elif kind == 2:  # opcode typo: repair loop should fix
            prompt, expected = f"Print {b} - {a}", str(b - a)
            src = f"cap stdio\n%b = const_i64 {b}\n%a = const_i64 {a}\n%r = subb_i %b %a\n%p = print_i %r\n"
        elif kind == 3:
            prompt, expected = f"Print sum 0..{a-1}", str(a * (a - 1) // 2)
            src = f"cap stdio\n%a = const_i64 {a}\n%one = const_i64 1\n%m = sub_i %a %one\n%prod = mul_i %a %m\n%two = const_i64 2\n%r = div_i %prod %two\n%p = print_i %r\n"
        else:
            prompt, expected = f'Print "task-{i}"', f"task-{i}"
            src = f'cap stdio\n%s = const_str "task-{i}"\n%p = print_str %s\n'
        out.append({"id": i, "prompt": prompt, "expected": expected, "source": src})
    return out

def proxy_tokens(*texts):
    return sum(math.ceil(len(t) / 4) for t in texts)

def run_task(pmd, task, tmp):
    start = time.perf_counter()
    src = Path(tmp) / f"task{task['id']}.pds"
    src.write_text(task["source"])
    diagnostics, repairs = "", 0
    check = subprocess.run([pmd, "check", str(src)], capture_output=True, text=True)
    diagnostics += check.stdout + check.stderr
    if check.returncode != 0:
        fixed = Path(tmp) / f"task{task['id']}.fixed.pds"
        rep = subprocess.run([pmd, "repair", str(src), "--json", "--out", str(fixed)],
                             capture_output=True, text=True)
        diagnostics += rep.stdout + rep.stderr
        try:
            repairs = int(json.loads(rep.stdout).get("rounds", 1))
        except Exception:
            repairs = 1
        if fixed.exists():
            src = fixed
    run = subprocess.run([pmd, "run", str(src)], capture_output=True, text=True)
    diagnostics += run.stderr
    output = run.stdout.strip()
    return {"id": task["id"], "success": run.returncode == 0 and output == task["expected"],
            "output": output, "expected": task["expected"], "repair_rounds": repairs,
            "token_proxy": proxy_tokens(task["prompt"], task["source"], diagnostics),
            "seconds": round(time.perf_counter() - start, 4)}

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pmd", default="target/release/pmd")
    ap.add_argument("--json", default="")
    args = ap.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        results = [run_task(args.pmd, t, tmp) for t in tasks()]
    summary = {"agent": "simulated template emitter (not an LLM)",
               "tasks": len(results),
               "succeeded": sum(r["success"] for r in results),
               "success_rate": sum(r["success"] for r in results) / len(results),
               "total_token_proxy": sum(r["token_proxy"] for r in results),
               "total_repair_rounds": sum(r["repair_rounds"] for r in results),
               "total_seconds": round(sum(r["seconds"] for r in results), 3),
               "results": results}
    print(json.dumps({k: v for k, v in summary.items() if k != "results"}, indent=2))
    if args.json:
        Path(args.json).write_text(json.dumps(summary, indent=2) + "\n")

if __name__ == "__main__":
    main()
