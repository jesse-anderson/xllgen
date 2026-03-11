# Changelog

## [0.1.2] - 2026-03-11

### Fixed

- Fix inverted `xlfRegister` return code check in generated `xlAutoOpen` — success (`XLRET_SUCCESS = 0`) was treated as failure, causing early abort after registering only the diagnostic function
- Use `XLRET_SUCCESS` named constant instead of magic `0` in registration checks

## [0.1.1] - 2026-03-11

### Fixed

- `rust_name` in `XllExport` now stores the wrapper symbol name (e.g. `xl_add`) instead of the bare Rust function name, fixing `xlfRegister` procedure lookup failures in `xlAutoOpen`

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
