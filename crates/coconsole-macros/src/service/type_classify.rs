//! Dependency type classification extracted from `service` to keep
//! that module under the code-analysis size gate.

use syn::Type;

use super::ArcClassification;
use crate::support;

pub(super) fn arc_inner(ty: &Type) -> ArcClassification<'_> {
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

pub(super) fn option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = support::ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segment = path.path.segments.last()?;
    if segment.ident != "Option" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return None;
    };
    if args.args.len() != 1 {
        return None;
    }
    let syn::GenericArgument::Type(inner) = args.args.first()? else {
        return None;
    };
    // Accept Option<T>, std::option::Option<T>, core::option::Option<T>.
    let segments = &path.path.segments;
    let is_option = segments.len() == 1
        || (segments.len() == 3
            && (segments[0].ident == "std" || segments[0].ident == "core")
            && segments[1].ident == "option"
            && segments[2].ident == "Option");
    is_option.then_some(inner)
}

/// Extracts `T` from `Result<T, E>` for service identity.
pub(super) fn result_success_type(ty: &Type) -> Option<Type> {
    result_parts(ty).map(|(ok, _)| ok)
}

pub(super) fn result_error_type(ty: &Type) -> Option<Type> {
    result_parts(ty).map(|(_, error)| error)
}

pub(super) fn result_parts(ty: &Type) -> Option<(Type, Type)> {
    let Type::Path(path) = support::ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segment = path.path.segments.last()?;
    if segment.ident != "Result" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return None;
    };
    let mut iter = args.args.iter();
    let ok = match iter.next()? {
        syn::GenericArgument::Type(ty) => ty.clone(),
        _ => return None,
    };
    // Require an explicit error type argument.
    let error = match iter.next()? {
        syn::GenericArgument::Type(ty) => ty.clone(),
        _ => return None,
    };
    if iter.next().is_some() {
        return None;
    }
    let segments = &path.path.segments;
    let is_result = segments.len() == 1
        || (segments.len() == 3
            && (segments[0].ident == "std" || segments[0].ident == "core")
            && segments[1].ident == "result"
            && segments[2].ident == "Result");
    is_result.then_some((ok, error))
}
