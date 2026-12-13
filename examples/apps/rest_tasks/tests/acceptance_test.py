#!/usr/bin/env python3
"""Independent acceptance test for rest_tasks (Pmd 1.0.24).

Starts `pmd serve` on a free loopback port with the database in a
temporary working directory, then exercises the HTTP API from Python.
No test state is written into the app directory.

Usage:
    python3 tests/acceptance_test.py
    PMD_BIN=/path/to/pmd python3 tests/acceptance_test.py

Binary lookup order: $PMD_BIN, the repo target/release/pmd,
`pmd` on PATH, then the glibc tarball in ../../dist (extracted to a
temp dir). The glibc build is required: the musl build cannot dlopen
libsqlite3.
"""
import concurrent.futures
import json
import os
import shutil
import socket
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.request

APP_DIR = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOKEN = {"x-api-token": "demo-token"}

passed = 0
failed = 0
failures = []


def check(name, cond, detail=""):
    global passed, failed
    if cond:
        passed += 1
        print(f"PASS {name}")
    else:
        failed += 1
        failures.append(name)
        print(f"FAIL {name} {detail}")


def find_pmd(tmp):
    env = os.environ.get("PMD_BIN")
    if env and os.path.isfile(env):
        return env
    known = os.path.join(APP_DIR, "..", "..", "target", "release", "pmd")
    if os.path.isfile(known):
        return known
    on_path = shutil.which("pmd")
    if on_path:
        return on_path
    tarball = os.path.join(APP_DIR, "..", "..", "dist",
                           "pmd-1.0.24-linux-x86_64-glibc.tar.gz")
    if os.path.isfile(tarball):
        with tarfile.open(tarball) as tf:
            tf.extractall(tmp)
        for root, _dirs, files in os.walk(tmp):
            if "pmd" in files:
                return os.path.join(root, "pmd")
    raise SystemExit("pmd binary not found; set PMD_BIN")


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Client:
    def __init__(self, base):
        self.base = base

    def req(self, method, path, body=None, headers=None, raw=None):
        data = raw
        hdrs = dict(headers or {})
        if body is not None:
            data = json.dumps(body).encode()
            hdrs.setdefault("content-type", "application/json")
        request = urllib.request.Request(self.base + path, data=data,
                                         method=method, headers=hdrs)
        try:
            with urllib.request.urlopen(request, timeout=15) as resp:
                return resp.status, resp.read().decode()
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode()

    def api(self, method, path, body=None, headers=None, raw=None):
        hdrs = dict(TOKEN)
        hdrs.update(headers or {})
        status, text = self.req(method, path, body=body, headers=hdrs, raw=raw)
        try:
            return status, json.loads(text)
        except ValueError:
            return status, text


def main():
    with tempfile.TemporaryDirectory(prefix="rest_tasks_test_") as tmp:
        pmd = find_pmd(tmp)
        version = subprocess.run([pmd, "--help"], capture_output=True,
                                 text=True)
        version = (version.stdout + version.stderr).splitlines()[0]
        print(f"binary: {pmd}\n{version}")

        # Static verification of the handler.
        r = subprocess.run([pmd, "check", os.path.join(APP_DIR, "src/main.pds")],
                           capture_output=True, text=True)
        check("pmd check handler", r.returncode == 0, r.stdout + r.stderr)

        # Native AOT build of the handler (result recorded, not assumed):
        # the binary runs main (a hint); HTTP serving stays interpreter-side.
        native = os.path.join(tmp, "rest_tasks_native")
        r = subprocess.run([pmd, "build", os.path.join(APP_DIR, "src/main.pds"),
                            "--target", "x86_64", "-o", native],
                           capture_output=True, text=True)
        check("native AOT build x86_64", r.returncode == 0 and os.path.isfile(native),
              r.stdout + r.stderr)
        if r.returncode == 0:
            r2 = subprocess.run([native], capture_output=True, text=True, timeout=10)
            check("native binary runs main hint",
                  r2.returncode == 0 and "pmd serve" in r2.stdout,
                  f"rc={r2.returncode} out={r2.stdout!r} err={r2.stderr!r}")

        port = free_port()
        base = f"http://127.0.0.1:{port}"
        server = subprocess.Popen(
            [pmd, "serve", APP_DIR, "--port", str(port), "--host", "127.0.0.1"],
            cwd=tmp, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        try:
            c = Client(base)
            deadline = time.time() + 15
            while True:
                try:
                    status, _ = c.req("GET", "/health")
                    if status == 200:
                        break
                except Exception:
                    pass
                if time.time() > deadline or server.poll() is not None:
                    raise SystemExit("server did not start")
                time.sleep(0.1)

            # --- static web app ---
            status, text = c.req("GET", "/")
            check("static index", status == 200 and "Tasks" in text, f"{status}")
            status, text = c.req("GET", "/style.css")
            check("static css", status == 200 and "font-family" in text, f"{status}")
            status, text = c.req("GET", "/app.js")
            check("static js calls api", status == 200 and "/api/tasks" in text, f"{status}")
            status, _ = c.req("GET", "/no-such-page.html")
            check("static unknown 404", status == 404, f"{status}")

            # --- auth ---
            status, _ = c.req("GET", "/api/tasks")
            check("auth missing 401", status == 401, f"{status}")
            status, _ = c.req("GET", "/api/tasks", headers={"x-api-token": "wrong"})
            check("auth wrong 401", status == 401, f"{status}")
            status, _ = c.req("GET", "/api/tasks",
                              headers={"x-api-token": "demo-tokenXYZ"})
            check("auth token suffix 401", status == 401, f"{status}")
            status, data = c.req("GET", "/api/tasks",
                                 headers={"authorization": "Bearer demo-token"})
            check("auth bearer ok", status == 200, f"{status} {data}")

            # --- CRUD basics ---
            status, data = c.api("GET", "/api/tasks")
            check("list empty", status == 200 and data["total"] == 0
                  and data["tasks"] == [], f"{status} {data}")
            status, data = c.api("POST", "/api/tasks", {"title": "first"})
            check("create 201", status == 201 and data["task"]["title"] == "first"
                  and data["task"]["done"] is False, f"{status} {data}")
            first_id = data["task"]["id"]
            status, data = c.api("POST", "/api/tasks",
                                 {"title": "second", "done": True})
            second_id = data["task"]["id"]
            check("create done=true", status == 201 and data["task"]["done"] is True
                  and second_id != first_id, f"{status} {data}")
            status, data = c.api("GET", f"/api/tasks/{first_id}")
            check("get one", status == 200 and data["task"]["id"] == first_id,
                  f"{status} {data}")
            status, data = c.api("PUT", f"/api/tasks/{first_id}",
                                 {"title": "first v2", "done": True})
            check("put full replace", status == 200
                  and data["task"] == {"id": first_id, "title": "first v2",
                                       "done": True}, f"{status} {data}")
            status, data = c.api("PATCH", f"/api/tasks/{first_id}", {"done": False})
            check("patch partial keeps title", status == 200
                  and data["task"]["title"] == "first v2"
                  and data["task"]["done"] is False, f"{status} {data}")
            status, data = c.api("PATCH", f"/api/tasks/{first_id}",
                                 {"title": "first v3"})
            check("patch title only", status == 200
                  and data["task"]["title"] == "first v3", f"{status} {data}")

            # --- pagination ---
            for i in range(3):
                c.api("POST", "/api/tasks", {"title": f"page-{i}"})
            status, data = c.api("GET", "/api/tasks?limit=2&offset=0")
            check("pagination page1", status == 200 and len(data["tasks"]) == 2
                  and data["total"] == 5 and data["limit"] == 2
                  and data["offset"] == 0, f"{status} {data}")
            page1_ids = [t["id"] for t in data["tasks"]]
            status, data = c.api("GET", "/api/tasks?limit=2&offset=2")
            check("pagination page2 disjoint", status == 200
                  and len(data["tasks"]) == 2
                  and not set(page1_ids) & {t["id"] for t in data["tasks"]},
                  f"{status} {data}")
            status, data = c.api("GET", "/api/tasks?offset=99")
            check("pagination offset beyond end", status == 200
                  and data["tasks"] == [] and data["total"] == 5,
                  f"{status} {data}")
            for q in ("limit=0", "limit=101", "limit=abc", "limit=-1",
                      "limit=", "offset=-1", "offset=1.5"):
                status, _ = c.api("GET", f"/api/tasks?{q}")
                check(f"pagination invalid {q} 400", status == 400, f"{status}")

            # --- 404 / 405 ---
            status, _ = c.api("GET", "/api/tasks/999999")
            check("get missing 404", status == 404, f"{status}")
            status, _ = c.api("GET", "/api/tasks/abc")
            check("get non-numeric id 404", status == 404, f"{status}")
            status, _ = c.api("GET", "/api/unknown")
            check("unknown api 404", status == 404, f"{status}")
            status, _ = c.api("DELETE", "/api/tasks")
            check("collection DELETE 405", status == 405, f"{status}")
            status, _ = c.api("POST", f"/api/tasks/{first_id}", {"title": "x"})
            check("item POST 405", status == 405, f"{status}")
            status, _ = c.api("PUT", "/api/tasks/999999",
                              {"title": "x", "done": False})
            check("put missing 404", status == 404, f"{status}")
            status, _ = c.api("DELETE", "/api/tasks/999999")
            check("delete missing 404", status == 404, f"{status}")

            # --- validation ---
            cases = [
                ("invalid json", dict(raw=b"{not json")),
                ("empty body", dict(raw=b"")),
                ("array body", dict(body=[1, 2])),
                ("title missing", dict(body={"done": True})),
                ("title empty", dict(body={"title": ""})),
                ("title whitespace", dict(body={"title": "   "})),
                ("title wrong type", dict(body={"title": 42})),
                ("title too long", dict(body={"title": "x" * 121})),
                ("done wrong type", dict(body={"title": "ok", "done": "yes"})),
            ]
            for name, kw in cases:
                status, _ = c.api("POST", "/api/tasks", **kw)
                check(f"validation {name} 400", status == 400, f"{status}")
            status, _ = c.api("PATCH", f"/api/tasks/{first_id}", {})
            check("validation patch empty 400", status == 400, f"{status}")
            status, _ = c.api("PUT", f"/api/tasks/{first_id}", {"title": "only"})
            check("validation put missing done 400", status == 400, f"{status}")
            status, data = c.api("POST", "/api/tasks", {"title": "x" * 120})
            check("title exactly 120 bytes ok", status == 201, f"{status}")
            if status == 201:
                c.api("DELETE", f"/api/tasks/{data['task']['id']}")

            # --- Unicode, quotes, injection-shaped payload ---
            tricky = "O'Brien; DROP TABLE tasks;-- \\ ünïcödé ✓ tiếng Việt"
            status, data = c.api("POST", "/api/tasks", {"title": tricky})
            check("unicode+quote create", status == 201
                  and data["task"]["title"] == tricky, f"{status} {data}")
            tricky_id = data["task"]["id"] if status == 201 else -1
            status, data = c.api("GET", f"/api/tasks/{tricky_id}")
            check("unicode+quote roundtrip", status == 200
                  and data["task"]["title"] == tricky, f"{status} {data}")
            status, data = c.api("GET", "/api/tasks?limit=1")
            check("table intact after injection payload",
                  status == 200 and data["total"] == 6, f"{status} {data}")
            status, data = c.api("PATCH", f"/api/tasks/{tricky_id}",
                                 {"title": "'''"})
            check("patch all-quotes title", status == 200
                  and data["task"]["title"] == "'''", f"{status} {data}")

            # --- delete ---
            status, data = c.api("DELETE", f"/api/tasks/{second_id}")
            check("delete ok", status == 200 and data.get("deleted") is True,
                  f"{status} {data}")
            status, _ = c.api("GET", f"/api/tasks/{second_id}")
            check("get after delete 404", status == 404, f"{status}")
            status, _ = c.api("DELETE", f"/api/tasks/{second_id}")
            check("delete again 404", status == 404, f"{status}")

            status, _ = c.api("GET", "/api/tasks/")
            check("trailing slash 404", status == 404, f"{status}")
            status, data = c.api("POST", "/api/tasks",
                                 {"title": "extra field", "unknown": 1})
            check("unknown field ignored", status == 201, f"{status} {data}")
            if status == 201:
                c.api("DELETE", f"/api/tasks/{data['task']['id']}")

            # --- concurrency: 40 POSTs, 8 workers ---
            status, before = c.api("GET", "/api/tasks?limit=1")
            total_before = before["total"]

            def create_one(i):
                title = f"conc-{i:02d} 'q' ünï ✓"
                s, d = c.api("POST", "/api/tasks", {"title": title})
                return i, title, s, d

            with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
                results = list(pool.map(create_one, range(40)))
            ok_status = all(s == 201 for _i, _t, s, _d in results)
            check("concurrency 40 POST all 201", ok_status,
                  str([(i, s) for i, _t, s, _d in results if s != 201]))
            ids = [d["task"]["id"] for _i, _t, _s, d in results]
            check("concurrency ids unique", len(set(ids)) == 40, str(ids))
            payloads_ok = all(d["task"]["title"] == t
                              for _i, t, _s, d in results)
            check("concurrency payloads exact", payloads_ok)
            status, data = c.api("GET", "/api/tasks?limit=100&offset=0")
            titles = {t["title"] for t in data["tasks"]}
            check("concurrency no lost rows",
                  status == 200 and data["total"] == total_before + 40
                  and all(f"conc-{i:02d} 'q' ünï ✓" in titles for i in range(40)),
                  f"total={data.get('total')} before={total_before}")
        finally:
            server.terminate()
            try:
                server.wait(timeout=5)
            except subprocess.TimeoutExpired:
                server.kill()

        # --- persistence: same working directory, fresh server ---
        check("db file created in server cwd",
              os.path.isfile(os.path.join(tmp, "rest_tasks.db")))
        server2 = subprocess.Popen(
            [pmd, "serve", APP_DIR, "--port", str(port), "--host", "127.0.0.1"],
            cwd=tmp, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        try:
            deadline = time.time() + 15
            while True:
                try:
                    status, data = c.api("GET", "/api/tasks?limit=1")
                    if status == 200:
                        break
                except Exception:
                    pass
                if time.time() > deadline or server2.poll() is not None:
                    raise SystemExit("second server did not start")
                time.sleep(0.1)
            check("data survives restart", data["total"] == total_before + 40,
                  f"total={data.get('total')}")
        finally:
            server2.terminate()
            try:
                server2.wait(timeout=5)
            except subprocess.TimeoutExpired:
                server2.kill()

    print(f"\n{passed} passed, {failed} failed")
    if failures:
        print("failures:", ", ".join(failures))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
