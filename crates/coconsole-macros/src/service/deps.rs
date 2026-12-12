//! Dependency classification for service injection: required/optional,
//! owned/shared, and the `Arc` spelling rules behind them.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Result, Type};

use crate::support;

#[derive(Clone, Copy)]
pub(crate) enum DepKind {
    Required,
    Optional,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DepOwnership {
    Owned,
    Shared,
}

/// Classifies a dependency type as required/optional x owned/shared, returning the service identity type; rejects non-`Arc` shared spellings and non-`Arc` dyn traits.
pub(crate) fn dependency_kind(ty: &Type) -> Result<(DepKind, Type, DepOwnership)> {
    let (kind, inner) = if let Some(option_inner) = crate::inputs::option_argument(ty) {
        (DepKind::Optional, option_inner.clone())
    } else {
        (DepKind::Required, ty.clone())
    };
    let (service_ty, ownership) = match arc_inner(&inner) {
        ArcClassification::Shared(arc_inner) => (arc_inner.clone(), DepOwnership::Shared),
        ArcClassification::NotArc => (inner.clone(), DepOwnership::Owned),
        ArcClassification::Unsupported(span) => {
            return Err(support::unsupported(
                span,
                "shared dependencies must use std::sync::Arc, alloc::sync::Arc, sync::Arc, or Arc (an alias of std::sync::Arc); other spellings are unsupported",
            ));
        }
    };
    if ownership == DepOwnership::Owned && is_dyn_trait(&service_ty) {
        return Err(support::unsupported(
            &service_ty,
            "trait dependencies must use a shared Arc<dyn Trait> type",
        ));
    }
    Ok((kind, service_ty, ownership))
}

enum ArcClassification<'a> {
    Shared(&'a Type),
    NotArc,
    Unsupported(&'a syn::Ident),
}

fn arc_inner(ty: &Type) -> ArcClassification<'_> {
    let Type::Path(path) = support::ungroup(ty) else {
        return ArcClassification::NotArc;
    };
    if path.qself.is_some() {
        return ArcClassification::NotArc;
    }
    let segment = match path.path.segments.last() {
        Some(segment) => segment,
        None => return ArcClassification::NotArc,
    };
    if segment.ident != "Arc" {
        return ArcClassification::NotArc;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return ArcClassification::NotArc;
    };
    if args.args.len() != 1 {
        return ArcClassification::NotArc;
    }
    let inner = match args.args.first() {
        Some(syn::GenericArgument::Type(inner)) => inner,
        _ => return ArcClassification::NotArc,
    };
    let segments = &path.path.segments;
    let fully_qualified = segments.len() == 3
        && (segments[0].ident == "std" || segments[0].ident == "alloc")
        && segments[1].ident == "sync"
        && segments[2].ident == "Arc";
    if fully_qualified {
        return ArcClassification::Shared(inner);
    }
    // Shorthands are verified by the generated compile-time assertion.
    let shorthand =
        (segments.len() == 2 && segments[0].ident == "sync" && segments[1].ident == "Arc")
            || (segments.len() == 1 && segments[0].ident == "Arc");
    if shorthand {
        return ArcClassification::Shared(inner);
    }
    ArcClassification::Unsupported(&segment.ident)
}

/// Emits a compile-time assertion that the declared shared type is exactly `Arc<T>` (or `Option<Arc<T>>`).
pub(crate) fn shared_assertion(full_ty: &Type, kind: DepKind, inner: &Type) -> TokenStream {
    let target = match kind {
        DepKind::Optional => quote!(::core::option::Option<::std::sync::Arc<#inner>>),
        DepKind::Required => quote!(::std::sync::Arc<#inner>),
    };
    quote! {
        const _: () = {
            let _ = |value: #full_ty| -> #target { value };
        };
    }
}

pub(crate) fn is_dyn_trait(ty: &Type) -> bool {
    matches!(support::ungroup(ty), Type::TraitObject(object) if object.dyn_token.is_some())
}

#[cfg(test)]
mod tests {
    use quote::ToTokens as _;

    use super::*;

    fn ty(source: &str) -> Type {
        syn::parse_str(source).expect("fixture type")
    }

    #[test]
    fn arc_inner_classifies_only_arc_spellings() {
        for source in [
            "Arc<u32>",
            "std::sync::Arc<u32>",
            "alloc::sync::Arc<u32>",
            "sync::Arc<u32>",
        ] {
            match arc_inner(&ty(source)) {
                ArcClassification::Shared(inner) => {
                    assert_eq!(inner.to_token_stream().to_string(), "u32", "{source}");
                }
                _ => panic!("expected Shared for {source}"),
            }
        }
        for source in ["foo::Arc<u32>", "core::sync::Arc<u32>", "Arc::Arc<u32>"] {
            assert!(
                matches!(arc_inner(&ty(source)), ArcClassification::Unsupported(_)),
                "{source}"
            );
        }
        for source in ["Arc", "Arc<u32, u32>", "Vec<u32>", "u32", "*const u32"] {
            assert!(
                matches!(arc_inner(&ty(source)), ArcClassification::NotArc),
                "{source}"
            );
        }
    }
}
