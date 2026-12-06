//! Experimental Clap command tree, not a production grammar.

use clap::{Arg, ArgAction, ArgMatches, Command};
use std::collections::BTreeSet;

fn root() -> Command {
    Command::new("poc").arg(
        Arg::new("global-verbose")
            .long("verbose")
            .short('v')
            .global(true)
            .action(ArgAction::SetTrue),
    )
}

fn tree() -> Command {
    root()
        .subcommand(Command::new("inspect").alias("i"))
        .subcommand(
            Command::new("tools").alias("t").subcommand(
                Command::new("run")
                    .alias("i")
                    .arg(Arg::new("name").required(true)),
            ),
        )
}

/// Compare the same argv against one nested fixture.
pub fn parse_nested(argv: &[&str]) -> Result<ArgMatches, clap::Error> {
    tree().try_get_matches_from(argv)
}

#[derive(Clone, Copy)]
struct Flag<'a> {
    long: &'a str,
    short: Option<char>,
}

// Application pre-flight before constructing Clap, not a substitute for Clap
// validation. Independent sibling scopes do not participate in each other's sets.
fn check_flags(inherited: &[Flag<'_>], local: &[Flag<'_>]) -> Result<(), String> {
    let mut longs = BTreeSet::new();
    let mut shorts = BTreeSet::new();
    for flag in inherited.iter().chain(local) {
        if !longs.insert(flag.long) {
            return Err(format!("duplicate --{}", flag.long));
        }
        if let Some(short) = flag.short
            && !shorts.insert(short)
        {
            return Err(format!("duplicate -{short}"));
        }
    }
    Ok(())
}

fn check_names(names_and_aliases: &[(&str, &[&str])]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for (name, aliases) in names_and_aliases {
        for token in std::iter::once(name).chain(*aliases) {
            if !seen.insert(*token) {
                return Err(format!("duplicate command token {token}"));
            }
        }
    }
    Ok(())
}

/// Demonstrate pre-flight diagnostics for a two-level declaration.
pub fn rejected_collision() -> (Result<(), String>, Result<(), String>) {
    let global = Flag {
        long: "verbose",
        short: Some('v'),
    };
    let child = Flag {
        long: "version",
        short: Some('v'),
    };
    (
        check_flags(&[global], &[child]),
        check_names(&[("run", &["r"]), ("r", &[])]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::error::ErrorKind;

    #[test]
    fn root_mode_has_a_required_positional() {
        let m = root()
            .arg(Arg::new("item").required(true))
            .try_get_matches_from(["poc", "-v", "record"])
            .unwrap();
        assert!(m.get_flag("global-verbose"));
        assert_eq!(
            m.get_one::<String>("item").map(String::as_str),
            Some("record")
        );
    }

    #[test]
    fn globals_before_between_and_after_levels_are_visible_at_leaf() {
        for argv in [
            ["poc", "-v", "tools", "run", "job"],
            ["poc", "tools", "-v", "run", "job"],
            ["poc", "tools", "run", "job", "-v"],
        ] {
            let m = parse_nested(&argv).unwrap();
            let tools = m.subcommand_matches("tools").unwrap();
            let run = tools.subcommand_matches("run").unwrap();
            assert!(m.get_flag("global-verbose"));
            assert!(run.get_flag("global-verbose"));
            assert_eq!(
                run.get_one::<String>("name").map(String::as_str),
                Some("job")
            );
        }
    }

    #[test]
    fn identical_aliases_in_separate_scopes_resolve_to_canonical_names() {
        let root = parse_nested(&["poc", "i"]).unwrap();
        assert_eq!(root.subcommand_name(), Some("inspect"));
        let nested = parse_nested(&["poc", "t", "i", "job"]).unwrap();
        assert_eq!(nested.subcommand_name(), Some("tools"));
        assert_eq!(
            nested
                .subcommand_matches("tools")
                .unwrap()
                .subcommand_name(),
            Some("run")
        );
    }

    #[test]
    fn preflight_rejects_visible_collisions_not_distinct_scopes() {
        assert_eq!(
            rejected_collision(),
            (
                Err("duplicate -v".into()),
                Err("duplicate command token r".into())
            )
        );
        let global = Flag {
            long: "verbose",
            short: Some('v'),
        };
        assert_eq!(
            check_flags(
                &[global],
                &[Flag {
                    long: "verbose",
                    short: None
                }]
            ),
            Err("duplicate --verbose".into())
        );
        // The same alias is validated independently in two command scopes.
        assert!(check_names(&[("inspect", &["i"])]).is_ok());
        assert!(check_names(&[("run", &["i"])]).is_ok());
    }

    #[cfg(debug_assertions)]
    #[test]
    fn native_clap_debug_validation_panics_on_duplicate_long() {
        let malformed = root().arg(
            Arg::new("collision")
                .long("verbose")
                .action(ArgAction::SetTrue),
        );
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| malformed.debug_assert()))
                .is_err()
        );
    }

    #[test]
    fn allowing_subcommands_to_negate_root_requirement_changes_the_grammar() {
        let mixed = || {
            root()
                .arg(Arg::new("item").required(true))
                .subcommand(Command::new("run"))
        };
        let default_result = mixed().try_get_matches_from(["poc", "run"]);
        assert_eq!(
            default_result.unwrap_err().kind(),
            ErrorKind::MissingRequiredArgument
        );
        let enabled = mixed().subcommand_negates_reqs(true);
        let as_subcommand = enabled
            .clone()
            .try_get_matches_from(["poc", "run"])
            .unwrap();
        let as_positional = enabled.try_get_matches_from(["poc", "record"]).unwrap();
        assert_eq!(as_subcommand.subcommand_name(), Some("run"));
        assert_eq!(
            as_positional.get_one::<String>("item").map(String::as_str),
            Some("record")
        );
    }
}
