#!/usr/bin/env python3
"""Proof-pack check: serve the Pmd API + static site with Pmd itself,
smoke-test every route (including SQLite writes), then run a real HTTP
load test and print the measured numbers as JSON.

Usage:
    python3 benchmarks/proof_pack.py [--pmd PATH] [--port N]
        [--requests N] [--concurrency N] [--website-dir DIR]

Defaults: --pmd target/release/pmd, port 18099, 2000 requests,
16 concurrent keep-alive connections, load target GET /api/items
(SQLite-backed). With --website-dir, that directory is also served by
Pmd and /, /vi/ (when present) and /llms.txt are smoke-tested.

Only the Python standard library is used. Numbers are measured on the
machine that runs this script; shared hosts are noisy, so treat them
as a reproducibility check, not a marketing claim.
"""

import argparse
import http.client
import json
import os
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def request(port, method, path, body=None):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=10)
    headers = {"Content-Type": "application/json"} if body else {}
    conn.request(method, path, body=body, headers=headers)
    resp = conn.getresponse()
    data = body = resp.read().decode("utf-8", "replace")
    conn.close()
    return resp.status, data


def wait_ready(port, proc, timeout=15.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"server exited early with code {proc.returncode}")
        try:
            status, _ = request(port, "GET", "/health")
            if status == 200:
                return
        except OSError:
            time.sleep(0.1)
    raise RuntimeError("server did not become ready")


def load_test(port, path, total, concurrency):
    latencies = []
    errors = []
    lock = threading.Lock()
    per_thread = [total // concurrency] * concurrency
    for i in range(total % concurrency):
        per_thread[i] += 1

    def worker(count):
        conn = http.client.HTTPConnection("127.0.0.1", port, timeout=30)
        local = []
        try:
            for _ in range(count):
                start = time.perf_counter()
                conn.request("GET", path)
                resp = conn.getresponse()
                body = resp.read()
                local.append((time.perf_counter() - start) * 1000.0)
                if resp.status != 200:
                    with lock:
                        errors.append(f"status {resp.status}: {body[:160]!r}")
        except OSError as exc:
            with lock:
                errors.append(str(exc))
        finally:
            conn.close()
            with lock:
                latencies.extend(local)

    threads = [threading.Thread(target=worker, args=(n,)) for n in per_thread]
    start = time.perf_counter()
    for t in threads:
        t.start()
    for t in threads:
        t.join()
    elapsed = time.perf_counter() - start
    latencies.sort()

    def pct(p):
        if not latencies:
            return None
        idx = min(len(latencies) - 1, int(len(latencies) * p / 100.0))
        return round(latencies[idx], 3)

    return {
        "path": path,
        "requests": len(latencies),
        "concurrency": concurrency,
        "errors": errors[:5],
        "error_count": len(errors),
        "elapsed_s": round(elapsed, 3),
        "req_per_s": round(len(latencies) / elapsed, 1) if elapsed else None,
        "latency_ms": {
            "p50": pct(50),
            "p95": pct(95),
            "p99": pct(99),
            "mean": round(statistics.mean(latencies), 3) if latencies else None,
        },
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--pmd", default=os.path.join(ROOT, "target/release/pmd"))
    ap.add_argument("--port", type=int, default=18099)
    ap.add_argument("--requests", type=int, default=2000)
    ap.add_argument("--concurrency", type=int, default=16)
    ap.add_argument("--website-dir", default=None)
    args = ap.parse_args()

    api = os.path.join(ROOT, "examples/proof_pack/api.pds")
    public = os.path.join(ROOT, "examples/proof_pack/public")
    results = {"smoke": {}, "load": []}

    with tempfile.TemporaryDirectory() as workdir:
        proc = subprocess.Popen(
            [args.pmd, "serve", api, "--port", str(args.port),
             "--docroot", public],
            cwd=workdir, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            text=True,
        )
        try:
            wait_ready(args.port, proc)
            for name, method, path, body, want in [
                ("health", "GET", "/health", None, 200),
                ("static_index", "GET", "/", None, 200),
                ("api_hello", "GET", "/api/hello", None, 200),
                ("api_items_seed", "GET", "/api/items", None, 200),
                ("api_items_create", "POST", "/api/items",
                 json.dumps({"name": "proof-pack"}), 201),
                ("api_items_after_create", "GET", "/api/items", None, 200),
                ("api_items_bad_json", "POST", "/api/items", "not json", 400),
                ("api_items_bad_name", "POST", "/api/items",
                 json.dumps({"name": "x'; DROP TABLE items;--"}), 400),
                ("api_404", "GET", "/api/nope", None, 404),
            ]:
                status, data = request(args.port, method, path, body)
                results["smoke"][name] = {"status": status, "body": data[:200]}
                if status != want:
                    raise RuntimeError(f"{name}: got {status}, want {want}: {data}")
            items = json.loads(results["smoke"]["api_items_after_create"]["body"])
            names = [row["name"] for row in items["items"]]
            assert names == ["ada", "grace", "proof-pack"], names
            results["sqlite_rows"] = names
            results["load"].append(load_test(
                args.port, "/api/items", args.requests, args.concurrency))
            results["load"].append(load_test(
                args.port, "/api/hello", args.requests, args.concurrency))
            results["load"].append(load_test(
                args.port, "/", args.requests, args.concurrency))
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()

    if args.website_dir:
        port = args.port + 1
        proc = subprocess.Popen(
            [args.pmd, "serve", args.website_dir, "--port", str(port)],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, text=True,
        )
        try:
            wait_ready(port, proc)
            site = {}
            for path in ["/", "/vi/", "/llms.txt", "/health"]:
                status, _ = request(port, "GET", path)
                site[path] = status
            results["website"] = site
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()

    print(json.dumps(results, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
