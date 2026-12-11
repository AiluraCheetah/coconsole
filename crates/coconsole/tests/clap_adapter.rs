//! Production Clap translation exercised without runtime or terminal I/O.

use coconsole::{
    __internal::{
        CommandName, FlagInput, FlagMode, FlagRules, InputKind, Invocation, ParseOutcome, Parser,
        PublicInput, ShortFlag, Validation,
    },
    Application, Args, Commands, command,
};

fn invocation(outcome: ParseOutcome) -> Invocation {
    let ParseOutcome::Invoke(input) = outcome else {
        panic!("expected invocation, got {outcome:?}");
    };
    input
}

#[command]
fn calculate(#[arg] value: u16, #[flag(short = 'j')] jobs: u16) -> String {
    (u32::from(value) * u32::from(jobs)).to_string()
}

#[derive(Args)]
struct BuildInputs {
    #[arg]
    target: String,
    #[flag(short = 'r')]
    release: bool,
}

#[command]
fn build(#[args] inputs: BuildInputs) {
    assert!(!inputs.target.is_empty());
    assert!(inputs.release);
}

#[command]
fn greet(
    #[arg(help = "Name to greet")] name: String,
    #[flag(short = 's', help = "Shout the greeting")] shout: bool,
    #[flag] quiet: bool,
) -> String {
    let _ = quiet;
    if shout {
        format!("HELLO {name}")
    } else {
        format!("Hello {name}")
    }
}

fn tree() -> coconsole::CommandSet {
    Commands::compose(|commands| {
        commands.group("project", |commands| {
            commands.group("ci", |commands| commands.register(build::COMMAND));
        })
    })
    .unwrap()
}

const fn option(
    name: &'static str,
    mode: FlagMode,
    short: Option<ShortFlag>,
    aliases: &'static [CommandName<'static>],
) -> PublicInput<'static> {
    PublicInput::new(
        CommandName::new(name),
        InputKind::Flag {
            mode,
            short,
            aliases,
            required: matches!(mode, FlagMode::Value),
            repeatable: false,
        },
        Validation::None,
    )
}

const PROFILE: PublicInput<'static> = option(
    "profile",
    FlagMode::Value,
    ShortFlag::new('p'),
    &[CommandName::new("environment")],
)
.with_flag_rules(FlagRules::new(Some("dev"), &[], &[]));
const PUBLISH: PublicInput<'static> = option("publish", FlagMode::Switch, None, &[])
    .with_flag_rules(FlagRules::new(None, &[CommandName::new("profile")], &[]));
const GLOBALS: &[PublicInput<'static>] = &[PROFILE, PUBLISH];

#[test]
fn standalone_help_and_results_use_declared_inputs() {
    // Help and parsing use the executable identity, not a synthetic handler subcommand.
    let root = Application::new("scale").root(calculate::COMMAND).unwrap();
    let parser = Parser::root(&root).unwrap();
    let help = parser.help(&[]).unwrap();
    assert!(help.contains("Usage: scale"));
    assert!(help.contains("--jobs"));
    assert!(help.contains("<value>"));
    assert!(!help.contains("calculate"));

    let inputs = invocation(parser.parse(["scale", "-j", "3", "14"]).unwrap());
    assert!(inputs.path().is_empty());
    let (value,) = calculate::COMMAND
        .__parse_positionals(inputs.positionals())
        .unwrap();
    let (jobs,) = calculate::COMMAND
        .__parse_flags(|name| inputs.option(name))
        .unwrap();
    assert_eq!(calculate(value, jobs), "42");

    // A malformed CLI produces usage, before a caller can invoke a handler.
    let error = parser.parse(["scale", "14", "--unknown"]).unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert!(error.message().contains("--unknown"));
}

#[test]
fn nested_help_and_grouped_binding_agree_with_effective_metadata() {
    // Project the globals at every node and group leaves at the declared handler.
    let parser = Parser::nested("app", &tree(), GLOBALS).unwrap();
    let root_help = parser.help(&[]).unwrap();
    assert!(root_help.contains("--profile"));
    assert!(!root_help.contains("--release"));
    let leaf_help = parser.help(&["project", "ci", "build"]).unwrap();
    for text in ["app project ci build", "--profile", "--release", "<target>"] {
        assert!(leaf_help.contains(text), "{leaf_help}");
    }

    let argv = invocation(
        parser
            .parse([
                "app",
                "project",
                "ci",
                "build",
                "test",
                "-r",
                "--profile",
                "qa",
            ])
            .unwrap(),
    );
    assert_eq!(argv.path(), ["project", "ci", "build"]);
    assert!(matches!(
        argv.option("profile"),
        Some(FlagInput::Value("qa"))
    ));
    let (inputs,) = build::COMMAND
        .__parse_inputs(argv.positionals(), |name| argv.option(name))
        .unwrap();
    assert_eq!(inputs.target, "test");
    assert!(inputs.release);
    assert!(
        parser
            .parse(["app", "--release", "project", "ci", "build", "test"])
            .is_err()
    );
}

#[test]
fn global_placement_and_aliases_preserve_exactly_one_explicit_occurrence() {
    // Every supported placement and spelling normalizes to the same value.
    let parser = Parser::nested("app", &tree(), GLOBALS).unwrap();
    for args in [
        [
            "app",
            "--profile",
            "qa",
            "project",
            "ci",
            "build",
            "test",
            "--publish",
        ],
        [
            "app",
            "project",
            "-p",
            "qa",
            "ci",
            "build",
            "test",
            "--publish",
        ],
        [
            "app",
            "project",
            "ci",
            "build",
            "test",
            "--environment",
            "qa",
            "--publish",
        ],
    ] {
        let input = invocation(parser.parse(args).unwrap());
        assert!(matches!(
            input.option("profile"),
            Some(FlagInput::Value("qa"))
        ));
        assert!(matches!(input.option("publish"), Some(FlagInput::Present)));
    }
    // A default is not an explicit occurrence and cannot fulfill a requirement.
    let input = invocation(
        parser
            .parse(["app", "project", "ci", "build", "test"])
            .unwrap(),
    );
    assert!(input.option("profile").is_none());
    let error = parser
        .parse(["app", "--publish", "project", "ci", "build", "test"])
        .unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert!(error.message().contains("requires '--profile'"));
}

#[test]
fn rejects_global_repetition_across_levels_and_at_the_same_level() {
    // Clap propagation across subcommands does not discard the earlier occurrence.
    let parser = Parser::nested("app", &tree(), GLOBALS).unwrap();
    for args in [
        &[
            "app",
            "--profile=qa",
            "project",
            "ci",
            "build",
            "test",
            "-p",
            "prod",
        ][..],
        &[
            "app",
            "project",
            "-p",
            "qa",
            "ci",
            "build",
            "test",
            "--environment",
            "prod",
        ][..],
        &[
            "app",
            "project",
            "ci",
            "build",
            "test",
            "--profile=qa",
            "--profile=prod",
        ][..],
        &[
            "app",
            "--profile=qa",
            "--publish",
            "project",
            "ci",
            "build",
            "test",
            "--publish",
        ][..],
    ] {
        let error = parser.parse(args).unwrap_err();
        assert_eq!(error.exit_code(), 2);
        assert!(
            error.message().contains("once") || error.message().contains("multiple times"),
            "{error}"
        );
    }
}

#[test]
fn rejects_invalid_metadata_before_clap_builds_any_scope() {
    // A collision occurs inside a derived group; an invalid token and a bad
    // constraint target must also fail preflight rather than panic in Clap.
    const COLLISION: &[PublicInput<'static>] =
        &[option("global", FlagMode::Switch, ShortFlag::new('r'), &[])];
    const INVALID: &[PublicInput<'static>] = &[option("two words", FlagMode::Switch, None, &[])];
    const RULE: &[PublicInput<'static>] = &[option("publish", FlagMode::Switch, None, &[])
        .with_flag_rules(FlagRules::new(None, &[CommandName::new("missing")], &[]))];
    for (globals, message) in [
        (COLLISION, "conflicts with a global option"),
        (INVALID, "invalid CLI spelling"),
        (RULE, "invalid constraint target"),
    ] {
        let Err(error) = Parser::nested("app", &tree(), globals) else {
            panic!("invalid builder was accepted");
        };
        assert_eq!(error.exit_code(), 1);
        assert!(error.message().contains(message), "{error}");
    }
}

#[test]
fn declared_help_text_renders_for_positional_and_flag() {
    let root = Application::new("tool").root(greet::COMMAND).unwrap();
    let parser = Parser::root(&root).unwrap();
    let help = parser.help(&[]).unwrap();
    for text in ["<name>", "Name to greet", "--shout", "Shout the greeting"] {
        assert!(help.contains(text), "{help}");
    }

    // Declared help is metadata: arguments without it carry none.
    let declaration = greet::COMMAND.__typed();
    let inputs = declaration.declaration().meta().inputs();
    let declared: Vec<Option<&str>> = inputs.iter().map(|input| input.help()).collect();
    assert_eq!(
        declared,
        [Some("Name to greet"), Some("Shout the greeting"), None]
    );

    // Binding is unchanged by the extra metadata.
    let inputs = invocation(parser.parse(["tool", "-s", "Ada"]).unwrap());
    let (name,) = greet::COMMAND
        .__parse_positionals(inputs.positionals())
        .unwrap();
    let (shout, quiet) = greet::COMMAND
        .__parse_flags(|name| inputs.option(name))
        .unwrap();
    assert_eq!(greet(name, shout, quiet), "HELLO Ada");
}

#[test]
fn declared_help_text_takes_precedence_over_synthesized_global_note() {
    const TOKEN: PublicInput<'static> =
        option("token", FlagMode::Value, None, &[]).with_help("Access token");
    let parser = Parser::nested("app", &tree(), &[TOKEN]).unwrap();
    let leaf_help = parser.help(&["project", "ci", "build"]).unwrap();
    assert!(leaf_help.contains("--token"), "{leaf_help}");
    assert!(leaf_help.contains("Access token"), "{leaf_help}");
    assert!(
        !leaf_help.contains("Required when invoking a command"),
        "{leaf_help}"
    );
}
