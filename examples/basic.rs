use xllgen::{xll_auto_open, xll_bindgen};
use xll_rs::types::{XllError, XLLError};

#[xll_bindgen]
pub fn add(a: f64, b: f64) -> f64 {
    a + b
}

#[xll_bindgen(name = "MEAN", args = "a, b", help = "Average of two numbers")]
pub fn mean(a: f64, b: f64) -> f64 {
    (a + b) / 2.0
}

#[xll_bindgen(name = "SCI.SCALE", threadsafe, category = "xllgen")]
pub fn scale(x: f64, factor: f64) -> f64 {
    x * factor
}

#[xll_bindgen]
pub fn must_be_positive(x: f64) -> Result<f64, XllError> {
    if x < 0.0 {
        return Err(XllError::msg(XLLError::VALUE, "x must be >= 0"));
    }
    Ok(x)
}

xll_auto_open!();

fn main() {}
