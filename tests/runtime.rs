use xllgen::xll_bindgen;
use xll_rs::memory::xlAutoFree12;
use xll_rs::types::{XLOPER12, XLTYPE_NUM};

#[xll_bindgen]
pub fn add(a: f64, b: f64) -> f64 {
    a + b
}

#[test]
fn wrapper_add_works() {
    let a = XLOPER12::from_f64(2.0);
    let b = XLOPER12::from_f64(3.0);
    let out = unsafe { xl_add(&a as *const _, &b as *const _) };
    assert!(!out.is_null());
    let oper = unsafe { &*out };
    assert_eq!(oper.base_type(), XLTYPE_NUM);
    assert_eq!(unsafe { oper.val.num }, 5.0);
    unsafe { xlAutoFree12(out) };
}
