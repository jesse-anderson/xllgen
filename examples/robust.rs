use xllgen::{xll_auto_open, xll_bindgen};
use xll_rs::types::{XllError, XLLError};

use std::time::{SystemTime, UNIX_EPOCH};

fn mean(values: &[f64]) -> Result<f64, XllError> {
    if values.is_empty() {
        return Err("VALUE: empty input".into());
    }
    Ok(values.iter().sum::<f64>() / values.len() as f64)
}

fn variance(values: &[f64], mean: f64) -> Result<f64, XllError> {
    if values.len() < 2 {
        return Err("VALUE: need at least 2 values".into());
    }
    let mut acc = 0.0;
    for v in values {
        let d = v - mean;
        acc += d * d;
    }
    Ok(acc / (values.len() as f64 - 1.0))
}

#[xll_bindgen(
    name = "STATS.SUMMARY",
    args = "values",
    help = "Count, mean, std, min, max (row output)",
    category = "xllgen",
    threadsafe
)]
pub fn stats_summary(values: Vec<f64>) -> Result<Vec<Vec<f64>>, XllError> {
    if values.is_empty() {
        return Err(XllError::msg(XLLError::VALUE, "empty input"));
    }
    let count = values.len() as f64;
    let mean = mean(&values)?;
    let var = variance(&values, mean)?;
    let std = var.sqrt();
    let min = values
        .iter()
        .fold(f64::INFINITY, |a, b| if *b < a { *b } else { a });
    let max = values
        .iter()
        .fold(f64::NEG_INFINITY, |a, b| if *b > a { *b } else { a });
    Ok(vec![vec![count, mean, std, min, max]])
}

#[xll_bindgen(
    name = "STATS.NORMALIZE",
    args = "values, method",
    help = "Normalize: zscore | minmax",
    category = "xllgen",
    threadsafe
)]
pub fn normalize(values: Vec<f64>, method: Option<String>) -> Result<Vec<f64>, XllError> {
    if values.is_empty() {
        return Err("VALUE: empty input".into());
    }
    let mode = method
        .unwrap_or_else(|| "zscore".to_string())
        .to_ascii_lowercase();
    match mode.as_str() {
        "zscore" => {
            let m = mean(&values)?;
            let std = variance(&values, m)?.sqrt();
            if std == 0.0 {
                return Err("VALUE: zero variance".into());
            }
            Ok(values.iter().map(|v| (v - m) / std).collect())
        }
        "minmax" => {
            let min = values
                .iter()
                .fold(f64::INFINITY, |a, b| if *b < a { *b } else { a });
            let max = values
                .iter()
                .fold(f64::NEG_INFINITY, |a, b| if *b > a { *b } else { a });
            if max <= min {
                return Err("VALUE: zero range".into());
            }
            Ok(values.iter().map(|v| (v - min) / (max - min)).collect())
        }
        _ => Err("VALUE: method must be zscore or minmax".into()),
    }
}

#[xll_bindgen(
    name = "STATS.WMEAN",
    args = "values, weights",
    help = "Weighted mean (weights optional)",
    category = "xllgen",
    threadsafe
)]
pub fn weighted_mean(values: Vec<f64>, weights: Option<Vec<f64>>) -> Result<f64, XllError> {
    if values.is_empty() {
        return Err("VALUE: empty input".into());
    }
    match weights {
        None => mean(&values),
        Some(w) => {
            if w.len() != values.len() {
                return Err("VALUE: weights length mismatch".into());
            }
            let mut num = 0.0;
            let mut den = 0.0;
            for (v, w) in values.iter().zip(w.iter()) {
                num += v * w;
                den += w;
            }
            if den == 0.0 {
                return Err("VALUE: weights sum to zero".into());
            }
            Ok(num / den)
        }
    }
}

#[xll_bindgen(
    name = "STATS.ROLLMEAN",
    args = "values, window",
    help = "Rolling mean (window > 0)",
    category = "xllgen",
    threadsafe
)]
pub fn rolling_mean(values: Vec<f64>, window: i32) -> Result<Vec<f64>, XllError> {
    if window <= 0 {
        return Err("VALUE: window must be > 0".into());
    }
    let w = window as usize;
    if values.is_empty() || w > values.len() {
        return Err("VALUE: window too large".into());
    }
    let mut out = Vec::with_capacity(values.len());
    let mut sum = 0.0;
    for i in 0..values.len() {
        sum += values[i];
        if i >= w {
            sum -= values[i - w];
        }
        if i + 1 < w {
            out.push(f64::NAN);
        } else {
            out.push(sum / w as f64);
        }
    }
    Ok(out)
}

#[xll_bindgen(
    name = "MATRIX.MUL",
    args = "a, b",
    help = "Matrix multiply (row-major)",
    category = "xllgen",
    threadsafe
)]
pub fn matmul(a: Vec<Vec<f64>>, b: Vec<Vec<f64>>) -> Result<Vec<Vec<f64>>, XllError> {
    if a.is_empty() || b.is_empty() {
        return Err("VALUE: empty matrix".into());
    }
    let a_rows = a.len();
    let a_cols = a[0].len();
    let b_rows = b.len();
    let b_cols = b[0].len();
    if a_cols != b_rows {
        return Err("VALUE: dimension mismatch".into());
    }
    if !a.iter().all(|r| r.len() == a_cols) || !b.iter().all(|r| r.len() == b_cols) {
        return Err("VALUE: ragged matrix".into());
    }
    let mut out = vec![vec![0.0; b_cols]; a_rows];
    for i in 0..a_rows {
        for k in 0..a_cols {
            let aik = a[i][k];
            for j in 0..b_cols {
                out[i][j] += aik * b[k][j];
            }
        }
    }
    Ok(out)
}

#[xll_bindgen(
    name = "MATRIX.COLSUM",
    args = "cols",
    help = "Column sums (column-major input)",
    category = "xllgen",
    layout = "col",
    threadsafe
)]
pub fn col_sums(cols: Vec<Vec<f64>>) -> Result<Vec<f64>, XllError> {
    if cols.is_empty() {
        return Err("VALUE: empty input".into());
    }
    Ok(cols.iter().map(|c| c.iter().sum::<f64>()).collect())
}

#[xll_bindgen(
    name = "MASK.COUNT",
    args = "mask",
    help = "Count TRUE values",
    category = "xllgen",
    threadsafe
)]
pub fn count_true(mask: Vec<bool>) -> i32 {
    mask.iter().filter(|&&b| b).count() as i32
}

#[xll_bindgen(
    name = "SYS.NOW_MS",
    help = "Milliseconds since UNIX epoch",
    category = "xllgen",
    volatile
)]
pub fn now_ms() -> Result<f64, XllError> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| XllError::new(XLLError::VALUE))?;
    Ok(now.as_secs_f64() * 1000.0)
}

#[xll_bindgen(name = "SYS.MANIFEST", help = "Export manifest JSON", category = "xllgen")]
pub fn manifest_json() -> String {
    xllgen_exports_json()
}

xll_auto_open!(prefix = "SCI", manifest = "json");

fn main() {}
