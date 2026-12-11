//! Type-shape classification for handler parameters.

use syn::{GenericArgument, PathArguments, Type};

use crate::support;

/// Returns the binding type inside `Option<T>`, when the whole type is that path.
pub(crate) fn option_argument(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = support::ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segments = &path.path.segments;
    let is_option = (segments.len() == 1 && segments[0].ident == "Option")
        || (segments.len() == 3
            && (segments[0].ident == "core" || segments[0].ident == "std")
            && segments[1].ident == "option"
            && segments[2].ident == "Option");
    if !is_option {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segments.last()?.arguments else {
        return None;
    };
    match arguments.args.first()? {
        GenericArgument::Type(inner) if arguments.args.len() == 1 => Some(inner),
        _ => None,
    }
}

/// Returns the element type inside `Vec<T>`, when the whole type is that path.
pub(crate) fn vec_argument(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = support::ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segments = &path.path.segments;
    let is_vec = (segments.len() == 1 && segments[0].ident == "Vec")
        || (segments.len() == 3
            && (segments[0].ident == "core"
                || segments[0].ident == "std"
                || segments[0].ident == "alloc")
            && segments[1].ident == "vec"
            && segments[2].ident == "Vec");
    if !is_vec {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segments.last()?.arguments else {
        return None;
    };
    match arguments.args.first()? {
        GenericArgument::Type(inner) if arguments.args.len() == 1 => Some(inner),
        _ => None,
    }
}

/// Returns the element type of a repeatable flag type: `Vec<T>` or `Option<Vec<T>>`.
pub(crate) fn repeatable_element(ty: &Type) -> Option<&Type> {
    vec_argument(ty).or_else(|| option_argument(ty).and_then(vec_argument))
}

/// Whether `ty` spells `bool` through any primitive alias path.
pub(crate) fn is_bool(ty: &Type) -> bool {
    match support::ungroup(ty) {
        Type::Path(path) if path.qself.is_none() => {
            path.path.is_ident("bool")
                || path.path.segments.len() == 3
                    && (path.path.segments[0].ident == "core"
                        || path.path.segments[0].ident == "std")
                    && path.path.segments[1].ident == "primitive"
                    && path.path.segments[2].ident == "bool"
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use syn::Type;

    use super::is_bool;

    #[test]
    fn grouped_bool_stays_bool() {
        for source in [
            "bool",
            "(bool)",
            "((bool))",
            "std::primitive::bool",
            "core::primitive::bool",
        ] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(is_bool(&ty), "{source}");
        }
        for source in ["u32", "alloc::primitive::bool", "std::other::bool"] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(!is_bool(&ty), "{source}");
        }
    }

    #[test]
    fn option_argument_extracts_only_option_spellings() {
        use quote::ToTokens as _;

        for source in ["Option<u32>", "std::option::Option<String>"] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            let inner = super::option_argument(&ty).expect("option argument");
            assert!(
                inner.to_token_stream().to_string().contains("u32")
                    || inner.to_token_stream().to_string().contains("String"),
                "{source}"
            );
        }
        for source in [
            "my::Option<u32>",
            "Option<u32, u32>",
            "Vec<u32>",
            "u32",
            "Option",
        ] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(super::option_argument(&ty).is_none(), "{source}");
        }
    }
}
