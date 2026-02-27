use xllgen::xll_bindgen;

#[xll_bindgen(type_str = "QU")]
pub fn bad(arg: *const xll_rs::types::XLOPER12) -> *mut xll_rs::types::XLOPER12 {
    let _ = arg;
    std::ptr::null_mut()
}

fn main() {}
