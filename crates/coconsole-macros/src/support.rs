//! Private attribute grammar, span diagnostics and generated facade paths.

use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use syn::{
    Attribute, Error, Ident, Meta, Path, Result, Token, Type, parse::Parser, punctuated::Punctuated,
};

/// Parse comma-separated Rust metadata without assigning command semantics.
pub(crate) fn parse_options(input: TokenStream) -> Result<Punctuated<Meta, Token![,]>> {
    Punctuated::parse_terminated.parse2(input)
}

/// Point to the input node rather than to the generated adapter.
pub(crate) fn unsupported(input: &impl ToTokens, message: &str) -> Error {
    Error::new_spanned(input, message)
}

/// Forward only `cfg` and nested `cfg_attr` gates to a generated companion,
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

/// Strip top-level parentheses and macro token groups from a type.
pub(crate) fn ungroup(mut ty: &Type) -> &Type {
    loop {
        ty = match ty {
            Type::Paren(value) => &value.elem,
            Type::Group(value) => &value.elem,
            _ => return ty,
        };
    }
}

/// Whether any of `tys` mentions `Rc` as a path segment or generic argument.
/// Conservative `Send` heuristic for generated async wrappers: an `Rc`
/// dependency held across an await would make the wrapper future `!Send`.
pub(crate) fn any_type_mentions_rc(tys: &[Type]) -> bool {
    tys.iter().any(type_mentions_rc)
}

fn type_mentions_rc(ty: &Type) -> bool {
    match ungroup(ty) {
        Type::Path(path) => path_mentions_rc(&path.path),
        Type::Reference(r) => type_mentions_rc(&r.elem),
        Type::Ptr(p) => type_mentions_rc(&p.elem),
        Type::Slice(s) => type_mentions_rc(&s.elem),
        Type::Array(a) => type_mentions_rc(&a.elem),
        Type::Tuple(t) => t.elems.iter().any(type_mentions_rc),
        Type::TraitObject(o) => o.bounds.iter().any(|bound| match bound {
            syn::TypeParamBound::Trait(b) => path_mentions_rc(&b.path),
            _ => false,
        }),
        _ => false,
    }
}

fn path_mentions_rc(path: &Path) -> bool {
    path.segments.iter().any(|seg| seg.ident == "Rc")
        || path.segments.iter().any(|seg| match &seg.arguments {
            syn::PathArguments::AngleBracketed(args) => args.args.iter().any(
                |arg| matches!(arg, syn::GenericArgument::Type(inner) if type_mentions_rc(inner)),
            ),
            _ => false,
        })
}

/// Whether a trait-object type (e.g. `dyn Read + Send + Sync`) carries both
/// auto-trait bounds as written. Used only to decide whether a synchronous
/// constructor's binding also registers an async resolver: written bounds
/// prove the object may cross the async boundary. Mode selection itself is
/// not syntactic — generated async code always calls the async trait API
/// and the container dispatches on the registered resolver, so
/// supertrait-inherited bounds (`trait Read: Send + Sync`) and plain
/// `dyn Read` under a sync constructor both resolve correctly.
pub(crate) fn trait_object_is_thread_safe(ty: &Type) -> bool {
    let Type::TraitObject(object) = ungroup(ty) else {
        return false;
    };
    let mut send = false;
    let mut sync = false;
    for bound in &object.bounds {
        if let syn::TypeParamBound::Trait(bound) = bound
            && let Some(segment) = bound.path.segments.last()
        {
            send |= segment.ident == "Send";
            sync |= segment.ident == "Sync";
        }
    }
    send && sync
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

#[cfg(test)]
mod tests {
    use proc_macro2::TokenStream;
    use quote::ToTokens;
    use syn::{ItemFn, Type};

    use super::{any_type_mentions_rc, conditional_attrs, trait_object_is_thread_safe, ungroup};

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
    fn any_type_mentions_rc_reaches_every_type_position() {
        for source in [
            "Rc<u32>",
            "std::rc::Rc<u32>",
            "Vec<Rc<u32>>",
            "&Rc<u32>",
            "*const Rc<u32>",
            "[Rc<u32>]",
            "[Rc<u32>; 3]",
            "(u32, Rc<u32>)",
            "dyn Rc",
        ] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(any_type_mentions_rc(&[ty]), "{source}");
        }
        for source in ["u32", "Vec<u8>", "Box<u32>", "&u32"] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(!any_type_mentions_rc(&[ty]), "{source}");
        }
        assert!(!any_type_mentions_rc(&[]));
    }

    #[test]
    fn trait_object_thread_safety_requires_both_written_bounds() {
        for source in ["dyn Send + Sync", "dyn Sync + Send", "(dyn Send + Sync)"] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(trait_object_is_thread_safe(&ty), "{source}");
        }
        for source in ["dyn Send", "dyn Sync", "dyn Send + Send", "dyn Read", "u32"] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(!trait_object_is_thread_safe(&ty), "{source}");
        }
    }
}
