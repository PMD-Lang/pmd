//! Columnar benchmark (1.0.22): conversion cost, columnar query
//! vs the row-wise baseline, same session, median of repetitions.
//! Run: `cargo run --release --example columnar_bench`
//! Results are recorded in benchmarks/RESULTS.md.

use std::hint::black_box;
use std::time::Instant;

use pmd::columnar::{Aggregate, ColumnTable, Filter, Scalar};
use pmd::zonemap::Predicate;
use pmd::JsonValue;

fn median_ms(reps: usize, mut f: impl FnMut()) -> f64 {
    let mut samples: Vec<f64> = (0..reps)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed().as_secs_f64() * 1000.0
        })
        .collect();
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    samples[samples.len() / 2]
}

fn rows(n: usize, sorted: bool) -> JsonValue {
    let mut state = 0x1234_5678_9abc_def0u64;
    JsonValue::Arr(
        (0..n)
            .map(|i| {
                let x = if sorted {
                    i as f64
                } else {
                    state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
                    let mut z = state;
                    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                    ((z ^ (z >> 27)) % (n as u64)) as f64
                };
                JsonValue::Obj(vec![
                    ("id".into(), JsonValue::Num(i as f64)),
                    ("x".into(), JsonValue::Num(x)),
                    ("name".into(), JsonValue::Str(format!("user{}", i % 1000))),
                    ("active".into(), JsonValue::Bool(i % 3 != 0)),
                ])
            })
            .collect(),
    )
}

fn bench_case(label: &str, n: usize, sorted: bool, threshold: f64) {
    let data = rows(n, sorted);
    let filter = Filter {
        column: "x".into(),
        pred: Predicate::Gt,
        value: Scalar::F64(threshold),
    };
    let agg = Aggregate::Sum("x".into());
    let reps = if n >= 1_000_000 { 15 } else { 51 };
    let convert = median_ms(reps, || {
        black_box(ColumnTable::from_json_rows(&data).unwrap().rows());
    });
    let table = ColumnTable::from_json_rows(&data).unwrap();
    let columnar = median_ms(reps, || {
        black_box(table.query(Some(&filter), &agg).unwrap().value);
    });
    let row = median_ms(reps, || {
        black_box(
            pmd::query_json_rows(&data, Some(&filter), &agg)
                .unwrap()
                .value,
        );
    });
    let result = table.query(Some(&filter), &agg).unwrap();
    let row_result = pmd::query_json_rows(&data, Some(&filter), &agg).unwrap();
    assert_eq!(result.value.to_text(), row_result.value.to_text());
    println!(
        "| {label} | {convert:.3} | {columnar:.3} | {row:.3} | {:.2}x | {:.2}x | {}/{} |",
        row / columnar,
        row / (convert + columnar),
        result.stats.blocks_skipped,
        result.stats.blocks_total
    );
}

fn main() {
    println!("| Workload | Convert ms | Columnar query ms | Row query ms | Query ratio | First-query ratio (incl. convert) | Blocks skipped |");
    println!("|---|---:|---:|---:|---:|---:|---:|");
    bench_case(
        "sorted 1M rows, x>990000 sum(x) (~1% match)",
        1_000_000,
        true,
        990_000.0,
    );
    bench_case(
        "sorted 1M rows, x>500000 sum(x) (~50% match)",
        1_000_000,
        true,
        500_000.0,
    );
    bench_case(
        "unsorted 1M rows, x>990000 sum(x) (~1% match)",
        1_000_000,
        false,
        990_000.0,
    );
    bench_case(
        "unsorted 1M rows, x>500000 sum(x) (~50% match)",
        1_000_000,
        false,
        500_000.0,
    );
    bench_case("sorted 65536 rows, x>65000 sum(x)", 65_536, true, 65_000.0);
    bench_case("unsorted 100 rows, x>50 sum(x) (small)", 100, false, 50.0);

    // Dictionary-encoded string filter + count, 1M rows.
    let data = rows(1_000_000, false);
    let table = ColumnTable::from_json_rows(&data).unwrap();
    let filter = Filter {
        column: "name".into(),
        pred: Predicate::Eq,
        value: Scalar::Str("user42".into()),
    };
    let columnar = median_ms(15, || {
        black_box(table.query(Some(&filter), &Aggregate::Count).unwrap().value);
    });
    let row = median_ms(15, || {
        black_box(
            pmd::query_json_rows(&data, Some(&filter), &Aggregate::Count)
                .unwrap()
                .value,
        );
    });
    println!(
        "| unsorted 1M rows, name==user42 count | - | {columnar:.3} | {row:.3} | {:.2}x | - | 0/977 |",
        row / columnar
    );

    // Typed i64 column (host API), sorted, selective.
    let mut table = ColumnTable::new();
    table
        .add_i64_column("n", (0..1_000_000).map(|i| Some(i as i64)).collect())
        .unwrap();
    let filter = Filter {
        column: "n".into(),
        pred: Predicate::Gt,
        value: Scalar::I64(990_000),
    };
    let columnar = median_ms(15, || {
        black_box(
            table
                .query(Some(&filter), &Aggregate::Sum("n".into()))
                .unwrap()
                .value,
        );
    });
    println!("| typed i64 sorted 1M, n>990000 sum(n) | - | {columnar:.3} | - | - | - | - |");
}
