//! Parser-neutral fixture: one metadata view feeds option lookup and help.

use coconsole::{
    __internal::{
        CommandIdentity, CommandMetadata, CommandName, FlagMode, InputKind, ProjectedOptions,
        PublicInput, SchemaVersion, ShortFlag, Validation, generated_command,
        project_global_options,
    },
    CommandSet, Commands, RegistrationError, command,
};

const fn option(
    name: &'static str,
    short: Option<char>,
    aliases: &'static [CommandName<'static>],
) -> PublicInput<'static> {
    PublicInput::new(
        CommandName::new(name),
        InputKind::Flag {
            mode: FlagMode::Switch,
            repeatable: false,
            short: match short {
                Some(c) => ShortFlag::new(c),
                None => None,
            },
            aliases,
            required: false,
        },
        Validation::None,
    )
}

const GLOBALS: &[PublicInput<'static>] =
    &[option("verbose", Some('v'), &[CommandName::new("chatty")])];

#[command]
fn build(#[flag(short = 'r')] release: bool) {
    assert!(release);
}
#[command]
fn inspect() {}

fn tree() -> CommandSet {
    Commands::compose(|commands| {
        commands.group("project", |commands| {
            commands.group("ci", |commands| commands.register(build::COMMAND));
            commands.register(inspect::COMMAND);
        });
    })
    .unwrap()
}

fn matches(input: &PublicInput<'_>, token: &str) -> bool {
    let InputKind::Flag { short, aliases, .. } = input.kind() else {
        return false;
    };
    if let Some(long) = token.strip_prefix("--") {
        return long == input.name().as_str() || aliases.iter().any(|a| a.as_str() == long);
    }
    token
        .strip_prefix('-')
        .is_some_and(|s| short.is_some_and(|flag| s.starts_with(flag.get()) && s.len() == 1))
}

fn fixture<'a>(view: &ProjectedOptions<'a>, argv: &[&str]) -> Result<Vec<&'a str>, &'static str> {
    // This fixture models only route tokens and single-occurrence Boolean options.
    // It does not select a repetition policy, a production parser or option grammar.
    let path: Vec<_> = argv
        .iter()
        .copied()
        .filter(|s| !s.starts_with('-'))
        .collect();
    let effective = view.for_path(&path).ok_or("unknown route")?;
    let effective: Vec<_> = effective.collect();
    let leaf = argv
        .iter()
        .rposition(|s| !s.starts_with('-'))
        .ok_or("missing route")?;
    argv.iter()
        .enumerate()
        .filter(|(_, s)| s.starts_with('-'))
        .map(|(index, token)| {
            if index < leaf {
                view.globals().iter().find(|input| matches(input, token))
            } else {
                effective
                    .iter()
                    .copied()
                    .find(|input| matches(input, token))
            }
            .map(|input| input.name().as_str())
            .ok_or("option not visible in this scope")
        })
        .collect()
}

#[test]
fn global_long_short_and_alias_resolve_to_the_same_canonical_option() {
    // Exercise placement at root, between nested groups and after the leaf.
    let commands = tree();
    let view = project_global_options(&commands, GLOBALS).unwrap();
    for argv in [
        ["--verbose", "project", "ci", "build"],
        ["project", "--verbose", "ci", "build"],
        ["project", "ci", "build", "--verbose"],
        ["project", "ci", "build", "-v"],
        ["project", "ci", "build", "--chatty"],
    ] {
        assert_eq!(fixture(&view, &argv), Ok(vec!["verbose"]));
    }
}

#[test]
fn local_is_visible_only_at_its_leaf_and_help_uses_the_same_metadata() {
    // Seen in build help, not at an ancestor or on a sibling leaf.
    let commands = tree();
    let view = project_global_options(&commands, GLOBALS).unwrap();
    let build = ["project", "ci", "build"];
    let help_spellings = view
        .for_path(&build)
        .unwrap()
        .map(|input| format!("--{}", input.name().as_str()))
        .collect::<Vec<_>>();
    assert_eq!(help_spellings, ["--verbose", "--release"]);
    assert_eq!(
        fixture(&view, &["project", "ci", "build", "-r"]),
        Ok(vec!["release"])
    );
    for argv in [
        &["--release", "project", "ci", "build"][..],
        &["project", "-r", "ci", "build"][..],
        &["project", "inspect", "--release"][..],
    ] {
        assert_eq!(
            fixture(&view, argv),
            Err("option not visible in this scope")
        );
    }
}

#[test]
fn rejects_global_local_long_short_and_alias_collisions_before_lookup() {
    // Each global is individually valid, but one unseen nested leaf is not.
    const RELEASE_ALIAS: &[CommandName<'static>] = &[CommandName::new("release")];
    let commands = tree();
    for globals in [
        &[option("release", None, &[])][..],
        &[option("output", Some('r'), &[])][..],
        &[option("output", None, RELEASE_ALIAS)][..],
    ] {
        let Err(error) = project_global_options(&commands, globals) else {
            panic!("published a projection with an inherited collision");
        };
        assert!(
            error
                .to_string()
                .contains("group 'project': group 'ci': command 'build'")
        );
        assert!(error.to_string().contains("conflicts with a global option"));
    }
}

#[test]
fn inherited_alias_checks_include_grouped_local_options() {
    // Technical descriptor supplies alias metadata not yet exposed by macro syntax.
    const MEMBER: PublicInput<'static> = option("report", None, &[CommandName::new("verbose")]);
    const GROUP: PublicInput<'static> = PublicInput::new(
        CommandName::new("format"),
        InputKind::Group { members: &[MEMBER] },
        Validation::None,
    );
    let commands = Commands::compose(|commands| {
        commands.register(generated_command(
            (),
            |_| {
                let name = CommandName::new("inspect");
                CommandMetadata::new(
                    CommandIdentity::new(name, name, &[]),
                    SchemaVersion::new(1),
                    &[GROUP],
                )
            },
            None,
            None,
        ));
    })
    .unwrap();
    assert!(matches!(
        project_global_options(&commands, GLOBALS),
        Err(RegistrationError::GlobalOptionCollision { command: Some("inspect"), input })
        if input == "verbose"
    ));
}

#[test]
fn checks_global_declarations_even_when_no_leaf_is_selected() {
    // Declared globals cannot share spellings or include a positional.
    let commands = Commands::compose(|_| {}).unwrap();
    let duplicate = [
        option("verbose", Some('v'), &[]),
        option("verify", Some('v'), &[]),
    ];
    let positional = [PublicInput::new(
        CommandName::new("target"),
        InputKind::Positional,
        Validation::None,
    )];
    assert!(matches!(
        project_global_options(&commands, &duplicate),
        Err(RegistrationError::GlobalOptionCollision { command: None, .. })
    ));
    assert!(matches!(
        project_global_options(&commands, &positional),
        Err(RegistrationError::GlobalOptionNotNamed { input }) if input == "target"
    ));
}
