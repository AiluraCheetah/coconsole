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
fn valid_long_flag_requires_lowercase_kebab_segments() {
    for source in ["verbose", "dry-run", "v2", "a-b-c"] {
        assert!(super::valid_long_flag(source), "{source}");
    }
    for source in ["", "-x", "x-", "x--y", "Upper", "a_b", "a b"] {
        assert!(!super::valid_long_flag(source), "{source:?}");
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
