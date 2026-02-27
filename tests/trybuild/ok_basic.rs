use xllgen::xll_bindgen;

#[xll_bindgen]
pub fn add(a: f64, b: f64) -> f64 {
    a + b
}

fn main() {}
