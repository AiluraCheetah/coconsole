//! Verifies display fast paths, reservations and advertised capabilities.

mod common;
use crate::common::{
    CommandName, FlagMode, InputKind, ParseOutcome, Parser, PublicInput, ShortFlag, Validation,
};
use coconsole::{Application, Commands, command};

struct Storage;

#[command]
fn execute(#[arg] target: String, storage: Storage) {
    let _ = (target, storage);
    panic!("display must never invoke a handler");
}

#[command]
fn version(#[flag(short = 'V')] version: bool) {
    assert!(version);
}

#[command]
fn help() {}

#[command]
fn literal_names(#[arg] help: String, #[arg] version: String) {
    let _ = (help, version);
}

fn display(output: ParseOutcome) -> String {
    match output {
        ParseOutcome::Help(text) | ParseOutcome::Version(text) => text,
        ParseOutcome::Invoke(_) => panic!("display request produced invocation input"),
    }
}

#[test]
fn standalone_display_bypasses_required_inputs_and_keeps_no_subcommands() {
    // Neither normalized invocation input nor a business service is needed.
    let app = Application::new("app").root(execute::COMMAND).unwrap();
    let parser = Parser::root(&app).unwrap().with_version("2.4.1");
    for option in ["--help", "-h"] {
        let output = parser.parse(["app", option]).unwrap();
        assert!(matches!(output, ParseOutcome::Help(_)));
        let text = display(output);
        assert!(text.contains("Usage: app"));
        assert!(text.contains("<target>"));
        assert!(!text.contains("storage"));
    }
    for option in ["--version", "-V"] {
        let output = parser.parse(["app", option]).unwrap();
        assert!(matches!(output, ParseOutcome::Version(_)));
        assert_eq!(display(output).trim(), "app 2.4.1");
    }
    assert!(matches!(
        parser.parse(["app", "help"]),
        Ok(ParseOutcome::Invoke(_))
    ));
}

#[test]
fn nested_help_flag_and_subcommand_select_scope_while_version_stays_at_root() {
    // A custom command named version and its local -V are not root built-ins.
    let commands = Commands::compose(|commands| {
        commands.register(version::COMMAND);
        commands.group("project", |commands| commands.register(execute::COMMAND));
    })
    .unwrap();
    let parser = Parser::nested("app", &commands, &[])
        .unwrap()
        .with_version("2.4.1");
    for args in [
        &["app", "help", "project", "execute"][..],
        &["app", "project", "help", "execute"][..],
        &["app", "project", "execute", "--help"][..],
    ] {
        let output = parser.parse(args).unwrap();
        assert!(matches!(output, ParseOutcome::Help(_)));
        let text = display(output);
        assert!(text.contains("app project execute"), "{text}");
        assert!(text.contains("<target>"));
        assert!(!text.contains("--version"));
    }
    assert!(matches!(
        parser.parse(["app", "-V"]),
        Ok(ParseOutcome::Version(_))
    ));
    assert!(matches!(
        parser.parse(["app", "version", "-V"]),
        Ok(ParseOutcome::Invoke(_))
    ));
    assert_eq!(
        parser
            .parse(["app", "project", "execute", "-V"])
            .unwrap_err()
            .exit_code(),
        2
    );
}

#[test]
fn reserved_spellings_fail_preflight_in_the_scope_that_owns_them() {
    // The reserved subcommand is hierarchical; a global cannot shadow a
    // built-in through either its spelling or a secondary alias.
    let commands =
        Commands::compose(|commands| commands.group("project", |c| c.register(help::COMMAND)))
            .unwrap();
    let Err(error) = Parser::nested("app", &commands, &[]) else {
        panic!("help was silently shadowed");
    };
    assert!(error.message().contains("reserved subcommand 'help'"));

    const COLLISIONS: &[PublicInput<'static>] = &[
        PublicInput::new(
            CommandName::new("assist"),
            InputKind::Flag {
                mode: FlagMode::Switch,
                repeatable: false,
                short: None,
                aliases: &[CommandName::new("help")],
                required: false,
            },
            Validation::None,
        ),
        PublicInput::new(
            CommandName::new("verbose"),
            InputKind::Flag {
                mode: FlagMode::Switch,
                repeatable: false,
                short: ShortFlag::new('V'),
                aliases: &[],
                required: false,
            },
            Validation::None,
        ),
    ];
    let commands = Commands::compose(|commands| commands.register(execute::COMMAND)).unwrap();
    for entry in COLLISIONS {
        let Err(error) = Parser::nested("app", &commands, core::slice::from_ref(entry)) else {
            panic!("a global option shadowed a built-in");
        };
        assert!(error.message().contains("reserved option"));
    }
}

#[test]
fn positional_names_and_repeated_version_configuration_do_not_conflict() {
    // Reserved switches are not positional IDs; replacing version metadata
    // does not insert a second Clap argument.
    let root = Application::new("app")
        .root(literal_names::COMMAND)
        .unwrap();
    let parser = Parser::root(&root)
        .unwrap()
        .with_version("1")
        .with_version("2");
    assert_eq!(
        display(parser.parse(["app", "-V"]).unwrap()).trim(),
        "app 2"
    );
    assert!(matches!(
        parser.parse(["app", "help", "version"]),
        Ok(ParseOutcome::Invoke(_)),
    ));
    let root = Application::new("app").root(version::COMMAND).unwrap();
    let Err(error) = Parser::root(&root) else {
        panic!("root declared the reserved --version spelling");
    };
    assert!(error.message().contains("reserved option '--version'"));
}

#[test]
fn json_and_other_unimplemented_capabilities_are_not_advertised() {
    // `--quiet`/`--non-interactive` are never installed. `--json` is
    // the framework-reserved machine flag (#20): advertised and
    // parsed only with the `json` feature; without it, it is an
    // ordinary unknown argument.
    let app = Application::new("app").root(execute::COMMAND).unwrap();
    let parser = Parser::root(&app).unwrap();
    let text = display(parser.parse(["app", "--help"]).unwrap());
    for option in ["--quiet", "--non-interactive"] {
        assert!(!text.contains(option));
        assert_eq!(parser.parse(["app", option]).unwrap_err().exit_code(), 2);
    }
    #[cfg(feature = "json")]
    {
        assert!(text.contains("--json"), "{text}");
        let outcome = parser.parse(["app", "--json", "target"]).unwrap();
        let ParseOutcome::Invoke(invocation) = outcome else {
            panic!("--json must parse as the reserved machine flag");
        };
        assert!(invocation.json_present());
        assert!(invocation.option("json").is_none());
    }
    #[cfg(not(feature = "json"))]
    {
        assert!(!text.contains("--json"), "{text}");
        assert_eq!(parser.parse(["app", "--json"]).unwrap_err().exit_code(), 2);
    }
}
