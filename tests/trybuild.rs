#[test]
fn trybuild_cases() {
    let t = trybuild::TestCases::new();
    t.pass("tests/trybuild/ok_basic.rs");
    t.compile_fail("tests/trybuild/invalid_type_str.rs");
}
