//! `#[command]` option grammars: handler naming and reuse registration.

use proc_macro2::TokenStream;
use syn::{Error, Expr, Ident, Lit, LitStr, Meta, Path, Result};

use crate::support;

#[derive(Default)]
pub(super) struct Naming {
    pub(super) name: Option<LitStr>,
    pub(super) aliases: Option<Vec<LitStr>>,
    pub(super) machine_disabled: bool,
    machine_seen: bool,
}

impl Naming {
    pub(super) fn parse(args: TokenStream) -> Result<Self> {
        let options = support::parse_options(args).map_err(|error| {
            Error::new(
                error.span(),
                "malformed command options; use name = \"...\", aliases = [...], or machine = false",
            )
        })?;
        let mut naming = Self::default();
        for option in options {
            let Meta::NameValue(option) = option else {
                return Err(support::unsupported(
                    &option,
                    "expected a command name or aliases assignment",
                ));
            };
            if option.path.is_ident("name") {
                if naming.name.is_some() {
                    return Err(support::unsupported(
                        &option.path,
                        "duplicate command name option",
                    ));
                }
                naming.name = Some(string_literal(
                    &option.value,
                    "command name must be a string literal",
                )?);
            } else if option.path.is_ident("aliases") {
                if naming.aliases.is_some() {
                    return Err(support::unsupported(
                        &option.path,
                        "duplicate command aliases option",
                    ));
                }
                let Expr::Array(array) = option.value else {
                    return Err(support::unsupported(
                        &option.value,
                        "command aliases must be an array of string literals",
                    ));
                };
                naming.aliases = Some(
                    array
                        .elems
                        .iter()
                        .map(|expr| string_literal(expr, "command alias must be a string literal"))
                        .collect::<Result<_>>()?,
                );
            } else if option.path.is_ident("machine") {
                if naming.machine_seen {
                    return Err(support::unsupported(
                        &option.path,
                        "duplicate command machine option",
                    ));
                }
                naming.machine_seen = true;
                naming.machine_disabled = parse_machine_disabled(&option.value)?;
            } else {
                return Err(support::unsupported(
                    &option,
                    "unknown command option; use name, aliases, or machine",
                ));
            }
        }
        Ok(naming)
    }
}

/// Parses the `machine` command option: only the boolean literal
/// `false` is accepted. A command can refuse machine mode but
/// never force-enable it; `true`, a non-boolean value, and a duplicate
/// option are compile errors at the declaration.
pub(super) fn parse_machine_disabled(value: &Expr) -> Result<bool> {
    if let Expr::Lit(literal) = value
        && let Lit::Bool(boolean) = &literal.lit
    {
        return if boolean.value {
            Err(support::unsupported(
                value,
                "command machine option only accepts false; a command can disable machine mode but cannot force-enable it",
            ))
        } else {
            Ok(true)
        };
    }
    Err(support::unsupported(
        value,
        "command machine option must be the boolean literal false",
    ))
}

pub(super) fn string_literal(expr: &Expr, message: &str) -> Result<LitStr> {
    if let Expr::Lit(literal) = expr
        && let Lit::Str(value) = &literal.lit
    {
        Ok(value.clone())
    } else {
        Err(support::unsupported(expr, message))
    }
}

pub(super) struct ReuseOptions {
    pub(super) reuse: Path,
    pub(super) name: LitStr,
    pub(super) machine_disabled: Option<bool>,
}

/// Parses the reuse form's options: exactly one `reuse` path and one
/// `name`, plus an optional `machine` override for this registration.
pub(super) fn parse_reuse(args: TokenStream, ident: &Ident) -> Result<ReuseOptions> {
    let mut reuse = None;
    let mut name = None;
    let mut machine_disabled = None;
    for option in support::parse_options(args)? {
        let Meta::NameValue(option) = option else {
            return Err(support::unsupported(
                &option,
                "expected reuse or name assignment",
            ));
        };
        if option.path.is_ident("reuse") && reuse.is_none() {
            let Expr::Path(path) = option.value else {
                return Err(support::unsupported(
                    &option.value,
                    "reuse must be a command path",
                ));
            };
            if path.qself.is_some()
                || path
                    .path
                    .segments
                    .iter()
                    .any(|segment| !segment.arguments.is_empty())
            {
                return Err(support::unsupported(&path, "reuse must be a command path"));
            }
            reuse = Some(path.path);
        } else if option.path.is_ident("name") && name.is_none() {
            name = Some(string_literal(
                &option.value,
                "command name must be a string literal",
            )?);
        } else if option.path.is_ident("machine") && machine_disabled.is_none() {
            // The reuse form accepts the same option and
            // applies it to this registration only.
            machine_disabled = Some(parse_machine_disabled(&option.value)?);
        } else {
            return Err(support::unsupported(
                &option.path,
                "use exactly one reuse and one name option, plus an optional machine option",
            ));
        }
    }
    let Some((reuse, name)) = reuse.zip(name) else {
        return Err(support::unsupported(
            ident,
            "named command reuse needs a handler path and a name",
        ));
    };
    Ok(ReuseOptions {
        reuse,
        name,
        machine_disabled,
    })
}
