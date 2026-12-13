#!/usr/bin/env python3
"""Acceptance tests for the cli_tools Pmd apps (json_processor, ffi_tool,
cli_tool) plus probes of the argv/env/stdin/exit limitations.

Every app case runs twice -- interpreter (`pmd run`) and native x86_64
AOT binary -- in fresh directories with identical inputs, and checks:
  * stdout / stderr / exit code parity between the two runtimes,
  * output-file side effects parity,
  * results against an independent Python oracle.

Probe cases pin down documented 1.0.24 behaviour;
if a probe starts failing because the behaviour was fixed, update the
probe and README.md together.

Usage:
  python3 acceptance_test.py [--pmd PATH] [--keep]
The pmd binary is taken from --pmd, $PMD_BIN,
the repo target/release/pmd, or extracted from the
repo dist/ glibc tarball, in that order. Exit code 0 = all checks pass.
"""

import argparse
import json
import math
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
APPS = {
    "json_processor": HERE / "json_processor.pds",
    "ffi_tool": HERE / "ffi_tool.pds",
    "cli_tool": HERE / "cli_tool.pds",
}

CHECKS = 0
FAILURES = []
CASES = 0


def check(cond, label, detail=""):
    global CHECKS
    CHECKS += 1
    if not cond:
        FAILURES.append(f"{label}: {detail}")
        print(f"  FAIL {label} {detail}")
    return cond


def find_pmd(arg):
    repo = HERE.parents[2]
    candidates = [arg, os.environ.get("PMD_BIN"),
                  str(repo / "target" / "release" / "pmd")]
    for c in candidates:
        if c and Path(c).is_file() and os.access(c, os.X_OK):
            return Path(c)
    tarball = repo / "dist" / "pmd-1.0.24-linux-x86_64-glibc.tar.gz"
    if tarball.is_file():
        dest = Path(tempfile.mkdtemp(prefix="pmd-dist-"))
        with tarfile.open(tarball) as tf:
            tf.extractall(dest)
        for p in dest.rglob("pmd"):
            if p.is_file():
                p.chmod(0o755)
                return p
    sys.exit("pmd binary not found (use --pmd or $PMD_BIN)")


class Harness:
    def __init__(self, pmd, keep=False):
        self.pmd = str(pmd)
        self.keep = keep
        self.tmp = Path(tempfile.mkdtemp(prefix="cli-tools-test-"))
        self.native = {}
        for name, src in APPS.items():
            out = self.tmp / f"{name}.bin"
            r = subprocess.run([self.pmd, "build", str(src), "--target",
                                "x86_64", "-o", str(out)],
                               capture_output=True, text=True, timeout=60)
            if r.returncode != 0:
                sys.exit(f"native build of {name} failed: {r.stderr}")
            self.native[name] = out
            r = subprocess.run([self.pmd, "check", str(src)],
                               capture_output=True, text=True, timeout=60)
            check(r.returncode == 0, f"check {name}", r.stderr)
        print(f"pmd: {self.pmd}")
        print(f"work dir: {self.tmp}")

    def run_one(self, app, files, env, stdin, native, extra_args=()):
        d = Path(tempfile.mkdtemp(dir=self.tmp))
        for rel, content in files.items():
            p = d / rel
            p.parent.mkdir(parents=True, exist_ok=True)
            if isinstance(content, bytes):
                p.write_bytes(content)
            else:
                p.write_text(content, encoding="utf-8")
        run_env = {k: v for k, v in os.environ.items()
                   if not k.startswith("PMD_FFI_TOOL_")}
        run_env.update(env or {})
        if native:
            cmd = [str(self.native[app]), *extra_args]
        else:
            cmd = [self.pmd, "run", str(APPS[app]), *extra_args]
        r = subprocess.run(cmd, cwd=d, env=run_env, input=stdin,
                           capture_output=True, text=True, timeout=60)
        outputs = {}
        for p in sorted(d.rglob("*")):
            if p.is_file():
                outputs[str(p.relative_to(d))] = p.read_bytes()
        return r, outputs

    def case(self, name, app, files, env=None, stdin=None,
             parity=True, normalize_stderr=False):
        """Run interp+native; check parity; return (interp, outputs)."""
        global CASES
        CASES += 1
        print(f"case {name}")
        ri, oi = self.run_one(app, files, env, stdin, native=False)
        rn, on = self.run_one(app, files, env, stdin, native=True)
        if parity:
            check(ri.returncode == rn.returncode, f"{name} exit parity",
                  f"interp={ri.returncode} native={rn.returncode}")
            check(ri.stdout == rn.stdout, f"{name} stdout parity",
                  f"interp={ri.stdout!r} native={rn.stdout!r}")
            si, sn = ri.stderr, rn.stderr
            if normalize_stderr:
                si = si.replace("error: ", "", 1)
                sn = sn.replace("pmd runtime error: ", "", 1)
            check(si == sn, f"{name} stderr parity",
                  f"interp={ri.stderr!r} native={rn.stderr!r}")
            check(oi == on, f"{name} file side-effect parity",
                  f"interp={sorted(oi)} native={sorted(on)}")
        return ri, oi, rn, on


def kv(stdout):
    out = {}
    for line in stdout.splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            out[k] = v
    return out


# ---------------------------------------------------------------- oracle
def integral_value(v):
    """Replicate Pmd: JSON numbers are f64; integral check via f64."""
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        return None
    f = float(v)
    if not math.isfinite(f) or abs(f) >= 9e18 or f != int(f):
        return None
    return int(f)


def json_processor_oracle(records, min_score=0.0, require_active=False):
    kept, skipped_filter, skipped_invalid = [], 0, 0
    total_tags = sum_id = sum_meta_n = name_bytes = 0
    sum_score = 0.0
    min_kept = max_kept = None
    for rec in records:
        valid = isinstance(rec, dict)
        id_v = integral_value(rec.get("id")) if valid else None
        name = rec.get("name") if valid else None
        score = rec.get("score") if valid else None
        active = rec.get("active") if valid else None
        tags = rec.get("tags") if valid else None
        meta = rec.get("meta") if valid else None
        meta_n = integral_value(meta.get("n")) if isinstance(meta, dict) else None
        meta_ok = meta is None or (
            isinstance(meta, dict)
            and (meta.get("n") is None or meta_n is not None))
        valid = (valid and id_v is not None and isinstance(name, str)
                 and isinstance(score, (int, float))
                 and not isinstance(score, bool)
                 and isinstance(active, bool)
                 and (tags is None or isinstance(tags, list)) and meta_ok)
        if not valid:
            skipped_invalid += 1
            continue
        score = float(score)
        if score < min_score or (require_active and not active):
            skipped_filter += 1
            continue
        kept.append(rec)
        total_tags += len(tags) if isinstance(tags, list) else 0
        sum_id += id_v
        sum_meta_n += meta_n or 0
        name_bytes += len(name.encode("utf-8"))
        sum_score += score
        min_kept = score if min_kept is None else min(min_kept, score)
        max_kept = score if max_kept is None else max(max_kept, score)
    summary = {
        "ok": True, "total": len(records), "kept": len(kept),
        "skipped_filter": skipped_filter, "skipped_invalid": skipped_invalid,
        "sum_score": sum_score, "min_score_kept": min_kept or 0.0,
        "max_score_kept": max_kept or 0.0, "sum_id": sum_id,
        "total_tags": total_tags, "sum_meta_n": sum_meta_n,
        "name_bytes": name_bytes,
    }
    return kept, summary


def normalize_record(rec):
    """What Pmd's f64 JSON round-trip does to a record."""
    out = {}
    for k, v in rec.items():
        if isinstance(v, bool) or v is None or isinstance(v, str):
            out[k] = v
        elif isinstance(v, (int, float)):
            f = float(v)
            out[k] = int(f) if f == int(f) and abs(f) < 9e18 else f
        elif isinstance(v, list):
            out[k] = [normalize_record(x) if isinstance(x, dict) else x
                      for x in v]
        elif isinstance(v, dict):
            out[k] = normalize_record(v)
        else:
            out[k] = v
    return out


def check_json_processor(h, name, records, config=None, raw_input=None):
    files = {"input.json": raw_input if raw_input is not None
             else json.dumps(records, ensure_ascii=False)}
    if config is not None:
        files["json_processor.config.json"] = json.dumps(config)
    r, outputs, _, _ = h.case(name, "json_processor", files)
    cfg = config or {}
    kept, summary = json_processor_oracle(
        records, cfg.get("min_score", 0.0), cfg.get("require_active", False))
    check(r.returncode == 0, f"{name} exit 0 (no FFI exit)", str(r.returncode))
    got_summary = json.loads(outputs[cfg.get("summary", "summary.json")])
    for k, want in summary.items():
        got = got_summary.get(k)
        if isinstance(want, float):
            check(got is not None and math.isclose(got, want, rel_tol=1e-12),
                  f"{name} summary {k}", f"got {got} want {want}")
        else:
            check(got == want, f"{name} summary {k}", f"got {got} want {want}")
    out_text = outputs[cfg.get("output", "output.jsonl")].decode("utf-8")
    got_kept = [json.loads(line) for line in out_text.splitlines() if line]
    check(got_kept == [normalize_record(x) for x in kept],
          f"{name} kept records vs oracle",
          f"got {len(got_kept)} want {len(kept)}")
    vals = kv(r.stdout)
    check(vals.get("status") == "ok", f"{name} stdout status", r.stdout)
    check(vals.get("kept") == str(summary["kept"]), f"{name} stdout kept")
    return r, outputs


def text_oracle(text, needle):
    data = text.encode("utf-8")
    lines = text.split("\n")
    if text.endswith("\n"):
        lines = lines[:-1]
    if text == "":
        lines = []
    words, in_word = 0, False
    for b in data:
        sep = b in (32, 9, 13, 10)
        if not sep and not in_word:
            words += 1
        in_word = not sep
    return {"bytes": len(data), "lines": len(lines), "words": words,
            "needle_lines": sum(1 for ln in lines if needle in ln)}


# ------------------------------------------------------------------ cases
def json_processor_cases(h):
    # 1. Large generated input: unicode, nested, boundary, invalid rows.
    records = []
    for i in range(20000):
        rec = {"id": i, "name": f"user-{i}-é😀",
               "score": ((i * 37) % 1000) / 10.0, "active": i % 3 != 0,
               "tags": ["x", "yy"] if i % 5 else [],
               "meta": {"city": "Hà Nội", "n": i % 7,
                        "deep": {"a": [1, {"b": None}]}}}
        if i % 5000 == 4999:
            rec["score"] = "not-a-number"      # invalid
        if i % 7000 == 6999:
            rec["id"] = 1.5                    # invalid
        records.append(rec)
    t0 = time.time()
    check_json_processor(h, "json/large-20000", records,
                         {"min_score": 50.0, "require_active": True})
    print(f"  (large case wall time {time.time()-t0:.2f}s for both runtimes)")

    # 2. Defaults, no config file.
    check_json_processor(h, "json/defaults-no-config", [
        {"id": 1, "name": "a", "score": -5, "active": False},
        {"id": 2, "name": "b", "score": 0, "active": True}])

    # 3. Empty array.
    check_json_processor(h, "json/empty-array", [],
                         {"min_score": 10, "require_active": True})

    # 4-8. Error inputs: status=error, exit still 0, error summary file.
    for name, files in [
        ("json/malformed-input", {"input.json": "{bad json"}),
        ("json/malformed-trailing", {"input.json": "[1,2] trailing"}),
        ("json/top-level-object", {"input.json": '{"a":1}'}),
        ("json/top-level-scalar", {"input.json": "42"}),
        ("json/missing-input", {}),
        ("json/malformed-config",
         {"input.json": "[]", "json_processor.config.json": "{nope"}),
        ("json/config-not-object",
         {"input.json": "[]", "json_processor.config.json": "[1]"}),
        ("json/config-wrong-type",
         {"input.json": "[]",
          "json_processor.config.json": '{"min_score":"high"}'}),
        ("json/deep-nesting-rejected",
         {"input.json": "[" * 200 + "]" * 200}),
    ]:
        r, outputs, _, _ = h.case(name, "json_processor", files)
        check(r.returncode == 0, f"{name} exit 0 despite error",
              str(r.returncode))
        check("status=error" in r.stdout, f"{name} stdout status=error",
              r.stdout)
        check(r.stdout.startswith("ERROR: "), f"{name} stdout ERROR line",
              r.stdout)
        summary = json.loads(outputs["summary.json"])
        check(summary.get("ok") is False and "error" in summary,
              f"{name} error summary", str(summary))

    # 9. Boundary scores + every invalid-record flavour, custom paths.
    records = [
        {"id": 1, "name": "edge", "score": 50.0, "active": True},
        {"id": 2, "name": "below", "score": 49.999999, "active": True},
        {"id": 3, "name": "neg", "score": -0.0, "active": True},
        {"id": 4, "name": "inactive", "score": 99, "active": False},
        "not-an-object",
        {"id": 1.5, "name": "x", "score": 99, "active": True},
        {"id": "6", "name": "x", "score": 99, "active": True},
        {"id": 7, "name": 8, "score": 99, "active": True},
        {"id": 8, "name": "x", "score": "99", "active": True},
        {"id": 9, "name": "x", "score": 99, "active": "yes"},
        {"id": 10, "name": "x", "score": 99, "active": True, "tags": "a"},
        {"id": 11, "name": "x", "score": 99, "active": True, "meta": []},
        {"id": 12, "name": "x", "score": 99, "active": True,
         "meta": {"n": 2.5}},
        {"name": "no-id", "score": 99, "active": True},
        {"id": 14, "name": "x", "active": True},
        {"id": 15, "name": "x", "score": True, "active": True},
        {"id": 16, "name": "ok-no-tags-meta", "score": 50, "active": True},
    ]
    cfg = {"input": "in/data.json", "output": "out/kept.jsonl",
           "summary": "out/summary.json", "min_score": 50.0,
           "require_active": True}
    # custom input path: feed through the generic checker by renaming
    files = {"in/data.json": json.dumps(records),
             "json_processor.config.json": json.dumps(cfg),
             "out/.keep": ""}
    r, outputs, _, _ = h.case("json/boundary+invalid+custom-paths",
                              "json_processor", files)
    kept, summary = json_processor_oracle(records, 50.0, True)
    got = json.loads(outputs["out/summary.json"])
    check(got["kept"] == summary["kept"] == 2, "json/boundary kept",
          str(got))
    check(got["skipped_invalid"] == summary["skipped_invalid"],
          "json/boundary invalid count", str(got))
    check(got["skipped_filter"] == summary["skipped_filter"],
          "json/boundary filter count", str(got))

    # 10. Unicode escapes, duplicate keys (last wins), big-integer f64
    # rounding, nested meta -- raw text so the bytes are exact.
    raw = ('[{"id":9007199254740993,"name":"caf\\u00e9 \\ud83d\\ude00",'
           '"score":10,"score":20,"active":true,'
           '"meta":{"n":3,"deep":{"x":[true,null]}}}]')
    records = json.loads(raw)
    check_json_processor(h, "json/unicode+dup-keys+big-id", records,
                         {"min_score": 15}, raw_input=raw)

    # 11. Output path in a missing directory: unhandled runtime error.
    r, _, rn, _ = h.case(
        "json/output-dir-missing", "json_processor",
        {"input.json": "[]",
         "json_processor.config.json": '{"output":"no/dir/out.jsonl"}'},
        normalize_stderr=True)
    check(r.returncode == 1, "json/output-dir-missing exit 1",
          str(r.returncode))
    check("file_write_str" in r.stderr, "json/output-dir-missing stderr",
          r.stderr)


def ffi_tool_cases(h):
    def expected(name):
        lines = [
            f"tool={name}",
            f"tool_name_bytes={len(name.encode('utf-8'))}",
            "abs_neg7=7", "abs_int_min=-2147483648", "labs_neg9=9",
            "strlen_unicode_bytes=10", "strlen_empty=0",
            f"strerror_0={os.strerror(0)}",
            f"strerror_2={os.strerror(2)}",
            f"strerror_13={os.strerror(13)}",
            f"strerror_9999={os.strerror(9999)}",
            "setenv_roundtrip=roundtrip-ok", "pid_positive=true",
        ]
        return "\n".join(lines) + "\n"

    r, _, _, _ = h.case("ffi/default-env", "ffi_tool", {})
    check(r.returncode == 0 and r.stdout == expected("ffi_tool")
          and r.stderr == "", "ffi/default-env oracle",
          f"exit={r.returncode} out={r.stdout!r} err={r.stderr!r}")

    r, _, _, _ = h.case("ffi/custom-name+exit7", "ffi_tool", {},
                        env={"PMD_FFI_TOOL_NAME": "tên-😀",
                             "PMD_FFI_TOOL_EXIT": "7"})
    check(r.returncode == 7 and r.stdout == expected("tên-😀"),
          "ffi/custom-name+exit7 oracle",
          f"exit={r.returncode} out={r.stdout!r}")

    r, _, _, _ = h.case("ffi/empty-name", "ffi_tool", {},
                        env={"PMD_FFI_TOOL_NAME": ""})
    check(r.returncode == 0 and r.stdout == expected(""),
          "ffi/empty-name oracle", f"out={r.stdout!r}")

    r, _, _, _ = h.case("ffi/exit-007", "ffi_tool", {},
                        env={"PMD_FFI_TOOL_EXIT": "007"})
    check(r.returncode == 7, "ffi/exit-007 leading zeros", str(r.returncode))

    for bad in ["abc", "999", "-1", "12x", "", " 7", "1234567"]:
        r, _, _, _ = h.case(f"ffi/bad-exit-{bad!r}", "ffi_tool", {},
                            env={"PMD_FFI_TOOL_EXIT": bad})
        check(r.returncode == 2 and r.stdout == ""
              and "PMD_FFI_TOOL_EXIT" in r.stderr,
              f"ffi/bad-exit-{bad!r} usage error",
              f"exit={r.returncode} out={r.stdout!r} err={r.stderr!r}")


def cli_tool_cases(h):
    def text_case(name, text, needle):
        cfg = {"input": "in.txt", "output": "report.json",
               "mode": "text", "needle": needle}
        r, outputs, _, _ = h.case(name, "cli_tool",
                                  {"in.txt": text,
                                   "cli_tool.config.json": json.dumps(cfg)})
        want = text_oracle(text, needle)
        check(r.returncode == 0, f"{name} exit", str(r.returncode))
        report = json.loads(outputs["report.json"])
        for k, v in want.items():
            check(report.get(k) == v, f"{name} report {k}",
                  f"got {report.get(k)} want {v}")
        vals = kv(r.stdout)
        check(vals.get("status") == "ok" and vals.get("mode") == "text",
              f"{name} stdout", r.stdout)
        check(vals.get("lines") == str(want["lines"])
              and vals.get("needle_lines") == str(want["needle_lines"]),
              f"{name} stdout counts", r.stdout)

    text_case("cli/text-unicode-crlf-no-trailing-nl",
              "hello world\nerror here\nHà Nội 😀 test\r\nlast error line",
              "error")
    text_case("cli/text-empty", "", "")
    text_case("cli/text-only-newlines", "\n\n\n", "absent")
    text_case("cli/text-unicode-needle",
              "không lỗi\ncó lỗi ở đây\nlỗi nữa", "lỗi")
    text_case("cli/text-tabs-and-spaces", "  a\t b  \n\t\n c ", "a")
    big = "".join(f"line {i} {'ERROR' if i % 7 == 0 else 'ok'} é\n"
                  for i in range(5000))
    text_case("cli/text-large-5000-lines", big, "ERROR")

    for name, raw, want_type, want_count in [
        ("cli/json-array", '[1,"é",null]', "array", 3),
        ("cli/json-object", '{"b":1,"a":[2,3]}', "object", 2),
        ("cli/json-string", '"héllo😀"', "string", 10),
        ("cli/json-number", "42.5", "number", 0),
        ("cli/json-bool", "true", "bool", 0),
        ("cli/json-null", "null", "null", 0),
    ]:
        cfg = {"input": "in.json", "output": "out.json", "mode": "json"}
        r, outputs, _, _ = h.case(name, "cli_tool",
                                  {"in.json": raw,
                                   "cli_tool.config.json": json.dumps(cfg)})
        vals = kv(r.stdout)
        check(r.returncode == 0 and vals.get("type") == want_type
              and vals.get("count") == str(want_count),
              f"{name} stdout", f"exit={r.returncode} out={r.stdout!r}")
        check(json.loads(outputs["out.json"]) == json.loads(raw),
              f"{name} normalised output")

    for name, files, want_code in [
        ("cli/missing-config", {}, 2),
        ("cli/malformed-config", {"cli_tool.config.json": "{bad"}, 2),
        ("cli/config-not-object", {"cli_tool.config.json": "[]"}, 2),
        ("cli/config-missing-field",
         {"cli_tool.config.json": '{"input":"in.txt","mode":"text"}'}, 2),
        ("cli/config-wrong-type",
         {"cli_tool.config.json":
          '{"input":1,"output":"o","mode":"text"}'}, 2),
        ("cli/config-needle-wrong-type",
         {"cli_tool.config.json":
          '{"input":"i","output":"o","mode":"text","needle":3}'}, 2),
        ("cli/unknown-mode",
         {"cli_tool.config.json":
          '{"input":"i","output":"o","mode":"yaml"}',
          "i": "x"}, 2),
        ("cli/missing-input",
         {"cli_tool.config.json":
          '{"input":"nope.txt","output":"o","mode":"text"}'}, 3),
        ("cli/malformed-json-input",
         {"cli_tool.config.json":
          '{"input":"in.json","output":"o","mode":"json"}',
          "in.json": "{bad"}, 3),
    ]:
        r, outputs, _, _ = h.case(name, "cli_tool", files)
        check(r.returncode == want_code, f"{name} exit {want_code}",
              str(r.returncode))
        check(r.stdout == "" and r.stderr.startswith("error: "),
              f"{name} stderr only", f"out={r.stdout!r} err={r.stderr!r}")
        check("o" not in outputs and "report.json" not in outputs,
              f"{name} no output file", str(sorted(outputs)))


    # Invalid UTF-8 input: file_read_str is UTF-8-only, so this is an
    # unhandled runtime error (exit 1) in both runtimes, not exit 3.
    cfg = {"input": "in.txt", "output": "report.json", "mode": "text"}
    r, _, _, _ = h.case("cli/invalid-utf8-input", "cli_tool",
                        {"in.txt": b"hello \xff\xfe world\n",
                         "cli_tool.config.json": json.dumps(cfg)},
                        normalize_stderr=True)
    check(r.returncode == 1 and "file_read_str" in r.stderr,
          "cli/invalid-utf8-input runtime error",
          f"exit={r.returncode} err={r.stderr!r}")


# ----------------------------------------------------------------- probes
def probe_program(h, name, source, env=None, stdin=None):
    """Run a throwaway .pds in both runtimes; return (interp, native)."""
    global CASES
    CASES += 1
    print(f"probe {name}")
    src = h.tmp / f"probe-{name}.pds"
    src.write_text(source, encoding="utf-8")
    binp = h.tmp / f"probe-{name}.bin"
    rb = subprocess.run([h.pmd, "build", str(src), "--target", "x86_64",
                         "-o", str(binp)], capture_output=True, text=True,
                        timeout=60)
    run_env = dict(os.environ)
    run_env.update(env or {})
    ri = subprocess.run([h.pmd, "run", str(src)], capture_output=True,
                        text=True, timeout=30, env=run_env, input=stdin,
                        cwd=h.tmp)
    rn = None
    if rb.returncode == 0:
        rn = subprocess.run([str(binp)], capture_output=True, text=True,
                            timeout=30, env=run_env, input=stdin, cwd=h.tmp)
    return ri, rn, rb


def probes(h):
    # No argv/env/stdin/exit/stderr opcode exists (1.0.24, 116 opcodes).
    for op in ["argv", "env_get", "stdin_read", "exit", "print_err"]:
        src = h.tmp / f"probe-op-{op}.pds"
        src.write_text(f"cap stdio\n%x = {op}\n%p = print_i %x\n")
        r = subprocess.run([h.pmd, "check", str(src)], capture_output=True,
                           text=True, timeout=30)
        check(r.returncode != 0 and "unknown opcode" in r.stderr,
              f"probe/no-{op}-opcode", r.stderr)
    globals()["CASES"] += 1
    print("probe no-argv/env/stdin/exit/stderr-opcodes")

    # `pmd run` rejects extra arguments; a native binary ignores argv.
    r = subprocess.run([h.pmd, "run", str(APPS["ffi_tool"]), "extra"],
                       capture_output=True, text=True, timeout=30)
    check(r.returncode != 0 and "unexpected argument" in r.stderr,
          "probe/pmd-run-rejects-args", r.stderr)
    rn = subprocess.run([str(h.native["ffi_tool"]), "extra", "--flag"],
                        capture_output=True, text=True, timeout=30)
    check(rn.returncode == 0 and "tool=ffi_tool" in rn.stdout,
          "probe/native-ignores-argv", f"exit={rn.returncode}")
    globals()["CASES"] += 1
    print("probe argv-handling")

    # Bare getenv of an unset variable: runtime error, exit 1, both.
    ri, rn, _ = probe_program(h, "getenv-unset", """
cap stdio, ffi
%k = const_str "PMD_CLI_TOOLS_DEFINITELY_UNSET"
%v = ffi_call_str "libc.so.6" "getenv" "s:s" %k
%p = print_str %v
""")
    check(ri.returncode == 1 and rn.returncode == 1
          and "null char*" in ri.stderr and "null char*" in rn.stderr,
          "probe/getenv-unset-runtime-error",
          f"interp={ri.returncode}/{ri.stderr!r} native={rn.returncode}/{rn.stderr!r}")

    # Printed stdout survives FFI exit in both runtimes (1.0.24:
    # the interpreter streams each line as it prints).
    ri, rn, _ = probe_program(h, "ffi-exit-print-loss", """
cap stdio, ffi
%msg = const_str "before-exit"
%p = print_str %msg
%code = const_i64 7
%r = ffi_call_i64 "libc.so.6" "exit" "i:i" %code
""")
    check(ri.returncode == 7 and ri.stdout == "before-exit\n",
          "probe/ffi-exit-interp-stdout-kept",
          f"exit={ri.returncode} out={ri.stdout!r}")
    check(rn.returncode == 7 and rn.stdout == "before-exit\n",
          "probe/ffi-exit-native-stdout-kept",
          f"exit={rn.returncode} out={rn.stdout!r}")

    # Runtime error likewise keeps prior stdout in both runtimes.
    ri, rn, _ = probe_program(h, "error-print-loss", """
cap stdio
%msg = const_str "line1"
%p = print_str %msg
%z = const_i64 0
%one = const_i64 1
%q = div_i %one %z
%p2 = print_i %q
""")
    check(ri.returncode == 1 and ri.stdout == "line1\n",
          "probe/runtime-error-interp-stdout-kept", repr(ri.stdout))
    check(rn.returncode == 1 and rn.stdout == "line1\n",
          "probe/runtime-error-native-stdout-kept", repr(rn.stdout))

    # Mixing print_* with FFI write(1) stays in program order in
    # both runtimes.
    ri, rn, _ = probe_program(h, "print-ffi-order", """
cap stdio, ffi
%a = const_str "print-1"
%p1 = print_str %a
%msg = const_str "ffi-write-2\\n"
%fd = const_i64 1
%len = str_len %msg
%n = ffi_call_i64 "libc.so.6" "write" "i:isi" %fd %msg %len
%b = const_str "print-3"
%p2 = print_str %b
""")
    check(rn.stdout == "print-1\nffi-write-2\nprint-3\n",
          "probe/print-ffi-order-native", repr(rn.stdout))
    check(ri.stdout == "print-1\nffi-write-2\nprint-3\n",
          "probe/print-ffi-order-interp", repr(ri.stdout))

    # /dev/stdin via file_read_str works in both (Linux-only workaround).
    ri, rn, _ = probe_program(h, "dev-stdin", """
cap stdio, fs_read
%path = const_str "/dev/stdin"
%c = file_read_str %path
%p = print_str %c
""", stdin="piped-hello\n")
    check(ri.returncode == 0 and ri.stdout == "piped-hello\n\n"
          and rn.returncode == 0 and rn.stdout == ri.stdout,
          "probe/dev-stdin-workaround",
          f"interp={ri.stdout!r} native={rn.stdout!r}")

    # Host-effect opcodes inside a function work in both runtimes
    # (native x86_64 segfaulted here before 1.0.24).
    host_in_fn = {
        "file-exists": ('cap stdio, fs_read\n'
                        'fn f(str) -> bool {\n %p = param 0\n'
                        ' %e = file_exists %p\n %r = return %e\n}\n'
                        '%p = const_str "x"\n%e = call f %p\n'
                        '%q = print_bool %e\n'),
        "file-read": ('cap stdio, fs_read\n'
                      'fn f(str) -> str {\n %p = param 0\n'
                      ' %c = file_read_str %p\n %r = return %c\n}\n'
                      '%p = const_str "/dev/null"\n%c = call f %p\n'
                      '%q = print_str %c\n'),
        "ffi-call": ('cap stdio, ffi\n'
                     'fn f(i64) -> i64 {\n %x = param 0\n'
                     ' %a = ffi_call_i64 "libc.so.6" "abs" "w:i" %x\n'
                     ' %r = return %a\n}\n'
                     '%n = const_i64 -9\n%a = call f %n\n%q = print_i %a\n'),
        "time-now": ('cap stdio, clock\n'
                     'fn f() -> i64 {\n %t = time_now_ms\n'
                     ' %r = return %t\n}\n'
                     '%t = call f\n%z = const_i64 0\n'
                     '%a = cmp_gt_i %t %z\n%q = print_bool %a\n'),
    }
    for label, source in host_in_fn.items():
        ri, rn, _ = probe_program(h, f"host-in-fn-{label}", source)
        check(ri.returncode == 0, f"probe/host-in-fn-{label} interp ok",
              f"exit={ri.returncode} err={ri.stderr!r}")
        check(rn.returncode == 0 and rn.stdout == ri.stdout,
              f"probe/host-in-fn-{label} native ok, stdout parity",
              f"exit={rn.returncode} out={rn.stdout!r} err={rn.stderr!r}")

    # ...while print_*, file_write_str and random_* in a function are OK.
    ri, rn, _ = probe_program(h, "safe-ops-in-fn", """
cap stdio, fs_write, random
fn f(str) -> i64 {
  %p = param 0
  %msg = const_str "from-fn\\n"
  %w = file_write_str %p %msg
  %seed = const_i64 42
  %s = random_seed %seed
  %hundred = const_i64 100
  %roll = random_range %hundred
  %q = print_i %roll
  %r = return %w
}
%p = const_str "safe-ops-out.txt"
%w = call f %p
%q = print_i %w
""")
    check(ri.returncode == 0 and rn.returncode == 0
          and ri.stdout == rn.stdout == "74\n8\n",
          "probe/print+file-write+random-in-fn-ok",
          f"interp={ri.stdout!r} native={rn.stdout!r}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pmd")
    ap.add_argument("--keep", action="store_true",
                    help="keep the temporary work directory")
    args = ap.parse_args()
    pmd = find_pmd(args.pmd)
    version = subprocess.run([str(pmd), "--version"], capture_output=True,
                             text=True).stdout.strip()
    print(version)
    h = Harness(pmd, keep=args.keep)
    json_processor_cases(h)
    ffi_tool_cases(h)
    cli_tool_cases(h)
    probes(h)
    if not args.keep:
        shutil.rmtree(h.tmp, ignore_errors=True)
    print(f"\n{CASES} cases, {CHECKS} checks, "
          f"{CHECKS - len(FAILURES)} passed, {len(FAILURES)} failed")
    if FAILURES:
        print("FAILURES:")
        for f in FAILURES:
            print(f"  {f}")
        return 1
    print("ALL PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
