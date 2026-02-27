use xllgen::{xll_auto_open, xll_bindgen};

#[xll_bindgen]
pub fn fun1(x: f64) -> f64 {
    x
}

#[xll_bindgen(name = "MEAN")]
pub fn mean(a: f64, b: f64) -> f64 {
    (a + b) / 2.0
}

#[xll_bindgen(name = "SCI.EXPLICIT")]
pub fn explicit(x: f64) -> f64 {
    x * 2.0
}

#[xll_bindgen(aliases = ["A.FUN1", "B.FUN1"])]
pub fn alias_demo(x: f64) -> f64 {
    x + 10.0
}

xll_auto_open!(prefix = "SCI");

fn main() {}
