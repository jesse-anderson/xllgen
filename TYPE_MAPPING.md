# xllgen Type Mapping (v0.1)

This document defines the initial mapping between Rust function signatures and
Excel/XLOPER12 types. v0.1 favors **simplicity and correctness**: all generated
UDFs use the `Q` type string by default (XLOPER12 by reference, Excel coerces
input references to values).

## Default Type String Strategy

- **Return type:** `Q`
- **Arguments:** all `Q`
- **Modifiers:** optional `$` (threadsafe) or `!` (volatile)

This means all arguments arrive as **values** (`xltypeNum`, `xltypeStr`,
`xltypeBool`, `xltypeErr`, `xltypeMulti`, `xltypeMissing`, `xltypeNil`) and
never `xltypeSRef`/`xltypeRef`.

### Raw Reference Escape Hatch

If an argument is declared as `*const XLOPER12` / `*mut XLOPER12`, the macro
can optionally use `U` for that argument and append `#` to the type string.
This enables raw references (`xltypeSRef`/`xltypeRef`) and XLM info calls.

## Argument Type Mapping

Matrix layout defaults to **row-major** (outer vec = rows, inner vec = columns).
Use `layout = "col"` to opt into column-major for a specific function.

| Rust type | Excel input types accepted | Conversion behavior |
|---|---|---|
| `f64` | `xltypeNum`, `xltypeInt` | `num` or `int` -> `f64` |
| `i32` | `xltypeInt`, `xltypeNum` | `int` direct; `num` truncated to `i32` |
| `bool` | `xltypeBool`, `xltypeNum`, `xltypeInt` | non‑zero -> `true` |
| `String` / `&str` | `xltypeStr` | UTF‑16 -> Rust `String` |
| `Vec<f64>` | `xltypeMulti`, scalar | 1‑column or flattened numeric |
| `Vec<i32>` | `xltypeMulti`, scalar | numeric -> `i32` (truncation) |
| `Vec<bool>` | `xltypeMulti`, scalar | numeric/bool -> `bool` |
| `Vec<Vec<T>>` | `xltypeMulti` | **row‑major**: outer vec = rows |
| `Option<T>` | `xltypeMissing`, `xltypeNil` | missing/nil -> `None` |
| `*const XLOPER12` / `*mut XLOPER12` | any | raw XLOPER12 pointer |

## Return Type Mapping

| Rust type | Excel output | Notes |
|---|---|---|
| `f64` | `xltypeNum` | via `XLOPER12::from_f64` |
| `i32` | `xltypeInt` | via `XLOPER12::from_int` |
| `bool` | `xltypeBool` | via `XLOPER12::from_bool` |
| `String` | `xltypeStr` | `XLOPER12::from_str` |
| `Vec<T>` | `xltypeMulti` | 1‑column array |
| `Vec<Vec<T>>` | `xltypeMulti` | 2D array (rows x cols) |
| `Result<T, i32>` | `T` or `#ERR` | `Err(code)` -> `return_xl_error(code)` |
| `Result<T, XLLError>` | `T` or `#ERR` | `Err(code)` -> `return_xl_error(code.code())` |
| `Result<T, XllError>` | `T` or `#ERR`/string | If `message()` is set, returns a string; otherwise returns Excel error code |

## Error Handling

- Conversion failures map to `#VALUE!` (`XLERR_VALUE`).
- `Result<T, i32>` uses the provided error code.
- `Result<T, XLLError>` and `Result<T, XllError>` are supported.