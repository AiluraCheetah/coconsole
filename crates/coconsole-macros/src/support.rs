//! Private attribute grammar, span diagnostics and generated facade paths.

use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::{
    Attribute, Error, Expr, GenericArgument, Ident, Lit, LitStr, Meta, Path, PathArguments, Result,
    Token, Type, TypePath, parse::Parser, punctuated::Punctuated,
};

/// Parses comma-separated Rust metadata without assigning command semantics.
pub(crate) fn parse_options(input: TokenStream) -> Result<Punctuated<Meta, Token![,]>> {
    Punctuated::parse_terminated.parse2(input)
}

/// Points to the input node rather than to the generated adapter.
pub(crate) fn unsupported(input: &impl ToTokens, message: &str) -> Error {
    Error::new_spanned(input, message)
}

/// Forwards only `cfg` and nested `cfg_attr` gates to a generated companion,
/// so a gated declaration removes its companion with it.
pub(crate) fn conditional_attrs(attrs: &[Attribute]) -> Result<Vec<TokenStream>> {
    attrs
        .iter()
        .filter_map(|attr| conditional_meta(&attr.meta).transpose())
        .map(|meta| meta.map(|meta| quote!(#[#meta])))
        .collect()
}

fn conditional_meta(meta: &Meta) -> Result<Option<TokenStream>> {
    if meta.path().is_ident("cfg") {
        return Ok(Some(quote!(#meta)));
    }
    let Meta::List(list) = meta else {
        return Ok(None);
    };
    if !list.path.is_ident("cfg_attr") {
        return Ok(None);
    }
    let items = parse_options(list.tokens.clone())?;
    let mut items = items.iter();
    let Some(condition) = items.next() else {
        return Ok(None);
    };
    let nested: Vec<_> = items
        .filter_map(|item| conditional_meta(item).transpose())
        .collect::<Result<_>>()?;
    Ok((!nested.is_empty()).then(|| quote!(cfg_attr(#condition, #(#nested),*))))
}

/// Strips top-level parentheses and macro token groups from a type.
pub(crate) fn ungroup(mut ty: &Type) -> &Type {
    loop {
        ty = match ty {
            Type::Paren(value) => &value.elem,
            Type::Group(value) => &value.elem,
            _ => return ty,
        };
    }
}

/// Returns the type path when `ty` spells one of `spellings` exactly
/// (segment-for-segment, no qualified self type).
pub(crate) fn spelled_path<'a>(ty: &'a Type, spellings: &[&[&str]]) -> Option<&'a TypePath> {
    let Type::Path(path) = ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segments = &path.path.segments;
    spellings
        .iter()
        .any(|spelling| {
            segments.len() == spelling.len()
                && segments
                    .iter()
                    .zip(spelling.iter())
                    .all(|(segment, name)| segment.ident == *name)
        })
        .then_some(path)
}

/// Returns the sole type argument of a spelled generic path
/// (`Option<T>`, `Vec<T>`, ...), when it has exactly one.
pub(crate) fn single_argument<'a>(ty: &'a Type, spellings: &[&[&str]]) -> Option<&'a Type> {
    let path = spelled_path(ty, spellings)?;
    let PathArguments::AngleBracketed(arguments) = &path.path.segments.last()?.arguments else {
        return None;
    };
    match arguments.args.first()? {
        GenericArgument::Type(inner) if arguments.args.len() == 1 => Some(inner),
        _ => None,
    }
}

/// Extracts a string literal, or an error at `expr` with `message`.
pub(crate) fn string_literal(expr: &Expr, message: &str) -> Result<LitStr> {
    if let Expr::Lit(literal) = expr
        && let Lit::Str(value) = &literal.lit
    {
        Ok(value.clone())
    } else {
        Err(unsupported(expr, message))
    }
}

/// The declared identity of `ident` as a string literal (raw prefix stripped).
pub(crate) fn declared_name(ident: &Ident) -> LitStr {
    let raw = ident.to_string();
    LitStr::new(raw.strip_prefix("r#").unwrap_or(&raw), ident.span())
}

/// Fresh `__coconsole_<name>` local at mixed site, so generated locals cannot capture or collide with user identifiers.
pub(crate) fn fresh_local(name: &str) -> Ident {
    format_ident!("__coconsole_{name}", span = Span::mixed_site())
}

/// Resolves the consumer's Cargo alias and generates an absolute extern path.
pub(crate) fn facade_path(span: Span) -> Result<Path> {
    package_path("coconsole", "the coconsole facade", "coconsole", span)
}

/// Resolves the consumer's `coconsole-config` Cargo alias the same
/// way [`facade_path`] resolves the facade, so generated `Config`
/// implementations name the trait crate the consumer actually
/// depends on (including under a Cargo rename).
/// Resolves the consumer's `coconsole-validation` Cargo alias the
/// same way, for `#[validate(...)]` on command inputs: generated
/// validation calls name the validation crate the consumer
/// actually depends on (including under a Cargo rename).
pub(crate) fn validation_path(span: Span) -> Result<Path> {
    package_path(
        "coconsole-validation",
        "the coconsole-validation crate (required by #[validate(...)] here; \
         add `coconsole-validation` to your Cargo.toml dependencies)",
        "coconsole-validation",
        span,
    )
}

pub(crate) fn config_path(span: Span) -> Result<Path> {
    package_path(
        "coconsole-config",
        "the coconsole-config crate",
        "coconsole-config",
        span,
    )
}

fn package_path(package: &str, unresolved: &str, alias_label: &str, span: Span) -> Result<Path> {
    let found = crate_name(package)
        .map_err(|error| Error::new(span, format!("cannot resolve {unresolved}: {error}")))?;

    match found {
        FoundCrate::Itself => Ok(syn::parse_quote_spanned!(span=> crate)),
        FoundCrate::Name(name) => {
            // Parsing replaces a direct `Ident::new_raw` call: special
            // identifiers such as `self` must produce a diagnostic rather than
            // a panic.
            let mut alias = syn::parse_str::<Ident>(&name)
                .or_else(|_| syn::parse_str::<Ident>(&format!("r#{name}")))
                .map_err(|_| {
                    Error::new(span, format!("invalid {alias_label} Cargo alias: {name}"))
                })?;
            alias.set_span(span);
            syn::parse2(quote_spanned!(span=> ::#alias))
        }
    }
}

#[cfg(test)]
mod tests {
    use proc_macro2::TokenStream;
    use quote::ToTokens;
    use syn::{ItemFn, Type};

    use super::{conditional_attrs, ungroup};

    fn attrs(source: &str) -> Vec<syn::Attribute> {
        syn::parse_str::<ItemFn>(source)
            .expect("fixture function")
            .attrs
    }

    fn compact(tokens: &TokenStream) -> String {
        tokens
            .to_string()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect()
    }

    fn gates(source: &str) -> Vec<String> {
        conditional_attrs(&attrs(source))
            .expect("conditional attrs")
            .iter()
            .map(compact)
            .collect()
    }

    #[test]
    fn ordinary_cfg_is_forwarded() {
        assert_eq!(gates("#[cfg(any())] fn f() {}"), ["#[cfg(any())]"]);
    }

    #[test]
    fn nested_cfg_attr_is_forwarded() {
        assert_eq!(
            gates("#[cfg_attr(all(), cfg_attr(all(), cfg(any())))] fn f() {}"),
            ["#[cfg_attr(all(),cfg_attr(all(),cfg(any())))]"]
        );
    }

    #[test]
    fn non_conditional_attributes_are_not_forwarded() {
        assert!(gates("#[allow(dead_code)] fn f() {}").is_empty());
        assert!(gates("#[cfg_attr(all(), allow(dead_code))] fn f() {}").is_empty());
        assert!(gates("#[cfg_attr(all())] fn f() {}").is_empty());
        assert_eq!(
            gates("#[allow(dead_code)] #[cfg(any(unix))] fn f() {}"),
            ["#[cfg(any(unix))]"]
        );
    }

    #[test]
    fn malformed_conditional_metadata_is_an_error() {
        assert!(conditional_attrs(&attrs("#[cfg_attr(all(), %%)] fn f() {}")).is_err());
    }

    #[test]
    fn ungroup_collapses_grouped_types() {
        let grouped = Type::Group(syn::TypeGroup {
            attrs: Vec::new(),
            group_token: syn::token::Group {
                span: proc_macro2::Span::call_site(),
            },
            elem: Box::new(syn::parse_str("bool").expect("inner type")),
        });
        assert_eq!(ungroup(&grouped).to_token_stream().to_string(), "bool");
        assert!(matches!(ungroup(&grouped), Type::Path(_)));

        let parenthesized: Type = syn::parse_str("((bool))").expect("parenthesized type");
        assert_eq!(
            ungroup(&parenthesized).to_token_stream().to_string(),
            "bool"
        );

        let reference: Type = syn::parse_str("&bool").expect("reference type");
        assert_eq!(ungroup(&reference).to_token_stream().to_string(), "& bool");
    }

    #[test]
    fn parse_options_rejects_malformed_metadata() {
        let tokens: TokenStream = "a = ,".parse().expect("tokens");
        assert!(super::parse_options(tokens).is_err());
        let tokens: TokenStream = "a, b = 1".parse().expect("tokens");
        assert_eq!(super::parse_options(tokens).expect("options").len(), 2);
    }

    #[test]
    fn unsupported_carries_the_given_message() {
        let ty: Type = syn::parse_str("u32").expect("type");
        let err = super::unsupported(&ty, "custom diagnostic");
        assert_eq!(err.to_string(), "custom diagnostic");
    }
}
