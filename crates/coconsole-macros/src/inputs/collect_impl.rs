//! Input classification extracted from `inputs` to keep that module
//! under the code-analysis size and complexity gates.

use std::collections::HashSet;

use syn::{LitStr, Meta, Result};

use super::{FlagSpellings, Input, Kind, flag_spellings, is_bool, valid_long_flag};
use crate::{signature, support};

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
        let (spelling, kind, duplicate) = match parameter.source {
            signature::Source::Positional => {
                if !matches!(marker.meta, Meta::Path(_)) {
                    return Err(support::unsupported(
                        marker,
                        "use bare #[arg] for a required positional",
                    ));
                }
                (
                    declared.to_owned(),
                    Kind::Positional,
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
                (declared.to_owned(), Kind::Group, "")
            }
            signature::Source::Injected | signature::Source::Globals => continue,
        };
        if !matches!(kind, Kind::Group) && !names.insert(spelling.clone()) {
            return Err(support::unsupported(parameter.name, duplicate));
        }
        inputs.push(Input {
            name: LitStr::new(&spelling, parameter.name.span()),
            ty: parameter.ty,
            kind,
        });
    }
    Ok(inputs)
}
