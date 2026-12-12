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
            if spellings.short.is_some() {
                return Err(support::unsupported(
                    &pair.path,
                    "short option declared more than once",
                ));
            }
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
            if aliases_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "flag aliases declared more than once",
                ));
            }
            aliases_seen = true;
            spellings.aliases = lit_string_list(pair, "alias", "aliases")?;
        } else if pair.path.is_ident("conflicts") {
            if conflicts_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "flag conflicts declared more than once",
                ));
            }
            conflicts_seen = true;
            spellings.conflicts = lit_string_list(pair, "conflict", "conflicts")?;
        } else if pair.path.is_ident("requires") {
            if requires_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "flag requirements declared more than once",
                ));
            }
            requires_seen = true;
            spellings.requires = lit_string_list(pair, "requirement", "requirements")?;
        } else if pair.path.is_ident("default") {
            if default_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "flag default declared more than once",
                ));
            }
            default_seen = true;
            spellings.default = Some(default_literal(pair)?);
        } else if pair.path.is_ident("help") {
            if help_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "help option declared more than once",
                ));
            }
            help_seen = true;
            let Expr::Lit(syn::ExprLit {
                lit: Lit::Str(value),
                ..
            }) = &pair.value
            else {
                return Err(support::unsupported(
                    &pair.value,
                    "help text must be a string literal",
                ));
            };
            spellings.help = Some(value.clone());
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
        let Expr::Lit(syn::ExprLit {
            lit: Lit::Str(value),
            ..
        }) = item
        else {
            return Err(support::unsupported(
                item,
                &format!("flag {singular} must be a string literal"),
            ));
        };
        if !valid_long_flag(&value.value()) {
            return Err(support::unsupported(
                value,
                &format!("flag {singular} must be lowercase kebab-case without leading dashes"),
            ));
        }
        values.push(value.clone());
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
        if help.is_some() {
            return Err(support::unsupported(
                &pair.path,
                "help option declared more than once",
            ));
        }
        let Expr::Lit(syn::ExprLit {
            lit: Lit::Str(value),
            ..
        }) = &pair.value
        else {
            return Err(support::unsupported(
                &pair.value,
                "help text must be a string literal",
            ));
        };
        help = Some(value.clone());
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
}
