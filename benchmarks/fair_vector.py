#!/usr/bin/env python3
"""Fair single-thread vector benchmark.

Same algorithm, data, passes and output for every entry:
data[i] = i % 1000 (1M f64); 10 passes of
sum(x*x + 1 for x in data if x*x + 1 > 500000).
Single thread everywhere. No ZoneMap/block skipping, no multicore.
SIMD: Pmd uses its AVX2/SSE2/NEON fused chain; C/Rust use -O2/-O
auto-vectorization with -march=native / target-cpu=native so the
comparison is SIMD-vs-SIMD, not SIMD-vs-scalar. Wall clock includes
process startup, best of 5. Outputs must match or the run aborts.
"""
import subprocess, tempfile, time
from pathlib import Path

PMD = """cap stdio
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
"""
C = """
#include <stdio.h>
#include <stdlib.h>
int main(void){int n=1000000;double*d=malloc(n*8);for(int i=0;i<n;i++)d[i]=i%1000;
double sum=0;for(int p=0;p<10;p++){sum=0;for(int i=0;i<n;i++){double v=d[i]*d[i]+1;if(v>500000)sum+=v;}}
printf("%.1f\\n",sum);return 0;}
"""
RUST = """
fn main(){let d:Vec<f64>=(0..1_000_000).map(|i|(i%1000)as f64).collect();
let mut sum=0.0;for _ in 0..10{sum=d.iter().map(|x|x*x+1.0).filter(|v|*v>500000.0).sum();}
println!("{:.1}",sum);}
"""

def timed(cmd):
    best, out = 1e9, ""
    for _ in range(5):
        t = time.perf_counter()
        r = subprocess.run(cmd, capture_output=True, text=True)
        best = min(best, time.perf_counter() - t); out = r.stdout.strip()
        assert r.returncode == 0, (cmd, r.stderr)
    return best * 1000, out

def main():
    root = Path(__file__).resolve().parent.parent
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        (tmp / "v.pds").write_text(PMD); (tmp / "v.c").write_text(C); (tmp / "v.rs").write_text(RUST)
        subprocess.run([str(root / "target/release/pmd"), "build", str(tmp / "v.pds"),
                        "--target", "x86_64", "-o", str(tmp / "v_pmd")], check=True, capture_output=True)
        subprocess.run(["gcc", "-O2", "-march=native", str(tmp / "v.c"), "-o", str(tmp / "v_c")], check=True)
        subprocess.run([str(Path.home() / ".cargo/bin/rustc"), "-O", "-C", "target-cpu=native",
                        str(tmp / "v.rs"), "-o", str(tmp / "v_rs")], check=True)
        rows = [(name, *timed([str(tmp / exe)])) for name, exe in
                [("Pmd native (AVX2 fused)", "v_pmd"), ("C -O2 -march=native", "v_c"),
                 ("Rust -O target-cpu=native", "v_rs")]]
    outs = {float(r[2]) for r in rows}
    assert len(outs) == 1, f"output mismatch: {rows}"
    print("conditions: 1M f64, 10 passes, single thread, no ZoneMap, SIMD all entries, best-of-5 incl. startup")
    for name, ms, out in rows:
        print(f"{name}: {ms:.1f} ms (output {out})")

if __name__ == "__main__":
    main()
