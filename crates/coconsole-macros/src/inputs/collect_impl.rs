//! Classifies analyzed parameters into typed inputs.

use std::collections::HashSet;

use syn::{Attribute, Error, Expr, Lit, LitStr, Meta, Result};

use super::{FlagSpellings, Input, Kind, flag_spellings, is_bool, valid_long_flag};
use crate::{signature, support};

/// Classifies marked parameters into inputs, validating spellings and rejecting duplicate names/shorts; injected/globals/cancellation parameters are skipped.
pub(crate) fn collect<'a>(parameters: &[signature::Parameter<'a>]) -> Result<Vec<Input<'a>>> {
    let mut names = HashSet::new();
    let mut shorts = HashSet::new();
    let mut inputs = Vec::new();
    for parameter in parameters {
        let Some(marker) = parameter.marker else {
            continue;
        };
        let raw = parameter.name.to_string();
        let declared = raw.strip_prefix("r#").unwrap_or(&raw);
        let (spelling, kind, help, duplicate) = match parameter.source {
            signature::Source::Positional => {
                let help = positional_help(marker)?;
                (
                    declared.to_owned(),
                    Kind::Positional,
                    help,
                    "duplicate positional argument name",
                )
            }
            signature::Source::Flag => {
                let spelling = declared.replace('_', "-");
                if !valid_long_flag(&spelling) {
                    return Err(support::unsupported(
                        parameter.name,
                        "use lowercase snake_case for the named option",
                    ));
                }
                let FlagSpellings {
                    short,
                    aliases,
                    conflicts,
                    requires,
                    default,
                    help,
                } = flag_spellings(marker)?;
                if is_bool(parameter.ty)
                    && let Some(default) = &default
                {
                    return Err(support::unsupported(
                        default,
                        "switch option cannot declare a default",
                    ));
                }
                if let Some(short) = &short
                    && !shorts.insert(short.value())
                {
                    return Err(support::unsupported(
                        short,
                        &format!("duplicate short option '-{}'", short.value()),
                    ));
                }
                for (targets, relation) in [(&conflicts, "conflict with"), (&requires, "require")] {
                    if let Some(target) = targets.iter().find(|target| target.value() == spelling) {
                        return Err(support::unsupported(
                            target,
                            &format!("option '--{spelling}' cannot {relation} itself"),
                        ));
                    }
                }
                (
                    spelling,
                    Kind::Flag {
                        short,
                        aliases,
                        conflicts,
                        requires,
                        default,
                        switch: is_bool(parameter.ty),
                    },
                    help,
                    "duplicate effective option name",
                )
            }
            signature::Source::Grouped => {
                if !matches!(marker.meta, Meta::Path(_)) {
                    return Err(support::unsupported(
                        marker,
                        "use bare #[args] for an explicit argument group",
                    ));
                }
                (declared.to_owned(), Kind::Group, None, "")
            }
            signature::Source::Injected
            | signature::Source::Globals
            | signature::Source::Cancellation => continue,
        };
        if !matches!(kind, Kind::Group) && !names.insert(spelling.clone()) {
            return Err(support::unsupported(parameter.name, duplicate));
        }
        inputs.push(Input {
            name: LitStr::new(&spelling, parameter.name.span()),
            ty: parameter.ty,
            kind,
            help,
        });
    }
    Ok(inputs)
}

/// Extracts the optional `help = "..."` option from a positional marker.
fn positional_help(marker: &Attribute) -> Result<Option<LitStr>> {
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
