//! Type-shape classification for handler parameters.

use syn::Type;

use crate::support;

const OPTION_SPELLINGS: &[&[&str]] = &[
    &["Option"],
    &["core", "option", "Option"],
    &["std", "option", "Option"],
];

const VEC_SPELLINGS: &[&[&str]] = &[
    &["Vec"],
    &["core", "vec", "Vec"],
    &["std", "vec", "Vec"],
    &["alloc", "vec", "Vec"],
];

const BOOL_SPELLINGS: &[&[&str]] = &[
    &["bool"],
    &["core", "primitive", "bool"],
    &["std", "primitive", "bool"],
];

/// Returns the binding type inside `Option<T>`, when the whole type is that path.
pub(crate) fn option_argument(ty: &Type) -> Option<&Type> {
    support::single_argument(ty, OPTION_SPELLINGS)
}

/// Returns the element type inside `Vec<T>`, when the whole type is that path.
fn vec_argument(ty: &Type) -> Option<&Type> {
    support::single_argument(ty, VEC_SPELLINGS)
}

/// Returns the element type of a repeatable flag type: `Vec<T>` or `Option<Vec<T>>`.
pub(crate) fn repeatable_element(ty: &Type) -> Option<&Type> {
    vec_argument(ty).or_else(|| option_argument(ty).and_then(vec_argument))
}

/// Whether `ty` spells `bool` through any primitive alias path.
pub(crate) fn is_bool(ty: &Type) -> bool {
    support::spelled_path(ty, BOOL_SPELLINGS).is_some()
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

    #[test]
    fn repeatable_element_covers_vec_and_option_vec() {
        use quote::ToTokens as _;

        for (source, expected) in [
            ("Vec<u32>", "u32"),
            ("Option<Vec<u32>>", "u32"),
            ("std::vec::Vec<String>", "String"),
            ("alloc::vec::Vec<u8>", "u8"),
        ] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            let inner =
                super::repeatable_element(&ty).unwrap_or_else(|| panic!("repeatable for {source}"));
            assert!(
                inner.to_token_stream().to_string().contains(expected),
                "{source}"
            );
        }
        for source in ["my::Vec<u32>", "Vec<u32, u8>", "Option<u32>", "u32"] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(super::repeatable_element(&ty).is_none(), "{source}");
        }
    }
}
