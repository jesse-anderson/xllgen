//! xllgen - proc-macros for generating Excel XLL wrappers.

extern crate proc_macro;

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use std::io::Write;
use syn::{
    parse::{Parse, ParseStream, Parser},
    parse_macro_input, Expr, ExprArray, ExprLit, ExprPath, FnArg, Ident, ItemFn, Lit,
    LitStr, Pat, PathArguments, ReturnType, Token, Type, TypePath,
};

#[derive(Default)]
struct BindgenArgs {
    name: Option<String>,
    aliases: Vec<String>,
    category: Option<String>,
    args: Option<String>,
    help: Option<String>,
    type_str: Option<String>,
    threadsafe: bool,
    volatile: bool,
    layout: Option<String>,
    errors: Vec<String>,
}

fn parse_bindgen_args(attr: TokenStream) -> Result<BindgenArgs, syn::Error> {
    let mut out = BindgenArgs::default();
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("name") {
            let lit: LitStr = meta.value()?.parse()?;
            out.name = Some(lit.value());
            return Ok(());
        }
        if meta.path.is_ident("category") {
            let lit: LitStr = meta.value()?.parse()?;
            out.category = Some(lit.value());
            return Ok(());
        }
        if meta.path.is_ident("args") {
            let lit: LitStr = meta.value()?.parse()?;
            out.args = Some(lit.value());
            return Ok(());
        }
        if meta.path.is_ident("help") {
            let lit: LitStr = meta.value()?.parse()?;
            out.help = Some(lit.value());
            return Ok(());
        }
        if meta.path.is_ident("type_str") {
            let lit: LitStr = meta.value()?.parse()?;
            out.type_str = Some(lit.value());
            return Ok(());
        }
        if meta.path.is_ident("aliases") {
            let expr: Expr = meta.value()?.parse()?;
            let Expr::Array(ExprArray { elems, .. }) = expr else {
                return Err(meta.error("aliases must be an array of strings"));
            };
            for e in elems {
                match e {
                    Expr::Lit(ExprLit { lit: Lit::Str(s), .. }) => {
                        out.aliases.push(s.value());
                    }
                    _ => return Err(meta.error("aliases must be an array of strings")),
                }
            }
            return Ok(());
        }
        if meta.path.is_ident("errors") {
            let expr: Expr = meta.value()?.parse()?;
            let Expr::Array(ExprArray { elems, .. }) = expr else {
                return Err(meta.error("errors must be an array of identifiers"));
            };
            for e in elems {
                match e {
                    Expr::Path(ExprPath { path, .. }) => {
                        if let Some(ident) = path.get_ident() {
                            out.errors.push(ident.to_string());
                        } else {
                            return Err(meta.error("errors must be identifiers like VALUE, NA"));
                        }
                    }
                    Expr::Lit(ExprLit { lit: Lit::Str(s), .. }) => {
                        out.errors.push(s.value());
                    }
                    _ => return Err(meta.error("errors must be identifiers like VALUE, NA")),
                }
            }
            return Ok(());
        }
        if meta.path.is_ident("layout") {
            let lit: LitStr = meta.value()?.parse()?;
            out.layout = Some(lit.value());
            return Ok(());
        }
        if meta.path.is_ident("threadsafe") {
            out.threadsafe = true;
            return Ok(());
        }
        if meta.path.is_ident("volatile") {
            out.volatile = true;
            return Ok(());
        }
        Err(meta.error("unsupported xll_bindgen attribute"))
    });

    parser.parse(attr)?;
    Ok(out)
}

#[derive(Clone)]
enum TypeKind {
    F64,
    I32,
    Bool,
    String,
    StrRef,
    Vec(Box<TypeKind>),
    Matrix(Box<TypeKind>),
    Option(Box<TypeKind>),
    XlOperConstPtr,
    XlOperMutPtr,
}

#[derive(Clone)]
enum ErrKind {
    I32,
    XlError,
    XllError,
}

#[derive(Clone)]
enum ReturnKind {
    Plain(TypeKind),
    Result { ok: TypeKind, err: ErrKind },
}

fn type_ident(tp: &Type) -> Option<String> {
    if let Type::Path(TypePath { path, .. }) = tp {
        return path.segments.last().map(|s| s.ident.to_string());
    }
    None
}

fn single_generic_arg_path(tp: &TypePath) -> Option<Type> {
    let seg = tp.path.segments.last()?;
    if let PathArguments::AngleBracketed(args) = &seg.arguments {
        if args.args.len() == 1 {
            if let syn::GenericArgument::Type(t) = args.args.first().unwrap() {
                return Some(t.clone());
            }
        }
    }
    None
}

fn parse_type_kind(tp: &Type) -> Result<TypeKind, syn::Error> {
    match tp {
        Type::Ptr(ptr) => {
            let ident = type_ident(&ptr.elem).unwrap_or_default();
            if ident == "XLOPER12" {
                if ptr.mutability.is_some() {
                    Ok(TypeKind::XlOperMutPtr)
                } else {
                    Ok(TypeKind::XlOperConstPtr)
                }
            } else {
                Err(syn::Error::new_spanned(tp, "unsupported pointer type"))
            }
        }
        Type::Reference(r) => {
            if let Type::Path(TypePath { path, .. }) = &*r.elem {
                if path.is_ident("str") {
                    return Ok(TypeKind::StrRef);
                }
            }
            Err(syn::Error::new_spanned(tp, "unsupported reference type"))
        }
        Type::Path(tp) => {
            let ident = tp.path.segments.last().unwrap().ident.to_string();
            match ident.as_str() {
                "f64" => Ok(TypeKind::F64),
                "i32" => Ok(TypeKind::I32),
                "bool" => Ok(TypeKind::Bool),
                "String" => Ok(TypeKind::String),
                "Vec" => {
                    let inner = single_generic_arg_path(tp).ok_or_else(|| {
                        syn::Error::new_spanned(tp, "Vec<T> must have one type parameter")
                    })?;
                    let inner_kind = parse_type_kind(&inner)?;
                    if matches!(inner_kind, TypeKind::Vec(_)) {
                        Ok(TypeKind::Matrix(match inner_kind {
                            TypeKind::Vec(inner) => inner,
                            _ => unreachable!(),
                        }))
                    } else {
                        Ok(TypeKind::Vec(Box::new(inner_kind)))
                    }
                }
                "Option" => {
                    let inner = single_generic_arg_path(tp).ok_or_else(|| {
                        syn::Error::new_spanned(tp, "Option<T> must have one type parameter")
                    })?;
                    Ok(TypeKind::Option(Box::new(parse_type_kind(&inner)?)))
                }
                _ => Err(syn::Error::new_spanned(tp, "unsupported argument type")),
            }
        }
        _ => Err(syn::Error::new_spanned(tp, "unsupported argument type")),
    }
}

fn parse_return_kind(ret: &ReturnType) -> Result<ReturnKind, syn::Error> {
    match ret {
        ReturnType::Default => Err(syn::Error::new(Span::call_site(), "return type required")),
        ReturnType::Type(_, tp) => {
            if let Type::Path(TypePath { path, .. }) = &**tp {
                let seg = path.segments.last().unwrap();
                if seg.ident == "Result" {
                    if let PathArguments::AngleBracketed(args) = &seg.arguments {
                        let mut iter = args.args.iter();
                        let ok_ty = match iter.next() {
                            Some(syn::GenericArgument::Type(t)) => t.clone(),
                            _ => return Err(syn::Error::new_spanned(tp, "Result<T, E> required")),
                        };
                        let err_ty = match iter.next() {
                            Some(syn::GenericArgument::Type(t)) => t.clone(),
                            _ => return Err(syn::Error::new_spanned(tp, "Result<T, E> required")),
                        };
                        let ok_kind = parse_type_kind(&ok_ty)?;
                        let err_ident = type_ident(&err_ty).unwrap_or_default();
                        let err_kind = match err_ident.as_str() {
                            "i32" => ErrKind::I32,
                            "XLLError" => ErrKind::XlError,
                            "XllError" => ErrKind::XllError,
                            _ => {
                                return Err(syn::Error::new_spanned(
                                    err_ty,
                                    "unsupported error type (use i32, XLLError, or XllError)",
                                ))
                            }
                        };
                        return Ok(ReturnKind::Result { ok: ok_kind, err: err_kind });
                    }
                }
            }
            Ok(ReturnKind::Plain(parse_type_kind(tp)?))
        }
    }
}

fn upper_name(name: &Ident) -> String {
    name.to_string().to_ascii_uppercase()
}

fn collect_arg_idents(inputs: &syn::punctuated::Punctuated<FnArg, Token![,]>) -> Result<Vec<Ident>, syn::Error> {
    let mut out = Vec::new();
    for arg in inputs.iter() {
        match arg {
            FnArg::Typed(pat) => match &*pat.pat {
                Pat::Ident(pat_ident) => out.push(pat_ident.ident.clone()),
                _ => {
                    return Err(syn::Error::new_spanned(
                        arg,
                        "unsupported argument pattern (use simple identifiers)",
                    ))
                }
            },
            _ => {
                return Err(syn::Error::new_spanned(
                    arg,
                    "methods are not supported (use free functions)",
                ))
            }
        }
    }
    Ok(out)
}

fn build_default_type_str(arg_count: usize, threadsafe: bool, volatile: bool) -> String {
    let mut s = String::with_capacity(1 + arg_count + 2);
    s.push('Q');
    for _ in 0..arg_count {
        s.push('Q');
    }
    if threadsafe {
        s.push('$');
    }
    if volatile {
        s.push('!');
    }
    s
}

fn validate_type_str(type_str: &str) -> Result<(), syn::Error> {
    let chars: Vec<char> = type_str.chars().collect();
    if chars.is_empty() {
        return Err(syn::Error::new(
            Span::call_site(),
            "type_str cannot be empty",
        ));
    }
    let has_u = chars.iter().any(|c| *c == 'U');
    let has_hash = chars.iter().any(|c| *c == '#');
    let has_dollar = chars.iter().any(|c| *c == '$');
    if has_u && !has_hash {
        return Err(syn::Error::new(
            Span::call_site(),
            "type_str contains 'U' but is missing '#' (macro sheet equivalent)",
        ));
    }
    if has_hash && has_dollar {
        return Err(syn::Error::new(
            Span::call_site(),
            "type_str cannot contain both '#' and '$'",
        ));
    }
    Ok(())
}

fn error_tokens(errors: &[String]) -> TokenStream2 {
    if errors.is_empty() {
        return quote! { &[] };
    }
    let items = errors.iter().map(|e| {
        let key = e.trim().to_ascii_uppercase();
        match key.as_str() {
            "NULL" => quote! { xll_rs::types::XLLError::NULL },
            "DIV0" => quote! { xll_rs::types::XLLError::DIV0 },
            "VALUE" => quote! { xll_rs::types::XLLError::VALUE },
            "REF" => quote! { xll_rs::types::XLLError::REF },
            "NAME" => quote! { xll_rs::types::XLLError::NAME },
            "NUM" => quote! { xll_rs::types::XLLError::NUM },
            "NA" => quote! { xll_rs::types::XLLError::NA },
            "GETTING_DATA" | "GETTINGDATA" => quote! { xll_rs::types::XLLError::GETTING_DATA },
            _ => {
                let msg = format!("unsupported error identifier: {}", e);
                quote! { compile_error!(#msg) }
            }
        }
    });
    quote! { &[ #(#items),* ] }
}

fn layout_tokens(layout: Option<&str>) -> TokenStream2 {
    match layout {
        Some("col") | Some("column") => quote! { xll_rs::registry::XllLayout::Col },
        _ => quote! { xll_rs::registry::XllLayout::Row },
    }
}

fn convert_arg(
    kind: &TypeKind,
    ptr_ident: &Ident,
    var_ident: &Ident,
    layout: Option<&str>,
) -> TokenStream2 {
    let err_return = quote! {{ return xll_rs::convert::return_xl_error(xll_rs::types::XLERR_VALUE); }};
    match kind {
        TypeKind::F64 => quote! {
            let #var_ident = {
                if #ptr_ident.is_null() {
                    #err_return
                }
                let oper = unsafe { &*#ptr_ident };
                match oper.base_type() {
                    xll_rs::types::XLTYPE_NUM => unsafe { oper.val.num },
                    xll_rs::types::XLTYPE_INT => (unsafe { oper.val.w }) as f64,
                    xll_rs::types::XLTYPE_ERR => return xll_rs::convert::return_xl_error(unsafe { oper.val.err }),
                    _ => #err_return,
                }
            };
        },
        TypeKind::I32 => quote! {
            let #var_ident = {
                if #ptr_ident.is_null() {
                    #err_return
                }
                let oper = unsafe { &*#ptr_ident };
                match oper.base_type() {
                    xll_rs::types::XLTYPE_INT => unsafe { oper.val.w },
                    xll_rs::types::XLTYPE_NUM => (unsafe { oper.val.num }) as i32,
                    xll_rs::types::XLTYPE_ERR => return xll_rs::convert::return_xl_error(unsafe { oper.val.err }),
                    _ => #err_return,
                }
            };
        },
        TypeKind::Bool => quote! {
            let #var_ident = {
                if #ptr_ident.is_null() {
                    #err_return
                }
                let oper = unsafe { &*#ptr_ident };
                match oper.base_type() {
                    xll_rs::types::XLTYPE_BOOL => unsafe { oper.val.xbool } != 0,
                    xll_rs::types::XLTYPE_INT => unsafe { oper.val.w } != 0,
                    xll_rs::types::XLTYPE_NUM => unsafe { oper.val.num } != 0.0,
                    xll_rs::types::XLTYPE_ERR => return xll_rs::convert::return_xl_error(unsafe { oper.val.err }),
                    _ => #err_return,
                }
            };
        },
        TypeKind::String | TypeKind::StrRef => quote! {
            let #var_ident = {
                if #ptr_ident.is_null() {
                    #err_return
                }
                let oper = unsafe { &*#ptr_ident };
                let s = oper.as_string().ok_or(xll_rs::types::XLERR_VALUE);
                match s {
                    Ok(v) => v,
                    Err(code) => return xll_rs::convert::return_xl_error(code),
                }
            };
        },
        TypeKind::Vec(inner) => match inner.as_ref() {
            TypeKind::F64 => quote! {
                let #var_ident = match xll_rs::convert::xloper_to_f64_vec(#ptr_ident) {
                    Ok(v) => v,
                    Err(code) => return xll_rs::convert::return_xl_error(code),
                };
            },
            TypeKind::I32 => quote! {
                let #var_ident = match xll_rs::convert::xloper_to_i32_vec(#ptr_ident) {
                    Ok(v) => v,
                    Err(code) => return xll_rs::convert::return_xl_error(code),
                };
            },
            TypeKind::Bool => quote! {
                let #var_ident = match xll_rs::convert::xloper_to_bool_vec(#ptr_ident) {
                    Ok(v) => v,
                    Err(code) => return xll_rs::convert::return_xl_error(code),
                };
            },
            _ => quote! { compile_error!("unsupported Vec<T> argument type"); },
        },
        TypeKind::Matrix(inner) => {
            let base = match inner.as_ref() {
                TypeKind::F64 => quote! { xll_rs::convert::xloper_to_rows_f64(#ptr_ident) },
                TypeKind::I32 => quote! { xll_rs::convert::xloper_to_rows_i32(#ptr_ident) },
                TypeKind::Bool => quote! { xll_rs::convert::xloper_to_rows_bool(#ptr_ident) },
                _ => quote! { compile_error!("unsupported Vec<Vec<T>> argument type"); },
            };
            if matches!(layout, Some("col") | Some("column")) {
                quote! {
                    let #var_ident = {
                        let rows = match #base {
                            Ok(v) => v,
                            Err(code) => return xll_rs::convert::return_xl_error(code),
                        };
                        if rows.is_empty() {
                            Vec::new()
                        } else {
                            let n_rows = rows.len();
                            let n_cols = rows[0].len();
                            let mut cols = vec![Vec::with_capacity(n_rows); n_cols];
                            for r in 0..n_rows {
                                for c in 0..n_cols {
                                    cols[c].push(rows[r][c]);
                                }
                            }
                            cols
                        }
                    };
                }
            } else {
                quote! {
                    let #var_ident = match #base {
                        Ok(v) => v,
                        Err(code) => return xll_rs::convert::return_xl_error(code),
                    };
                }
            }
        }
        TypeKind::Option(inner) => {
            let inner_ident = format_ident!("{}_inner", var_ident);
            let inner_tokens = convert_arg(inner.as_ref(), ptr_ident, &inner_ident, layout);
            quote! {
                let #var_ident = {
                    if #ptr_ident.is_null() {
                        #err_return
                    }
                    let oper = unsafe { &*#ptr_ident };
                    if matches!(oper.base_type(), xll_rs::types::XLTYPE_MISSING | xll_rs::types::XLTYPE_NIL) {
                        None
                    } else {
                        #inner_tokens
                        Some(#inner_ident)
                    }
                };
            }
        }
        TypeKind::XlOperConstPtr => quote! {
            let #var_ident = #ptr_ident;
        },
        TypeKind::XlOperMutPtr => quote! {
            let #var_ident = #ptr_ident as *mut xll_rs::types::XLOPER12;
        },
    }
}

fn convert_return(ok_kind: &TypeKind, expr: TokenStream2, layout: Option<&str>) -> TokenStream2 {
    match ok_kind {
        TypeKind::F64 => quote! { xll_rs::returning::XlReturn::num(#expr).into_raw() },
        TypeKind::I32 => quote! { xll_rs::returning::XlReturn::int(#expr).into_raw() },
        TypeKind::Bool => quote! { xll_rs::returning::XlReturn::bool(#expr).into_raw() },
        TypeKind::String => quote! { xll_rs::returning::XlReturn::str(&#expr).into_raw() },
        TypeKind::StrRef => quote! { xll_rs::returning::XlReturn::str(#expr).into_raw() },
        TypeKind::Vec(inner) => {
            let push = match inner.as_ref() {
                TypeKind::F64 => quote! { xll_rs::types::XLOPER12::from_f64(v) },
                TypeKind::I32 => quote! { xll_rs::types::XLOPER12::from_int(v) },
                TypeKind::Bool => quote! { xll_rs::types::XLOPER12::from_bool(v) },
                _ => quote! { compile_error!("unsupported Vec<T> return type"); },
            };
            quote! {{
                let vec = #expr;
                let mut cells: Vec<xll_rs::types::XLOPER12> = Vec::with_capacity(vec.len());
                for v in vec {
                    cells.push(#push);
                }
                let len = cells.len();
                xll_rs::convert::build_multi(cells, len, 1)
            }}
        }
        TypeKind::Matrix(inner) => {
            let push = match inner.as_ref() {
                TypeKind::F64 => quote! { xll_rs::types::XLOPER12::from_f64(v) },
                TypeKind::I32 => quote! { xll_rs::types::XLOPER12::from_int(v) },
                TypeKind::Bool => quote! { xll_rs::types::XLOPER12::from_bool(v) },
                _ => quote! { compile_error!("unsupported Vec<Vec<T>> return type"); },
            };
            if matches!(layout, Some("col") | Some("column")) {
                quote! {{
                    let cols = #expr;
                    if cols.is_empty() {
                        return xll_rs::convert::return_xl_error(xll_rs::types::XLERR_VALUE);
                    }
                    let n_cols = cols.len();
                    let n_rows = cols[0].len();
                    if !cols.iter().all(|c| c.len() == n_rows) {
                        return xll_rs::convert::return_xl_error(xll_rs::types::XLERR_VALUE);
                    }
                    let mut cells: Vec<xll_rs::types::XLOPER12> = Vec::with_capacity(n_rows * n_cols);
                    for r in 0..n_rows {
                        for c in 0..n_cols {
                            let v = cols[c][r];
                            cells.push(#push);
                        }
                    }
                    xll_rs::convert::build_multi(cells, n_rows, n_cols)
                }}
            } else {
                quote! {{
                    let rows = #expr;
                    if rows.is_empty() {
                        return xll_rs::convert::return_xl_error(xll_rs::types::XLERR_VALUE);
                    }
                    let n_rows = rows.len();
                    let n_cols = rows[0].len();
                    if !rows.iter().all(|r| r.len() == n_cols) {
                        return xll_rs::convert::return_xl_error(xll_rs::types::XLERR_VALUE);
                    }
                    let mut cells: Vec<xll_rs::types::XLOPER12> = Vec::with_capacity(n_rows * n_cols);
                    for row in rows {
                        for v in row {
                            cells.push(#push);
                        }
                    }
                    xll_rs::convert::build_multi(cells, n_rows, n_cols)
                }}
            }
        }
        TypeKind::XlOperMutPtr | TypeKind::XlOperConstPtr => quote! { #expr },
        TypeKind::Option(_) => quote! { compile_error!("Option<T> not supported as return type"); },
    }
}

#[proc_macro_attribute]
pub fn xll_bindgen(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = match parse_bindgen_args(attr) {
        Ok(v) => v,
        Err(e) => return e.to_compile_error().into(),
    };

    let input = parse_macro_input!(item as ItemFn);
    if !matches!(input.vis, syn::Visibility::Public(_)) {
        return syn::Error::new_spanned(&input, "xll_bindgen requires a pub fn")
            .to_compile_error()
            .into();
    }

    let fn_name = input.sig.ident.clone();
    let wrapper_name = format_ident!("xl_{}", fn_name);
    let base_name = upper_name(&fn_name);
    let rust_name = fn_name.to_string();

    let arg_idents = match collect_arg_idents(&input.sig.inputs) {
        Ok(v) => v,
        Err(e) => return e.to_compile_error().into(),
    };

    let mut arg_kinds = Vec::new();
    for arg in input.sig.inputs.iter() {
        match arg {
            FnArg::Typed(pat) => {
                let kind = match parse_type_kind(&pat.ty) {
                    Ok(v) => v,
                    Err(e) => return e.to_compile_error().into(),
                };
                arg_kinds.push(kind);
            }
            _ => {
                return syn::Error::new_spanned(
                    arg,
                    "xll_bindgen only supports free functions",
                )
                .to_compile_error()
                .into();
            }
        }
    }

    let return_kind = match parse_return_kind(&input.sig.output) {
        Ok(v) => v,
        Err(e) => return e.to_compile_error().into(),
    };

    if let Some(layout) = args.layout.as_deref() {
        if !matches!(layout, "row" | "col" | "column") {
            return syn::Error::new(
                Span::call_site(),
                "layout must be \"row\" or \"col\"",
            )
            .to_compile_error()
            .into();
        }
    }

    let arg_names_default = arg_idents
        .iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let arg_names = args.args.unwrap_or(arg_names_default);
    let help = args.help.unwrap_or_else(|| "".to_string());
    let category = args
        .category
        .unwrap_or_else(|| env!("CARGO_PKG_NAME").to_string());
    let type_str = args
        .type_str
        .unwrap_or_else(|| build_default_type_str(arg_idents.len(), args.threadsafe, args.volatile));
    if let Err(e) = validate_type_str(&type_str) {
        return e.to_compile_error().into();
    }

    let layout = args.layout.as_deref();
    let layout_tok = layout_tokens(layout);

    let wrapper_args = (0..arg_idents.len()).map(|i| {
        let ident = format_ident!("arg{}", i);
        quote! { #ident: *const xll_rs::types::XLOPER12 }
    });

    let conversions = arg_kinds.iter().enumerate().map(|(i, kind)| {
        let ptr_ident = format_ident!("arg{}", i);
        let var_ident = &arg_idents[i];
        convert_arg(kind, &ptr_ident, var_ident, layout)
    });

    let call_args = arg_kinds.iter().enumerate().map(|(i, kind)| {
        let ident = &arg_idents[i];
        match kind {
            TypeKind::StrRef => quote! { #ident.as_str() },
            _ => quote! { #ident },
        }
    });

    let call_expr = quote! { #fn_name( #(#call_args),* ) };
    let ret_tokens = match return_kind {
        ReturnKind::Plain(ok) => convert_return(&ok, call_expr, layout),
        ReturnKind::Result { ok, err } => {
            let ok_tokens = convert_return(&ok, quote! { v }, layout);
            let err_tokens = match err {
                ErrKind::I32 => quote! { xll_rs::convert::return_xl_error(e) },
                ErrKind::XlError => quote! { xll_rs::convert::return_xl_error(e.code()) },
                ErrKind::XllError => quote! {{
                    if let Some(msg) = e.message() {
                        xll_rs::returning::XlReturn::str(msg).into_raw()
                    } else {
                        xll_rs::convert::return_xl_error(e.code())
                    }
                }},
            };
            quote! {{
                let result = #call_expr;
                match result {
                    Ok(v) => #ok_tokens,
                    Err(e) => #err_tokens,
                }
            }}
        }
    };

    let (name_lit, auto_name) = if let Some(name) = args.name {
        (name, false)
    } else {
        ("".to_string(), true)
    };
    let aliases = args.aliases;
    let aliases_tokens = if aliases.is_empty() {
        quote! { &[] }
    } else {
        let items = aliases.iter().map(|a| {
            let lit = LitStr::new(a, Span::call_site());
            quote! { #lit }
        });
        quote! { &[ #(#items),* ] }
    };
    let errors_tok = error_tokens(&args.errors);
    let threadsafe = args.threadsafe;
    let volatile = args.volatile;

    let export = quote! {
        xll_rs::registry::XllExport {
            rust_name: stringify!(#wrapper_name),
            base_name: #base_name,
            name: #name_lit,
            auto_name: #auto_name,
            aliases: #aliases_tokens,
            type_str: #type_str,
            arg_names: #arg_names,
            category: #category,
            help: #help,
            arg_help: &[],
            threadsafe: #threadsafe,
            volatile: #volatile,
            layout: #layout_tok,
            errors: #errors_tok,
        }
    };

    let submit = quote! {
        xll_rs::inventory::submit! {
            #export
        }
    };

    let expanded = quote! {
        #input

        #[no_mangle]
        pub extern "system" fn #wrapper_name( #(#wrapper_args),* ) -> *mut xll_rs::types::XLOPER12 {
            #(#conversions)*
            #ret_tokens
        }

        #submit
    };

    if std::env::var("XLLGEN_DUMP").is_ok() {
        if let Ok(dir) = std::env::var("CARGO_MANIFEST_DIR") {
            let path = std::path::Path::new(&dir).join("target").join("xllgen_expanded.rs");
            if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
                let _ = writeln!(file, "\n// ---- {} ----\n{}\n", rust_name, expanded.to_string());
            }
        }
    }

    expanded.into()
}

struct AutoOpenArgs {
    prefix: Option<String>,
    addin: Option<String>,
    manifest: Option<String>,
    strict: bool,
    reg_errors: bool,
}

impl Parse for AutoOpenArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut out = AutoOpenArgs {
            prefix: None,
            addin: None,
            manifest: None,
            strict: false,
            reg_errors: true,
        };
        while !input.is_empty() {
            let ident: Ident = input.parse()?;
            let key = ident.to_string();
            if input.peek(Token![=]) {
                let _: Token![=] = input.parse()?;
                match key.as_str() {
                    "prefix" => {
                        let lit: LitStr = input.parse()?;
                        out.prefix = Some(lit.value());
                    }
                    "addin" => {
                        let lit: LitStr = input.parse()?;
                        out.addin = Some(lit.value());
                    }
                    "manifest" => {
                        let lit: LitStr = input.parse()?;
                        out.manifest = Some(lit.value());
                    }
                    "strict" => {
                        if input.peek(syn::LitBool) {
                            let lit: syn::LitBool = input.parse()?;
                            out.strict = lit.value();
                        } else {
                            let lit: LitStr = input.parse()?;
                            out.strict = matches!(
                                lit.value().to_ascii_lowercase().as_str(),
                                "true" | "1" | "yes" | "on"
                            );
                        }
                    }
                    "reg_errors" => {
                        if input.peek(syn::LitBool) {
                            let lit: syn::LitBool = input.parse()?;
                            out.reg_errors = lit.value();
                        } else {
                            let lit: LitStr = input.parse()?;
                            out.reg_errors = matches!(
                                lit.value().to_ascii_lowercase().as_str(),
                                "true" | "1" | "yes" | "on"
                            );
                        }
                    }
                    _ => {
                        return Err(syn::Error::new_spanned(
                            ident,
                            "unknown xll_auto_open argument",
                        ))
                    }
                }
            } else {
                match key.as_str() {
                    "strict" => out.strict = true,
                    "reg_errors" => out.reg_errors = true,
                    _ => {
                        return Err(syn::Error::new_spanned(
                            ident,
                            "unknown xll_auto_open argument",
                        ))
                    }
                }
            }
            if input.peek(Token![,]) {
                let _: Token![,] = input.parse()?;
            }
        }
        Ok(out)
    }
}

#[proc_macro]
pub fn xll_auto_open(item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(item as AutoOpenArgs);
    let prefix_expr = if let Some(prefix) = args.prefix {
        let lit = LitStr::new(&prefix, Span::call_site());
        quote! { #lit.to_string() }
    } else {
        quote! { env!("CARGO_PKG_NAME").to_ascii_uppercase() }
    };

    let addin_block = if let Some(addin) = args.addin {
        let lit = LitStr::new(&addin, Span::call_site());
        quote! {
            #[no_mangle]
            pub extern "system" fn xlAddInManagerInfo12(action: *const xll_rs::types::XLOPER12) -> *mut xll_rs::types::XLOPER12 {
                if !action.is_null() {
                    let oper = unsafe { &*action };
                    let is_one = match oper.base_type() {
                        xll_rs::types::XLTYPE_NUM => (unsafe { oper.val.num }) == 1.0,
                        xll_rs::types::XLTYPE_INT => (unsafe { oper.val.w }) == 1,
                        _ => false,
                    };
                    if is_one {
                        return xll_rs::returning::XlReturn::str(#lit).into_raw();
                    }
                }
                xll_rs::convert::return_xl_error(xll_rs::types::XLERR_VALUE)
            }
        }
    } else {
        quote! {}
    };

    let manifest = args.manifest.as_deref().unwrap_or("");
    let strict = args.strict;
    let reg_errors = args.reg_errors;
    let manifest_helpers = if manifest.is_empty() {
        quote! {}
    } else {
        let json_fn = if manifest == "json" || manifest == "both" {
            quote! {
                pub fn xllgen_exports_json() -> String {
                    fn esc(s: &str) -> String {
                        let mut out = String::with_capacity(s.len());
                        for ch in s.chars() {
                            match ch {
                                '\\' => out.push_str("\\\\"),
                                '"' => out.push_str("\\\""),
                                '\n' => out.push_str("\\n"),
                                '\r' => out.push_str("\\r"),
                                _ => out.push(ch),
                            }
                        }
                        out
                    }
                    let exports = xllgen_exports();
                    let mut out = String::from("[");
                    for (i, e) in exports.iter().enumerate() {
                        if i > 0 { out.push(','); }
                        out.push_str("{\"name\":\"");
                        out.push_str(&esc(e.name));
                        out.push_str("\",\"base_name\":\"");
                        out.push_str(&esc(e.base_name));
                        out.push_str("\",\"type_str\":\"");
                        out.push_str(&esc(e.type_str));
                        out.push_str("\",\"args\":\"");
                        out.push_str(&esc(e.arg_names));
                        out.push_str("\",\"category\":\"");
                        out.push_str(&esc(e.category));
                        out.push_str("\",\"help\":\"");
                        out.push_str(&esc(e.help));
                        out.push_str("\"}");
                    }
                    out.push(']');
                    out
                }
            }
        } else {
            quote! {}
        };
        let text_fn = if manifest == "text" || manifest == "both" {
            quote! {
                pub fn xllgen_exports_text() -> String {
                    let exports = xllgen_exports();
                    let mut out = String::new();
                    for e in exports {
                        out.push_str(e.name);
                        out.push_str(" | ");
                        out.push_str(e.arg_names);
                        out.push_str(" | ");
                        out.push_str(e.help);
                        out.push('\n');
                    }
                    out
                }
            }
        } else {
            quote! {}
        };
        quote! {
            pub fn xllgen_exports() -> &'static [xll_rs::registry::XllExport] {
                use std::sync::OnceLock;
                static EXPORTS: OnceLock<Vec<xll_rs::registry::XllExport>> = OnceLock::new();
                EXPORTS.get_or_init(|| {
                    let mut items: Vec<xll_rs::registry::XllExport> =
                        xll_rs::inventory::iter::<xll_rs::registry::XllExport>
                            .into_iter()
                            .copied()
                            .collect();
                    items.sort_by(|a, b| a.rust_name.cmp(b.rust_name));
                    items
                })
            }
            #json_fn
            #text_fn
        }
    };

    let expanded = quote! {
        static XLLGEN_REG_ERRORS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

        #[no_mangle]
        pub extern "system" fn xlAutoOpen() -> i32 {
            let reg = xll_rs::register::Reg::new();
            let prefix = #prefix_expr;
            if #reg_errors {
                if let Ok(mut errs) = XLLGEN_REG_ERRORS.lock() {
                    errs.clear();
                }

                let diag_ret = reg.add(
                    "xl_xllgen_reg_errors",
                    "Q$",
                    "XLLGEN.REG_ERRORS",
                    "",
                    "xllgen",
                    "Registration errors (if any)",
                    &[],
                );
                if diag_ret.is_err() {
                    return 0;
                }
            }

            let mut exports: Vec<xll_rs::registry::XllExport> =
                xll_rs::inventory::iter::<xll_rs::registry::XllExport>
                    .into_iter()
                    .copied()
                    .collect();
            exports.sort_by(|a, b| a.rust_name.cmp(b.rust_name));

            for export in exports {
                let mut names: Vec<String> = Vec::new();
                let mut push_name = |name: String| {
                    if !names.iter().any(|n| n == &name) {
                        names.push(name);
                    }
                };

                if !export.name.is_empty() {
                    if export.name.contains('.') {
                        push_name(export.name.to_string());
                    } else if !prefix.is_empty() {
                        push_name(format!("{}.{}", prefix, export.name));
                    } else {
                        push_name(export.name.to_string());
                    }
                } else if !export.base_name.is_empty() {
                    if !prefix.is_empty() {
                        push_name(format!("{}.{}", prefix, export.base_name));
                    } else {
                        push_name(export.base_name.to_string());
                    }
                }

                for alias in export.aliases {
                    push_name((*alias).to_string());
                }

                for excel_name in names {
                    let ret = reg.add(
                        export.rust_name,
                        export.type_str,
                        &excel_name,
                        export.arg_names,
                        export.category,
                        export.help,
                        export.arg_help,
                    );
                    if ret.is_err() {
                        if #reg_errors {
                            if let Ok(mut errs) = XLLGEN_REG_ERRORS.lock() {
                                errs.push(format!(
                                    "name={}; rust={}; type={}; args={}; cat={}",
                                    excel_name,
                                    export.rust_name,
                                    export.type_str,
                                    export.arg_names,
                                    export.category
                                ));
                            }
                        }
                        if #strict {
                            return 0;
                        }
                    }
                }
            }
            1
        }

        #[no_mangle]
        pub extern "system" fn xlAutoClose() -> i32 {
            1
        }

        pub use xll_rs::memory::xlAutoFree12;

        #[no_mangle]
        pub extern "system" fn xl_xllgen_reg_errors() -> *mut xll_rs::types::XLOPER12 {
            let msg = if let Ok(errs) = XLLGEN_REG_ERRORS.lock() {
                if errs.is_empty() {
                    "OK".to_string()
                } else {
                    errs.join("; ")
                }
            } else {
                "LOCK_ERR".to_string()
            };
            xll_rs::returning::XlReturn::str(&msg).into_raw()
        }

        #addin_block
        #manifest_helpers
    };

    expanded.into()
}

// Backward-compatible aliases (temporary)
#[proc_macro_attribute]
pub fn xll_func(attr: TokenStream, item: TokenStream) -> TokenStream {
    xll_bindgen(attr, item)
}

#[proc_macro]
pub fn xll_module(item: TokenStream) -> TokenStream {
    xll_auto_open(item)
}
