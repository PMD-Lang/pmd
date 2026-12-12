#!/usr/bin/env python3
"""Full Pmd benchmark suite (interpreter vs native, plus Rust/Go/C/C++/Java/Zig/Node/Deno/Bun/Python).

One command, from anywhere:

    python3 benchmarks/bench.py

It builds the release toolchain first if the binary is missing or older
than the sources (`cargo build --release`, using ~/.cargo/bin when cargo
is not on PATH), then measures, on this machine:

  * Pmd interpreter (`pmd run`) vs AOT native (`pmd build --target x86_64`)
    for fib/recursion, strings, JSON, vector/SIMD, arrays (create/set/get
    and a 100k scan), file I/O, and startup;
  * the same fib/strings/JSON/vector/arrays/file-I/O/startup workloads
    in Rust (`rustc -O`), Go (`go build`, stdlib encoding/json), C
    (`gcc -O2`), C++ (`g++ -O2`), Java (`javac` + `java`, JIT warmup
    included in process time), Zig (`zig build-exe -O ReleaseFast`,
    std.json), Node, Deno, Bun, and Python. A language is reported as
    not measured when its toolchain is absent; ~/workspace/tools/<lang>
    is checked as a fallback. JSON in Rust/C/C++/Java is a hand-rolled
    minimal parser for this fixed document (no JSON in those stdlibs
    as used here) and does less work than a general JSON library;
    Go/Zig/Node/Deno/Bun/Python/Pmd use their real JSON support.
  * Pmd Web HTTP throughput/latency (`pmd serve`, Python http.client,
    single keep-alive connection, sequential requests), plus the same
    client against a Go net/http server serving the same bodies;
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
    "file write+read 44B x2000",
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
    "file write+read 44B x2000": """
fn main() {
    let content = "hello from Pmd benchmark payload 0123456789\\n";
    let mut len = 0usize;
    for _ in 0..2000 {
        std::fs::write("bench_io.txt", content).unwrap();
        len = std::fs::read_to_string("bench_io.txt").unwrap().len();
    }
    println!("{}", len);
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
    "file write+read 44B x2000": """
const fs = require("fs");
const content = "hello from Pmd benchmark payload 0123456789\\n";
let len = 0;
for (let i = 0; i < 2000; i++) {
  fs.writeFileSync("bench_io.txt", content);
  len = fs.readFileSync("bench_io.txt", "utf8").length;
}
console.log(len);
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
    "file write+read 44B x2000": """
content = "hello from Pmd benchmark payload 0123456789\\n"
length = 0
for _ in range(2000):
    with open("bench_io.txt", "w") as f:
        f.write(content)
    with open("bench_io.txt") as f:
        length = len(f.read())
print(length)
""",
    "startup (print hello)": 'print("hello")\n',
}


GO_SRC = {
    "fib(27) recursion": """
package main

import "fmt"

func fib(n int64) int64 {
	if n < 2 {
		return n
	}
	return fib(n-1) + fib(n-2)
}

func main() { fmt.Println(fib(27)) }
""",
    "strings slice/concat/len/index x200k": """
package main

import (
	"fmt"
	"strings"
)

func main() {
	base := "hello, Pmd native runtime"
	length, at := 0, 0
	for i := 0; i < 200000; i++ {
		head := base[0:5]
		joined := head + base
		length = len(joined)
		at = strings.Index(joined, head)
	}
	fmt.Println(length)
	fmt.Println(at)
}
""",
    "json parse/get/stringify x200k": """
package main

import (
	"encoding/json"
	"fmt"
)

func main() {
	text := []byte(`{"name":"Pmd","scores":[10,20,30,40],"stable":true}`)
	length, count := 0, 0
	for i := 0; i < 200000; i++ {
		var doc map[string]interface{}
		if err := json.Unmarshal(text, &doc); err != nil {
			panic(err)
		}
		count = len(doc["scores"].([]interface{}))
		out, err := json.Marshal(doc)
		if err != nil {
			panic(err)
		}
		length = len(out)
	}
	fmt.Println(length)
	fmt.Println(count)
}
""",
    "vector arena 1M f64, 10 passes": """
package main

import "fmt"

func main() {
	data := make([]float64, 1000000)
	for i := range data {
		data[i] = float64(i % 1000)
	}
	sum := 0.0
	for p := 0; p < 10; p++ {
		sum = 0
		for _, x := range data {
			y := x*x + 1
			if y > 500000 {
				sum += y
			}
		}
	}
	fmt.Println(int64(sum))
}
""",
    "arrays create/set/get x200k (size 16)": """
package main

import "fmt"

func main() {
	v, length := int64(0), 0
	for i := int64(0); i < 200000; i++ {
		arr := make([]int64, 16)
		for j := range arr {
			arr[j] = i
		}
		arr[15] = 7
		v = arr[15]
		length = len(arr)
	}
	fmt.Println(v)
	fmt.Println(length)
}
""",
    "arrays scan get x100k (size 100k)": """
package main

import "fmt"

func main() {
	arr := make([]int64, 100000)
	for i := range arr {
		arr[i] = 7
	}
	w := int64(0)
	for i := 0; i < 100000; i++ {
		w = arr[i] + int64(i)
	}
	fmt.Println(w)
}
""",
    "file write+read 44B x2000": """
package main

import (
	"fmt"
	"os"
)

func main() {
	content := []byte("hello from Pmd benchmark payload 0123456789\\n")
	length := 0
	for i := 0; i < 2000; i++ {
		if err := os.WriteFile("bench_io.txt", content, 0o644); err != nil {
			panic(err)
		}
		back, err := os.ReadFile("bench_io.txt")
		if err != nil {
			panic(err)
		}
		length = len(back)
	}
	fmt.Println(length)
}
""",
    "startup (print hello)": """
package main

import "fmt"

func main() { fmt.Println("hello") }
""",
}

GO_HTTP_SRC = """
package main

import (
	"fmt"
	"net/http"
	"os"
	"time"
)

var start = time.Now()

func main() {
	mux := http.NewServeMux()
	mux.HandleFunc("/api/hello", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		fmt.Fprint(w, `{"message":"hello from Pmd","service":"pmd-web"}`)
	})
	mux.HandleFunc("/health", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		fmt.Fprintf(w, `{"status":"ok","uptime_seconds":%d}`, int(time.Since(start).Seconds()))
	})
	mux.HandleFunc("/", func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Content-Type", "text/html; charset=utf-8")
		fmt.Fprint(w, INDEX_HTML)
	})
	addr := "127.0.0.1:" + os.Args[1]
	if err := http.ListenAndServe(addr, mux); err != nil {
		panic(err)
	}
}
"""


C_SRC = {
    "fib(27) recursion": r'''
#include <stdio.h>
#include <stdint.h>
static int64_t fib(int64_t n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
int main(void) { printf("%lld\n", (long long)fib(27)); return 0; }
''',
    "strings slice/concat/len/index x200k": r'''
#include <stdio.h>
#include <string.h>
int main(void) {
    const char *base = "hello, Pmd native runtime";
    size_t blen = strlen(base);
    long length = 0, at = 0;
    char joined[64];
    for (int i = 0; i < 200000; i++) {
        memcpy(joined, base, 5);
        memcpy(joined + 5, base, blen + 1);
        length = (long)strlen(joined);
        char head[6];
        memcpy(head, base, 5);
        head[5] = 0;
        const char *found = strstr(joined, head);
        at = found ? (long)(found - joined) : -1;
    }
    printf("%ld\n%ld\n", length, at);
    return 0;
}
''',
    # Hand-rolled minimal JSON for this fixed document (C stdlib has
    # no JSON): parse the scores array, rebuild the document string.
    "json parse/get/stringify x200k": r'''
#include <stdio.h>
#include <string.h>
#include <stdlib.h>
int main(void) {
    const char *text = "{\"name\":\"Pmd\",\"scores\":[10,20,30,40],\"stable\":true}";
    long length = 0, count = 0;
    char out[128];
    for (int i = 0; i < 200000; i++) {
        const char *start = strstr(text, "\"scores\":[") + 10;
        const char *end = strchr(start, ']');
        char buf[64];
        size_t n = (size_t)(end - start);
        memcpy(buf, start, n);
        buf[n] = 0;
        long scores[16];
        count = 0;
        char *save = NULL;
        for (char *tok = strtok_r(buf, ",", &save); tok;
             tok = strtok_r(NULL, ",", &save)) {
            scores[count++] = strtol(tok, NULL, 10);
        }
        int pos = snprintf(out, sizeof out,
                           "{\"name\":\"Pmd\",\"scores\":[");
        for (long j = 0; j < count; j++) {
            pos += snprintf(out + pos, sizeof out - pos, "%s%ld",
                            j ? "," : "", scores[j]);
        }
        pos += snprintf(out + pos, sizeof out - pos,
                        "],\"stable\":true}");
        length = pos;
    }
    printf("%ld\n%ld\n", length, count);
    return 0;
}
''',
    "vector arena 1M f64, 10 passes": r'''
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
int main(void) {
    double *data = malloc(1000000 * sizeof(double));
    for (int i = 0; i < 1000000; i++) data[i] = i % 1000;
    double sum = 0;
    for (int p = 0; p < 10; p++) {
        sum = 0;
        for (int i = 0; i < 1000000; i++) {
            double y = data[i] * data[i] + 1;
            if (y > 500000) sum += y;
        }
    }
    printf("%lld\n", (long long)(int64_t)sum);
    return 0;
}
''',
    "arrays create/set/get x200k (size 16)": r'''
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
int main(void) {
    int64_t v = 0;
    long length = 0;
    for (int64_t i = 0; i < 200000; i++) {
        int64_t *arr = malloc(16 * sizeof(int64_t));
        for (int j = 0; j < 16; j++) arr[j] = i;
        arr[15] = 7;
        v = arr[15];
        length = 16;
        free(arr);
    }
    printf("%lld\n%ld\n", (long long)v, length);
    return 0;
}
''',
    "arrays scan get x100k (size 100k)": r'''
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
int main(void) {
    int64_t *arr = malloc(100000 * sizeof(int64_t));
    for (int i = 0; i < 100000; i++) arr[i] = 7;
    int64_t w = 0;
    for (int i = 0; i < 100000; i++) w = arr[i] + i;
    printf("%lld\n", (long long)w);
    return 0;
}
''',
    "file write+read 44B x2000": r'''
#include <stdio.h>
#include <string.h>
int main(void) {
    const char *content = "hello from Pmd benchmark payload 0123456789\n";
    long length = 0;
    char buf[256];
    for (int i = 0; i < 2000; i++) {
        FILE *f = fopen("bench_io.txt", "w");
        fputs(content, f);
        fclose(f);
        f = fopen("bench_io.txt", "r");
        size_t n = fread(buf, 1, sizeof buf, f);
        fclose(f);
        length = (long)n;
    }
    printf("%ld\n", length);
    return 0;
}
''',
    "startup (print hello)": r'''
#include <stdio.h>
int main(void) { printf("hello\n"); return 0; }
''',
}

CPP_SRC = {
    "fib(27) recursion": r'''
#include <cstdint>
#include <cstdio>
static int64_t fib(int64_t n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
int main() { std::printf("%lld\n", (long long)fib(27)); }
''',
    "strings slice/concat/len/index x200k": r'''
#include <cstdio>
#include <string>
int main() {
    std::string base = "hello, Pmd native runtime";
    long length = 0, at = 0;
    for (int i = 0; i < 200000; i++) {
        std::string head = base.substr(0, 5);
        std::string joined = head + base;
        length = (long)joined.size();
        at = (long)joined.find(head);
    }
    std::printf("%ld\n%ld\n", length, at);
}
''',
    # Hand-rolled minimal JSON for this fixed document (no JSON in
    # the C++ standard library as used here).
    "json parse/get/stringify x200k": r'''
#include <cstdio>
#include <string>
#include <vector>
int main() {
    std::string text = "{\"name\":\"Pmd\",\"scores\":[10,20,30,40],\"stable\":true}";
    long length = 0, count = 0;
    for (int i = 0; i < 200000; i++) {
        size_t start = text.find("\"scores\":[") + 10;
        size_t end = text.find(']', start);
        std::string inner = text.substr(start, end - start);
        std::vector<long> scores;
        size_t pos = 0;
        while (pos < inner.size()) {
            size_t comma = inner.find(',', pos);
            scores.push_back(std::stol(inner.substr(pos, comma - pos)));
            if (comma == std::string::npos) break;
            pos = comma + 1;
        }
        count = (long)scores.size();
        std::string out = "{\"name\":\"Pmd\",\"scores\":[";
        for (size_t j = 0; j < scores.size(); j++) {
            if (j) out += ",";
            out += std::to_string(scores[j]);
        }
        out += "],\"stable\":true}";
        length = (long)out.size();
    }
    std::printf("%ld\n%ld\n", length, count);
}
''',
    "vector arena 1M f64, 10 passes": r'''
#include <cstdint>
#include <cstdio>
#include <vector>
int main() {
    std::vector<double> data(1000000);
    for (int i = 0; i < 1000000; i++) data[i] = i % 1000;
    double sum = 0;
    for (int p = 0; p < 10; p++) {
        sum = 0;
        for (double x : data) {
            double y = x * x + 1;
            if (y > 500000) sum += y;
        }
    }
    std::printf("%lld\n", (long long)(int64_t)sum);
}
''',
    "arrays create/set/get x200k (size 16)": r'''
#include <cstdint>
#include <cstdio>
#include <vector>
int main() {
    int64_t v = 0;
    long length = 0;
    for (int64_t i = 0; i < 200000; i++) {
        std::vector<int64_t> arr(16, i);
        arr[15] = 7;
        v = arr[15];
        length = (long)arr.size();
    }
    std::printf("%lld\n%ld\n", (long long)v, length);
}
''',
    "arrays scan get x100k (size 100k)": r'''
#include <cstdint>
#include <cstdio>
#include <vector>
int main() {
    std::vector<int64_t> arr(100000, 7);
    int64_t w = 0;
    for (int i = 0; i < 100000; i++) w = arr[i] + i;
    std::printf("%lld\n", (long long)w);
}
''',
    "file write+read 44B x2000": r'''
#include <cstdio>
#include <fstream>
#include <sstream>
#include <string>
int main() {
    std::string content = "hello from Pmd benchmark payload 0123456789\n";
    long length = 0;
    for (int i = 0; i < 2000; i++) {
        { std::ofstream f("bench_io.txt"); f << content; }
        std::ifstream f("bench_io.txt");
        std::ostringstream ss;
        ss << f.rdbuf();
        length = (long)ss.str().size();
    }
    std::printf("%ld\n", length);
}
''',
    "startup (print hello)": r'''
#include <cstdio>
int main() { std::printf("hello\n"); }
''',
}

JAVA_SRC = {
    "fib(27) recursion": r'''
public class Bench {
    static long fib(long n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); }
    public static void main(String[] args) { System.out.println(fib(27)); }
}
''',
    "strings slice/concat/len/index x200k": r'''
public class Bench {
    public static void main(String[] args) {
        String base = "hello, Pmd native runtime";
        long length = 0, at = 0;
        for (int i = 0; i < 200000; i++) {
            String head = base.substring(0, 5);
            String joined = head + base;
            length = joined.length();
            at = joined.indexOf(head);
        }
        System.out.println(length);
        System.out.println(at);
    }
}
''',
    # Hand-rolled minimal JSON for this fixed document (no JSON in
    # the JDK standard library as used here).
    "json parse/get/stringify x200k": r'''
public class Bench {
    public static void main(String[] args) {
        String text = "{\"name\":\"Pmd\",\"scores\":[10,20,30,40],\"stable\":true}";
        long length = 0, count = 0;
        for (int i = 0; i < 200000; i++) {
            int start = text.indexOf("\"scores\":[") + 10;
            int end = text.indexOf(']', start);
            String[] parts = text.substring(start, end).split(",");
            count = parts.length;
            StringBuilder out = new StringBuilder("{\"name\":\"Pmd\",\"scores\":[");
            for (int j = 0; j < parts.length; j++) {
                if (j > 0) out.append(',');
                out.append(Long.parseLong(parts[j]));
            }
            out.append("],\"stable\":true}");
            length = out.length();
        }
        System.out.println(length);
        System.out.println(count);
    }
}
''',
    "vector arena 1M f64, 10 passes": r'''
public class Bench {
    public static void main(String[] args) {
        double[] data = new double[1000000];
        for (int i = 0; i < data.length; i++) data[i] = i % 1000;
        double sum = 0;
        for (int p = 0; p < 10; p++) {
            sum = 0;
            for (double x : data) {
                double y = x * x + 1;
                if (y > 500000) sum += y;
            }
        }
        System.out.println((long) sum);
    }
}
''',
    "arrays create/set/get x200k (size 16)": r'''
import java.util.Arrays;
public class Bench {
    public static void main(String[] args) {
        long v = 0, length = 0;
        for (long i = 0; i < 200000; i++) {
            long[] arr = new long[16];
            Arrays.fill(arr, i);
            arr[15] = 7;
            v = arr[15];
            length = arr.length;
        }
        System.out.println(v);
        System.out.println(length);
    }
}
''',
    "arrays scan get x100k (size 100k)": r'''
import java.util.Arrays;
public class Bench {
    public static void main(String[] args) {
        long[] arr = new long[100000];
        Arrays.fill(arr, 7);
        long w = 0;
        for (int i = 0; i < arr.length; i++) w = arr[i] + i;
        System.out.println(w);
    }
}
''',
    "file write+read 44B x2000": r'''
import java.nio.file.Files;
import java.nio.file.Path;
public class Bench {
    public static void main(String[] args) throws Exception {
        String content = "hello from Pmd benchmark payload 0123456789\n";
        Path path = Path.of("bench_io.txt");
        long length = 0;
        for (int i = 0; i < 2000; i++) {
            Files.writeString(path, content);
            length = Files.readString(path).length();
        }
        System.out.println(length);
    }
}
''',
    "startup (print hello)": r'''
public class Bench {
    public static void main(String[] args) { System.out.println("hello"); }
}
''',
}

ZIG_SRC = {
    "fib(27) recursion": r'''
const std = @import("std");
fn fib(n: i64) i64 {
    return if (n < 2) n else fib(n - 1) + fib(n - 2);
}
pub fn main(init: std.process.Init) !void {
    const io = init.io;
    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(io, &buf);
    try w.interface.print("{d}\n", .{fib(27)});
    try w.interface.flush();
}
''',
    "strings slice/concat/len/index x200k": r'''
const std = @import("std");
pub fn main(init: std.process.Init) !void {
    const io = init.io;
    var arena = std.heap.ArenaAllocator.init(std.heap.smp_allocator);
    const alloc = arena.allocator();
    const base = "hello, Pmd native runtime";
    var length: usize = 0;
    var at: usize = 0;
    for (0..200000) |_| {
        const head = base[0..5];
        const joined = try std.mem.concat(alloc, u8, &.{ head, base });
        length = joined.len;
        at = std.mem.indexOf(u8, joined, head).?;
    }
    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(io, &buf);
    try w.interface.print("{d}\n{d}\n", .{ length, at });
    try w.interface.flush();
}
''',
    "json parse/get/stringify x200k": r'''
const std = @import("std");
pub fn main(init: std.process.Init) !void {
    const io = init.io;
    var arena = std.heap.ArenaAllocator.init(std.heap.smp_allocator);
    const alloc = arena.allocator();
    const text = "{\"name\":\"Pmd\",\"scores\":[10,20,30,40],\"stable\":true}";
    var length: usize = 0;
    var count: usize = 0;
    for (0..200000) |_| {
        const doc = try std.json.parseFromSlice(std.json.Value, alloc, text, .{});
        count = doc.value.object.get("scores").?.array.items.len;
        const out = try std.json.Stringify.valueAlloc(alloc, doc.value, .{});
        length = out.len;
    }
    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(io, &buf);
    try w.interface.print("{d}\n{d}\n", .{ length, count });
    try w.interface.flush();
}
''',
    "vector arena 1M f64, 10 passes": r'''
const std = @import("std");
pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const alloc = std.heap.smp_allocator;
    const data = try alloc.alloc(f64, 1000000);
    for (data, 0..) |*x, i| x.* = @floatFromInt(i % 1000);
    var sum: f64 = 0;
    for (0..10) |_| {
        sum = 0;
        for (data) |x| {
            const y = x * x + 1;
            if (y > 500000) sum += y;
        }
    }
    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(io, &buf);
    try w.interface.print("{d}\n", .{@as(i64, @intFromFloat(sum))});
    try w.interface.flush();
}
''',
    "arrays create/set/get x200k (size 16)": r'''
const std = @import("std");
pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const alloc = std.heap.smp_allocator;
    var v: i64 = 0;
    var length: usize = 0;
    for (0..200000) |i| {
        const arr = try alloc.alloc(i64, 16);
        @memset(arr, @intCast(i));
        arr[15] = 7;
        v = arr[15];
        length = arr.len;
        alloc.free(arr);
    }
    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(io, &buf);
    try w.interface.print("{d}\n{d}\n", .{ v, length });
    try w.interface.flush();
}
''',
    "arrays scan get x100k (size 100k)": r'''
const std = @import("std");
pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const alloc = std.heap.smp_allocator;
    const arr = try alloc.alloc(i64, 100000);
    @memset(arr, 7);
    var w: i64 = 0;
    for (arr, 0..) |x, i| w = x + @as(i64, @intCast(i));
    var buf: [64]u8 = undefined;
    var out = std.Io.File.stdout().writer(io, &buf);
    try out.interface.print("{d}\n", .{w});
    try out.interface.flush();
}
''',
    "file write+read 44B x2000": r'''
const std = @import("std");
pub fn main(init: std.process.Init) !void {
    const io = init.io;
    const alloc = std.heap.smp_allocator;
    const content = "hello from Pmd benchmark payload 0123456789\n";
    var length: usize = 0;
    for (0..2000) |_| {
        try std.Io.Dir.cwd().writeFile(io, .{ .sub_path = "bench_io.txt", .data = content });
        const back = try std.Io.Dir.cwd().readFileAlloc(io, "bench_io.txt", alloc, .limited(1 << 20));
        length = back.len;
        alloc.free(back);
    }
    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(io, &buf);
    try w.interface.print("{d}\n", .{length});
    try w.interface.flush();
}
''',
    "startup (print hello)": r'''
const std = @import("std");
pub fn main(init: std.process.Init) !void {
    const io = init.io;
    var buf: [64]u8 = undefined;
    var w = std.Io.File.stdout().writer(io, &buf);
    try w.interface.print("hello\n", .{});
    try w.interface.flush();
}
''',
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
        return measure_http(port, rounds, requests)
    finally:
        server.terminate()
        try:
            server.wait(timeout=5)
        except subprocess.TimeoutExpired:
            server.kill()


def measure_http(port, rounds, requests):
    """Same sequential keep-alive client for every HTTP server."""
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


def bench_http_go(tmp, go, index_html, rounds, requests):
    """Go net/http serving the same bodies as the Pmd Web scaffold:
    /api/hello JSON, /health JSON, / the scaffold index.html."""
    go_dir = os.path.join(tmp, "gohttp")
    os.makedirs(go_dir, exist_ok=True)
    src = GO_HTTP_SRC.replace("INDEX_HTML", "`" + index_html.replace("`", "") + "`")
    with open(os.path.join(go_dir, "main.go"), "w") as f:
        f.write(src)
    go_bin = os.path.join(tmp, "go_http")
    subprocess.run([go, "build", "-o", go_bin, "main.go"], cwd=go_dir,
                   check=True, capture_output=True, text=True)
    port = free_port()
    server = subprocess.Popen([go_bin, str(port)],
                              stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL)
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
                    raise RuntimeError("go http server did not come up")
                time.sleep(0.1)
        return measure_http(port, rounds, requests)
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

    def find_tool(name, *fallbacks):
        found = shutil.which(name)
        if found:
            return found
        for path in fallbacks:
            path = os.path.expanduser(path)
            if os.path.exists(path):
                return path
        return None

    go = find_tool("go", "~/workspace/tools/go/bin/go")
    gcc = find_tool("gcc")
    gxx = find_tool("g++")
    javac = find_tool("javac", "~/workspace/tools/jdk/bin/javac")
    java = find_tool("java", "~/workspace/tools/jdk/bin/java")
    zig = find_tool("zig", "~/workspace/tools/zig/zig")
    deno = find_tool("deno", "~/workspace/tools/deno/deno")
    bun = find_tool("bun", "~/.bun/bin/bun")

    print("# Pmd benchmark results (this run)\n")
    print(f"- Machine: {cpu}, {os.cpu_count()} vCPU visible, {mem} RAM, "
          f"{os_name}, {platform.machine()}, kernel {platform.release()}")
    print(f"- pmd: {tool_version([PMD, '--version'])}; "
          f"rustc: {tool_version([rustc, '--version'])}; "
          f"node: {tool_version([node, '--version']) if node else 'not found'}; "
          f"python: {platform.python_version()}; "
          f"go: {tool_version([go, 'version']) if go else 'NOT INSTALLED'}; "
          f"gcc: {tool_version([gcc, '--version']) if gcc else 'NOT INSTALLED'}; "
          f"g++: {tool_version([gxx, '--version']) if gxx else 'NOT INSTALLED'}; "
          f"java: {tool_version([java, '-version']) if java else 'NOT INSTALLED'}; "
          f"zig: {tool_version([zig, 'version']) if zig else 'NOT INSTALLED'}; "
          f"deno: {tool_version([deno, '--version']) if deno else 'NOT INSTALLED'}; "
          f"bun: {tool_version([bun, '--version']) if bun else 'NOT INSTALLED'}")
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
            if go:
                go_dir = os.path.join(tmp, "gobench")
                os.makedirs(go_dir, exist_ok=True)
                with open(os.path.join(go_dir, "main.go"), "w") as f:
                    f.write(GO_SRC[name])
                go_bin = os.path.join(tmp, "bench_go")
                go_build_s, _ = time_best(
                    [go, "build", "-o", go_bin, "main.go"], 3, cwd=go_dir)
                t, out = time_best([go_bin], n, cwd=tmp)
                assert normalize(out) == expected, (name, "go", out, expected)
                row["go"] = t
                row["go_build_s"] = go_build_s
                if name in ("startup (print hello)", "fib(27) recursion"):
                    shutil.copy(go_bin, os.path.join(
                        tmp, "go_" + ("hello" if "startup" in name else "fib")))
            if name in ("startup (print hello)", "fib(27) recursion"):
                shutil.copy(rs_bin, os.path.join(
                    tmp, "rust_" + ("hello" if "startup" in name else "fib")))
            if gcc:
                c_path = os.path.join(tmp, "bench.c")
                c_bin = os.path.join(tmp, "bench_c")
                with open(c_path, "w") as f:
                    f.write(C_SRC[name])
                gcc_s, _ = time_best([gcc, "-O2", c_path, "-o", c_bin], 3)
                t, out = time_best([c_bin], n, cwd=tmp)
                assert normalize(out) == expected, (name, "c", out, expected)
                row["c"] = t
                row["gcc_s"] = gcc_s
                if name in ("startup (print hello)", "fib(27) recursion"):
                    shutil.copy(c_bin, os.path.join(
                        tmp, "c_" + ("hello" if "startup" in name else "fib")))
            if gxx:
                cpp_path = os.path.join(tmp, "bench.cpp")
                cpp_bin = os.path.join(tmp, "bench_cpp")
                with open(cpp_path, "w") as f:
                    f.write(CPP_SRC[name])
                gxx_s, _ = time_best([gxx, "-O2", cpp_path, "-o", cpp_bin], 3)
                t, out = time_best([cpp_bin], n, cwd=tmp)
                assert normalize(out) == expected, (name, "cpp", out, expected)
                row["cpp"] = t
                row["gxx_s"] = gxx_s
                if name in ("startup (print hello)", "fib(27) recursion"):
                    shutil.copy(cpp_bin, os.path.join(
                        tmp, "cpp_" + ("hello" if "startup" in name else "fib")))
            if javac and java:
                java_dir = os.path.join(tmp, "javabench")
                os.makedirs(java_dir, exist_ok=True)
                with open(os.path.join(java_dir, "Bench.java"), "w") as f:
                    f.write(JAVA_SRC[name])
                javac_s, _ = time_best(
                    [javac, "Bench.java"], 3, cwd=java_dir)
                t, out = time_best([java, "-cp", java_dir, "Bench"], n, cwd=tmp)
                assert normalize(out) == expected, (name, "java", out, expected)
                row["java"] = t
                row["javac_s"] = javac_s
                if name in ("startup (print hello)", "fib(27) recursion"):
                    shutil.copy(os.path.join(java_dir, "Bench.class"),
                                os.path.join(tmp, "java_" + (
                                    "hello" if "startup" in name else "fib")
                                    + ".class"))
            if zig:
                zig_path = os.path.join(tmp, "bench.zig")
                zig_bin = os.path.join(tmp, "bench_zig")
                with open(zig_path, "w") as f:
                    f.write(ZIG_SRC[name])
                zig_s, _ = time_best(
                    [zig, "build-exe", "-O", "ReleaseFast",
                     f"-femit-bin={zig_bin}", zig_path], 3, cwd=tmp)
                t, out = time_best([zig_bin], n, cwd=tmp)
                assert normalize(out) == expected, (name, "zig", out, expected)
                row["zig"] = t
                row["zig_s"] = zig_s
                if name in ("startup (print hello)", "fib(27) recursion"):
                    shutil.copy(zig_bin, os.path.join(
                        tmp, "zig_" + ("hello" if "startup" in name else "fib")))
            if node:
                js_path = os.path.join(tmp, "bench.js")
                with open(js_path, "w") as f:
                    f.write(NODE_SRC[name])
                t, out = time_best([node, js_path], n, cwd=tmp)
                assert normalize(out) == expected, (name, "node", out, expected)
                row["node"] = t
            if deno or bun:
                js_path = os.path.join(tmp, "bench.js")
                with open(js_path, "w") as f:
                    f.write(NODE_SRC[name])
                if deno:
                    # Deno has no CommonJS require; the file workload
                    # uses Deno's own sync file APIs instead.
                    deno_src = NODE_SRC[name]
                    if name == "file write+read 44B x2000":
                        deno_src = """
const content = "hello from Pmd benchmark payload 0123456789\\n";
let len = 0;
for (let i = 0; i < 2000; i++) {
  Deno.writeTextFileSync("bench_io.txt", content);
  len = Deno.readTextFileSync("bench_io.txt").length;
}
console.log(len);
"""
                    deno_path = os.path.join(tmp, "bench_deno.js")
                    with open(deno_path, "w") as f:
                        f.write(deno_src)
                    t, out = time_best(
                        [deno, "run", "--quiet", "-A", deno_path], n, cwd=tmp)
                    assert normalize(out) == expected, (name, "deno", out, expected)
                    row["deno"] = t
                if bun:
                    t, out = time_best([bun, "run", js_path], n, cwd=tmp)
                    assert normalize(out) == expected, (name, "bun", out, expected)
                    row["bun"] = t
            py_path = os.path.join(tmp, "bench.py")
            with open(py_path, "w") as f:
                f.write(PYTHON_SRC[name])
            t, out = time_best([sys.executable, py_path], n, cwd=tmp)
            assert normalize(out) == expected, (name, "python", out, expected)
            row["python"] = t
            cross[name] = row

        print(f"## Cross-language, same workload (best of {runs}, ms, "
              f"startup included; startup row best of {startup_runs})\n")
        print("| Workload | Pmd interp | Pmd native | Rust -O | Go | C -O2 | C++ -O2 | Java | Zig | Node | Deno | Bun | Python |")
        print("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
        for name in CROSS:
            t_i, t_n = pmd_times[name][0], pmd_times[name][1]
            r = cross[name]
            cells = [ms(r[k]) if k in r else "n/a" for k in
                     ("rust", "go", "c", "cpp", "java", "zig",
                      "node", "deno", "bun", "python")]
            print(f"| {name} | {ms(t_i)} | {ms(t_n)} | " +
                  " | ".join(cells) + " |")
        print("\nJSON caveat: Rust/C/C++/Java use a hand-rolled minimal "
              "parser for this fixed document (no JSON in those stdlibs "
              "as used here): less work than a general JSON library, "
              "not a like-for-like library comparison. Go (encoding/json "
              "into map[string]interface{}), Zig (std.json), Node/Deno/"
              "Bun, Python, and Pmd use real JSON support. Java times "
              "include JVM startup and JIT warmup. Deno runs with "
              "--quiet -A; its file workload uses Deno.writeTextFileSync/"
              "readTextFileSync (no CommonJS require in Deno).")
        missing = [label for label, tool in
                   (("Go", go), ("C", gcc), ("C++", gxx), ("Java", java),
                    ("Zig", zig), ("Deno", deno), ("Bun", bun)) if not tool]
        if missing:
            print("Not measured (toolchain absent): " + ", ".join(missing))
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
            if go:
                with open(os.path.join(tmp, "webbench", "public",
                                       "index.html")) as f:
                    index_html = f.read()
                go_rows = bench_http_go(tmp, go, index_html,
                                        http_rounds, http_requests)
                print(f"## Go net/http HTTP (same client, same bodies; best "
                      f"of {http_rounds} rounds x {http_requests} requests)\n")
                print("| Path | req/s | p50 (ms) | p99 (ms) | body bytes |")
                print("|---|---:|---:|---:|---:|")
                for path, rps, p50, p99, body_len in go_rows:
                    print(f"| GET {path} | {rps:.0f} | {p50:.3f} | "
                          f"{p99:.3f} | {body_len} |")
                print()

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
        if go:
            print(f"| `go build` fib(27) | {cross['fib(27) recursion']['go_build_s']:.2f} s | "
                  f"{os.path.getsize(os.path.join(tmp, 'go_fib')):,} B binary |")
            print(f"| `go build` hello | {cross['startup (print hello)']['go_build_s']:.2f} s | "
                  f"{os.path.getsize(os.path.join(tmp, 'go_hello')):,} B binary |")
        for label, key, compile_key, prefix in (
                ("`gcc -O2`", "c", "gcc_s", "c"),
                ("`g++ -O2`", "cpp", "gxx_s", "cpp"),
                ("`zig build-exe -O ReleaseFast`", "zig", "zig_s", "zig")):
            if key in cross["fib(27) recursion"]:
                print(f"| {label} fib(27) | "
                      f"{cross['fib(27) recursion'][compile_key]:.2f} s | "
                      f"{os.path.getsize(os.path.join(tmp, prefix + '_fib')):,} B binary |")
                print(f"| {label} hello | "
                      f"{cross['startup (print hello)'][compile_key]:.2f} s | "
                      f"{os.path.getsize(os.path.join(tmp, prefix + '_hello')):,} B binary |")
        if "java" in cross["fib(27) recursion"]:
            print(f"| `javac` fib(27) | "
                  f"{cross['fib(27) recursion']['javac_s']:.2f} s | "
                  f"{os.path.getsize(os.path.join(tmp, 'java_fib.class')):,} B .class (JVM not included) |")
            print(f"| `javac` hello | "
                  f"{cross['startup (print hello)']['javac_s']:.2f} s | "
                  f"{os.path.getsize(os.path.join(tmp, 'java_hello.class')):,} B .class (JVM not included) |")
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
