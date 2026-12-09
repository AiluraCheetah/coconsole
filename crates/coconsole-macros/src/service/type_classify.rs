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

#[cfg(test)]
mod tests {
    use super::*;
    use quote::ToTokens as _;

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

    #[test]
    fn option_inner_accepts_only_option_spellings() {
        for source in [
            "Option<u32>",
            "std::option::Option<u32>",
            "core::option::Option<u32>",
        ] {
            let ty = ty(source);
            let inner = option_inner(&ty).expect("option inner");
            assert_eq!(inner.to_token_stream().to_string(), "u32", "{source}");
        }
        for source in [
            "my::Option<u32>",
            "core::Option<u32>",
            "alloc::option::Option<u32>",
            "Option",
            "Option<u32, u32>",
            "Vec<u32>",
            "u32",
        ] {
            assert!(option_inner(&ty(source)).is_none(), "{source}");
        }
    }

    #[test]
    fn result_parts_require_exactly_ok_and_error_types() {
        for source in [
            "Result<u32, String>",
            "std::result::Result<u32, String>",
            "core::result::Result<u32, String>",
        ] {
            let (ok, error) = result_parts(&ty(source)).expect("result parts");
            assert_eq!(ok.to_token_stream().to_string(), "u32", "{source}");
            assert_eq!(error.to_token_stream().to_string(), "String", "{source}");
            assert_eq!(
                result_success_type(&ty(source))
                    .expect("success")
                    .to_token_stream()
                    .to_string(),
                "u32"
            );
            assert_eq!(
                result_error_type(&ty(source))
                    .expect("error")
                    .to_token_stream()
                    .to_string(),
                "String"
            );
        }
        for source in [
            "Result<u32>",
            "Result<u32, String, u8>",
            "Vec<u32>",
            "my::Result<u32, String>",
            "alloc::result::Result<u32, String>",
            "std::other::Result<u32, String>",
        ] {
            assert!(result_parts(&ty(source)).is_none(), "{source}");
        }
    }
}
