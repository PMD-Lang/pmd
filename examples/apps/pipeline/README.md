# Data pipeline + analysis tools (Pmd 1.0.24)

Acceptance app exercising the vector/ZoneMap/columnar/autotune/
certify/formal/ownership/telemetry/difftest surface and native AOT,
all checked against independent Python oracles with exact arithmetic.

## Programs

| File | What it does | Output |
| --- | --- | --- |
| `pipeline_sorted.pds` | Sorted arena 0..262143: fused 3-binop map+filter-reduce `((x*2)+3)*0.5`, then ZoneMap filter-reduce (x>200000) and filter-count (x>250000) | `14359507296`, `12143`, `14359800512` |
| `pipeline_random.pds` | Same shape over unsorted `i % 1000` data (every block spans ~0..999, ZoneMap skips nothing) | `2346210`, `1048`, `2349747` |
| `ownership_pipeline.pds` | Owned buffer 0..65535, snapshot, mutate to x+10, ZoneMap filter-reduce/count on the new generation, old snapshot total | `35573785`, `2147450880`, `45` |
| `formal_core.pds` | i64/bool core-fragment scoring kernel (clamp + bonus), provable by `pmd formal` | `85`, `true` |

## Run the acceptance tests

```sh
python3 acceptance.py            # uses target/release/pmd by default
python3 acceptance.py /path/to/pmd   # or PMD_BIN=/path/to/pmd
```

76 checks, exit 0 iff all pass (~12 s). Generated data (100k-row
SQLite db dumped in `sqlite_query` shape, 1M-row JSON, certs, proofs,
native binaries) is created in a temp dir inside this folder and
removed afterwards. Coverage:

1. **Vector/SIMD fusion/ZoneMap** — oracle equality on sorted and
   unsorted arenas; bit-identical stdout under `PMD_ZONEMAP=on/off`,
   `--schedule fusion=off`, `fusion=on,width=2`,
   `chunk=1024,workers=4`, `--no-schedule`, `PMD_SCHEDULE=fusion=off`;
   `pmd zonemap` block metadata + prunable sites.
2. **Columnar** — program arenas (sorted: 195/256 blocks skipped;
   unsorted: 0 skipped), 100k SQLite-shaped rows (sum/count/avg/max,
   string/bool filters, null scores), 1M compact JSON (937/977 blocks
   skipped) and 1M arena; every result equal to the Python oracle and
   to the `PMD_COLUMNAR=off` row fallback; `--no-zonemap` identical.
3. **Autotune** — `--deterministic` (sizes 4096/65536, all candidates
   oracle-verified) and `--off` (no candidates, speedup 1) run for real.
4. **Analysis tools** — `certify`/`verify-cert` (incl.
   `formalEvidence` proven_core vs not_in_core_fragment), tampered and
   capability-inflated certs rejected; `formal` proof + `--eval`,
   forged/truncated/wrong-program proofs rejected, out-of-fragment
   reason reported; `ownership` report + stale-token program rejected
   by the verifier; `telemetry` exact opcode counts (21 executed);
   `difftest --seed 123 --count 200 --native 10`.
5. **Native AOT** — all four programs built `--target x86_64`
   (fusion on and `fusion=off`) match interpreter stdout bit-for-bit.

## Measured (shared noisy host, median wall ms, whole CLI invocation)

| Workload | ms |
| --- | --- |
| interpreter `pipeline_sorted` (ZoneMap on / off) | 8.5–9.1 / 10.4–10.5 |
| interpreter `pipeline_random` | 11.7 |
| native `pipeline_sorted` (fusion on / off) | 1.1–1.3 / 2.9–7.5 (noisy) |
| columnar 1M JSON convert+query (zonemap / `--no-zonemap` / row fallback) | 480–569 / 432–452 / 376–392 |
| columnar 1M arena convert+query | 12.5 |
| columnar 100k rich JSON convert+query | 177 |
| autotune deterministic 4096+65536 | tuning 59.7 ms; best 1.62x / 1.29x, break-even ~9917 / ~1023 runs |

Honest reading: a single columnar query over fresh JSON loses to the
row fallback — JSON parse + conversion dominate and the CLI exposes
no conversion/query split, so no split is claimed. Columnar over an
arena (no JSON parse) is ~45x faster than over the same 1M values as
JSON. ZoneMap skipping helps the interpreter sorted case (~18% here,
where the fused chain still scans everything).

## Known limits (1.0.25)

1. **JSON input size cap ~16 MiB** for `pmd columnar` (15.96 MB
   accepted, 18.19 MB rejected with `json parse error: input exceeds
   size limit`). 1M rich rows (~73 MB) therefore cannot go through
   JSON; 1M rows fit only as compact one-column JSON (12.9 MB), or
   via a program arena. The cap is enforced cleanly (error, exit != 0,
   no truncation).
2. Columnar conversion cost is not separable from query cost in the
   CLI output; single-query JSON columnar is slower than row fallback
   (above). Reuse/convert-once is not exposed by this CLI surface.
3. Formal proof covers only the 21-opcode core fragment:
   `pipeline_sorted.pds` is reported `not_in_core_fragment`
   ("arena buffers are outside the core fragment"), as documented.

Fixed in 1.0.24: a derived-vector filter-reduce written after a
ZoneMap pattern no longer drops the earlier site from `pmd zonemap`
(pattern detection treated constant-pool indices as frame
references); the acceptance suite pins the site in both orders.
