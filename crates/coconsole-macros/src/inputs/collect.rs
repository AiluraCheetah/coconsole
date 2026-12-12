//! Classifies analyzed parameters into typed inputs.

use std::collections::HashSet;

use syn::{LitStr, Meta, Result};

use super::spellings::positional_help;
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
        let declared = support::declared_name(parameter.name);
        let (spelling, kind, help, duplicate) = match parameter.source {
            signature::Source::Positional => {
                let help = positional_help(marker)?;
                (
                    declared.value(),
                    Kind::Positional,
                    help,
                    "duplicate positional argument name",
                )
            }
            signature::Source::Flag => {
                let spelling = declared.value().replace('_', "-");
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
                (declared.value(), Kind::Group, None, "")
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

#[cfg(test)]
mod tests {
    use syn::ItemFn;

    fn collect(source: &str) -> Result<Vec<String>, String> {
        let function: ItemFn = syn::parse_str(source).expect("fixture fn");
        let analysis = crate::signature::analyze(&function.sig).expect("analysis");
        let inputs = super::collect(&analysis.parameters).map_err(|error| error.to_string())?;
        Ok(inputs
            .iter()
            .map(|input| {
                let kind = match &input.kind {
                    super::super::Kind::Positional => "positional",
                    super::super::Kind::Group => "group",
                    super::super::Kind::Flag { switch, .. } => {
                        if *switch {
                            "switch"
                        } else {
                            "flag"
                        }
                    }
                };
                format!("{}:{kind}", input.name.value())
            })
            .collect())
    }

    fn collect_err(source: &str) -> String {
        collect(source).expect_err("rejected collection")
    }

    #[test]
    fn collect_classifies_and_skips_injected() {
        let inputs = collect(
            "fn handler(#[arg] count: u32, #[flag] verbose_flag: bool, #[flag(short = 'x')] xray: String, config: Config, #[args] group: Group) {}",
        )
        .expect("collection");
        assert_eq!(
            inputs,
            [
                "count:positional",
                "verbose-flag:switch",
                "xray:flag",
                "group:group"
            ]
        );
    }

    #[test]
    fn collect_rejections() {
        let cases: &[(&str, &str)] = &[
            (
                "fn handler(#[arg] a: u32, #[arg] a: u32) {}",
                "duplicate positional argument name",
            ),
            (
                "fn handler(#[flag(short = 'x')] a: String, #[flag(short = 'x')] b: String) {}",
                "duplicate short option '-x'",
            ),
            (
                "fn handler(#[flag] verbose: bool, #[flag] verbose: bool) {}",
                "duplicate effective option name",
            ),
            (
                "fn handler(#[flag(default = \"x\")] verbose: bool) {}",
                "switch option cannot declare a default",
            ),
            (
                "fn handler(#[flag(conflicts = [\"verbose\"])] verbose: bool) {}",
                "option '--verbose' cannot conflict with itself",
            ),
            (
                "fn handler(#[args(x)] group: Group) {}",
                "use bare #[args] for an explicit argument group",
            ),
        ];
        for (source, expected) in cases {
            let err = collect_err(source);
            assert!(err.contains(expected), "{source}: {err}");
        }
    }

    #[test]
    fn collect_rejects_non_snake_case_flag_names() {
        let err = collect_err("fn handler(#[flag] Verbose: bool) {}");
        assert!(
            err.contains("use lowercase snake_case for the named option"),
            "{err}"
        );
    }
}
