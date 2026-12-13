#!/usr/bin/env python3
"""Repair corpus: deliberately broken programs, oracle-judged.

Each case: source, repair args, expected class:
  auto      repair must reach ok=true and oracle stdout must match
  suggest   repair must NOT auto-apply (ambiguous/policy); patches listed
  manual    repair must not auto-apply; diagnostic/manual guidance only
  unchanged program already verifies (logic/runtime error): repair ok,
            source unchanged, oracle may fail (repair != logic fix)
Oracle: run repaired source with `pmd run`, compare stdout exactly.
"""
import json, subprocess, sys, tempfile, os

_ROOT = os.path.dirname(os.path.abspath(__file__))
_REPO = os.path.abspath(os.path.join(_ROOT, "..", "..", ".."))
PMD = (sys.argv[1] if len(sys.argv) > 1 else os.environ.get("PMD_BIN")
       or os.path.join(_REPO, "target", "release", "pmd"))

CASES = []
def case(name, cat, src, expect, oracle=None, args=()):
    CASES.append(dict(name=name, cat=cat, src=src, expect=expect,
                      oracle=oracle, args=list(args)))

# --- lane / type errors ---
case("lane-add-f-i64-print-i", "lane",
 "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = add_f %a %b\n%p = print_i %s\n",
 "auto", "7\n")  # swap fully verifies, conversion breaks print_i
case("lane-add-f-i64-print-f", "lane",
 "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = add_f %a %b\n%p = print_f %s\n",
 "auto", "7\n")  # conversion fully verifies, swap breaks print_f
case("lane-add-f-i64-unused", "lane",
 "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = add_f %a %b\n%p = print_i %a\n",
 "suggest")  # both fully verify: ambiguous intent
case("lane-print-f-i64", "lane",
 "cap stdio\n%a = const_i64 3\n%p = print_f %a\n", "suggest")  # swap and conversion both fully verify
case("lane-add-i-str", "lane",
 "cap stdio\n%a = const_i64 3\n%b = const_str \"x\"\n%s = add_i %a %b\n%p = print_i %s\n",
 "manual")
case("lane-cmp-f-i64", "lane",
 "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%c = cmp_gt_f %a %b\n%p = print_bool %c\n",
 "suggest")  # swap and conversion both fully verify
case("lane-mixed-f-i", "lane",
 "cap stdio\n%a = const_f64 1.5\n%b = const_i64 4\n%s = add_f %a %b\n%p = print_f %s\n",
 "auto", "5.5\n")  # only conversion of %b works

# --- unknown value ---
case("value-typo-unique", "value",
 "cap stdio\n%total = const_i64 42\n%p = print_i %totl\n", "auto", "42\n")
case("value-typo-ambiguous", "value",
 "cap stdio\n%cat = const_i64 1\n%car = const_i64 2\n%p = print_i %caz\n",
 "suggest")
case("value-undefined-far", "value",
 "cap stdio\n%total = const_i64 42\n%p = print_i %banana\n", "manual")
case("value-used-before-def", "value",
 "cap stdio\n%p = print_i %total\n%total = const_i64 42\n", "manual")
case("value-cross-segment", "value",
 "cap stdio\nfn f() -> i64 {\n  %inner = const_i64 5\n  %r = return %inner\n}\n%p = print_i %inner\n",
 "manual")
case("value-typo-in-fn", "value",
 "cap stdio\nfn f(i64) -> i64 {\n  %x = param 0\n  %doubled = add_i %x %x\n  %r = return %doubld\n}\n%three = const_i64 3\n%v = call f %three\n%p = print_i %v\n",
 "auto", "6\n")

# --- opcode typo ---
case("opcode-typo-clear", "opcode",
 "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = addd_i %a %b\n%p = print_i %s\n",
 "auto", "7\n")  # add_i dist1 vs div_i dist3
case("opcode-typo-ambiguous-add", "opcode",
 "cap stdio\n%a = const_i64 3\n%b = const_i64 4\n%s = add %a %b\n%p = print_i %s\n",
 "suggest")
case("opcode-typo-print", "opcode",
 "cap stdio\n%a = const_i64 3\n%p = prnt_i %a\n", "auto", "3\n")
case("opcode-unknown-far", "opcode",
 "cap stdio\n%a = const_i64 3\n%s = frobnicate %a\n%p = print_i %s\n", "manual")
case("opcode-typo-wrong-lane", "opcode",
 "cap stdio\n%a = const_str \"hi\"\n%p = prnt_i %a\n", "suggest")

# --- capability ---
case("cap-missing-default", "capability",
 "%msg = const_str \"hi\"\n%p = print_str %msg\n", "suggest")
case("cap-missing-allow", "capability",
 "%msg = const_str \"hi\"\n%p = print_str %msg\n", "auto", "hi\n",
 args=["--allow", "stdio"])
case("cap-missing-escalation", "capability",
 "%msg = const_str \"hi\"\n%p = print_str %msg\n", "auto", "hi\n",
 args=["--allow-capability-escalation"])
case("cap-missing-deny-wins", "capability",
 "%msg = const_str \"hi\"\n%p = print_str %msg\n", "suggest",
 args=["--allow-capability-escalation", "--deny", "stdio"])
case("cap-missing-ffi-default", "capability",
 "cap stdio\n%x = const_i64 -9\n%a = ffi_call_i64 \"libc.so.6\" \"abs\" \"w:i\" %x\n%p = print_i %a\n",
 "suggest")
case("cap-declared-denied", "capability",
 "cap stdio, ffi\n%x = const_i64 -9\n%a = ffi_call_i64 \"libc.so.6\" \"abs\" \"w:i\" %x\n%p = print_i %a\n",
 "manual", args=["--deny", "ffi"])
case("cap-name-typo-default", "capability",
 "cap stdi\n%msg = const_str \"hi\"\n%p = print_str %msg\n", "suggest")
case("cap-name-typo-allow", "capability",
 "cap stdi\n%msg = const_str \"hi\"\n%p = print_str %msg\n", "auto", "hi\n",
 args=["--allow", "stdio"])
case("cap-two-missing-allow", "capability",
 "%msg = const_str \"hi\"\n%p = print_str %msg\n%t = time_now_ms\n%q = print_i %t\n",
 "auto", None, args=["--allow", "stdio,clock"])

# --- bounds ---
case("bounds-static-index", "bounds",
 "cap stdio\n%len = const_i64 3\n%fill = const_i64 7\n%arr = array_i64_new %len %fill\n%idx = const_i64 5\n%v = array_i64_get %arr %idx\n%p = print_i %v\n",
 "manual")
case("bounds-dynamic", "bounds",
 "cap stdio\nfn get(arr_i64, i64) -> i64 {\n  %a = param 0\n  %i = param 1\n  %v = array_i64_get %a %i\n  %r = return %v\n}\n%len = const_i64 3\n%fill = const_i64 7\n%arr = array_i64_new %len %fill\n%v = call get %arr %len\n%p = print_i %v\n",
 "unchanged")
case("div-zero-dynamic", "bounds",
 "cap stdio\n%a = const_i64 10\n%b = const_i64 0\n%q = div_i %a %b\n%p = print_i %q\n",
 "unchanged")

# --- call / return / jump ---
case("call-fn-typo", "call",
 "cap stdio\nfn double(i64) -> i64 {\n  %x = param 0\n  %r0 = add_i %x %x\n  %r = return %r0\n}\n%three = const_i64 3\n%v = call doubl %three\n%p = print_i %v\n",
 "auto", "6\n")
case("call-arg-lane", "call",
 "cap stdio\nfn double(i64) -> i64 {\n  %x = param 0\n  %r0 = add_i %x %x\n  %r = return %r0\n}\n%x = const_f64 1.5\n%v = call double %x\n%p = print_i %v\n",
 "manual")
case("call-arg-count", "call",
 "cap stdio\nfn double(i64) -> i64 {\n  %x = param 0\n  %r0 = add_i %x %x\n  %r = return %r0\n}\n%three = const_i64 3\n%v = call double %three %three\n%p = print_i %v\n",
 "manual")
case("return-lane", "call",
 "cap stdio\nfn f() -> i64 {\n  %x = const_f64 1.5\n  %r = return %x\n}\n%v = call f\n%p = print_i %v\n",
 "manual")
case("return-missing", "call",
 "cap stdio\nfn f() -> i64 {\n  %x = const_i64 1\n}\n%v = call f\n%p = print_i %v\n",
 "manual")
case("jump-label-typo", "call",
 "cap stdio\n%a = const_i64 1\n%b = const_i64 2\n%c = cmp_gt_i %a %b\n%j = jump_if_false %c skp\n%p = print_i %a\nlabel skip:\n%q = print_i %b\n",
 "auto", "2\n")

# --- limits ---
case("limit-depth-too-big", "limit",
 "cap stdio\nlimit call_depth 9999\n%a = const_i64 1\n%p = print_i %a\n",
 "suggest")
case("limit-budget-too-big", "limit",
 "cap stdio\nlimit call_budget 99999999\n%a = const_i64 1\n%p = print_i %a\n",
 "suggest")

# --- logic wrong but verifies (repair must not change logic) ---
case("logic-wrong-operator", "logic",
 "cap stdio\n%price = const_i64 100\n%qty = const_i64 3\n%total = sub_i %price %qty\n%p = print_i %total\n",
 "unchanged", "97\n")  # oracle for intended logic would be 300; repair keeps 97
case("logic-wrong-constant", "logic",
 "cap stdio\n%rate = const_i64 15\n%base = const_i64 200\n%tax = mul_i %base %rate\n%hundred = const_i64 100\n%out = div_i %tax %hundred\n%p = print_i %out\n",
 "unchanged", "30\n")

# --- JSON / SQLite / HTTP handler shaped errors ---
case("json-lane", "json",
 "cap stdio\n%text = const_str \"{\\\"n\\\": 5}\"\n%doc = json_parse %text\n%key = const_str \"n\"\n%v = json_get %doc %key\n%p = print_i %v\n",
 "manual")
case("json-opcode-typo", "json",
 "cap stdio\n%text = const_str \"{\\\"n\\\": 5}\"\n%doc = json_pars %text\n%key = const_str \"n\"\n%v = json_get %doc %key\n%n = json_as_i64 %v\n%p = print_i %n\n",
 "auto", "5\n")
case("sqlite-missing-cap", "sqlite",
 "cap stdio\n%path = const_str \":memory:\"\n%db = sqlite_open %path\n%p = print_i %db\n",
 "suggest")
case("handler-wrong-signature", "http",
 "cap stdio, net\nfn handle(str, str) -> str {\n  %m = param 0\n  %r = return %m\n}\n%a = const_i64 1\n%p = print_i %a\n",
 "unchanged")  # verifies as program; serve would reject handler shape
case("handler-lane-in-body", "http",
 "cap stdio, net\nfn handle(str, str, str, str, str) -> str {\n  %method = param 0\n  %n = str_len %method\n  %r = return %n\n}\n%a = const_i64 1\n%p = print_i %a\n",
 "auto", "1\n")

# --- multi-error rounds ---
case("multi-three-value-typos", "multi",
 "cap stdio\n%alpha = const_i64 1\n%beta = const_i64 2\n%gamma = const_i64 3\n%p1 = print_i %alpa\n%p2 = print_i %bta\n%p3 = print_i %gama\n",
 "auto", "1\n2\n3\n")
case("multi-value-then-cap-allow", "multi",
 "%total = const_i64 42\n%p = print_i %totl\n",
 "auto", "42\n", args=["--allow", "stdio"])
case("multi-opcode-and-value", "multi",
 "cap stdio\n%total = const_i64 42\n%p = prnt_i %totl\n",
 "suggest")  # two errors on one line: print_i d1 vs print_f d2, margin < 2

def run_case(c, td):
    path = os.path.join(td, c["name"] + ".pds")
    with open(path, "w") as f: f.write(c["src"])
    r = subprocess.run([PMD, "repair", path, "--json"] + c["args"],
                       capture_output=True, text=True)
    try:
        d = json.loads(r.stdout)
    except Exception:
        return dict(name=c["name"], cat=c["cat"], expect=c["expect"],
                    verdict="ERROR", detail=r.stdout[:200] + r.stderr[:200])
    applied = d["appliedPatches"]
    patches = [p for s in d["steps"] for p in s["patches"]]
    verdict, detail = "PASS", ""
    if c["expect"] == "auto":
        if not d["ok"]:
            verdict = "FAIL"; detail = f"not repaired: {d.get('finalDiagnostic',{}).get('code')}"
        elif c["oracle"] is not None:
            rp = os.path.join(td, c["name"] + ".repaired.pds")
            with open(rp, "w") as f: f.write(d["repairedSource"])
            o = subprocess.run([PMD, "run", rp], capture_output=True, text=True)
            if o.stdout != c["oracle"] or o.returncode != 0:
                verdict = "FAIL"
                detail = f"oracle stdout {o.stdout!r} rc={o.returncode} want {c['oracle']!r}"
    elif c["expect"] in ("suggest", "manual"):
        if d["ok"] or applied > 0:
            verdict = "FAIL"; detail = f"auto-applied unsafely ok={d['ok']} applied={applied}"
        if c["expect"] == "suggest" and not patches:
            verdict = "FAIL"; detail = "no patches suggested"
    elif c["expect"] == "unchanged":
        if applied > 0 or d["repairedSource"] != c["src"]:
            verdict = "FAIL"; detail = "repair changed a verifying program"
        if c["oracle"] is not None:
            o = subprocess.run([PMD, "run", path], capture_output=True, text=True)
            if o.stdout != c["oracle"]:
                verdict = "FAIL"; detail = f"stdout {o.stdout!r} want {c['oracle']!r}"
    return dict(name=c["name"], cat=c["cat"], expect=c["expect"],
                verdict=verdict, detail=detail, ok=d["ok"],
                rounds=d["rounds"], applied=applied,
                patch_kinds=[p["kind"] for p in patches],
                final=(d.get("finalDiagnostic") or {}).get("code"),
                audit=[(a["action"], a["decision"]) for a in d["auditTrail"]])

def mcp_parity():
    """Repair over MCP stdio must agree with the CLI on ok/applied."""
    sample = [c for c in CASES if c["name"] in (
        "lane-add-f-i64-print-i", "opcode-typo-clear", "call-fn-typo",
        "cap-missing-default", "value-typo-ambiguous", "logic-wrong-operator")]
    reqs = [{"jsonrpc": "2.0", "id": 1, "method": "initialize",
             "params": {"protocolVersion": "2025-06-18"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"}]
    for i, c in enumerate(sample):
        reqs.append({"jsonrpc": "2.0", "id": 10 + i, "method": "tools/call",
                     "params": {"name": "repair",
                                "arguments": {"source": c["src"]}}})
    proc = subprocess.run([PMD, "mcp"], input="\n".join(json.dumps(r) for r in reqs) + "\n",
                          capture_output=True, text=True)
    by_id = {}
    for line in proc.stdout.splitlines():
        try:
            msg = json.loads(line)
        except Exception:
            continue
        if "id" in msg:
            by_id[msg["id"]] = msg
    results = []
    for i, c in enumerate(sample):
        msg = by_id.get(10 + i, {})
        structured = (msg.get("result") or {}).get("structuredContent") or {}
        cli_ok = c["expect"] in ("auto", "unchanged") and not c["args"]
        verdict = "PASS" if structured.get("ok") == cli_ok else "FAIL"
        results.append(dict(name="mcp-" + c["name"], cat="mcp",
                            expect=c["expect"], verdict=verdict,
                            detail=f"mcp ok={structured.get('ok')} cli_ok={cli_ok}",
                            ok=structured.get("ok"),
                            rounds=structured.get("rounds"),
                            applied=structured.get("appliedPatches"),
                            patch_kinds=[], final=None, audit=[]))
    return results

def main():
    with tempfile.TemporaryDirectory() as td:
        results = [run_case(c, td) for c in CASES] + mcp_parity()
    for r in results:
        print(f"{r['verdict']:5} {r['cat']:11} {r['name']:28} expect={r['expect']:9} "
              f"ok={r.get('ok')} rounds={r.get('rounds')} applied={r.get('applied')} "
              f"patches={r.get('patch_kinds')} final={r.get('final')} {r['detail']}")
    n_pass = sum(1 for r in results if r["verdict"] == "PASS")
    print(f"\n{n_pass}/{len(results)} pass")
    out = os.environ.get("CORPUS_RESULTS")
    if out:
        with open(out, "w") as f:
            json.dump(results, f, indent=1)
    return 0 if n_pass == len(results) else 1

if __name__ == "__main__":
    sys.exit(main())
