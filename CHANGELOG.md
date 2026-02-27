# Changelog

## [0.1.0] - 2026-02-26

Initial release.

- `#[xll_bindgen]` macro for generating Excel UDF wrappers from Rust functions
- `xll_auto_open!` macro for xlAutoOpen registration
- Automatic type mapping between Rust and Excel
- Custom function names, args, help text, categories
- Threadsafe function support
- `Result<T, XllError>` error handling
- Configurable prefix, strict mode, registration diagnostics
- Optional JSON manifest export
