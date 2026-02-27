use xllgen::{xll_auto_open, xll_bindgen};
use xll_rs::types::{XllError, XLLError};

#[xll_bindgen]
pub fn positive_only(x: f64) -> Result<f64, XllError> {
    if x < 0.0 {
        return Err(XllError::msg(XLLError::VALUE, "x must be >= 0"));
    }
    Ok(x)
}

#[xll_bindgen]
pub fn positive_only_alt(x: f64) -> Result<f64, XllError> {
    if x < 0.0 {
        return Err("VALUE: x must be >= 0".into());
    }
    Ok(x)
}

#[xll_bindgen]
pub fn error_code_only(x: f64) -> Result<f64, XllError> {
    if x < 0.0 {
        return Err(XLLError::VALUE.into());
    }
    Ok(x)
}

xll_auto_open!(prefix = "ERR");

fn main() {}
