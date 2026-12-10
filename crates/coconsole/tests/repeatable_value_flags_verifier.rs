//! Verifier regression probes for Stage 03.20 (repeatable value flags).

use coconsole::{
    __internal::{
        CommandError, CommandName, FlagInput, FlagMode, FlagRules, InputKind, ParseOutcome, Parser,
        PublicInput, SyncOutcome, Validation, execute_root,
    },
    Application, Commands, command,
};

macro_rules! runner {
    ($name:ident, $command:path) => {
        fn $name(args: &[&str]) -> Result<String, CommandError> {
            let app = Application::new("tool").root($command).unwrap();
            let outcome = execute_root(&app, None, args)?;
            let SyncOutcome::Returned(value) = outcome else {
                panic!("expected native handler result");
            };
            Ok(*value.downcast::<String>().unwrap())
        }
    };
}

#[command]
fn tags(#[flag(short = 't')] tags: Vec<String>) -> String {
    format!("tags={tags:?}")
}
runner!(run_tags, tags::COMMAND);

#[command]
fn nums(#[flag] nums: Vec<u32>) -> String {
    format!("nums={nums:?}")
}
runner!(run_nums, nums::COMMAND);

#[command]
fn bad_default(#[flag(default = "nope")] sizes: Vec<u32>) -> String {
    format!("sizes={sizes:?}")
}
runner!(run_bad_default, bad_default::COMMAND);

#[command]
fn helped(#[flag(help = "Pick tags")] tags: Vec<String>) -> String {
    format!("tags={tags:?}")
}

#[command]
fn plain(#[flag] name: String) -> String {
    format!("name={name}")
}
runner!(run_plain, plain::COMMAND);

#[command]
fn sub(#[flag] tags: Vec<String>) -> String {
    format!("sub tags={tags:?}")
}

fn sub_tree() -> coconsole::CommandSet {
    Commands::compose(|commands| commands.register(sub::COMMAND)).unwrap()
}

const fn global(
    name: &'static str,
    mode: FlagMode,
    required: bool,
    repeatable: bool,
) -> PublicInput<'static> {
    PublicInput::new(
        CommandName::new(name),
        InputKind::Flag {
            mode,
            short: None,
            aliases: &[],
            required,
            repeatable,
        },
        Validation::None,
    )
}

const TAG_REQUIRED: PublicInput<'static> = global("tag", FlagMode::Value, true, true);
const VERBOSE: PublicInput<'static> = global("verbose", FlagMode::Switch, false, true);
const TAG_DEFAULT: PublicInput<'static> = PublicInput::new(
    CommandName::new("tag"),
    InputKind::Flag {
        mode: FlagMode::Value,
        short: None,
        aliases: &[],
        required: false,
        repeatable: true,
    },
    Validation::None,
)
.with_flag_rules(FlagRules::new(Some("d"), &[], &[]));

#[test]
fn s1_occurrences_keep_order_duplicates_and_empty_values() {
    assert_eq!(
        run_tags(&["tool", "-t", "a", "--tags=b", "--tags", "c", "-t", "a"]).unwrap(),
        "tags=[\"a\", \"b\", \"c\", \"a\"]"
    );
    assert_eq!(run_tags(&["tool", "--tags", ""]).unwrap(), "tags=[\"\"]");
}

#[test]
fn s1_invalid_value_among_occurrences_is_a_usage_error() {
    let error = run_nums(&["tool", "--nums", "1", "--nums", "nope"]).unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert_eq!(error.message(), "invalid value for option '--nums'");
}

#[test]
fn s2_global_repeatable_default_is_replaced_across_levels() {
    let commands = sub_tree();
    let parser = Parser::nested("tool", &commands, &[TAG_DEFAULT]).unwrap();
    let ParseOutcome::Invoke(absent) = parser.parse(["tool", "sub"]).unwrap() else {
        panic!("expected invocation");
    };
    assert!(absent.option("tag").is_none());
    let ParseOutcome::Invoke(one) = parser.parse(["tool", "sub", "--tag", "b"]).unwrap() else {
        panic!("expected invocation");
    };
    assert!(matches!(one.option("tag"), Some(FlagInput::Value("b"))));
    let ParseOutcome::Invoke(both) = parser
        .parse(["tool", "--tag", "a", "sub", "--tag", "b"])
        .unwrap()
    else {
        panic!("expected invocation");
    };
    assert!(matches!(
        both.option("tag"),
        Some(FlagInput::Values(values)) if values == ["a", "b"]
    ));
}

#[test]
fn s2_required_repeatable_metadata_demands_an_occurrence() {
    let commands = sub_tree();
    let parser = Parser::nested("tool", &commands, &[TAG_REQUIRED]).unwrap();
    let error = parser.parse(["tool", "sub"]).unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert_eq!(error.message(), "missing option '--tag'");
    let ParseOutcome::Invoke(invocation) = parser
        .parse(["tool", "--tag", "a", "sub", "--tag", "b"])
        .unwrap()
    else {
        panic!("expected invocation");
    };
    assert!(matches!(
        invocation.option("tag"),
        Some(FlagInput::Values(values)) if values == ["a", "b"]
    ));
}

#[test]
fn s2_invalid_repeatable_default_is_a_general_error() {
    let error = run_bad_default(&["tool"]).unwrap_err();
    assert_eq!(error.exit_code(), 1);
    assert_eq!(error.message(), "invalid default for option '--sizes'");
}

#[test]
fn s3_declared_help_replaces_repeatable_note() {
    let app = Application::new("tool").root(helped::COMMAND).unwrap();
    let help = Parser::root(&app).unwrap().help(&[]).unwrap();
    assert!(help.contains("Pick tags"), "{help}");
    assert!(!help.contains("May be repeated"), "{help}");
}

#[test]
fn s3_repeatable_global_help_notes_repetition() {
    let commands = sub_tree();
    let parser = Parser::nested("tool", &commands, &[TAG_REQUIRED]).unwrap();
    let help = parser.help(&[]).unwrap();
    assert!(help.contains("may be repeated"), "{help}");
}

#[test]
fn s4_scalar_flag_repetition_stays_rejected() {
    let error = run_plain(&["tool", "--name", "a", "--name", "b"]).unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert!(
        error.message().contains("cannot be used multiple times"),
        "{}",
        error.message()
    );
}

#[test]
fn repeatable_switch_metadata_is_rejected() {
    let commands = sub_tree();
    let error = match Parser::nested("tool", &commands, &[VERBOSE]) {
        Err(error) => error,
        Ok(_) => panic!("expected repeatable switch rejection"),
    };
    assert_eq!(error.exit_code(), 1);
    assert_eq!(error.message(), "switch '--verbose' cannot be repeatable");
}
