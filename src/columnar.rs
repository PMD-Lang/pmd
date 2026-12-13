//! Columnar execution engine (1.0.22).
//!
//! A *column table* stores row-shaped data (a JSON array of objects,
//! which is also the shape `sqlite_query` returns) as typed columns —
//! `f64`, `i64`, `bool`, and dictionary-encoded strings — each with a
//! validity bitmap for nulls and, for numeric columns, per-block
//! zone-map metadata (see `zonemap`) so filter scans can skip whole
//! 1024-row blocks that provably cannot match. Queries are a single
//! optional comparison filter plus one aggregate (`count`, `sum`,
//! `min`, `max`, `avg`), executed in batches over the columns.
//!
//! Reachable surfaces: the host Rust API in this module
//! (`ColumnTable::from_json_rows`, `from_sqlite_rows`,
//! `from_program_arenas`, typed `add_*_column`), the
//! `pmd columnar <file.json|file.pds>` CLI, and the MCP `columnar`
//! tool. There is deliberately no interpreter peephole: `.pds`
//! programs have no row-shaped value a pattern could match without
//! guessing, so arena/owned buffers enter through
//! `from_program_arenas` (each buffer is one `f64` column `a0`,
//! `a1`, ...) and JSON/SQLite rows enter as data. No new opcodes;
//! binary format stays 1.2. `PMD_COLUMNAR=off` selects the row-wise
//! fallback (`query_json_rows` / full row scan) with identical
//! results.
//!
//! Semantics (identical on the columnar and row paths):
//! - Missing keys and JSON `null` are null. A null never satisfies
//!   any filter predicate (including `!=`), and null aggregate
//!   inputs are skipped. A column whose non-null values mix JSON
//!   types, or contain nested arrays/objects, is rejected at
//!   conversion; an all-null column is typed `f64`. JSON numbers
//!   become `f64` columns (the JSON parser's number type); `i64`
//!   columns come from the typed host API.
//! - `sum`/`avg` accumulate matched non-null values sequentially in
//!   original row order starting from `+0.0`, so the result is
//!   bit-identical to a row scan for every batch size and worker
//!   count (workers parallelize only `count`/`min`/`max`, whose
//!   combination is order-independent; `-0.0`/`+0.0` min/max ties
//!   keep the earlier row). A sum whose counted values are all
//!   `-0.0` is `-0.0`; a sum over no counted values is `+0.0`.
//! - NaN filter inputs never match `>`, `<`, `==`, `>=`, `<=` and
//!   always match `!=` (exactly the language comparisons); a NaN
//!   threshold matches nothing except under `!=`. NaN aggregate
//!   inputs propagate into `sum`/`avg` and are ignored by
//!   `min`/`max` (all-NaN or empty `min`/`max`/`avg` is null).
//!   Infinities participate normally. `-0.0 == 0.0`.
//! - `i64` sum accumulates in `i128` and errors if the total does
//!   not fit `i64`. Comparing an `i64` column against an `f64`
//!   threshold compares in `f64` (values above 2^53 may round);
//!   `i64` against `i64` is exact. `bool` and string filters
//!   support only `==`/`!=`; string `min`/`max` are lexicographic.
//! - Schedule hints: `chunk` sets the batch size, `workers` caps
//!   the parallel `count`/`min`/`max` scan. Hints never change
//!   results.

use std::collections::HashMap;

use crate::schedule::ScheduleHint;
use crate::zonemap::{Predicate, ZoneMap, DEFAULT_BLOCK_SIZE};
use crate::{JsonValue, Program};

/// Default rows per execution batch (also the zone-map block size).
pub const DEFAULT_BATCH_SIZE: usize = DEFAULT_BLOCK_SIZE;

/// True unless `PMD_COLUMNAR=off` (the row-wise fallback switch).
pub fn columnar_enabled() -> bool {
    std::env::var("PMD_COLUMNAR").map_or(true, |v| v != "off")
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ColumnType {
    F64,
    I64,
    Bool,
    Str,
}

impl ColumnType {
    pub fn name(self) -> &'static str {
        match self {
            ColumnType::F64 => "f64",
            ColumnType::I64 => "i64",
            ColumnType::Bool => "bool",
            ColumnType::Str => "str",
        }
    }
}

/// A filter threshold / cell value.
#[derive(Clone, PartialEq, Debug)]
pub enum Scalar {
    F64(f64),
    I64(i64),
    Bool(bool),
    Str(String),
}

impl Scalar {
    fn type_name(&self) -> &'static str {
        match self {
            Scalar::F64(_) | Scalar::I64(_) => "number",
            Scalar::Bool(_) => "bool",
            Scalar::Str(_) => "string",
        }
    }
    fn to_json(&self) -> JsonValue {
        match self {
            Scalar::F64(x) => num_json(*x),
            Scalar::I64(x) => JsonValue::Num(*x as f64),
            Scalar::Bool(b) => JsonValue::Bool(*b),
            Scalar::Str(s) => JsonValue::Str(s.clone()),
        }
    }
}

/// One comparison filter: `column OP value`.
#[derive(Clone, PartialEq, Debug)]
pub struct Filter {
    pub column: String,
    pub pred: Predicate,
    pub value: Scalar,
}

/// Parse `col>1.5`, `col>=2`, `col==ada`, `col!=true` (also `=`
/// for equality). The value is a bool, an integer, a float, or a
/// bare/quoted string, in that order.
pub fn parse_filter_spec(spec: &str) -> Result<Filter, String> {
    for (sym, pred) in [
        (">=", Predicate::Ge),
        ("<=", Predicate::Le),
        ("==", Predicate::Eq),
        ("!=", Predicate::Ne),
        (">", Predicate::Gt),
        ("<", Predicate::Lt),
        ("=", Predicate::Eq),
    ] {
        if let Some((col, val)) = spec.split_once(sym) {
            let column = col.trim().to_string();
            let val = val.trim();
            if column.is_empty() || val.is_empty() {
                break;
            }
            let value = if val == "true" {
                Scalar::Bool(true)
            } else if val == "false" {
                Scalar::Bool(false)
            } else if let Ok(i) = val.parse::<i64>() {
                Scalar::I64(i)
            } else if let Ok(x) = val.parse::<f64>() {
                Scalar::F64(x)
            } else {
                Scalar::Str(
                    val.strip_prefix('"')
                        .and_then(|v| v.strip_suffix('"'))
                        .or_else(|| val.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
                        .unwrap_or(val)
                        .to_string(),
                )
            };
            return Ok(Filter {
                column,
                pred,
                value,
            });
        }
    }
    Err(format!(
        "columnar: bad filter `{spec}` (want e.g. `score>90`, `name==ada`)"
    ))
}

/// The aggregate half of a query.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Aggregate {
    /// Matched rows.
    Count,
    Sum(String),
    Min(String),
    Max(String),
    Avg(String),
}

impl Aggregate {
    pub fn name(&self) -> &'static str {
        match self {
            Aggregate::Count => "count",
            Aggregate::Sum(_) => "sum",
            Aggregate::Min(_) => "min",
            Aggregate::Max(_) => "max",
            Aggregate::Avg(_) => "avg",
        }
    }
    pub fn column(&self) -> Option<&str> {
        match self {
            Aggregate::Count => None,
            Aggregate::Sum(c) | Aggregate::Min(c) | Aggregate::Max(c) | Aggregate::Avg(c) => {
                Some(c)
            }
        }
    }
}

/// Parse `count`, `sum:col`, `min:col`, `max:col`, `avg:col`.
pub fn parse_aggregate_spec(spec: &str) -> Result<Aggregate, String> {
    let spec = spec.trim();
    if spec == "count" {
        return Ok(Aggregate::Count);
    }
    if let Some((kind, col)) = spec.split_once(':') {
        let col = col.trim().to_string();
        if !col.is_empty() {
            return match kind.trim() {
                "sum" => Ok(Aggregate::Sum(col)),
                "min" => Ok(Aggregate::Min(col)),
                "max" => Ok(Aggregate::Max(col)),
                "avg" => Ok(Aggregate::Avg(col)),
                _ => Err(format!("columnar: bad aggregate `{spec}`")),
            };
        }
    }
    Err(format!(
        "columnar: bad aggregate `{spec}` (want count, sum:col, min:col, max:col, or avg:col)"
    ))
}

/// Execution knobs. Defaults: 1024-row batches, one worker,
/// zone-map skipping on, columnar path on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ColumnarConfig {
    pub batch_size: usize,
    pub workers: usize,
    pub zonemap: bool,
    pub enabled: bool,
}

impl Default for ColumnarConfig {
    fn default() -> Self {
        ColumnarConfig {
            batch_size: DEFAULT_BATCH_SIZE,
            workers: 1,
            zonemap: true,
            enabled: true,
        }
    }
}

impl ColumnarConfig {
    /// `chunk` becomes the batch size, `workers` the worker cap.
    pub fn from_schedule(hint: &ScheduleHint) -> ColumnarConfig {
        ColumnarConfig {
            batch_size: hint.chunk.unwrap_or(DEFAULT_BATCH_SIZE).max(1),
            workers: hint.workers.unwrap_or(1).max(1),
            ..ColumnarConfig::default()
        }
    }
    /// Defaults with `PMD_COLUMNAR=off` honored.
    pub fn from_env() -> ColumnarConfig {
        ColumnarConfig {
            enabled: columnar_enabled(),
            ..ColumnarConfig::default()
        }
    }
}

/// What a query did, for evidence/benchmark reporting.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct ColumnarStats {
    pub rows_total: usize,
    pub rows_scanned: usize,
    pub rows_matched: usize,
    /// Matched rows whose aggregate input was non-null.
    pub values_counted: usize,
    pub blocks_total: usize,
    pub blocks_skipped: usize,
    pub batches: usize,
}

#[derive(Clone, PartialEq, Debug)]
pub enum AggValue {
    Null,
    I64(i64),
    F64(f64),
    Str(String),
}

impl AggValue {
    pub fn to_json(&self) -> JsonValue {
        match self {
            AggValue::Null => JsonValue::Null,
            AggValue::I64(x) => JsonValue::Num(*x as f64),
            AggValue::F64(x) => num_json(*x),
            AggValue::Str(s) => JsonValue::Str(s.clone()),
        }
    }
    pub fn to_text(&self) -> String {
        match self {
            AggValue::Null => "null".into(),
            AggValue::I64(x) => x.to_string(),
            AggValue::F64(x) => format!("{x}"),
            AggValue::Str(s) => s.clone(),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct QueryResult {
    pub value: AggValue,
    pub stats: ColumnarStats,
    /// `columnar`, `columnar-parallel`, or `row-fallback`.
    pub path: &'static str,
}

enum ColumnData {
    F64(Vec<f64>),
    I64(Vec<i64>),
    Bool(Vec<bool>),
    Str { dict: Vec<String>, codes: Vec<u32> },
}

#[derive(Clone, Copy)]
struct I64Block {
    min: i64,
    max: i64,
    valid: usize,
}

struct Column {
    name: String,
    data: ColumnData,
    /// Validity bitmap: bit `i` set means row `i` is non-null.
    valid: Vec<u64>,
    null_count: usize,
    /// Zone-map over the f64 values (nulls stored as NaN).
    zonemap: Option<ZoneMap>,
    /// Any `-0.0` value (guards the branchless sum fast path,
    /// whose -0.0 handling differs when only some rows match).
    has_neg_zero: bool,
    i64_blocks: Vec<I64Block>,
}

impl Column {
    fn ty(&self) -> ColumnType {
        match self.data {
            ColumnData::F64(_) => ColumnType::F64,
            ColumnData::I64(_) => ColumnType::I64,
            ColumnData::Bool(_) => ColumnType::Bool,
            ColumnData::Str { .. } => ColumnType::Str,
        }
    }
    fn len(&self) -> usize {
        match &self.data {
            ColumnData::F64(v) => v.len(),
            ColumnData::I64(v) => v.len(),
            ColumnData::Bool(v) => v.len(),
            ColumnData::Str { codes, .. } => codes.len(),
        }
    }
    fn is_valid(&self, row: usize) -> bool {
        self.valid[row / 64] >> (row % 64) & 1 == 1
    }
    fn finish(mut self) -> Column {
        self.null_count = self.len()
            - self
                .valid
                .iter()
                .map(|w| w.count_ones() as usize)
                .sum::<usize>();
        match &self.data {
            ColumnData::F64(values) => {
                self.has_neg_zero = values.iter().any(|x| x.to_bits() == (-0.0f64).to_bits());
                self.zonemap = Some(ZoneMap::build(values, DEFAULT_BLOCK_SIZE, 0));
            }
            ColumnData::I64(values) => {
                self.i64_blocks = values
                    .chunks(DEFAULT_BLOCK_SIZE)
                    .enumerate()
                    .map(|(b, chunk)| {
                        let mut block = I64Block {
                            min: i64::MAX,
                            max: i64::MIN,
                            valid: 0,
                        };
                        for (j, &x) in chunk.iter().enumerate() {
                            if self.is_valid(b * DEFAULT_BLOCK_SIZE + j) {
                                block.valid += 1;
                                block.min = block.min.min(x);
                                block.max = block.max.max(x);
                            }
                        }
                        block
                    })
                    .collect();
            }
            _ => {}
        }
        self
    }
}

fn bitmap(valid: &[bool]) -> Vec<u64> {
    let mut words = vec![0u64; valid.len().div_ceil(64)];
    for (i, &v) in valid.iter().enumerate() {
        if v {
            words[i / 64] |= 1 << (i % 64);
        }
    }
    words
}

/// A typed column table. Build from JSON/SQLite rows, program
/// arenas, or typed host columns; query with a filter + aggregate.
pub struct ColumnTable {
    columns: Vec<Column>,
    rows: usize,
}

impl ColumnTable {
    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn column_names(&self) -> Vec<&str> {
        self.columns.iter().map(|c| c.name.as_str()).collect()
    }
    pub fn column_type(&self, name: &str) -> Option<ColumnType> {
        self.columns.iter().find(|c| c.name == name).map(|c| c.ty())
    }
    fn column(&self, name: &str) -> Result<&Column, String> {
        self.columns.iter().find(|c| c.name == name).ok_or_else(|| {
            format!(
                "columnar: no column `{name}` (have: {})",
                self.column_names().join(", ")
            )
        })
    }

    /// Rows -> columns. `rows` must be a JSON array of objects;
    /// column order is first appearance. Missing keys and `null`
    /// become nulls; mixed non-null types in one column and nested
    /// arrays/objects are rejected (the caller keeps the row path).
    pub fn from_json_rows(rows: &JsonValue) -> Result<ColumnTable, String> {
        let items = match rows {
            JsonValue::Arr(items) => items,
            other => {
                return Err(format!(
                    "columnar: expected a JSON array of row objects, got {}",
                    other.type_name()
                ))
            }
        };
        let mut names: Vec<String> = Vec::new();
        for (r, row) in items.iter().enumerate() {
            match row {
                JsonValue::Obj(pairs) => {
                    for (k, _) in pairs {
                        if !names.contains(k) {
                            names.push(k.clone());
                        }
                    }
                }
                other => {
                    return Err(format!(
                        "columnar: row {r} is {}, expected an object",
                        other.type_name()
                    ))
                }
            }
        }
        let mut columns = Vec::with_capacity(names.len());
        for name in &names {
            // One typed vector per column, allocated once the first
            // non-null cell fixes the type (earlier nulls backfill).
            let mut ty: Option<ColumnType> = None;
            let mut f64s: Vec<f64> = Vec::new();
            let mut bools: Vec<bool> = Vec::new();
            let mut dict: Vec<String> = Vec::new();
            let mut dict_index: HashMap<String, u32> = HashMap::new();
            let mut codes: Vec<u32> = Vec::new();
            let mut valid = Vec::with_capacity(items.len());
            for (r, row) in items.iter().enumerate() {
                match row.get(name) {
                    None | Some(JsonValue::Null) => {
                        valid.push(false);
                        match ty {
                            Some(ColumnType::F64) => f64s.push(f64::NAN),
                            Some(ColumnType::Bool) => bools.push(false),
                            Some(ColumnType::Str) => codes.push(0),
                            _ => {}
                        }
                    }
                    Some(cell) => {
                        let cell_ty = match cell {
                            JsonValue::Num(_) => ColumnType::F64,
                            JsonValue::Bool(_) => ColumnType::Bool,
                            JsonValue::Str(_) => ColumnType::Str,
                            other => {
                                return Err(format!(
                                    "columnar: column `{name}` row {r} is a nested {}; only number/bool/string/null cells convert",
                                    other.type_name()
                                ))
                            }
                        };
                        match ty {
                            None => {
                                ty = Some(cell_ty);
                                let backfill = valid.len();
                                match cell_ty {
                                    ColumnType::F64 => {
                                        f64s = vec![f64::NAN; items.len()];
                                        f64s.truncate(backfill);
                                    }
                                    ColumnType::Bool => {
                                        bools = vec![false; items.len()];
                                        bools.truncate(backfill);
                                    }
                                    ColumnType::Str => {
                                        codes = vec![0; items.len()];
                                        codes.truncate(backfill);
                                    }
                                    ColumnType::I64 => unreachable!(),
                                }
                            }
                            Some(t) if t != cell_ty => {
                                return Err(format!(
                                    "columnar: column `{name}` mixes {} and {} (row {r}); conversion rejected, use the row path",
                                    t.name(),
                                    cell_ty.name()
                                ))
                            }
                            _ => {}
                        }
                        valid.push(true);
                        match cell {
                            JsonValue::Num(x) => f64s.push(*x),
                            JsonValue::Bool(b) => bools.push(*b),
                            JsonValue::Str(s) => {
                                let code = match dict_index.get(s) {
                                    Some(&p) => p,
                                    None => {
                                        let p = dict.len() as u32;
                                        dict.push(s.clone());
                                        dict_index.insert(s.clone(), p);
                                        p
                                    }
                                };
                                codes.push(code);
                            }
                            _ => unreachable!(),
                        }
                    }
                }
            }
            let data = match ty.unwrap_or(ColumnType::F64) {
                ColumnType::F64 => {
                    if ty.is_none() {
                        f64s = vec![f64::NAN; items.len()];
                    }
                    ColumnData::F64(f64s)
                }
                ColumnType::Bool => ColumnData::Bool(bools),
                ColumnType::Str => ColumnData::Str { dict, codes },
                ColumnType::I64 => unreachable!(),
            };
            columns.push(
                Column {
                    name: name.clone(),
                    data,
                    valid: bitmap(&valid),
                    null_count: 0,
                    zonemap: None,
                    has_neg_zero: false,
                    i64_blocks: Vec::new(),
                }
                .finish(),
            );
        }
        Ok(ColumnTable {
            columns,
            rows: items.len(),
        })
    }

    pub fn from_json_text(text: &str) -> Result<ColumnTable, String> {
        let rows = crate::parse_json(text)?;
        ColumnTable::from_json_rows(&rows)
    }

    /// SQLite rows: `sqlite_query` returns a JSON array of row
    /// objects, so this is `from_json_rows` under its data-source
    /// name. SQLite NULL is JSON null; INTEGER/REAL both arrive as
    /// JSON numbers and become `f64` columns.
    pub fn from_sqlite_rows(rows: &JsonValue) -> Result<ColumnTable, String> {
        ColumnTable::from_json_rows(rows)
    }

    pub fn from_sqlite_text(text: &str) -> Result<ColumnTable, String> {
        ColumnTable::from_json_text(text)
    }

    /// One arena/owned buffer as a single `f64` column (no nulls).
    pub fn from_f64_column(name: &str, values: Vec<f64>) -> ColumnTable {
        let rows = values.len();
        let valid = vec![true; rows];
        ColumnTable {
            columns: vec![Column {
                name: name.to_string(),
                data: ColumnData::F64(values),
                valid: bitmap(&valid),
                null_count: 0,
                zonemap: None,
                has_neg_zero: false,
                i64_blocks: Vec::new(),
            }
            .finish()],
            rows,
        }
    }

    /// Every arena/owned buffer of a program as an `f64` column
    /// named `a0`, `a1`, ... over the buffers' generation-0
    /// contents. Buffers may differ in length; shorter columns are
    /// null-padded to the longest. Does not execute the program, so
    /// `own_mutate` results are not reflected.
    pub fn from_program_arenas(prog: &Program) -> ColumnTable {
        let rows = prog
            .arenas
            .iter()
            .map(|a| a.count as usize)
            .max()
            .unwrap_or(0);
        let columns = prog
            .arenas
            .iter()
            .enumerate()
            .map(|(i, desc)| {
                let mut values = desc.generate();
                let valid: Vec<bool> = (0..rows).map(|r| r < values.len()).collect();
                values.resize(rows, f64::NAN);
                Column {
                    name: format!("a{i}"),
                    data: ColumnData::F64(values),
                    valid: bitmap(&valid),
                    null_count: 0,
                    zonemap: None,
                    has_neg_zero: false,
                    i64_blocks: Vec::new(),
                }
                .finish()
            })
            .collect();
        ColumnTable { columns, rows }
    }

    fn add_column(&mut self, col: Column) -> Result<(), String> {
        if self.columns.iter().any(|c| c.name == col.name) {
            return Err(format!("columnar: duplicate column `{}`", col.name));
        }
        if self.columns.is_empty() && self.rows == 0 {
            self.rows = col.len();
        } else if col.len() != self.rows {
            return Err(format!(
                "columnar: column `{}` has {} rows, table has {}",
                col.name,
                col.len(),
                self.rows
            ));
        }
        self.columns.push(col.finish());
        Ok(())
    }

    /// Empty table for the typed host builders below. The first
    /// column added fixes the row count.
    pub fn new() -> ColumnTable {
        ColumnTable {
            columns: Vec::new(),
            rows: 0,
        }
    }

    pub fn add_f64_column(&mut self, name: &str, values: Vec<Option<f64>>) -> Result<(), String> {
        let valid: Vec<bool> = values.iter().map(|v| v.is_some()).collect();
        self.add_column(Column {
            name: name.into(),
            data: ColumnData::F64(values.into_iter().map(|v| v.unwrap_or(f64::NAN)).collect()),
            valid: bitmap(&valid),
            null_count: 0,
            zonemap: None,
            has_neg_zero: false,
            i64_blocks: Vec::new(),
        })
    }

    pub fn add_i64_column(&mut self, name: &str, values: Vec<Option<i64>>) -> Result<(), String> {
        let valid: Vec<bool> = values.iter().map(|v| v.is_some()).collect();
        self.add_column(Column {
            name: name.into(),
            data: ColumnData::I64(values.into_iter().map(|v| v.unwrap_or(0)).collect()),
            valid: bitmap(&valid),
            null_count: 0,
            zonemap: None,
            has_neg_zero: false,
            i64_blocks: Vec::new(),
        })
    }

    pub fn add_bool_column(&mut self, name: &str, values: Vec<Option<bool>>) -> Result<(), String> {
        let valid: Vec<bool> = values.iter().map(|v| v.is_some()).collect();
        self.add_column(Column {
            name: name.into(),
            data: ColumnData::Bool(values.into_iter().map(|v| v.unwrap_or(false)).collect()),
            valid: bitmap(&valid),
            null_count: 0,
            zonemap: None,
            has_neg_zero: false,
            i64_blocks: Vec::new(),
        })
    }

    pub fn add_str_column(
        &mut self,
        name: &str,
        values: Vec<Option<String>>,
    ) -> Result<(), String> {
        let valid: Vec<bool> = values.iter().map(|v| v.is_some()).collect();
        let mut dict: Vec<String> = Vec::new();
        let mut dict_index: HashMap<String, u32> = HashMap::new();
        let codes = values
            .into_iter()
            .map(|v| match v {
                None => 0,
                Some(s) => match dict_index.get(&s) {
                    Some(&p) => p,
                    None => {
                        let p = dict.len() as u32;
                        dict_index.insert(s.clone(), p);
                        dict.push(s);
                        p
                    }
                },
            })
            .collect();
        self.add_column(Column {
            name: name.into(),
            data: ColumnData::Str { dict, codes },
            valid: bitmap(&valid),
            null_count: 0,
            zonemap: None,
            has_neg_zero: false,
            i64_blocks: Vec::new(),
        })
    }

    /// Filter + aggregate with the default configuration.
    pub fn query(&self, filter: Option<&Filter>, agg: &Aggregate) -> Result<QueryResult, String> {
        self.query_with_config(filter, agg, &ColumnarConfig::default())
    }

    pub fn query_with_config(
        &self,
        filter: Option<&Filter>,
        agg: &Aggregate,
        config: &ColumnarConfig,
    ) -> Result<QueryResult, String> {
        let plan = Plan::new(self, filter, agg)?;
        if !config.enabled {
            return Ok(self.query_row_fallback(&plan));
        }
        // Branchless fast path: filter and sum (or count) over the
        // same no-null f64 column reuse the zone-map kernel
        // directly. Excluded when the column holds -0.0, whose
        // all-matched-(-0.0) sum rule the kernel only reproduces
        // when every row matches.
        if config.zonemap {
            if let Some((filter, idx)) = plan.filter {
                let col = &self.columns[idx];
                let same_column_sum = matches!(agg, Aggregate::Sum(name) if name == &filter.column);
                if self.rows > 0
                    && col.null_count == 0
                    && !col.has_neg_zero
                    && (same_column_sum || *agg == Aggregate::Count)
                {
                    if let (ColumnData::F64(values), Some(map)) = (&col.data, &col.zonemap) {
                        let threshold = match filter.value {
                            Scalar::F64(t) => Some(t),
                            Scalar::I64(t) => Some(t as f64),
                            _ => None,
                        };
                        if let Some(t) = threshold {
                            let (value, counted, stats) = if same_column_sum {
                                let (sum, st) = map.filter_reduce_sum(values, filter.pred, t);
                                (AggValue::F64(sum), st.elements_matched, st)
                            } else {
                                let (n, st) = map.filter_count(values, filter.pred, t);
                                (AggValue::I64(n), 0, st)
                            };
                            return Ok(QueryResult {
                                value,
                                stats: ColumnarStats {
                                    rows_total: self.rows,
                                    rows_scanned: stats.elements_scanned,
                                    rows_matched: stats.elements_matched,
                                    values_counted: counted,
                                    blocks_total: stats.blocks_total,
                                    blocks_skipped: stats.blocks_skipped,
                                    batches: stats.blocks_total - stats.blocks_skipped,
                                },
                                path: "columnar",
                            });
                        }
                    }
                }
            }
        }
        let blocks_total = self.rows.div_ceil(DEFAULT_BLOCK_SIZE);
        let parallel = config.workers > 1
            && self.rows >= 65_536
            && matches!(
                agg,
                Aggregate::Count | Aggregate::Min(_) | Aggregate::Max(_)
            );
        let partial = if parallel {
            let workers = config.workers.min(blocks_total.max(1));
            let per = blocks_total.div_ceil(workers);
            let plan_ref = &plan;
            let parts: Vec<Partial> = std::thread::scope(|scope| {
                let handles: Vec<_> = (0..workers)
                    .map(|w| {
                        let start = w * per;
                        let end = ((w + 1) * per).min(blocks_total);
                        scope.spawn(move || self.scan_blocks(plan_ref, config, start, end))
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
            let mut merged = Partial::default();
            for part in parts {
                merged.merge(part);
            }
            merged
        } else {
            self.scan_blocks(&plan, config, 0, blocks_total)
        };
        let value = partial.finish(agg, plan.agg_ty)?;
        Ok(QueryResult {
            value,
            stats: ColumnarStats {
                rows_total: self.rows,
                rows_scanned: partial.scanned,
                rows_matched: partial.matched,
                values_counted: partial.counted,
                blocks_total,
                blocks_skipped: partial.skipped,
                batches: partial.batches,
            },
            path: if parallel {
                "columnar-parallel"
            } else {
                "columnar"
            },
        })
    }

    /// Scan blocks `[start_block, end_block)` in batches, skipping
    /// blocks the filter column's metadata proves cannot match.
    fn scan_blocks(
        &self,
        plan: &Plan,
        config: &ColumnarConfig,
        start_block: usize,
        end_block: usize,
    ) -> Partial {
        let mut part = Partial::default();
        let batch = config.batch_size.max(1);
        for block in start_block..end_block {
            if config.zonemap && !plan.block_may_match(self, block) {
                part.skipped += 1;
                continue;
            }
            let lo = block * DEFAULT_BLOCK_SIZE;
            let hi = (lo + DEFAULT_BLOCK_SIZE).min(self.rows);
            let mut row = lo;
            while row < hi {
                let end = (row + batch).min(hi);
                part.batches += 1;
                for r in row..end {
                    part.scanned += 1;
                    if plan.matches(self, r) {
                        part.matched += 1;
                        plan.accumulate(self, r, &mut part);
                    }
                }
                row = end;
            }
        }
        part
    }

    /// Row-wise fallback (`PMD_COLUMNAR=off`): reconstruct each row
    /// cell by cell, no batches, no skipping, identical semantics.
    fn query_row_fallback(&self, plan: &Plan) -> QueryResult {
        let mut part = Partial::default();
        for r in 0..self.rows {
            part.scanned += 1;
            if plan.matches(self, r) {
                part.matched += 1;
                plan.accumulate(self, r, &mut part);
            }
        }
        let value = part.finish(plan.agg, plan.agg_ty).unwrap_or(AggValue::Null);
        QueryResult {
            value,
            stats: ColumnarStats {
                rows_total: self.rows,
                rows_scanned: part.scanned,
                rows_matched: part.matched,
                values_counted: part.counted,
                blocks_total: self.rows.div_ceil(DEFAULT_BLOCK_SIZE),
                blocks_skipped: 0,
                batches: 0,
            },
            path: "row-fallback",
        }
    }

    /// Schema + per-column block metadata as JSON (evidence).
    pub fn schema_json(&self) -> JsonValue {
        JsonValue::Obj(vec![
            ("rows".into(), JsonValue::Num(self.rows as f64)),
            (
                "columns".into(),
                JsonValue::Arr(
                    self.columns
                        .iter()
                        .map(|c| {
                            let mut fields = vec![
                                ("name".into(), JsonValue::Str(c.name.clone())),
                                ("type".into(), JsonValue::Str(c.ty().name().into())),
                                ("nulls".into(), JsonValue::Num(c.null_count as f64)),
                            ];
                            if let Some(map) = &c.zonemap {
                                fields.push((
                                    "blocks".into(),
                                    JsonValue::Arr(
                                        map.blocks
                                            .iter()
                                            .map(|b| {
                                                JsonValue::Obj(vec![
                                                    ("min".into(), num_json(b.min)),
                                                    ("max".into(), num_json(b.max)),
                                                    (
                                                        "count".into(),
                                                        JsonValue::Num(b.count as f64),
                                                    ),
                                                    (
                                                        "nanCount".into(),
                                                        JsonValue::Num(b.nan_count as f64),
                                                    ),
                                                ])
                                            })
                                            .collect(),
                                    ),
                                ));
                            }
                            if !c.i64_blocks.is_empty() {
                                fields.push((
                                    "blocks".into(),
                                    JsonValue::Arr(
                                        c.i64_blocks
                                            .iter()
                                            .map(|b| {
                                                JsonValue::Obj(vec![
                                                    ("min".into(), JsonValue::Num(b.min as f64)),
                                                    ("max".into(), JsonValue::Num(b.max as f64)),
                                                    (
                                                        "valid".into(),
                                                        JsonValue::Num(b.valid as f64),
                                                    ),
                                                ])
                                            })
                                            .collect(),
                                    ),
                                ));
                            }
                            if let ColumnData::Str { dict, .. } = &c.data {
                                fields.push((
                                    "dictionarySize".into(),
                                    JsonValue::Num(dict.len() as f64),
                                ));
                            }
                            JsonValue::Obj(fields)
                        })
                        .collect(),
                ),
            ),
        ])
    }

    pub fn schema_text(&self) -> String {
        let mut out = format!(
            "columnar table: {} row(s), {} column(s)\n",
            self.rows,
            self.columns.len()
        );
        for c in &self.columns {
            out.push_str(&format!(
                "  {} {} nulls={}",
                c.name,
                c.ty().name(),
                c.null_count
            ));
            if let Some(map) = &c.zonemap {
                out.push_str(&format!(" blocks={}", map.blocks.len()));
            }
            if let ColumnData::Str { dict, .. } = &c.data {
                out.push_str(&format!(" dictionary={}", dict.len()));
            }
            out.push('\n');
        }
        out
    }
}

impl Default for ColumnTable {
    fn default() -> Self {
        ColumnTable::new()
    }
}

/// Validated query: resolved column indices and type checks.
struct Plan<'a> {
    filter: Option<(&'a Filter, usize)>,
    agg: &'a Aggregate,
    agg_col: Option<usize>,
    agg_ty: Option<ColumnType>,
}

impl<'a> Plan<'a> {
    fn new(
        table: &ColumnTable,
        filter: Option<&'a Filter>,
        agg: &'a Aggregate,
    ) -> Result<Plan<'a>, String> {
        let filter = match filter {
            None => None,
            Some(f) => {
                let col = table.column(&f.column)?;
                let idx = table
                    .columns
                    .iter()
                    .position(|c| c.name == f.column)
                    .unwrap();
                match (col.ty(), &f.value) {
                    (ColumnType::F64 | ColumnType::I64, Scalar::F64(_) | Scalar::I64(_)) => {}
                    (ColumnType::Bool, Scalar::Bool(_)) | (ColumnType::Str, Scalar::Str(_)) => {
                        if !matches!(f.pred, Predicate::Eq | Predicate::Ne) {
                            return Err(format!(
                                "columnar: {} column `{}` supports only == and != filters",
                                col.ty().name(),
                                f.column
                            ));
                        }
                    }
                    (ty, value) => {
                        return Err(format!(
                            "columnar: filter on {} column `{}` with a {} value",
                            ty.name(),
                            f.column,
                            value.type_name()
                        ))
                    }
                }
                Some((f, idx))
            }
        };
        let (agg_col, agg_ty) = match agg.column() {
            None => (None, None),
            Some(name) => {
                let col = table.column(name)?;
                match (agg, col.ty()) {
                    (Aggregate::Sum(_) | Aggregate::Avg(_), ColumnType::Bool | ColumnType::Str) => {
                        return Err(format!(
                            "columnar: {} needs a numeric column, `{name}` is {}",
                            agg.name(),
                            col.ty().name()
                        ))
                    }
                    (Aggregate::Min(_) | Aggregate::Max(_), ColumnType::Bool) => {
                        return Err(format!(
                            "columnar: {} is not defined for bool column `{name}`",
                            agg.name()
                        ))
                    }
                    _ => {}
                }
                (
                    Some(table.columns.iter().position(|c| c.name == name).unwrap()),
                    Some(col.ty()),
                )
            }
        };
        Ok(Plan {
            filter,
            agg,
            agg_col,
            agg_ty,
        })
    }

    fn block_may_match(&self, table: &ColumnTable, block: usize) -> bool {
        let Some((filter, idx)) = self.filter else {
            return true;
        };
        let col = &table.columns[idx];
        match (&col.data, &filter.value) {
            (ColumnData::F64(_), Scalar::F64(t)) => col
                .zonemap
                .as_ref()
                .and_then(|m| m.blocks.get(block))
                .is_none_or(|b| b.may_match(filter.pred, *t)),
            (ColumnData::F64(_), Scalar::I64(t)) => col
                .zonemap
                .as_ref()
                .and_then(|m| m.blocks.get(block))
                .is_none_or(|b| b.may_match(filter.pred, *t as f64)),
            (ColumnData::I64(_), value) => {
                let Some(b) = col.i64_blocks.get(block) else {
                    return true;
                };
                if b.valid == 0 {
                    return false;
                }
                match value {
                    Scalar::I64(t) => match filter.pred {
                        Predicate::Gt => b.max > *t,
                        Predicate::Ge => b.max >= *t,
                        Predicate::Lt => b.min < *t,
                        Predicate::Le => b.min <= *t,
                        Predicate::Eq => b.min <= *t && *t <= b.max,
                        Predicate::Ne => b.min != b.max || b.min != *t,
                    },
                    Scalar::F64(t) => {
                        if t.is_nan() {
                            return filter.pred == Predicate::Ne;
                        }
                        let (min, max) = (b.min as f64, b.max as f64);
                        match filter.pred {
                            Predicate::Gt => max > *t,
                            Predicate::Ge => max >= *t,
                            Predicate::Lt => min < *t,
                            Predicate::Le => min <= *t,
                            Predicate::Eq => min <= *t && *t <= max,
                            Predicate::Ne => min != max || min != *t,
                        }
                    }
                    _ => true,
                }
            }
            _ => true,
        }
    }

    fn matches(&self, table: &ColumnTable, row: usize) -> bool {
        let Some((filter, idx)) = self.filter else {
            return true;
        };
        let col = &table.columns[idx];
        if !col.is_valid(row) {
            return false;
        }
        match (&col.data, &filter.value) {
            (ColumnData::F64(values), Scalar::F64(t)) => filter.pred.matches(values[row], *t),
            (ColumnData::F64(values), Scalar::I64(t)) => {
                filter.pred.matches(values[row], *t as f64)
            }
            (ColumnData::I64(values), Scalar::I64(t)) => match filter.pred {
                Predicate::Gt => values[row] > *t,
                Predicate::Ge => values[row] >= *t,
                Predicate::Lt => values[row] < *t,
                Predicate::Le => values[row] <= *t,
                Predicate::Eq => values[row] == *t,
                Predicate::Ne => values[row] != *t,
            },
            (ColumnData::I64(values), Scalar::F64(t)) => {
                filter.pred.matches(values[row] as f64, *t)
            }
            (ColumnData::Bool(values), Scalar::Bool(t)) => match filter.pred {
                Predicate::Eq => values[row] == *t,
                Predicate::Ne => values[row] != *t,
                _ => false,
            },
            (ColumnData::Str { dict, codes }, Scalar::Str(t)) => match filter.pred {
                Predicate::Eq => dict[codes[row] as usize] == *t,
                Predicate::Ne => dict[codes[row] as usize] != *t,
                _ => false,
            },
            _ => false,
        }
    }

    fn accumulate(&self, table: &ColumnTable, row: usize, part: &mut Partial) {
        let Some(idx) = self.agg_col else {
            return;
        };
        let col = &table.columns[idx];
        if !col.is_valid(row) {
            return;
        }
        match &col.data {
            ColumnData::F64(values) => part.add_f64(values[row]),
            ColumnData::I64(values) => part.add_i64(values[row]),
            ColumnData::Str { dict, codes } => part.add_str(&dict[codes[row] as usize]),
            ColumnData::Bool(_) => {}
        }
    }
}

#[derive(Default)]
struct Partial {
    scanned: usize,
    matched: usize,
    counted: usize,
    skipped: usize,
    batches: usize,
    sum_f64: f64,
    sum_i128: i128,
    all_neg_zero: bool,
    min_f64: Option<f64>,
    max_f64: Option<f64>,
    min_i64: Option<i64>,
    max_i64: Option<i64>,
    min_str: Option<String>,
    max_str: Option<String>,
}

impl Partial {
    fn add_f64(&mut self, x: f64) {
        if self.counted == 0 {
            self.all_neg_zero = true;
        }
        self.counted += 1;
        if x.to_bits() != (-0.0f64).to_bits() {
            self.all_neg_zero = false;
        }
        self.sum_f64 += x;
        if !x.is_nan() {
            if self.min_f64.is_none_or(|m| x < m) {
                self.min_f64 = Some(x);
            }
            if self.max_f64.is_none_or(|m| x > m) {
                self.max_f64 = Some(x);
            }
        }
    }
    fn add_i64(&mut self, x: i64) {
        self.counted += 1;
        self.sum_i128 += x as i128;
        self.sum_f64 += x as f64;
        if self.min_i64.is_none_or(|m| x < m) {
            self.min_i64 = Some(x);
        }
        if self.max_i64.is_none_or(|m| x > m) {
            self.max_i64 = Some(x);
        }
    }
    fn add_str(&mut self, s: &str) {
        self.counted += 1;
        if self.min_str.as_deref().is_none_or(|m| s < m) {
            self.min_str = Some(s.to_string());
        }
        if self.max_str.as_deref().is_none_or(|m| s > m) {
            self.max_str = Some(s.to_string());
        }
    }
    /// Combine a later block range into this one (parallel
    /// count/min/max only; sums are never merged across workers).
    fn merge(&mut self, other: Partial) {
        self.scanned += other.scanned;
        self.matched += other.matched;
        self.counted += other.counted;
        self.skipped += other.skipped;
        self.batches += other.batches;
        if let Some(x) = other.min_f64 {
            if self.min_f64.is_none_or(|m| x < m) {
                self.min_f64 = Some(x);
            }
        }
        if let Some(x) = other.max_f64 {
            if self.max_f64.is_none_or(|m| x > m) {
                self.max_f64 = Some(x);
            }
        }
        if let Some(x) = other.min_i64 {
            if self.min_i64.is_none_or(|m| x < m) {
                self.min_i64 = Some(x);
            }
        }
        if let Some(x) = other.max_i64 {
            if self.max_i64.is_none_or(|m| x > m) {
                self.max_i64 = Some(x);
            }
        }
        if let Some(s) = other.min_str {
            if self.min_str.as_deref().is_none_or(|m| s.as_str() < m) {
                self.min_str = Some(s);
            }
        }
        if let Some(s) = other.max_str {
            if self.max_str.as_deref().is_none_or(|m| s.as_str() > m) {
                self.max_str = Some(s);
            }
        }
    }
    fn finish(&self, agg: &Aggregate, agg_ty: Option<ColumnType>) -> Result<AggValue, String> {
        Ok(match agg {
            Aggregate::Count => AggValue::I64(self.matched as i64),
            Aggregate::Sum(_) => match agg_ty {
                Some(ColumnType::I64) => {
                    let total = i64::try_from(self.sum_i128).map_err(|_| {
                        "columnar: i64 sum overflow (total does not fit i64)".to_string()
                    })?;
                    AggValue::I64(total)
                }
                _ => AggValue::F64(if self.counted > 0 && self.all_neg_zero {
                    -0.0
                } else {
                    self.sum_f64
                }),
            },
            Aggregate::Avg(_) => {
                if self.counted == 0 {
                    AggValue::Null
                } else if self.all_neg_zero && agg_ty == Some(ColumnType::F64) {
                    AggValue::F64(-0.0)
                } else {
                    AggValue::F64(self.sum_f64 / self.counted as f64)
                }
            }
            Aggregate::Min(_) => match agg_ty {
                Some(ColumnType::I64) => self.min_i64.map_or(AggValue::Null, AggValue::I64),
                Some(ColumnType::Str) => self.min_str.clone().map_or(AggValue::Null, AggValue::Str),
                _ => self.min_f64.map_or(AggValue::Null, AggValue::F64),
            },
            Aggregate::Max(_) => match agg_ty {
                Some(ColumnType::I64) => self.max_i64.map_or(AggValue::Null, AggValue::I64),
                Some(ColumnType::Str) => self.max_str.clone().map_or(AggValue::Null, AggValue::Str),
                _ => self.max_f64.map_or(AggValue::Null, AggValue::F64),
            },
        })
    }
}

/// Row-wise query over JSON row objects — the `PMD_COLUMNAR=off`
/// fallback and the honest baseline. Same semantics as the
/// columnar path; no conversion, no skipping.
pub fn query_json_rows(
    rows: &JsonValue,
    filter: Option<&Filter>,
    agg: &Aggregate,
) -> Result<QueryResult, String> {
    let items = match rows {
        JsonValue::Arr(items) => items,
        other => {
            return Err(format!(
                "columnar: expected a JSON array of row objects, got {}",
                other.type_name()
            ))
        }
    };
    // A column named by the query must appear in at least one row,
    // mirroring the columnar path's schema check (an all-missing
    // column is unknown, not all-null; explicit nulls do appear).
    for name in [filter.map(|f| f.column.as_str()), agg.column()]
        .into_iter()
        .flatten()
    {
        if !items.iter().any(|row| row.get(name).is_some()) {
            return Err(format!("columnar: no column `{name}` in row data"));
        }
    }
    // Validate aggregate column type from the first non-null cell,
    // mirroring conversion, so both paths reject the same queries.
    let mut agg_ty = None;
    if let Some(name) = agg.column() {
        for row in items {
            match row.get(name) {
                None | Some(JsonValue::Null) => {}
                Some(JsonValue::Num(_)) => {
                    agg_ty = Some(ColumnType::F64);
                    break;
                }
                Some(JsonValue::Str(_)) => {
                    agg_ty = Some(ColumnType::Str);
                    break;
                }
                Some(JsonValue::Bool(_)) => {
                    agg_ty = Some(ColumnType::Bool);
                    break;
                }
                Some(other) => {
                    return Err(format!(
                        "columnar: column `{name}` holds a nested {}",
                        other.type_name()
                    ))
                }
            }
        }
        match (agg, agg_ty) {
            (Aggregate::Sum(_) | Aggregate::Avg(_), Some(ColumnType::Bool | ColumnType::Str)) => {
                return Err(format!(
                    "columnar: {} needs a numeric column, `{name}` is {}",
                    agg.name(),
                    agg_ty.unwrap().name()
                ))
            }
            (Aggregate::Min(_) | Aggregate::Max(_), Some(ColumnType::Bool)) => {
                return Err(format!(
                    "columnar: {} is not defined for bool column `{name}`",
                    agg.name()
                ))
            }
            _ => {}
        }
        if agg_ty.is_none() {
            agg_ty = Some(ColumnType::F64);
        }
    }
    let mut part = Partial::default();
    for row in items {
        part.scanned += 1;
        let matched = match filter {
            None => true,
            Some(f) => match row.get(&f.column) {
                None | Some(JsonValue::Null) => false,
                Some(JsonValue::Num(x)) => match &f.value {
                    Scalar::F64(t) => f.pred.matches(*x, *t),
                    Scalar::I64(t) => f.pred.matches(*x, *t as f64),
                    other => {
                        return Err(format!(
                            "columnar: filter on number column `{}` with a {} value",
                            f.column,
                            other.type_name()
                        ))
                    }
                },
                Some(JsonValue::Bool(b)) => match &f.value {
                    Scalar::Bool(t) => match f.pred {
                        Predicate::Eq => b == t,
                        Predicate::Ne => b != t,
                        _ => {
                            return Err(format!(
                                "columnar: bool column `{}` supports only == and != filters",
                                f.column
                            ))
                        }
                    },
                    other => {
                        return Err(format!(
                            "columnar: filter on bool column `{}` with a {} value",
                            f.column,
                            other.type_name()
                        ))
                    }
                },
                Some(JsonValue::Str(s)) => match &f.value {
                    Scalar::Str(t) => match f.pred {
                        Predicate::Eq => s == t,
                        Predicate::Ne => s != t,
                        _ => {
                            return Err(format!(
                                "columnar: str column `{}` supports only == and != filters",
                                f.column
                            ))
                        }
                    },
                    other => {
                        return Err(format!(
                            "columnar: filter on str column `{}` with a {} value",
                            f.column,
                            other.type_name()
                        ))
                    }
                },
                Some(other) => {
                    return Err(format!(
                        "columnar: column `{}` holds a nested {}",
                        f.column,
                        other.type_name()
                    ))
                }
            },
        };
        if matched {
            part.matched += 1;
            if let Some(name) = agg.column() {
                match row.get(name) {
                    None | Some(JsonValue::Null) => {}
                    Some(JsonValue::Num(x)) => part.add_f64(*x),
                    Some(JsonValue::Str(s)) => part.add_str(s),
                    Some(_) => {}
                }
            }
        }
    }
    Ok(QueryResult {
        value: part.finish(agg, agg_ty)?,
        stats: ColumnarStats {
            rows_total: items.len(),
            rows_scanned: part.scanned,
            rows_matched: part.matched,
            values_counted: part.counted,
            blocks_total: items.len().div_ceil(DEFAULT_BLOCK_SIZE),
            blocks_skipped: 0,
            batches: 0,
        },
        path: "row-fallback",
    })
}

fn num_json(x: f64) -> JsonValue {
    if x.is_finite() {
        JsonValue::Num(x)
    } else if x.is_nan() {
        JsonValue::Str("NaN".into())
    } else if x > 0.0 {
        JsonValue::Str("Infinity".into())
    } else {
        JsonValue::Str("-Infinity".into())
    }
}

/// One query as JSON evidence (filter, aggregate, result, stats).
pub fn query_json(filter: Option<&Filter>, agg: &Aggregate, result: &QueryResult) -> JsonValue {
    JsonValue::Obj(vec![
        (
            "filter".into(),
            match filter {
                None => JsonValue::Null,
                Some(f) => JsonValue::Obj(vec![
                    ("column".into(), JsonValue::Str(f.column.clone())),
                    ("predicate".into(), JsonValue::Str(f.pred.name().into())),
                    ("value".into(), f.value.to_json()),
                ]),
            },
        ),
        (
            "aggregate".into(),
            JsonValue::Obj(vec![
                ("kind".into(), JsonValue::Str(agg.name().into())),
                (
                    "column".into(),
                    agg.column()
                        .map(|c| JsonValue::Str(c.into()))
                        .unwrap_or(JsonValue::Null),
                ),
            ]),
        ),
        ("result".into(), result.value.to_json()),
        ("path".into(), JsonValue::Str(result.path.into())),
        (
            "stats".into(),
            JsonValue::Obj(vec![
                (
                    "rowsTotal".into(),
                    JsonValue::Num(result.stats.rows_total as f64),
                ),
                (
                    "rowsScanned".into(),
                    JsonValue::Num(result.stats.rows_scanned as f64),
                ),
                (
                    "rowsMatched".into(),
                    JsonValue::Num(result.stats.rows_matched as f64),
                ),
                (
                    "valuesCounted".into(),
                    JsonValue::Num(result.stats.values_counted as f64),
                ),
                (
                    "blocksTotal".into(),
                    JsonValue::Num(result.stats.blocks_total as f64),
                ),
                (
                    "blocksSkipped".into(),
                    JsonValue::Num(result.stats.blocks_skipped as f64),
                ),
                (
                    "batches".into(),
                    JsonValue::Num(result.stats.batches as f64),
                ),
            ]),
        ),
    ])
}

pub fn query_text(filter: Option<&Filter>, agg: &Aggregate, result: &QueryResult) -> String {
    let filter_text = match filter {
        None => "no filter".to_string(),
        Some(f) => format!(
            "{} {} {}",
            f.column,
            f.pred.name(),
            match &f.value {
                Scalar::F64(x) => format!("{x}"),
                Scalar::I64(x) => x.to_string(),
                Scalar::Bool(b) => b.to_string(),
                Scalar::Str(s) => s.clone(),
            }
        ),
    };
    let agg_text = match agg.column() {
        Some(c) => format!("{}({c})", agg.name()),
        None => agg.name().to_string(),
    };
    format!(
        "{agg_text} where {filter_text} = {} [{}; scanned {}/{} rows, matched {}, blocks skipped {}/{}, batches {}]\n",
        result.value.to_text(),
        result.path,
        result.stats.rows_scanned,
        result.stats.rows_total,
        result.stats.rows_matched,
        result.stats.blocks_skipped,
        result.stats.blocks_total,
        result.stats.batches
    )
}
