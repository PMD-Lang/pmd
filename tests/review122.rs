//! 1.0.22: columnar execution engine. Columnar filter+aggregate
//! must equal an independent row oracle for every distribution,
//! size, predicate, batch size, and worker count — including
//! NaN/Inf/-0.0, nulls/missing keys, and batch boundaries — and
//! zone-map skipping must never change a result.

use pmd::columnar::{Aggregate, ColumnTable, ColumnarConfig, Filter, Scalar};
use pmd::zonemap::Predicate;
use pmd::{parse_json, query_json_rows, AggValue, JsonValue};

fn rows_json(xs: &[Option<f64>]) -> JsonValue {
    JsonValue::Arr(
        xs.iter()
            .enumerate()
            .map(|(i, x)| {
                let mut pairs = vec![("id".to_string(), JsonValue::Num(i as f64))];
                // Every 7th row omits the key entirely (missing ==
                // null); explicit nulls come from None.
                if i % 7 != 3 {
                    pairs.push(("x".to_string(), x.map_or(JsonValue::Null, JsonValue::Num)));
                }
                JsonValue::Obj(pairs)
            })
            .collect(),
    )
}

/// Independent oracle: plain row scan over the source values,
/// implementing the documented semantics from scratch.
fn oracle(xs: &[Option<f64>], pred: Option<(Predicate, f64)>, agg: &Aggregate) -> AggValue {
    let matched: Vec<Option<f64>> = xs
        .iter()
        .enumerate()
        .filter(|(i, x)| {
            // Missing-key rows (i % 7 == 3) behave as null in x.
            let cell = if i % 7 == 3 { None } else { **x };
            match pred {
                None => true,
                Some((p, t)) => cell.is_some_and(|v| p.matches(v, t)),
            }
        })
        .map(|(i, x)| if i % 7 == 3 { None } else { *x })
        .collect();
    let counted: Vec<f64> = matched.iter().flatten().copied().collect();
    match agg {
        Aggregate::Count => AggValue::I64(matched.len() as i64),
        Aggregate::Sum(_) => {
            if !counted.is_empty() && counted.iter().all(|v| v.to_bits() == (-0.0f64).to_bits()) {
                AggValue::F64(-0.0)
            } else {
                AggValue::F64(counted.iter().fold(0.0, |a, b| a + b))
            }
        }
        Aggregate::Avg(_) => {
            if counted.is_empty() {
                AggValue::Null
            } else if counted.iter().all(|v| v.to_bits() == (-0.0f64).to_bits()) {
                AggValue::F64(-0.0)
            } else {
                AggValue::F64(counted.iter().fold(0.0, |a, b| a + b) / counted.len() as f64)
            }
        }
        Aggregate::Min(_) => counted
            .iter()
            .copied()
            .filter(|v| !v.is_nan())
            .reduce(|a, b| if b < a { b } else { a })
            .map_or(AggValue::Null, AggValue::F64),
        Aggregate::Max(_) => counted
            .iter()
            .copied()
            .filter(|v| !v.is_nan())
            .reduce(|a, b| if b > a { b } else { a })
            .map_or(AggValue::Null, AggValue::F64),
    }
}

fn assert_same(got: &AggValue, want: &AggValue, ctx: &str) {
    match (got, want) {
        (AggValue::F64(a), AggValue::F64(b)) => assert!(
            a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()),
            "{ctx}: {a} (bits {:#x}) != {b} (bits {:#x})",
            a.to_bits(),
            b.to_bits()
        ),
        _ => assert_eq!(got, want, "{ctx}"),
    }
}

fn distributions() -> Vec<(&'static str, Vec<Option<f64>>)> {
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut rand = move || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        ((z ^ (z >> 27)) % 2000) as f64 / 8.0 - 125.0
    };
    vec![
        ("empty", vec![]),
        ("one", vec![Some(1.5)]),
        ("one-null", vec![None]),
        ("batch-minus-1", (0..1023).map(|i| Some(i as f64)).collect()),
        ("batch-exact", (0..1024).map(|i| Some(i as f64)).collect()),
        ("batch-plus-1", (0..1025).map(|i| Some(i as f64)).collect()),
        ("sorted", (0..10_000).map(|i| Some(i as f64)).collect()),
        (
            "reverse",
            (0..10_000).rev().map(|i| Some(i as f64)).collect(),
        ),
        ("random", (0..10_000).map(|_| Some(rand())).collect()),
        (
            "nulls-and-edges",
            (0..5000)
                .map(|i| match i % 11 {
                    0 => None,
                    1 => Some(f64::NAN),
                    2 => Some(f64::INFINITY),
                    3 => Some(f64::NEG_INFINITY),
                    4 => Some(-0.0),
                    5 => Some(0.0),
                    _ => Some((i % 97) as f64 - 48.0),
                })
                .collect(),
        ),
        ("all-nan", vec![Some(f64::NAN); 3000]),
        ("all-neg-zero", vec![Some(-0.0); 3000]),
        ("all-null", vec![None; 3000]),
        ("constant", vec![Some(42.0); 5000]),
    ]
}

#[test]
fn columnar_matches_row_oracle_everywhere() {
    let preds = [
        Predicate::Gt,
        Predicate::Lt,
        Predicate::Eq,
        Predicate::Ge,
        Predicate::Le,
        Predicate::Ne,
    ];
    let thresholds = [-1.0, 0.0, -0.0, 42.0, 5000.0, f64::INFINITY, f64::NAN];
    let aggregates = [
        Aggregate::Count,
        Aggregate::Sum("x".into()),
        Aggregate::Min("x".into()),
        Aggregate::Max("x".into()),
        Aggregate::Avg("x".into()),
    ];
    for (name, xs) in distributions() {
        let rows = rows_json(&xs);
        let table = ColumnTable::from_json_rows(&rows).unwrap();
        assert_eq!(table.rows(), xs.len(), "{name}");
        for pred in preds {
            for t in thresholds {
                let filter = Filter {
                    column: "x".into(),
                    pred,
                    value: Scalar::F64(t),
                };
                for agg in &aggregates {
                    if table.column_type("x").is_none() {
                        // Empty input has no schema: naming a column
                        // is an error, not a silent zero.
                        let filter = Filter {
                            column: "x".into(),
                            pred,
                            value: Scalar::F64(t),
                        };
                        assert!(table.query(Some(&filter), agg).is_err());
                        continue;
                    }
                    let want = oracle(&xs, Some((pred, t)), agg);
                    for config in [
                        ColumnarConfig::default(),
                        ColumnarConfig {
                            batch_size: 7,
                            ..ColumnarConfig::default()
                        },
                        ColumnarConfig {
                            zonemap: false,
                            ..ColumnarConfig::default()
                        },
                        ColumnarConfig {
                            enabled: false,
                            ..ColumnarConfig::default()
                        },
                    ] {
                        let got = table
                            .query_with_config(Some(&filter), agg, &config)
                            .unwrap();
                        assert_same(
                            &got.value,
                            &want,
                            &format!("{name} {pred:?} t={t} {agg:?} cfg={config:?}"),
                        );
                        assert!(got.stats.blocks_skipped <= got.stats.blocks_total);
                        assert!(got.stats.rows_scanned <= xs.len());
                    }
                    // The row fallback over the raw JSON agrees too.
                    let row = query_json_rows(&rows, Some(&filter), agg).unwrap();
                    assert_same(
                        &row.value,
                        &want,
                        &format!("{name} row {pred:?} t={t} {agg:?}"),
                    );
                }
            }
        }
        // No filter.
        for agg in &aggregates {
            if table.column_type("x").is_none() && *agg != Aggregate::Count {
                continue;
            }
            let want = oracle(&xs, None, agg);
            let got = table.query(None, agg).unwrap();
            assert_same(&got.value, &want, &format!("{name} no-filter {agg:?}"));
        }
    }
}

#[test]
fn zonemap_skipping_is_real_and_correct() {
    let xs: Vec<Option<f64>> = (0..65_536).map(|i| Some(i as f64)).collect();
    let table = ColumnTable::from_json_rows(&rows_json(&xs)).unwrap();
    let filter = Filter {
        column: "x".into(),
        pred: Predicate::Gt,
        value: Scalar::F64(65_000.0),
    };
    let got = table
        .query(Some(&filter), &Aggregate::Sum("x".into()))
        .unwrap();
    assert_eq!(got.stats.blocks_total, 64);
    assert!(
        got.stats.blocks_skipped >= 62,
        "skipped {}",
        got.stats.blocks_skipped
    );
    assert!(got.stats.rows_scanned <= 2048);
    // Unsorted data: nothing skippable, result still exact.
    let mut state = 7u64;
    let random: Vec<f64> = (0..65_536)
        .map(|_| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((state >> 33) % 65_536) as f64
        })
        .collect();
    let table = ColumnTable::from_f64_column("x", random.clone());
    let got = table.query(Some(&filter), &Aggregate::Count).unwrap();
    assert_eq!(got.stats.blocks_skipped, 0);
    assert_eq!(
        got.value,
        AggValue::I64(random.iter().filter(|&&v| v > 65_000.0).count() as i64)
    );
}

#[test]
fn typed_columns_i64_bool_string() {
    let mut table = ColumnTable::new();
    table
        .add_i64_column(
            "n",
            vec![Some(10), Some(-3), None, Some(7), Some(i64::MAX - 1)],
        )
        .unwrap();
    table
        .add_str_column(
            "name",
            vec![
                Some("ada".into()),
                Some("grace".into()),
                Some("ada".into()),
                None,
                Some("alan".into()),
            ],
        )
        .unwrap();
    table
        .add_bool_column(
            "active",
            vec![Some(true), Some(false), Some(true), Some(true), None],
        )
        .unwrap();
    let f = |column: &str, pred: Predicate, value: Scalar| Filter {
        column: column.into(),
        pred,
        value,
    };
    assert_eq!(
        table
            .query(
                Some(&f("name", Predicate::Eq, Scalar::Str("ada".into()))),
                &Aggregate::Count
            )
            .unwrap()
            .value,
        AggValue::I64(2)
    );
    assert_eq!(
        table
            .query(
                Some(&f("active", Predicate::Eq, Scalar::Bool(true))),
                &Aggregate::Sum("n".into())
            )
            .unwrap()
            .value,
        // Rows 0, 2, 3 match; row 2's n is null and skipped.
        AggValue::I64(17)
    );
    assert_eq!(
        table
            .query(None, &Aggregate::Min("name".into()))
            .unwrap()
            .value,
        AggValue::Str("ada".into())
    );
    assert_eq!(
        table
            .query(None, &Aggregate::Max("n".into()))
            .unwrap()
            .value,
        AggValue::I64(i64::MAX - 1)
    );
    // i64 sum overflow is an error, never a wrap.
    assert!(table.query(None, &Aggregate::Sum("n".into())).is_err());
    // Type errors are rejected, not silently coerced.
    assert!(table
        .query(
            Some(&f("name", Predicate::Gt, Scalar::Str("a".into()))),
            &Aggregate::Count
        )
        .is_err());
    assert!(table.query(None, &Aggregate::Sum("name".into())).is_err());
    assert!(table.query(None, &Aggregate::Min("active".into())).is_err());
    assert!(table
        .query(
            Some(&f("n", Predicate::Eq, Scalar::Str("x".into()))),
            &Aggregate::Count
        )
        .is_err());
    assert!(table.query(None, &Aggregate::Sum("nope".into())).is_err());
    // Length mismatch on add.
    assert!(table.add_f64_column("bad", vec![Some(1.0)]).is_err());
}

#[test]
fn conversion_rejects_mixed_and_nested() {
    let mixed = parse_json(r#"[{"x": 1}, {"x": "a"}]"#).unwrap();
    let err = ColumnTable::from_json_rows(&mixed).err().unwrap();
    assert!(err.contains("mixes"), "{err}");
    let nested = parse_json(r#"[{"x": [1]}]"#).unwrap();
    assert!(ColumnTable::from_json_rows(&nested).is_err());
    let not_rows = parse_json(r#"{"x": 1}"#).unwrap();
    assert!(ColumnTable::from_json_rows(&not_rows).is_err());
    let scalar_rows = parse_json(r#"[1, 2]"#).unwrap();
    assert!(ColumnTable::from_json_rows(&scalar_rows).is_err());
    // Empty and all-null shapes convert.
    let empty = ColumnTable::from_json_text("[]").unwrap();
    assert_eq!(empty.rows(), 0);
    assert_eq!(
        empty.query(None, &Aggregate::Count).unwrap().value,
        AggValue::I64(0)
    );
    let all_null = ColumnTable::from_json_text(r#"[{"x": null}, {}]"#).unwrap();
    assert_eq!(
        all_null
            .query(None, &Aggregate::Avg("x".into()))
            .unwrap()
            .value,
        AggValue::Null
    );
    assert_eq!(
        all_null
            .query(None, &Aggregate::Sum("x".into()))
            .unwrap()
            .value,
        AggValue::F64(0.0)
    );
    // SQLite shape is the same JSON rows shape.
    let sqlite = ColumnTable::from_sqlite_text(
        r#"[{"id": 1, "name": "ada", "score": 9.5}, {"id": 2, "name": "grace", "score": null}]"#,
    )
    .unwrap();
    assert_eq!(
        sqlite
            .query(None, &Aggregate::Sum("score".into()))
            .unwrap()
            .value,
        AggValue::F64(9.5)
    );
}

#[test]
fn workers_and_schedule_do_not_change_results() {
    let xs: Vec<f64> = (0..200_000).map(|i| (i % 1000) as f64 - 500.0).collect();
    let table = ColumnTable::from_f64_column("x", xs);
    let filter = Filter {
        column: "x".into(),
        pred: Predicate::Gt,
        value: Scalar::F64(0.0),
    };
    for agg in [
        Aggregate::Count,
        Aggregate::Sum("x".into()),
        Aggregate::Min("x".into()),
        Aggregate::Max("x".into()),
        Aggregate::Avg("x".into()),
    ] {
        let base = table.query(Some(&filter), &agg).unwrap();
        for workers in [2usize, 4] {
            let got = table
                .query_with_config(
                    Some(&filter),
                    &agg,
                    &ColumnarConfig {
                        workers,
                        batch_size: 4096,
                        ..ColumnarConfig::default()
                    },
                )
                .unwrap();
            assert_same(
                &got.value,
                &base.value,
                &format!("workers={workers} {agg:?}"),
            );
            if matches!(agg, Aggregate::Min(_) | Aggregate::Max(_)) {
                assert_eq!(got.path, "columnar-parallel");
            } else {
                // Sum/avg stay sequential for bit-identical order;
                // count may take the branchless zone-map kernel.
                assert_eq!(got.path, "columnar");
            }
        }
    }
    let hint = pmd::ScheduleHint::parse("chunk=4096,workers=2").unwrap();
    let config = ColumnarConfig::from_schedule(&hint);
    assert_eq!(config.batch_size, 4096);
    assert_eq!(config.workers, 2);
}

#[test]
fn program_arenas_become_columns() {
    let prog = pmd::assemble(
        "cap stdio\nschedule chunk 1024 workers 2\narena a f64 65536 gen seq\n%v = load_arena a\n%t = const_f64 65000\n%m = cmp_gt_f %v %t\n%s = select_zero %m %v\n%r = reduce_sum %s\n%p = print_f %r\n",
    )
    .unwrap();
    let table = ColumnTable::from_program_arenas(&prog);
    assert_eq!(table.column_names(), vec!["a0"]);
    let filter = pmd::parse_filter_spec("a0>65000").unwrap();
    let agg = pmd::parse_aggregate_spec("sum:a0").unwrap();
    let got = table.query(Some(&filter), &agg).unwrap();
    // Same value the interpreter prints for the pattern.
    let out = pmd::run(&prog).unwrap();
    assert_eq!(got.value.to_text(), out.lines[0]);
    assert!(got.stats.blocks_skipped >= 62);
    // Spec parsers reject garbage.
    assert!(pmd::parse_filter_spec("x").is_err());
    assert!(pmd::parse_aggregate_spec("median:x").is_err());
    assert!(pmd::parse_aggregate_spec("sum:").is_err());
}

#[test]
fn conversion_cost_is_linear_and_bounded() {
    // Sanity, not a benchmark: converting 100k rows must complete
    // quickly and produce a table whose query scans only matches
    // on sorted data. (Real numbers live in benchmarks/RESULTS.md.)
    let xs: Vec<Option<f64>> = (0..100_000).map(|i| Some(i as f64)).collect();
    let rows = rows_json(&xs);
    let start = std::time::Instant::now();
    let table = ColumnTable::from_json_rows(&rows).unwrap();
    let convert = start.elapsed();
    assert!(
        convert.as_secs() < 5,
        "conversion of 100k rows took {convert:?}"
    );
    let filter = Filter {
        column: "x".into(),
        pred: Predicate::Gt,
        value: Scalar::F64(99_000.0),
    };
    let got = table.query(Some(&filter), &Aggregate::Count).unwrap();
    assert!(got.stats.rows_scanned <= 2048, "{:?}", got.stats);
}
