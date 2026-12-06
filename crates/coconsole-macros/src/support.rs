//! Private attribute grammar, span diagnostics and generated facade paths.

use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote_spanned};
use syn::{Error, Ident, Meta, Path, Result, Token, parse::Parser, punctuated::Punctuated};

/// Parse comma-separated Rust metadata without assigning command semantics.
pub(crate) fn parse_options(input: TokenStream) -> Result<Punctuated<Meta, Token![,]>> {
    Punctuated::parse_terminated.parse2(input)
}

/// Point to the input node rather than to the generated adapter.
pub(crate) fn unsupported(input: &impl ToTokens, message: &str) -> Error {
    Error::new_spanned(input, message)
}

/// Resolve the consumer's Cargo alias and generate an absolute extern path.
pub(crate) fn facade_path(span: Span) -> Result<Path> {
    let found = crate_name("coconsole").map_err(|error| {
        Error::new(
            span,
            format!("cannot resolve the coconsole facade: {error}"),
        )
    })?;

    match found {
        FoundCrate::Itself => Ok(syn::parse_quote_spanned!(span=> crate)),
        FoundCrate::Name(name) => {
            // Parse instead of calling Ident::new_raw: special identifiers
            // such as `self` must produce a diagnostic rather than a panic.
            let mut alias = syn::parse_str::<Ident>(&name)
                .or_else(|_| syn::parse_str::<Ident>(&format!("r#{name}")))
                .map_err(|_| Error::new(span, format!("invalid coconsole Cargo alias: {name}")))?;
            alias.set_span(span);
            syn::parse2(quote_spanned!(span=> ::#alias))
        }
    }
}
