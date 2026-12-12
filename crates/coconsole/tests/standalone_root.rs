//! Parser-neutral fixture: the executable has one handler and no console.rs.

mod common;
use crate::common::{CommandError, CommandMetadata, InputKind, root_descriptor};
use coconsole::{Application, command};

#[command]
fn sum_values(#[arg] left: i32, #[arg] right: i32) -> String {
    (i64::from(left) + i64::from(right)).to_string()
}

fn usage(name: &str, metadata: &CommandMetadata<'_>) -> String {
    let mut usage = format!("Usage: {name}");
    for input in metadata.inputs() {
        if input.kind() == InputKind::Positional {
            usage.push_str(&format!(" <{}>", input.name().as_str()));
        }
    }
    usage
}

fn fixture(argv: &[&str]) -> Result<String, CommandError> {
    let root = Application::new("sum").root(sum_values::COMMAND).unwrap();
    let descriptor = root_descriptor(&root);
    let command = descriptor.__typed();
    let usage = usage(root.name(), command.declaration().meta());

    // Fixture only: normalized positional input and help, not production parsing.
    if argv == ["--help"] {
        return Ok(usage);
    }
    let (left, right) = descriptor
        .__parse_positionals(argv.iter().copied())
        .map_err(|error| CommandError::invalid_usage(format!("{error}\n{usage}")))?;
    Ok((command.invoker().handler())(left, right).to_string())
}

#[test]
fn binds_typed_arguments_at_the_root() {
    // The first token is data, not a subcommand or a prefix naming the handler.
    assert_eq!(fixture(&["2", "40"]).unwrap(), "42");
    assert_eq!(fixture(&["-5", "3"]).unwrap(), "-2");
    assert_eq!(sum_values(2, 40), "42");
}

#[test]
fn renders_root_help_without_requiring_data() {
    // The invocation path uses the executable identity and generated input names.
    assert_eq!(fixture(&["--help"]).unwrap(), "Usage: sum <left> <right>");
}

#[test]
fn reports_invalid_root_input_with_usage() {
    // Omitted, malformed, excess, and synthetic-subcommand tokens are not valid.
    for (argv, expected) in [
        (&["2"][..], "missing positional argument 'right'"),
        (
            &["2", "bad"][..],
            "invalid value for positional argument 'right'",
        ),
        (&["2", "40", "1"][..], "too many positional arguments"),
        (
            &["sum-values", "2", "40"][..],
            "invalid value for positional argument 'left'",
        ),
    ] {
        let e = fixture(argv).unwrap_err();
        assert_eq!(e.exit_code(), 2);
        assert!(e.message().contains(expected), "{e}");
        assert!(e.message().contains("Usage: sum <left> <right>"), "{e}");
    }
}
