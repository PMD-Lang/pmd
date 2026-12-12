#!/usr/bin/env python3
"""Full Pmd benchmark suite (interpreter vs native, plus Rust/Node/Python).

One command, from anywhere:

    python3 benchmarks/bench.py

It builds the release toolchain first if the binary is missing or older
than the sources (`cargo build --release`, using ~/.cargo/bin when cargo
is not on PATH), then measures, on this machine:

  * Pmd interpreter (`pmd run`) vs AOT native (`pmd build --target x86_64`)
    for fib/recursion, strings, JSON, vector/SIMD, arrays (create/set/get
    and a 100k scan), file I/O, and startup;
  * the same fib/strings/JSON/vector/arrays/startup workloads in Rust
    (`rustc -O`), Node, and Python (Go is reported as not measured when
    no `go` binary is present);
  * Pmd Web HTTP throughput/latency (`pmd serve`, Python http.client,
    single keep-alive connection, sequential requests);
  * verifier time (`pmd check`) for generated 1k/10k/100k-frame programs;
  * compile time (pmd native build, rustc -O, clean toolchain build in a
    temp copy) and binary sizes.

Method: wall clock including process startup, best of N runs (N is
printed per table). Outputs of every implementation of a workload are
asserted equal (float formatting normalized) before timings are trusted.
Results are printed as Markdown tables; see benchmarks/RESULTS.md for a
recorded run with machine details and limitations.

Flags: --quick (fewer runs / smaller HTTP sample), --skip-http,
--skip-clean-build, --skip-build (use the existing release binary as-is).
"""

import argparse
import http.client
import os
import platform
import shutil
import socket
import subprocess
import sys
import tempfile
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PMD = os.path.join(ROOT, "target", "release", "pmd")

PMD_PROGRAMS = {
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
    "strings slice/concat/len/index x200k": """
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
    "vector arena 1M f64, 10 passes": """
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
    "arrays create/set/get x200k (size 16)": """
cap stdio
%size = const_i64 16
%idx = const_i64 15
%seven = const_i64 7
%n = const_i64 200000
loop %n {
  %i = loop_index
  %arr = array_i64_new %size %i
  %arr2 = array_i64_set %arr %idx %seven
  %v = array_i64_get %arr2 %idx
  %len = array_len %arr2
}
%p = print_i %v
%p2 = print_i %len
""",
    "arrays scan get x100k (size 100k)": """
cap stdio
%size = const_i64 100000
%fill = const_i64 7
%arr = array_i64_new %size %fill
%n = const_i64 100000
loop %n {
  %i = loop_index
  %v = array_i64_get %arr %i
  %w = add_i %v %i
}
%p = print_i %w
""",
    "file write+read 44B x2000": """
cap stdio, fs_read, fs_write
%path = const_str "bench_io.txt"
%content = const_str "hello from Pmd benchmark payload 0123456789\\n"
%n = const_i64 2000
loop %n {
  %written = file_write_str %path %content
  %back = file_read_str %path
  %len = str_len %back
}
%p = print_i %len
""",
    "startup (print hello)": """
cap stdio
%s = const_str "hello"
%p = print_str %s
""",
}

CROSS = [
    "fib(27) recursion",
    "strings slice/concat/len/index x200k",
    "json parse/get/stringify x200k",
    "vector arena 1M f64, 10 passes",
    "arrays create/set/get x200k (size 16)",
    "arrays scan get x100k (size 100k)",
    "startup (print hello)",
]

RUST_SRC = {
    "fib(27) recursion": """
fn fib(n: i64) -> i64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }
fn main() { println!("{}", fib(27)); }
""",
    "strings slice/concat/len/index x200k": """
fn main() {
    let base = "hello, Pmd native runtime";
    let (mut len, mut at) = (0usize, 0usize);
    for _ in 0..200_000 {
        let head = &base[0..5];
        let joined = format!("{}{}", head, base);
        len = joined.len();
        at = joined.find(head).unwrap();
    }
    println!("{}\\n{}", len, at);
}
""",
    # Rust std has no JSON; hand-rolled minimal parser/stringifier for this
    # fixed document shape only (no serde). Less work than a general JSON
    # library -- see RESULTS.md limitations.
    "json parse/get/stringify x200k": """
fn main() {
    let text = "{\\"name\\":\\"Pmd\\",\\"scores\\":[10,20,30,40],\\"stable\\":true}";
    let (mut len, mut count) = (0usize, 0usize);
    for _ in 0..200_000 {
        let start = text.find("\\"scores\\":[").unwrap() + 10;
        let end = text[start..].find(']').unwrap() + start;
        let scores: Vec<i64> = text[start..end].split(',')
            .map(|s| s.parse().unwrap()).collect();
        count = scores.len();
        let out = format!(
            "{{\\"name\\":\\"Pmd\\",\\"scores\\":[{}],\\"stable\\":true}}",
            scores.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(","));
        len = out.len();
    }
    println!("{}\\n{}", len, count);
}
""",
    "vector arena 1M f64, 10 passes": """
fn main() {
    let data: Vec<f64> = (0..1_000_000).map(|i| (i % 1000) as f64).collect();
    let mut sum = 0.0f64;
    for _ in 0..10 {
        sum = 0.0;
        for &x in &data {
            let y = x * x + 1.0;
            if y > 500_000.0 { sum += y; }
        }
    }
    println!("{}", sum as i64);
}
""",
    "arrays create/set/get x200k (size 16)": """
fn main() {
    let (mut v, mut len) = (0i64, 0usize);
    for i in 0..200_000i64 {
        let mut arr = vec![i; 16];
        arr[15] = 7;
        v = arr[15];
        len = arr.len();
    }
    println!("{}\\n{}", v, len);
}
""",
    "arrays scan get x100k (size 100k)": """
fn main() {
    let arr = vec![7i64; 100_000];
    let mut w = 0i64;
    for i in 0..100_000usize { w = arr[i] + i as i64; }
    println!("{}", w);
}
""",
    "startup (print hello)": 'fn main() { println!("hello"); }\n',
}

NODE_SRC = {
    "fib(27) recursion": """
function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
console.log(fib(27));
""",
    "strings slice/concat/len/index x200k": """
const base = "hello, Pmd native runtime";
let len = 0, at = 0;
for (let i = 0; i < 200000; i++) {
  const head = base.slice(0, 5);
  const joined = head + base;
  len = joined.length;
  at = joined.indexOf(head);
}
console.log(len + "\\n" + at);
""",
    "json parse/get/stringify x200k": """
const text = '{"name":"Pmd","scores":[10,20,30,40],"stable":true}';
let len = 0, count = 0;
for (let i = 0; i < 200000; i++) {
  const doc = JSON.parse(text);
  count = doc.scores.length;
  len = JSON.stringify(doc).length;
}
console.log(len + "\\n" + count);
""",
    "vector arena 1M f64, 10 passes": """
const data = new Float64Array(1000000);
for (let i = 0; i < 1000000; i++) data[i] = i % 1000;
let sum = 0;
for (let p = 0; p < 10; p++) {
  sum = 0;
  for (let i = 0; i < 1000000; i++) {
    const y = data[i] * data[i] + 1;
    if (y > 500000) sum += y;
  }
}
console.log(sum);
""",
    "arrays create/set/get x200k (size 16)": """
let v = 0, len = 0;
for (let i = 0; i < 200000; i++) {
  const arr = new Array(16).fill(i);
  arr[15] = 7;
  v = arr[15];
  len = arr.length;
}
console.log(v + "\\n" + len);
""",
    "arrays scan get x100k (size 100k)": """
const arr = new Array(100000).fill(7);
let w = 0;
for (let i = 0; i < 100000; i++) w = arr[i] + i;
console.log(w);
""",
    "startup (print hello)": 'console.log("hello");\n',
}

PYTHON_SRC = {
    "fib(27) recursion": """
import sys
sys.setrecursionlimit(10000)
def fib(n):
    return n if n < 2 else fib(n - 1) + fib(n - 2)
print(fib(27))
""",
    "strings slice/concat/len/index x200k": """
base = "hello, Pmd native runtime"
length = at = 0
for _ in range(200000):
    head = base[0:5]
    joined = head + base
    length = len(joined)
    at = joined.index(head)
print(length)
print(at)
""",
    "json parse/get/stringify x200k": """
import json
text = '{"name":"Pmd","scores":[10,20,30,40],"stable":true}'
length = count = 0
for _ in range(200000):
    doc = json.loads(text)
    count = len(doc["scores"])
    length = len(json.dumps(doc, separators=(",", ":")))
print(length)
print(count)
""",
    "vector arena 1M f64, 10 passes": """
data = [float(i % 1000) for i in range(1000000)]
total = 0.0
for _ in range(10):
    total = 0.0
    for x in data:
        y = x * x + 1.0
        if y > 500000.0:
            total += y
print(int(total))
""",
    "arrays create/set/get x200k (size 16)": """
v = length = 0
for i in range(200000):
    arr = [i] * 16
    arr[15] = 7
    v = arr[15]
    length = len(arr)
print(v)
print(length)
""",
    "arrays scan get x100k (size 100k)": """
arr = [7] * 100000
w = 0
for i in range(100000):
    w = arr[i] + i
print(w)
""",
    "startup (print hello)": 'print("hello")\n',
}


def normalize(out):
    lines = []
    for line in out.strip().splitlines():
        line = line.strip()
        if line.endswith(".0"):
            line = line[:-2]
        lines.append(line)
    return "\n".join(lines)


def time_best(cmd, runs, cwd=None):
    best, out = None, None
    for _ in range(runs):
        t0 = time.perf_counter()
        proc = subprocess.run(cmd, capture_output=True, text=True, cwd=cwd)
        dt = time.perf_counter() - t0
        if proc.returncode != 0:
            raise RuntimeError(f"{cmd} failed rc={proc.returncode}: {proc.stderr[:500]}")
        out = proc.stdout
        best = dt if best is None else min(best, dt)
    return best, out


def ms(seconds):
    return f"{seconds * 1000:.1f}"


def tool_version(cmd):
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
        return (proc.stdout or proc.stderr).strip().splitlines()[0]
    except Exception:
        return "not found"


def machine_info():
    cpu = "unknown"
    try:
        with open("/proc/cpuinfo") as f:
            for line in f:
                if line.startswith("model name"):
                    cpu = line.split(":", 1)[1].strip()
                    break
    except OSError:
        pass
    mem = "unknown"
    try:
        with open("/proc/meminfo") as f:
            for line in f:
                if line.startswith("MemTotal"):
                    mem = f"{int(line.split()[1]) / 1048576:.1f} GiB"
                    break
    except OSError:
        pass
    os_name = platform.platform()
    try:
        with open("/etc/os-release") as f:
            for line in f:
                if line.startswith("PRETTY_NAME"):
                    os_name = line.split("=", 1)[1].strip().strip('"')
                    break
    except OSError:
        pass
    return cpu, mem, os_name


def ensure_built(skip_build):
    if skip_build:
        if not os.path.exists(PMD):
            sys.exit("--skip-build but target/release/pmd does not exist")
        return None
    stale = not os.path.exists(PMD)
    if not stale:
        bin_mtime = os.path.getmtime(PMD)
        for base in ("src", "runtime"):
            for dirpath, _dirs, files in os.walk(os.path.join(ROOT, base)):
                for name in files:
                    if os.path.getmtime(os.path.join(dirpath, name)) > bin_mtime:
                        stale = True
        if os.path.getmtime(os.path.join(ROOT, "Cargo.toml")) > bin_mtime:
            stale = True
    if not stale:
        print("release binary is up to date (no rebuild needed)", file=sys.stderr)
        return 0.0
    cargo = shutil.which("cargo") or os.path.expanduser("~/.cargo/bin/cargo")
    print("building release toolchain (cargo build --release) ...", file=sys.stderr)
    t0 = time.perf_counter()
    proc = subprocess.run([cargo, "build", "--release"], cwd=ROOT,
                          capture_output=True, text=True)
    dt = time.perf_counter() - t0
    if proc.returncode != 0:
        sys.exit(f"cargo build --release failed:\n{proc.stderr[-3000:]}")
    return dt


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def bench_http(tmp, rounds, requests):
    proj = os.path.join(tmp, "webbench")
    subprocess.run([PMD, "new", "--web", proj], check=True,
                   capture_output=True, text=True)
    port = free_port()
    server = subprocess.Popen(
        [PMD, "serve", proj, "--port", str(port)],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        deadline = time.time() + 15
        while True:
            try:
                conn = http.client.HTTPConnection("127.0.0.1", port, timeout=2)
                conn.request("GET", "/health")
                resp = conn.getresponse()
                resp.read()
                conn.close()
                if resp.status == 200:
                    break
            except OSError:
                if time.time() > deadline:
                    raise RuntimeError("pmd serve did not come up")
                time.sleep(0.1)
        rows = []
        for path in ("/api/hello", "/health", "/"):
            best = None
            for _ in range(rounds):
                conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
                lat = []
                body_len = 0
                t0 = time.perf_counter()
                for _i in range(requests):
                    s = time.perf_counter()
                    conn.request("GET", path)
                    resp = conn.getresponse()
                    body = resp.read()
                    lat.append(time.perf_counter() - s)
                    body_len = len(body)
                    assert resp.status == 200, (path, resp.status)
                dt = time.perf_counter() - t0
                conn.close()
                lat.sort()
                row = (requests / dt, lat[len(lat) // 2] * 1000,
                       lat[min(len(lat) - 1, int(len(lat) * 0.99))] * 1000,
                       body_len)
                if best is None or row[0] > best[0]:
                    best = row
            rows.append((path,) + best)
        return rows
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()


def gen_verifier_program(frames):
    lines = ["cap stdio", "%one = const_i64 1", "%v0 = const_i64 0"]
    for i in range(1, frames - 2):
        lines.append(f"%v{i} = add_i %v{i - 1} %one")
    lines.append(f"%p = print_i %v{frames - 3}")
    return "\n".join(lines) + "\n"


def clean_toolchain_build(tmp):
    dst = os.path.join(tmp, "clean-tree")
    shutil.copytree(ROOT, dst, ignore=shutil.ignore_patterns(
        "target", ".git", "dist", "__pycache__"))
    cargo = shutil.which("cargo") or os.path.expanduser("~/.cargo/bin/cargo")
    t0 = time.perf_counter()
    proc = subprocess.run([cargo, "build", "--release", "--offline"],
                          cwd=dst, capture_output=True, text=True)
    dt = time.perf_counter() - t0
    if proc.returncode != 0:
        raise RuntimeError(f"clean build failed:\n{proc.stderr[-2000:]}")
    return dt


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--quick", action="store_true",
                    help="fewer runs (best of 3, HTTP 1x500, no clean build)")
    ap.add_argument("--skip-http", action="store_true")
    ap.add_argument("--skip-clean-build", action="store_true")
    ap.add_argument("--skip-build", action="store_true",
                    help="use existing target/release/pmd as-is")
    args = ap.parse_args()

    runs = 3 if args.quick else 5
    startup_runs = 10 if args.quick else 20
    http_rounds, http_requests = (1, 500) if args.quick else (3, 2000)

    build_s = ensure_built(args.skip_build)
    cpu, mem, os_name = machine_info()
    rustc = shutil.which("rustc") or os.path.expanduser("~/.cargo/bin/rustc")
    node = shutil.which("node")
    go = shutil.which("go")

    print("# Pmd benchmark results (this run)\n")
    print(f"- Machine: {cpu}, {os.cpu_count()} vCPU visible, {mem} RAM, "
          f"{os_name}, {platform.machine()}, kernel {platform.release()}")
    print(f"- pmd: {tool_version([PMD, '--version'])}; "
          f"rustc: {tool_version([rustc, '--version'])}; "
          f"node: {tool_version([node, '--version']) if node else 'not found'}; "
          f"python: {platform.python_version()}; "
          f"go: {tool_version([go, 'version']) if go else 'NOT INSTALLED (not measured)'}")
    print(f"- Method: wall clock incl. process startup, best of {runs} runs "
          f"(startup: best of {startup_runs}); outputs cross-checked equal.")
    if build_s:
        print(f"- Release toolchain rebuild before measuring: {build_s:.1f} s "
              f"(incremental; see clean build below).")
    print()

    with tempfile.TemporaryDirectory() as tmp:
        pmd_times, native_bins = {}, {}
        for name, src in PMD_PROGRAMS.items():
            src_path = os.path.join(tmp, "bench.pds")
            bin_path = os.path.join(tmp, "bench_native")
            with open(src_path, "w") as f:
                f.write(src)
            compile_s, _ = time_best(
                [PMD, "build", src_path, "--target", "x86_64", "-o", bin_path], 3)
            n = startup_runs if name.startswith("startup") else runs
            t_interp, out_i = time_best([PMD, "run", src_path], n, cwd=tmp)
            t_native, out_n = time_best([bin_path], n, cwd=tmp)
            assert normalize(out_i) == normalize(out_n), (name, out_i, out_n)
            pmd_times[name] = (t_interp, t_native, normalize(out_i), compile_s)
            native_bins[name] = os.path.getsize(bin_path)
            if name in ("startup (print hello)", "fib(27) recursion"):
                shutil.copy(bin_path, os.path.join(
                    tmp, "pmd_" + ("hello" if "startup" in name else "fib")))

        print(f"## Pmd interpreter vs AOT native (best of {runs}, ms, "
              f"startup included; startup row best of {startup_runs})\n")
        print("| Workload | Interpreter | Native | Native speedup |")
        print("|---|---:|---:|---:|")
        for name, (t_i, t_n, _out, _c) in pmd_times.items():
            print(f"| {name} | {ms(t_i)} | {ms(t_n)} | {t_i / t_n:.1f}x |")
        print()

        cross = {}
        for name in CROSS:
            n = startup_runs if name.startswith("startup") else runs
            expected = pmd_times[name][2]
            row = {}
            rs_path = os.path.join(tmp, "bench.rs")
            rs_bin = os.path.join(tmp, "bench_rs")
            with open(rs_path, "w") as f:
                f.write(RUST_SRC[name])
            rustc_s, _ = time_best([rustc, "-O", rs_path, "-o", rs_bin], 3)
            t, out = time_best([rs_bin], n, cwd=tmp)
            assert normalize(out) == expected, (name, "rust", out, expected)
            row["rust"] = t
            row["rustc_s"] = rustc_s
            if name in ("startup (print hello)", "fib(27) recursion"):
                shutil.copy(rs_bin, os.path.join(
                    tmp, "rust_" + ("hello" if "startup" in name else "fib")))
            if node:
                js_path = os.path.join(tmp, "bench.js")
                with open(js_path, "w") as f:
                    f.write(NODE_SRC[name])
                t, out = time_best([node, js_path], n, cwd=tmp)
                assert normalize(out) == expected, (name, "node", out, expected)
                row["node"] = t
            py_path = os.path.join(tmp, "bench.py")
            with open(py_path, "w") as f:
                f.write(PYTHON_SRC[name])
            t, out = time_best([sys.executable, py_path], n, cwd=tmp)
            assert normalize(out) == expected, (name, "python", out, expected)
            row["python"] = t
            cross[name] = row

        print(f"## Cross-language, same workload (best of {runs}, ms, "
              f"startup included; startup row best of {startup_runs})\n")
        print("| Workload | Pmd interp | Pmd native | Rust -O | Node | Python |")
        print("|---|---:|---:|---:|---:|---:|")
        for name in CROSS:
            t_i, t_n = pmd_times[name][0], pmd_times[name][1]
            r = cross[name]
            node_s = ms(r["node"]) if "node" in r else "n/a"
            print(f"| {name} | {ms(t_i)} | {ms(t_n)} | {ms(r['rust'])} | "
                  f"{node_s} | {ms(r['python'])} |")
        if not go:
            print("\nRust JSON is a hand-rolled minimal parser for this fixed "
                  "document (std has no JSON, no serde): it does less work "
                  "than a general JSON library and is not a like-for-like "
                  "library comparison. Go: not measured (no go binary on "
                  "this machine).")
        print()

        if not args.skip_http:
            rows = bench_http(tmp, http_rounds, http_requests)
            print(f"## Pmd Web HTTP (`pmd serve`, Python http.client, single "
                  f"keep-alive connection, sequential; best of {http_rounds} "
                  f"rounds x {http_requests} requests)\n")
            print("| Path | req/s | p50 (ms) | p99 (ms) | body bytes |")
            print("|---|---:|---:|---:|---:|")
            for path, rps, p50, p99, body_len in rows:
                print(f"| GET {path} | {rps:.0f} | {p50:.3f} | {p99:.3f} | {body_len} |")
            print("\nSingle-connection sequential client: measures "
                  "per-request latency on loopback, not maximum server "
                  "throughput under concurrency. Server per-request log "
                  "lines go to /dev/null.\n")

        print(f"## Verifier (`pmd check`, generated add-chain, best of {runs})\n")
        print("| Frames | Source bytes | Check (ms) | frames/s |")
        print("|---:|---:|---:|---:|")
        for frames in (1_000, 10_000, 100_000):
            src = gen_verifier_program(frames)
            path = os.path.join(tmp, f"big{frames}.pds")
            with open(path, "w") as f:
                f.write(src)
            t, _out = time_best([PMD, "check", path], runs)
            print(f"| {frames:,} | {len(src):,} | {ms(t)} | {frames / t:,.0f} |")
        print()

        print("## Compile time (best of 3) and binary size\n")
        print("| Item | Time | Size |")
        print("|---|---:|---:|")
        print(f"| `pmd build --target x86_64` fib(27) | "
              f"{ms(pmd_times['fib(27) recursion'][3])} ms | "
              f"{native_bins['fib(27) recursion']:,} B native binary |")
        print(f"| `pmd build --target x86_64` hello (strings) | "
              f"{ms(pmd_times['startup (print hello)'][3])} ms | "
              f"{native_bins['startup (print hello)']:,} B native binary |")
        print(f"| `rustc -O` fib(27) | {cross['fib(27) recursion']['rustc_s']:.2f} s | "
              f"{os.path.getsize(os.path.join(tmp, 'rust_fib')):,} B binary |")
        print(f"| `rustc -O` hello | {cross['startup (print hello)']['rustc_s']:.2f} s | "
              f"{os.path.getsize(os.path.join(tmp, 'rust_hello')):,} B binary |")
        stripped = os.path.join(tmp, "rust_hello_stripped")
        shutil.copy(os.path.join(tmp, "rust_hello"), stripped)
        if shutil.which("strip"):
            subprocess.run(["strip", stripped], check=True)
            print(f"| Rust hello, stripped | - | {os.path.getsize(stripped):,} B |")
        print(f"| `pmd` toolchain binary | - | {os.path.getsize(PMD):,} B |")
        if node:
            print(f"| Node runtime binary (no per-program binary) | - | "
                  f"{os.path.getsize(os.path.realpath(node)):,} B |")
        print(f"| Python runtime binary (no per-program binary) | - | "
              f"{os.path.getsize(os.path.realpath(sys.executable)):,} B |")
        if not args.quick and not args.skip_clean_build:
            clean_s = clean_toolchain_build(tmp)
            print(f"| Clean toolchain build (`cargo build --release`, "
                  f"temp copy, no target/) | {clean_s:.1f} s | - |")
        print()


if __name__ == "__main__":
    main()
