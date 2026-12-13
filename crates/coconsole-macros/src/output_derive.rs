//! Generates a facade `CommandOutput` implementation for a custom
//! output type.
//!
//! The derive is unconditional (no cargo feature gates it): the
//! expansion is the same in every feature combination. A bare derive
//! is text-only -- `render_text` delegates to the type's `Display`
//! implementation and JSON capability stays `false`, so no serializer
//! enters the dependency graph. The type-level `#[coconsole(json)]`
//! helper opts into JSON capability: the expansion then also delegates
//! `render_json` to the facade's internal serializer (available only
//! under the facade `json` feature, so opting in without that feature
//! fails to compile instead of silently degrading to text). The bound
//! that makes serialization possible is the user's own
//! `serde::Serialize` implementation (typically a serde derive beside
//! this one); field selection, renaming and skipping stay serde's
//! grammar, and this derive adds no field attributes of its own.
//!
//! Beside `CommandOutput`, the derive also generates the internal
//! preservation implementation a handler return requires (#63), so a
//! derived type is directly returnable from a handler — plain,
//! `Result`, sync or async — with no hand-written glue. A hand-written
//! preservation implementation beside this derive is a duplicate
//! implementation error; hand-written `CommandOutput` implementations
//! keep their manual preservation implementation unchanged.

use proc_macro2::TokenStream;
use quote::quote_spanned;
use syn::{Attribute, DeriveInput, Expr, Lit, Meta, Result};

use crate::support;

pub(crate) fn expand(item: DeriveInput) -> Result<TokenStream> {
    let name = &item.ident;
    let json = parse_options(&item.attrs)?;
    let facade = support::facade_path(name.span())?;
    let (impl_generics, ty_generics, where_clause) = item.generics.split_for_impl();
    let render_json = json.then(|| {
        quote_spanned!(name.span() =>
            fn render_json(&self) -> Option<String> {
                #facade::__internal::serialize_json(self)
            }
        )
    });
    // Spanning the expansion at the type name keeps trait-bound
    // diagnostics (a missing `Display` or `Serialize`) on the type the
    // user wrote instead of on generated tokens.
    //
    // The second implementation is the handler-return preservation
    // seam (#63): a derived type is directly returnable from a
    // handler in plain, `Result` and async shapes, with no
    // hand-written glue. It delegates to the same normalization the
    // manual implementations call, mode-aware so a text selection
    // never captures a JSON payload it will not emit.
    Ok(quote_spanned!(name.span() =>
        impl #impl_generics #facade::CommandOutput for #name #ty_generics #where_clause {
            const JSON_CAPABLE: bool = #json;

            fn render_text(&self) -> Option<String> {
                Some(::std::format!("{}", self))
            }

            #render_json
        }

        impl #impl_generics #facade::__internal::NativeValue for #name #ty_generics #where_clause {
            fn preserved_value(self) -> #facade::__internal::PreservedNative {
                #facade::__internal::normalize_command_output_preserved(self)
            }

            fn preserved_value_for(self, want_json: bool) -> #facade::__internal::PreservedNative {
                #facade::__internal::normalize_command_output_preserved_for(self, want_json)
            }
        }
    ))
}

/// Reads the single `#[coconsole(...)]` helper attribute, if present.
///
/// The only option is `json`: bare, `json = true`, or `json = false`
/// for the explicit text-only spelling. Unknown, duplicate and
/// non-boolean uses are spanned diagnostics on the offending tokens.
fn parse_options(attrs: &[Attribute]) -> Result<bool> {
    let mut json = false;
    let mut seen_option = false;
    let mut seen_attribute = false;
    for attr in attrs
        .iter()
        .filter(|attr| attr.path().is_ident("coconsole"))
    {
        if seen_attribute {
            return Err(support::unsupported(
                &attr.meta,
                "duplicate #[coconsole] attribute; keep only one",
            ));
        }
        seen_attribute = true;
        let Meta::List(list) = &attr.meta else {
            return Err(support::unsupported(
                &attr.meta,
                "coconsole attribute needs an option; use #[coconsole(json)]",
            ));
        };
        let options = support::parse_options(list.tokens.clone())?;
        if options.is_empty() {
            return Err(support::unsupported(
                &attr.meta,
                "coconsole attribute needs an option; use #[coconsole(json)]",
            ));
        }
        for option in &options {
            if !option.path().is_ident("json") {
                return Err(support::unsupported(
                    option.path(),
                    "unknown coconsole option; use `json`",
                ));
            }
            if seen_option {
                return Err(support::unsupported(
                    option.path(),
                    "duplicate coconsole option `json`",
                ));
            }
            seen_option = true;
            json = match option {
                Meta::Path(_) => true,
                Meta::NameValue(value) => match &value.value {
                    Expr::Lit(lit) => match &lit.lit {
                        Lit::Bool(boolean) => boolean.value,
                        _ => {
                            return Err(support::unsupported(
                                &value.value,
                                "coconsole option `json` needs a boolean value; \
                                 use bare `json` or `json = true`",
                            ));
                        }
                    },
                    other => {
                        return Err(support::unsupported(
                            other,
                            "coconsole option `json` needs a boolean value; \
                             use bare `json` or `json = true`",
                        ));
                    }
                },
                Meta::List(_) => {
                    return Err(support::unsupported(
                        option,
                        "coconsole option `json` needs a boolean value; \
                         use bare `json` or `json = true`",
                    ));
                }
            };
        }
    }
    Ok(json)
}

#[cfg(test)]
mod tests {
    use syn::{Attribute, DeriveInput};

    use super::parse_options;

    fn attrs(source: &str) -> Vec<Attribute> {
        syn::parse_str::<DeriveInput>(source)
            .expect("fixture struct")
            .attrs
    }

    fn option(source: &str) -> Result<bool, String> {
        parse_options(&attrs(source)).map_err(|error| error.to_string())
    }

    #[test]
    fn json_option_spellings() {
        assert_eq!(option("struct S;"), Ok(false));
        assert_eq!(option("#[other] struct S;"), Ok(false));
        assert_eq!(option("#[coconsole(json)] struct S;"), Ok(true));
        assert_eq!(option("#[coconsole(json = true)] struct S;"), Ok(true));
        assert_eq!(option("#[coconsole(json = false)] struct S;"), Ok(false));
    }

    #[test]
    fn json_option_rejections() {
        let cases: &[(&str, &str)] = &[
            (
                "#[coconsole(bogus)] struct S;",
                "unknown coconsole option; use `json`",
            ),
            (
                "#[coconsole(json, json)] struct S;",
                "duplicate coconsole option `json`",
            ),
            (
                "#[coconsole(json = \"yes\")] struct S;",
                "coconsole option `json` needs a boolean value",
            ),
            (
                "#[coconsole(json = 1)] struct S;",
                "coconsole option `json` needs a boolean value",
            ),
            (
                "#[coconsole(json(x))] struct S;",
                "coconsole option `json` needs a boolean value",
            ),
            (
                "#[coconsole] struct S;",
                "coconsole attribute needs an option; use #[coconsole(json)]",
            ),
            (
                "#[coconsole()] struct S;",
                "coconsole attribute needs an option; use #[coconsole(json)]",
            ),
            (
                "#[coconsole(json)] #[coconsole(json)] struct S;",
                "duplicate #[coconsole] attribute; keep only one",
            ),
        ];
        for (source, expected) in cases {
            let err = option(source).expect_err("rejected option");
            assert!(err.contains(expected), "{source}: {err}");
        }
    }
}
