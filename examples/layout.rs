use xllgen::{xll_auto_open, xll_bindgen};

#[xll_bindgen]
pub fn sum_rows(rows: Vec<Vec<f64>>) -> Vec<f64> {
    rows.iter()
        .map(|row| row.iter().sum::<f64>())
        .collect()
}

#[xll_bindgen(layout = "col")]
pub fn sum_cols(cols: Vec<Vec<f64>>) -> Vec<f64> {
    cols.iter()
        .map(|col| col.iter().sum::<f64>())
        .collect()
}

#[xll_bindgen]
pub fn transpose(rows: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    if rows.is_empty() {
        return Vec::new();
    }
    let n_rows = rows.len();
    let n_cols = rows[0].len();
    let mut out = vec![vec![0.0; n_rows]; n_cols];
    for r in 0..n_rows {
        for c in 0..n_cols {
            out[c][r] = rows[r][c];
        }
    }
    out
}

xll_auto_open!(prefix = "LAY");

fn main() {}
