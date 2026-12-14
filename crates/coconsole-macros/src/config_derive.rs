//! Generates a `coconsole_config::Config` implementation for a
//! typed configuration struct (#99, 07.03).
//!
//! The grammar is field-local, split by concern:
//! `#[config(path = "db.host")]` declares the canonical dotted
//! path (defaulting to the field name), `#[config(env = "NAME")]`
//! declares the exact environment name,
//! `#[config(default = <expr>)]` declares a per-property default
//! expression, and `#[config(flatten)]` expands a nested
//! `Config` struct under the field prefix. Validation lives in
//! its own orthogonal attribute: `#[validate(int(min = 1,
//! max = 65535))]` bounds numeric fields and
//! `#[validate(string(min_length = 1, max_length = 8))]` bounds
//! text/collection lengths (only validators compatible
//! with the field type are accepted; diagnostics list them).
//! Garde-native text rules (`ascii`, `alphanumeric`, `ip`,
//! `contains`, `prefix`, `suffix`) delegate to the validation entry points,
//! `#[validate(function = <path>)]` (repeatable) names
//! `fn(&Field) -> Result<(), E>` validators, and
//! `#[validate(custom = <expr>)]` (repeatable) evaluates a
//! custom `Validator<Field>` — a struct or a plain function
//! through the shared contract. Applicability is inferred by
//! the compiler (`PartialOrd` plus literal typing for bounds;
//! the shared `coconsole-validation` helpers for lengths)
//! rather than macro spelling: spelled subtypes route to their
//! `types::*` validators (int, float, string, char), and aliases or other types fall back to the
//! generic helpers. `#[secret]` is the orthogonal bare classifier.
//! Misuse the macro can decide — unknown or duplicate options,
//! non-string or empty `env`, malformed paths, `env` on a flatten
//! field, container-level attributes, non-named-field structs —
//! is a spanned diagnostic on the offending tokens.
//!
//! When any field declares `default`, the expansion also generates
//! the struct's `Default` implementation (declared expressions,
//! `Default::default()` elsewhere), so a hand-written or derived
//! `Default` beside default attributes is a duplicate impl error.
//! `Secret<T>` classification stays orthogonal: fields remain
//! plain typed values and the facade output boundary is unchanged.
//!
//! The expansion spans the type name (like the output derive) so
//! trait-bound diagnostics land on the declaration, and it names
//! the trait through the consumer's resolved `coconsole-config`
//! Cargo alias rather than a hard-coded path.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::{
    Attribute, Data, DeriveInput, Expr, Fields, Ident, Lit, LitStr, Meta, Result, Type,
    spanned::Spanned,
};

use crate::support;
use coconsole_validation::macro_support::Validators;

/// One field's parsed `#[config(...)]` / `#[secret]` declaration.
#[derive(Default)]
struct FieldOptions {
    path: Option<LitStr>,
    env: Option<LitStr>,
    env_span: Option<proc_macro2::Span>,
    default: Option<Expr>,
    validators: Validators,
    flatten: bool,
    secret: bool,
}

struct FieldDecl {
    ident: Ident,
    ty: Type,
    options: FieldOptions,
}

pub(crate) fn expand(item: DeriveInput) -> Result<TokenStream> {
    let name = &item.ident;
    reject_container_attrs(&item.attrs)?;
    let fields = named_fields(&item)?;
    let config = support::config_path(name.span())?;
    let (impl_generics, ty_generics, where_clause) = item.generics.split_for_impl();

    let out = support::fresh_local("config_fields");
    let entry = support::fresh_local("config_entry");
    let error = support::fresh_local("config_error");

    let sibling_optional: std::collections::HashMap<String, bool> = fields
        .iter()
        .map(|field| {
            (
                support::declared_name(&field.ident).value(),
                coconsole_validation::macro_support::is_option_type(&field.ty),
            )
        })
        .collect();

    let mut metadata = Vec::new();
    let mut validation = Vec::new();
    let mut defaults = Vec::new();
    let mut any_default = false;

    for field in &fields {
        let ident = &field.ident;
        let ty = &field.ty;
        let options = &field.options;
        let canonical = options
            .path
            .clone()
            .unwrap_or_else(|| support::declared_name(ident));
        let env = match &options.env {
            Some(env) => quote!(::std::option::Option::Some(#env)),
            None => quote!(::std::option::Option::None),
        };
        let secret = options.secret;
        let has_default = options.default.is_some();
        any_default |= has_default;

        if options.flatten {
            metadata.push(quote_spanned!(ident.span() =>
                for mut #entry in <#ty as #config::Config>::field_metadata() {
                    #entry.path = ::std::format!("{}.{}", #canonical, #entry.path);
                    #entry.secret = #entry.secret || #secret;
                    #out.push(#entry);
                }
            ));
            validation.push(quote_spanned!(ident.span() =>
                if let ::std::result::Result::Err(#error) =
                    <#ty as #config::Config>::validate(&self.#ident)
                {
                    return ::std::result::Result::Err(#config::ValidationError::new(
                        if #error.field().is_empty() {
                            ::std::string::String::from(#canonical)
                        } else {
                            ::std::format!("{}.{}", #canonical, #error.field())
                        },
                        ::std::string::ToString::to_string(#error.message()),
                    ));
                }
            ));
        } else {
            metadata.push(quote_spanned!(ident.span() =>
                #out.push(#config::FieldMetadata {
                    path: ::std::string::String::from(#canonical),
                    env: #env,
                    secret: #secret,
                    has_default: #has_default,
                });
            ));
        }

        {
            let value = support::fresh_local("config_value");
            let access = quote!(&self.#ident);
            let sibling = |other: &syn::Ident| {
                let key = other
                    .to_string()
                    .strip_prefix("r#")
                    .unwrap_or(&other.to_string())
                    .to_string();
                coconsole_validation::macro_support::SiblingAccess {
                    access: quote!(&self.#other),
                    optional: sibling_optional.get(&key).copied().unwrap_or(false),
                }
            };
            validation.extend(options.validators.generate_for_binding(
                ident, ty, &canonical, &config, &value, &error, &access, &access, &sibling,
            ));
        }

        let default_value = match &options.default {
            Some(expr) => quote!(#expr),
            None => quote!(::std::default::Default::default()),
        };
        defaults.push(quote!(#ident: #default_value));
    }

    let default_impl = any_default.then(|| {
        quote_spanned!(name.span() =>
            impl #impl_generics ::std::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self { #(#defaults),* }
                }
            }
        )
    });

    Ok(quote_spanned!(name.span() =>
        impl #impl_generics #config::Config for #name #ty_generics #where_clause {
            fn field_metadata() -> ::std::vec::Vec<#config::FieldMetadata> {
                let mut #out = ::std::vec::Vec::new();
                #(#metadata)*
                #out
            }

            fn validate(&self) -> ::std::result::Result<(), #config::ValidationError> {
                #(#validation)*
                ::std::result::Result::Ok(())
            }
        }

        #default_impl
    ))
}

/// Names the fields of a named-field struct, with their parsed
/// declaration options. Anything else is rejected on the type name.
fn named_fields(item: &DeriveInput) -> Result<Vec<FieldDecl>> {
    let Data::Struct(data) = &item.data else {
        return Err(support::unsupported(
            &item.ident,
            "Config can only be derived for structs with named fields",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(support::unsupported(
            &item.ident,
            "Config can only be derived for structs with named fields",
        ));
    };
    fields
        .named
        .iter()
        .map(|field| {
            let ident = field.ident.clone().expect("named fields carry identifiers");
            Ok(FieldDecl {
                ident,
                ty: field.ty.clone(),
                options: {
                    let options = parse_field_options(&field.attrs)?;
                    options.validators.check_compatibility(&field.ty)?;
                    options
                },
            })
        })
        .collect()
}

/// `#[config]`, `#[validate]`, and `#[secret]` classify fields,
/// never the struct.
fn reject_container_attrs(attrs: &[Attribute]) -> Result<()> {
    if let Some(attr) = attrs.iter().find(|attr| {
        attr.path().is_ident("config")
            || attr.path().is_ident("validate")
            || attr.path().is_ident("secret")
    }) {
        return Err(support::unsupported(
            &attr.meta,
            "config attributes belong on fields, not on the struct",
        ));
    }
    Ok(())
}

/// Parses one field's `#[config(...)]` and `#[validate(...)]`
/// options and `#[secret]`.
fn parse_field_options(attrs: &[Attribute]) -> Result<FieldOptions> {
    let mut options = FieldOptions::default();
    let mut seen_config = false;
    let mut seen_validate = false;
    for attr in attrs {
        if attr.path().is_ident("secret") {
            if !matches!(attr.meta, Meta::Path(_)) {
                return Err(support::unsupported(
                    &attr.meta,
                    "#[secret] takes no arguments; write #[secret]",
                ));
            }
            options.secret = true;
        } else if attr.path().is_ident("config") {
            if seen_config {
                return Err(support::unsupported(
                    &attr.meta,
                    "duplicate #[config] attribute; keep only one",
                ));
            }
            seen_config = true;
            let Meta::List(list) = &attr.meta else {
                return Err(support::unsupported(
                    &attr.meta,
                    "config attribute needs an option; use #[config(...)]",
                ));
            };
            let parsed = support::parse_options(list.tokens.clone())?;
            if parsed.is_empty() {
                return Err(support::unsupported(
                    &attr.meta,
                    "config attribute needs an option; use #[config(...)]",
                ));
            }
            for option in &parsed {
                apply_option(&mut options, option)?;
            }
        } else if attr.path().is_ident("validate") {
            if seen_validate {
                return Err(support::unsupported(
                    &attr.meta,
                    "duplicate #[validate] attribute; keep only one",
                ));
            }
            seen_validate = true;
            let Meta::List(list) = &attr.meta else {
                return Err(support::unsupported(
                    &attr.meta,
                    "validate attribute needs an option; use #[validate(...)]",
                ));
            };
            let parsed = support::parse_options(list.tokens.clone())?;
            if parsed.is_empty() {
                return Err(support::unsupported(
                    &attr.meta,
                    "validate attribute needs an option; use #[validate(...)]",
                ));
            }
            for option in &parsed {
                options.validators.apply(option)?;
            }
        }
    }
    if options.flatten
        && let Some(span) = options.env_span
    {
        return Err(syn::Error::new(
            span,
            "config option `env` names a leaf field and cannot combine with `flatten`",
        ));
    }
    options.validators.check_bounds()?;
    Ok(options)
}

fn apply_option(options: &mut FieldOptions, option: &Meta) -> Result<()> {
    let name = option.path();
    if name.is_ident("flatten") {
        if !matches!(option, Meta::Path(_)) {
            return Err(support::unsupported(
                option,
                "config option `flatten` takes no value; write #[config(flatten)]",
            ));
        }
        if options.flatten {
            return Err(support::unsupported(
                name,
                "duplicate config option `flatten`",
            ));
        }
        options.flatten = true;
        return Ok(());
    }
    if !matches!(name.get_ident(), Some(ident) if ident == "path" || ident == "env" || ident == "default")
    {
        return Err(support::unsupported(
            name,
            "unknown config option; use `path`, `default`, `env`, or `flatten` \
             (validation lives in #[validate(...)])",
        ));
    }
    let Meta::NameValue(value) = option else {
        return Err(support::unsupported(
            option,
            "config option needs a value; write #[config(... = ...)]",
        ));
    };
    let key = name.get_ident().expect("known option names are idents");
    if key == "path" || key == "env" {
        let slot = if key == "path" {
            &mut options.path
        } else {
            &mut options.env
        };
        if slot.is_some() {
            return Err(support::unsupported(
                name,
                if key == "path" {
                    "duplicate config option `path`"
                } else {
                    "duplicate config option `env`"
                },
            ));
        }
        let literal = string_value(&value.value, key)?;
        if key == "path" {
            validate_path(&literal)?;
        } else if literal.value().is_empty() {
            return Err(support::unsupported(
                &value.value,
                "config option `env` needs a non-empty environment name",
            ));
        } else {
            options.env_span = Some(value.value.span());
        }
        *slot = Some(literal);
    } else if key == "default" {
        if options.default.is_some() {
            return Err(support::unsupported(
                name,
                "duplicate config option `default`",
            ));
        }
        options.default = Some(value.value.clone());
    }
    Ok(())
}

/// Reads a string literal for a `#[config(...)]` option
/// (`path`/`env`); any other value shape is rejected at the
/// value's span.
fn string_value(expr: &Expr, key: &Ident) -> Result<LitStr> {
    let message = format!("config option `{key}` needs a string value");
    match expr {
        Expr::Lit(lit) => match &lit.lit {
            Lit::Str(value) => Ok(value.clone()),
            _ => Err(support::unsupported(expr, &message)),
        },
        _ => Err(support::unsupported(expr, &message)),
    }
}

/// A canonical path is dotted segments with no empty segment and no
/// whitespace, so `db..host`, `.db.host`, and `db.host.` are all
/// malformed at expansion instead of silently never matching.
fn validate_path(literal: &LitStr) -> Result<()> {
    let value = literal.value();
    let malformed = value.is_empty()
        || value
            .split('.')
            .any(|segment| segment.is_empty() || segment.chars().any(char::is_whitespace));
    if malformed {
        return Err(support::unsupported(
            literal,
            "config option `path` needs non-empty dotted segments; \
             write #[config(path = \"db.host\")]",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use syn::{Data, DeriveInput, Fields};

    use super::{FieldOptions, named_fields, parse_field_options, validate_path};

    fn field_options(source: &str) -> Result<FieldOptions, String> {
        let item: DeriveInput = syn::parse_str(source).expect("fixture struct");
        let Data::Struct(data) = &item.data else {
            panic!("fixture struct");
        };
        let Fields::Named(fields) = &data.fields else {
            panic!("named fixture fields");
        };
        let field = fields.named.first().expect("one fixture field");
        parse_field_options(&field.attrs).map_err(|error| error.to_string())
    }

    fn one_field(attrs: &str) -> String {
        format!("struct S {{ {attrs} field: u16 }}")
    }

    #[test]
    fn declared_option_spellings() {
        let source = one_field(
            "#[config(path = \"db.port\", env = \"PORT\", default = 5432)] \
             #[validate(function = checks::port_nonzero, function = checks::other)] #[secret]",
        );
        let options = field_options(&source).expect("declared options parse");
        assert_eq!(options.path.expect("path").value(), "db.port");
        assert_eq!(options.env.expect("env").value(), "PORT");
        assert!(options.default.is_some());
        assert!(
            generated(&source).contains("port_nonzero") && generated(&source).contains("other")
        );
        assert!(!options.flatten);
        assert!(options.secret);
    }

    #[test]
    fn default_accepts_expression_forms() {
        for expr in ["5432", "\"localhost\"", "true", "Vec::new()", "-1"] {
            let source = one_field(&format!("#[config(default = {expr})]"));
            let options = field_options(&source).expect("default expression parses");
            assert!(options.default.is_some(), "default = {expr}");
        }
    }

    #[test]
    fn flatten_spelling() {
        let options = field_options(&one_field("#[config(flatten, path = \"database\")]"))
            .expect("flatten parses");
        assert!(options.flatten);
        assert_eq!(options.path.expect("path").value(), "database");
    }

    #[test]
    fn option_rejections() {
        let cases: &[(&str, &str)] = &[
            (
                "#[config(bogus = 1)]",
                "unknown config option; use `path`, `default`, `env`, or `flatten`",
            ),
            (
                "#[config(path = \"a\", path = \"b\")]",
                "duplicate config option `path`",
            ),
            (
                "#[config(env = \"A\", env = \"B\")]",
                "duplicate config option `env`",
            ),
            (
                "#[config(default = 1, default = 2)]",
                "duplicate config option `default`",
            ),
            (
                "#[config(flatten, flatten)]",
                "duplicate config option `flatten`",
            ),
            (
                "#[config(env = 42)]",
                "config option `env` needs a string value",
            ),
            (
                "#[config(env = \"\")]",
                "config option `env` needs a non-empty environment name",
            ),
            (
                "#[config(path = \"db..host\")]",
                "config option `path` needs non-empty dotted segments",
            ),
            (
                "#[secret(enabled)]",
                "#[secret] takes no arguments; write #[secret]",
            ),
            (
                "#[config(flatten, env = \"DB_HOST\")]",
                "config option `env` names a leaf field and cannot combine with `flatten`",
            ),
            (
                "#[validate(function = \"checks::port_nonzero\")]",
                "validate option `function` needs a function path, not a string",
            ),
            (
                "#[validate(function = 42)]",
                "validate option `function` needs a function path",
            ),
            (
                "#[config]",
                "config attribute needs an option; use #[config(...)]",
            ),
            (
                "#[config()]",
                "config attribute needs an option; use #[config(...)]",
            ),
            (
                "#[config(path = \"a\")] #[config(env = \"B\")]",
                "duplicate #[config] attribute; keep only one",
            ),
            (
                "#[validate(int(min = 1), int(min = 2))]",
                "duplicate validate option `int`",
            ),
            (
                "#[validate(int(min = 1, min = 2))]",
                "duplicate `int` bound",
            ),
            (
                "#[validate(string(min_length = 1), string(min_length = 2))]",
                "duplicate validate option `string`",
            ),
            (
                "#[validate(int(min = LIMIT))]",
                "validate `int` bound `min` needs a numeric literal",
            ),
            (
                "#[validate(string(max_length = 1.5))]",
                "validate `string` bound `max_length` needs a non-negative integer length",
            ),
            (
                "#[validate(string(min_length = -1))]",
                "validate `string` bound `min_length` needs a non-negative integer length",
            ),
            (
                "#[validate(int(min = 10, max = 1))]",
                "validate `int` max must not be less than `min`",
            ),
            (
                "#[validate(string(min_length = 8, max_length = 1))]",
                "validate `string` max_length must not be less than `min_length`",
            ),
            (
                "#[validate(bogus = 1)]",
                "unknown validate option; use `int`, `float`, `string`, `collections`, `ascii`, `alphanumeric`, `ip`, `contains`, `prefix`, `suffix`, `email`, `url`, `credit_card`, `phone_number`, `pattern`, `required`, `matches`, `inner`, `function`, or `custom`",
            ),
            (
                "#[validate(int(min = 1))] #[validate(string(min_length = 1))]",
                "duplicate #[validate] attribute; keep only one",
            ),
            (
                "#[validate]",
                "validate attribute needs an option; use #[validate(...)]",
            ),
            (
                "#[validate(min = 1)]",
                "unknown validate option; use `int`, `float`, `string`, `collections`, `ascii`, `alphanumeric`, `ip`, `contains`, `prefix`, `suffix`, `email`, `url`, `credit_card`, `phone_number`, `pattern`, `required`, `matches`, `inner`, `function`, or `custom`",
            ),
            (
                "#[config(validate = checks::port_nonzero)]",
                "unknown config option; use `path`, `default`, `env`, or `flatten`",
            ),
        ];
        for (attrs, expected) in cases {
            let err = match field_options(&one_field(attrs)) {
                Ok(_) => panic!("{attrs} must be rejected"),
                Err(error) => error,
            };
            assert!(err.contains(expected), "{attrs}: {err}");
        }
    }

    #[test]
    fn path_segment_validation() {
        for valid in ["host", "db.host", "a-b_c.d9"] {
            let literal: syn::LitStr = syn::parse_str(&format!("\"{valid}\"")).expect("literal");
            assert!(validate_path(&literal).is_ok(), "{valid}");
        }
        for invalid in ["", ".db.host", "db.host.", "db..host", "db host"] {
            let literal: syn::LitStr = syn::parse_str(&format!("\"{invalid}\"")).expect("literal");
            let err = validate_path(&literal)
                .expect_err("malformed path")
                .to_string();
            assert!(
                err.contains("non-empty dotted segments"),
                "{invalid}: {err}"
            );
        }
    }

    fn generated(source: &str) -> String {
        let item: DeriveInput = syn::parse_str(source).expect("fixture struct");
        let fields = named_fields(&item).expect("fields parse");
        let field = &fields[0];
        let canonical = syn::LitStr::new("field", proc_macro2::Span::call_site());
        let config: syn::Path = syn::parse_quote!(::config);
        let value = syn::Ident::new("value", proc_macro2::Span::call_site());
        let error = syn::Ident::new("error", proc_macro2::Span::call_site());
        field
            .options
            .validators
            .generate_for_field(&field.ident, &field.ty, &canonical, &config, &value, &error)
            .iter()
            .map(|tokens| tokens.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn u128_bounds_preserve_full_range() {
        let maxed = generated(
            "struct S { #[validate(int(max = 340282366920938463463374607431768211455))] field: u128 }",
        );
        assert!(maxed.contains("check_max"), "{maxed}");

        let item: DeriveInput = syn::parse_str(
            "struct S { #[validate(int(min = 340282366920938463463374607431768211455, max = 1))] field: u128 }",
        )
        .expect("fixture struct");
        assert!(
            named_fields(&item).is_err(),
            "inverted u128 bounds must be rejected at parse time"
        );

        let floored = generated(
            "struct S { #[validate(int(min = -170141183460469231731687303715884105728))] field: i128 }",
        );
        assert!(floored.contains("check_min"), "{floored}");
    }

    #[test]
    fn generic_rule_spellings() {
        let numeric = generated(&one_field(
            "#[validate(int(min = 1, max = 65535), function = checks::port_nonzero)]",
        ));
        assert!(numeric.contains("check_min"), "{numeric}");
        assert!(numeric.contains("check_max"), "{numeric}");
        assert!(numeric.contains("port_nonzero"), "{numeric}");

        let negative = generated(&one_field("#[validate(float(min = -5, max = 2.5))]"));
        assert!(negative.contains("check_min"), "{negative}");

        let lengths = generated(
            "struct S { #[validate(string(min_length = 1, max_length = 8))] field: String }",
        );
        assert!(lengths.contains("check_min_length"), "{lengths}");

        let custom = generated(&one_field(
            "#[validate(custom = EvenPort, custom = checks::port_nonzero)]",
        ));
        assert!(custom.matches("validate").count() >= 2, "{custom}");

        let email = generated("struct S { #[validate(email)] field: String }");
        assert!(email.contains("check_email"), "{email}");

        let pattern = generated("struct S { #[validate(pattern(\"^a+$\"))] field: String }");
        assert!(pattern.contains("check_pattern"), "{pattern}");

        let required = generated("struct S { #[validate(required)] field: Option<u16> }");
        assert!(required.contains("check_required"), "{required}");
        assert!(!required.contains("Option :: Some"), "{required}");

        let matches = generated("struct S { #[validate(matches = other)] field: String }");
        assert!(matches.contains("check_matches"), "{matches}");
        assert!(matches.contains("other"), "{matches}");

        let inner = generated("struct S { #[validate(inner = EvenPort)] field: Vec<u16> }");
        assert!(inner.contains("check_inner"), "{inner}");

        let bytes =
            generated("struct S { #[validate(string(bytes_min_length = 1))] field: String }");
        assert!(bytes.contains("check_min_length_bytes"), "{bytes}");
    }

    #[test]
    fn macro_accepts_rules_on_unspelled_field_types() {
        // Applicability is compiler inference now: the macro only
        // shapes literals and duplicates, so alias, newtype, and
        // generic spellings parse here and type-check downstream.
        let decl = |source: &str| -> Result<(), String> {
            let item: DeriveInput = syn::parse_str(source).expect("fixture struct");
            named_fields(&item)
                .map(|_| ())
                .map_err(|error| error.to_string())
        };
        assert!(decl("struct S { #[validate(int(min = 1))] field: Port }").is_ok());
        assert!(
            decl("struct S { #[validate(collections(min_length = 1))] field: TagList }").is_ok()
        );
        assert!(decl("struct S { #[validate(float(max = 1))] field: Decimal }").is_ok());
        assert!(decl("struct S { #[validate(int(min = 1))] field: Option<Port> }").is_ok());
        assert!(
            decl("struct S { #[validate(collections(max_length = 2))] field: [u8; 4] }").is_ok()
        );
    }

    #[test]
    fn incompatible_validators_are_rejected_listing_compatibles() {
        let decl = |source: &str| -> Result<(), String> {
            let item: DeriveInput = syn::parse_str(source).expect("fixture struct");
            named_fields(&item)
                .map(|_| ())
                .map_err(|error| error.to_string())
        };
        let err = decl("struct S { #[validate(int(min = 1))] field: String }")
            .expect_err("numeric bound on text is incompatible");
        assert!(err.contains("incompatible"), "{err}");
        assert!(err.contains("`string`"), "{err}");

        let err = decl("struct S { #[validate(string(min_length = 1))] field: u16 }")
            .expect_err("length bound on integer is incompatible");
        assert!(err.contains("incompatible"), "{err}");
        assert!(err.contains("`int`"), "{err}");

        let err = decl("struct S { #[validate(int(max = 1))] field: bool }")
            .expect_err("numeric bound on bool is incompatible");
        assert!(err.contains("`function`, `custom`"), "{err}");

        // Aliases defer to compiler inference (generic fallback).
        assert!(decl("struct S { #[validate(int(min = 1))] field: Port }").is_ok());
        assert!(
            decl("struct S { #[validate(collections(min_length = 1))] field: TagList }").is_ok()
        );
    }

    #[test]
    fn unrelated_attributes_are_ignored() {
        let options = field_options(&one_field("#[serde(rename = \"x\")] #[allow(dead_code)]"))
            .expect("unrelated attributes parse");
        assert!(options.path.is_none());
        assert!(options.env.is_none());
        assert!(options.default.is_none());
        assert!(generated(&one_field("#[serde(rename = \"x\")] #[allow(dead_code)]")).is_empty());
        assert!(!options.flatten);
        assert!(!options.secret);
    }
}
