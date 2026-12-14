//! Shared helpers for macro support: spanned diagnostics,
//! option-list parsing, and type-spelling utilities.

use syn::{GenericArgument, PathArguments, Type, TypePath};

pub(crate) fn unsupported(input: &impl quote::ToTokens, message: impl AsRef<str>) -> syn::Error {
    syn::Error::new_spanned(input, message.as_ref())
}

pub(super) fn parse_options(
    input: proc_macro2::TokenStream,
) -> syn::Result<syn::punctuated::Punctuated<syn::Meta, syn::Token![,]>> {
    use syn::parse::Parser;
    syn::punctuated::Punctuated::parse_terminated.parse2(input)
}

/// Parses the parenthesized option list of a `#[validate(...)]`
/// rule call such as `int(min = 1, max = 9)`, rejecting
/// non-list options at their span.
pub(crate) fn list_options(
    option: &syn::Meta,
    rule: &str,
    example: &str,
) -> syn::Result<syn::punctuated::Punctuated<syn::Meta, syn::Token![,]>> {
    let syn::Meta::List(list) = option else {
        return Err(unsupported(
            option,
            format!("validate option `{rule}` needs bounds; write #[validate({example})]"),
        ));
    };
    parse_options(list.tokens.clone())
}

/// Strips top-level parentheses and macro token groups from a type.
pub(super) fn ungroup(mut ty: &Type) -> &Type {
    loop {
        ty = match ty {
            Type::Paren(value) => &value.elem,
            Type::Group(value) => &value.elem,
            _ => return ty,
        };
    }
}

/// Returns the type path when `ty` spells one of `spellings` exactly.
fn spelled_path<'a>(ty: &'a Type, spellings: &[&[&str]]) -> Option<&'a TypePath> {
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

/// Returns the sole type argument of a spelled generic path.
pub(super) fn single_argument<'a>(ty: &'a Type, spellings: &[&[&str]]) -> Option<&'a Type> {
    let path = spelled_path(ty, spellings)?;
    let PathArguments::AngleBracketed(arguments) = &path.path.segments.last()?.arguments else {
        return None;
    };
    match arguments.args.first()? {
        GenericArgument::Type(inner) if arguments.args.len() == 1 => Some(inner),
        _ => None,
    }
}
