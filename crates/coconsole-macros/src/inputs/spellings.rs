//! Flag spelling and marker-value parsing for input attributes.

use syn::{Attribute, Error, Expr, Lit, LitChar, LitStr, Meta, Result, spanned::Spanned};

use crate::support;

/// Whether a long-flag name is lowercase kebab-case segments.
pub(crate) fn valid_long_flag(name: &str) -> bool {
    name.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    })
}

/// Parsed flag spellings and rules from one `#[flag]` marker.
#[derive(Default)]
pub(crate) struct FlagSpellings {
    pub(crate) short: Option<LitChar>,
    pub(crate) aliases: Vec<LitStr>,
    pub(crate) conflicts: Vec<LitStr>,
    pub(crate) requires: Vec<LitStr>,
    pub(crate) default: Option<LitStr>,
    pub(crate) help: Option<LitStr>,
}

/// Claims one option key, rejecting a second declaration at its path.
fn claim(seen: &mut bool, pair: &syn::MetaNameValue, message: &str) -> Result<()> {
    if *seen {
        return Err(support::unsupported(&pair.path, message));
    }
    *seen = true;
    Ok(())
}

/// Parse short, aliases, conflicts, requires, default and help from a marker.
pub(crate) fn flag_spellings(marker: &Attribute) -> Result<FlagSpellings> {
    let mut spellings = FlagSpellings::default();
    let options = match &marker.meta {
        Meta::Path(_) => return Ok(spellings),
        Meta::List(list) => support::parse_options(list.tokens.clone()).map_err(|error| {
            Error::new(
                error.span(),
                "malformed flag options; use #[flag(short = 'x')]",
            )
        })?,
        Meta::NameValue(_) => {
            return Err(support::unsupported(
                marker,
                "use #[flag] or #[flag(short = 'x')]",
            ));
        }
    };
    let mut short_seen = false;
    let mut aliases_seen = false;
    let mut conflicts_seen = false;
    let mut requires_seen = false;
    let mut default_seen = false;
    let mut help_seen = false;
    for option in options {
        let Meta::NameValue(pair) = &option else {
            return Err(support::unsupported(
                &option,
                "use an explicit short option: short = 'x'",
            ));
        };
        if pair.path.is_ident("short") {
            claim(
                &mut short_seen,
                pair,
                "short option declared more than once",
            )?;
            let Expr::Lit(syn::ExprLit {
                lit: Lit::Char(value),
                ..
            }) = &pair.value
            else {
                return Err(support::unsupported(
                    &pair.value,
                    "short option must be one ASCII letter or digit in single quotes",
                ));
            };
            if !value.value().is_ascii_alphanumeric() {
                return Err(support::unsupported(
                    value,
                    "short option must be one ASCII letter or digit",
                ));
            }
            spellings.short = Some(value.clone());
        } else if pair.path.is_ident("aliases") {
            claim(
                &mut aliases_seen,
                pair,
                "flag aliases declared more than once",
            )?;
            spellings.aliases = lit_string_list(pair, "alias", "aliases")?;
        } else if pair.path.is_ident("conflicts") {
            claim(
                &mut conflicts_seen,
                pair,
                "flag conflicts declared more than once",
            )?;
            spellings.conflicts = lit_string_list(pair, "conflict", "conflicts")?;
        } else if pair.path.is_ident("requires") {
            claim(
                &mut requires_seen,
                pair,
                "flag requirements declared more than once",
            )?;
            spellings.requires = lit_string_list(pair, "requirement", "requirements")?;
        } else if pair.path.is_ident("default") {
            claim(
                &mut default_seen,
                pair,
                "flag default declared more than once",
            )?;
            spellings.default = Some(default_literal(pair)?);
        } else if pair.path.is_ident("help") {
            claim(&mut help_seen, pair, "help option declared more than once")?;
            spellings.help = Some(support::string_literal(
                &pair.value,
                "help text must be a string literal",
            )?);
        } else {
            return Err(support::unsupported(
                &pair.path,
                "only 'short', 'aliases', 'conflicts', 'requires', 'default' and 'help' are supported on #[flag]",
            ));
        }
    }
    Ok(spellings)
}

/// Extract the string-literal `default = "..."` value from a marker pair.
fn default_literal(pair: &syn::MetaNameValue) -> Result<LitStr> {
    let Expr::Lit(syn::ExprLit { lit, .. }) = &pair.value else {
        return Err(support::unsupported(
            &pair.value,
            "flag default must be a string, integer, float or boolean literal",
        ));
    };
    let raw = match lit {
        Lit::Str(value) => value.value(),
        Lit::Int(value) => value.base10_digits().to_owned(),
        Lit::Float(value) => value.base10_digits().to_owned(),
        Lit::Bool(value) => value.value.to_string(),
        _ => {
            return Err(support::unsupported(
                &pair.value,
                "flag default must be a string, integer, float or boolean literal",
            ));
        }
    };
    Ok(LitStr::new(&raw, pair.value.span()))
}

/// Parse a string-list marker value given singular/plural key names.
fn lit_string_list(pair: &syn::MetaNameValue, singular: &str, plural: &str) -> Result<Vec<LitStr>> {
    let Expr::Array(items) = &pair.value else {
        return Err(support::unsupported(
            &pair.value,
            &format!("flag {plural} must be an array of strings"),
        ));
    };
    let mut values = Vec::new();
    for item in &items.elems {
        let value =
            support::string_literal(item, &format!("flag {singular} must be a string literal"))?;
        if !valid_long_flag(&value.value()) {
            return Err(support::unsupported(
                &value,
                &format!("flag {singular} must be lowercase kebab-case without leading dashes"),
            ));
        }
        values.push(value);
    }
    Ok(values)
}

/// Extracts the optional `help = "..."` option from a positional marker.
pub(super) fn positional_help(marker: &Attribute) -> Result<Option<LitStr>> {
    let options = match &marker.meta {
        Meta::Path(_) => return Ok(None),
        Meta::List(list) => support::parse_options(list.tokens.clone()).map_err(|error| {
            Error::new(
                error.span(),
                "malformed positional options; use #[arg(help = \"...\")]",
            )
        })?,
        Meta::NameValue(_) => {
            return Err(support::unsupported(
                marker,
                "use #[arg(help = \"...\")] for a positional",
            ));
        }
    };
    let mut help = None;
    let mut help_seen = false;
    for option in options {
        let Meta::NameValue(pair) = &option else {
            return Err(support::unsupported(
                &option,
                "only 'help' is supported on #[arg]",
            ));
        };
        if !pair.path.is_ident("help") {
            return Err(support::unsupported(
                &pair.path,
                "only 'help' is supported on #[arg]",
            ));
        }
        claim(&mut help_seen, pair, "help option declared more than once")?;
        help = Some(support::string_literal(
            &pair.value,
            "help text must be a string literal",
        )?);
    }
    Ok(help)
}

#[cfg(test)]
mod tests {

    #[test]
    fn valid_long_flag_requires_lowercase_kebab_segments() {
        for source in ["verbose", "dry-run", "v2", "a-b-c"] {
            assert!(super::valid_long_flag(source), "{source}");
        }
        for source in ["", "-x", "x-", "x--y", "Upper", "a_b", "a b"] {
            assert!(!super::valid_long_flag(source), "{source:?}");
        }
    }

    fn attribute(source: &str) -> syn::Attribute {
        use syn::parse::Parser as _;

        let tokens: proc_macro2::TokenStream = source.parse().expect("fixture tokens");
        syn::Attribute::parse_outer
            .parse2(tokens)
            .expect("fixture attribute")[0]
            .clone()
    }

    fn flag(source: &str) -> Result<super::FlagSpellings, String> {
        let attr = attribute(source);
        super::flag_spellings(&attr).map_err(|error| error.to_string())
    }

    fn flag_err(source: &str) -> String {
        match flag(source) {
            Ok(_) => panic!("expected rejection for {source}"),
            Err(error) => error,
        }
    }

    #[test]
    fn flag_spellings_parse_every_option() {
        let bare = flag("#[flag]").expect("bare flag");
        assert!(bare.short.is_none());
        assert!(bare.aliases.is_empty() && bare.conflicts.is_empty() && bare.requires.is_empty());
        assert!(bare.default.is_none() && bare.help.is_none());

        let full = flag(
            "#[flag(short = 'x', aliases = [\"a\", \"b-c\"], conflicts = [\"c\"], requires = [\"d\"], default = \"hi\", help = \"text\")]",
        )
        .expect("full flag");
        assert_eq!(full.short.expect("short").value(), 'x');
        let lists: Vec<Vec<String>> = [&full.aliases, &full.conflicts, &full.requires]
            .iter()
            .map(|list| list.iter().map(|value| value.value()).collect())
            .collect();
        assert_eq!(
            lists,
            [
                vec!["a".to_string(), "b-c".to_string()],
                vec!["c".to_string()],
                vec!["d".to_string()]
            ]
        );
        assert_eq!(full.default.expect("default").value(), "hi");
        assert_eq!(full.help.expect("help").value(), "text");
    }

    #[test]
    fn flag_default_accepts_scalar_literals() {
        for (source, expected) in [
            ("#[flag(default = \"hi\")]", "hi"),
            ("#[flag(default = 42)]", "42"),
            ("#[flag(default = true)]", "true"),
            ("#[flag(default = 1.5)]", "1.5"),
        ] {
            let spellings = flag(source).expect("flag");
            assert_eq!(
                spellings.default.expect("default").value(),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn flag_spellings_rejections() {
        let cases: &[(&str, &str)] = &[
            ("#[flag = 1]", "use #[flag] or #[flag(short = 'x')]"),
            (
                "#[flag(short = 'x', short = 'y')]",
                "short option declared more than once",
            ),
            (
                "#[flag(short = \"x\")]",
                "short option must be one ASCII letter or digit in single quotes",
            ),
            (
                "#[flag(short = '-')]",
                "short option must be one ASCII letter or digit",
            ),
            (
                "#[flag(short)]",
                "use an explicit short option: short = 'x'",
            ),
            (
                "#[flag(aliases = [\"a\"], aliases = [\"b\"])]",
                "flag aliases declared more than once",
            ),
            (
                "#[flag(conflicts = [\"a\"], conflicts = [\"b\"])]",
                "flag conflicts declared more than once",
            ),
            (
                "#[flag(requires = [\"a\"], requires = [\"b\"])]",
                "flag requirements declared more than once",
            ),
            (
                "#[flag(default = \"a\", default = \"b\")]",
                "flag default declared more than once",
            ),
            (
                "#[flag(help = \"a\", help = \"b\")]",
                "help option declared more than once",
            ),
            (
                "#[flag(aliases = \"a\")]",
                "flag aliases must be an array of strings",
            ),
            (
                "#[flag(aliases = [1])]",
                "flag alias must be a string literal",
            ),
            (
                "#[flag(aliases = [\"Bad\"])]",
                "flag alias must be lowercase kebab-case without leading dashes",
            ),
            (
                "#[flag(default = some_path)]",
                "flag default must be a string, integer, float or boolean literal",
            ),
            ("#[flag(help = 1)]", "help text must be a string literal"),
            (
                "#[flag(bogus = 1)]",
                "only 'short', 'aliases', 'conflicts', 'requires', 'default' and 'help' are supported on #[flag]",
            ),
        ];
        for (source, expected) in cases {
            let err = flag_err(source);
            assert!(err.contains(expected), "{source}: {err}");
        }
    }

    fn positional(source: &str) -> Result<Option<String>, String> {
        let attr = attribute(source);
        super::positional_help(&attr)
            .map(|help| help.map(|value| value.value()))
            .map_err(|error| error.to_string())
    }

    #[test]
    fn positional_help_cases() {
        assert_eq!(positional("#[arg]"), Ok(None));
        assert_eq!(
            positional("#[arg(help = \"hi\")]"),
            Ok(Some("hi".to_string()))
        );

        let cases: &[(&str, &str)] = &[
            ("#[arg(help = 1)]", "help text must be a string literal"),
            (
                "#[arg(help = \"a\", help = \"b\")]",
                "help option declared more than once",
            ),
            ("#[arg(short = 'x')]", "only 'help' is supported on #[arg]"),
            ("#[arg = 1]", "use #[arg(help = \"...\")] for a positional"),
        ];
        for (source, expected) in cases {
            let err = positional(source).expect_err("rejected positional");
            assert!(err.contains(expected), "{source}: {err}");
        }
    }
}
