use super::{
    CommandIdentity, CommandMetadata, CommandName, FlagMode, InputCollisionKind, InputKind,
    PublicInput, SchemaVersion, ShortFlag, Validation, first_input_collision,
};
use crate::command::CommandDeclaration;

const SCHEMA_V1: SchemaVersion = SchemaVersion::new(1);

#[test]
fn group_members_share_the_enclosing_cli_scope() {
    let direct = PublicInput::new(
        CommandName::new("jobs"),
        InputKind::Positional,
        Validation::None,
    );
    let members = [direct];
    let grouped = PublicInput::new(
        CommandName::new("options"),
        InputKind::Group { members: &members },
        Validation::None,
    );
    for inputs in [[direct, grouped], [grouped, direct], [grouped, grouped]] {
        let collision = first_input_collision(&inputs).expect("same effective CLI name");
        assert_eq!(collision.kind(), InputCollisionKind::DuplicateName);
        assert_eq!(collision.name(), "jobs");
        assert!(super::input_conflicts_with_previous(&inputs, 1));
    }
}

#[test]
fn identity_preserves_declared_and_effective_names_and_aliases() {
    let aliases = [CommandName::new("r")];
    let identity = CommandIdentity::new(
        CommandName::new("render-declaration"),
        CommandName::new("render"),
        &aliases,
    );

    assert_eq!(identity.declared_name().as_str(), "render-declaration");
    assert_eq!(identity.effective_name().as_str(), "render");
    assert_eq!(identity.aliases().len(), 1);
    assert_eq!(identity.aliases()[0].as_str(), "r");
}

#[test]
fn metadata_distinguishes_positions_named_flags_and_explicit_group() {
    const GROUP_MEMBERS: &[PublicInput<'static>] = &[PublicInput::new(
        CommandName::new("out"),
        InputKind::Flag {
            mode: FlagMode::Value,
            short: None,
            aliases: &[],
            required: true,
        },
        Validation::None,
    )];

    const INPUTS: &[PublicInput<'static>] = &[
        PublicInput::new(
            CommandName::new("name"),
            InputKind::Positional,
            Validation::None,
        ),
        PublicInput::new(
            CommandName::new("verbose"),
            InputKind::Flag {
                mode: FlagMode::Value,
                short: Some(ShortFlag::new('v').unwrap()),
                aliases: &[CommandName::new("loud")],
                required: true,
            },
            Validation::None,
        ),
        PublicInput::new(
            CommandName::new("output"),
            InputKind::Group {
                members: GROUP_MEMBERS,
            },
            Validation::CustomUnrepresentable,
        ),
    ];

    let metadata = CommandMetadata::new(
        CommandIdentity::new(CommandName::new("greet"), CommandName::new("greet"), &[]),
        SCHEMA_V1,
        INPUTS,
    );

    let names: Vec<&str> = metadata
        .inputs()
        .iter()
        .map(|i| i.name().as_str())
        .collect();
    assert_eq!(names, vec!["name", "verbose", "output"]);

    assert_eq!(metadata.inputs()[0].kind(), InputKind::Positional);

    match metadata.inputs()[1].kind() {
        InputKind::Flag { short, aliases, .. } => {
            assert_eq!(short.unwrap().get(), 'v');
            assert_eq!(aliases.len(), 1);
            assert_eq!(aliases[0].as_str(), "loud");
        }
        other => panic!("expected named flag, got {other:?}"),
    }

    match metadata.inputs()[2].kind() {
        InputKind::Group { members } => {
            assert_eq!(members.len(), 1);
            assert_eq!(members[0].name().as_str(), "out");
        }
        other => panic!("expected explicit group, got {other:?}"),
    }
}

#[test]
fn public_input_payload_contains_no_injected_types() {
    // The API only represents public CLI inputs (positional/flag/group).
    // There is no variant or field for injected parameters.
    const INPUTS: &[PublicInput<'static>] = &[
        PublicInput::new(
            CommandName::new("name"),
            InputKind::Positional,
            Validation::None,
        ),
        PublicInput::new(
            CommandName::new("verbose"),
            InputKind::Flag {
                mode: FlagMode::Value,
                short: Some(ShortFlag::new('v').unwrap()),
                aliases: &[],
                required: true,
            },
            Validation::None,
        ),
    ];

    let metadata = CommandMetadata::new(
        CommandIdentity::new(CommandName::new("cmd"), CommandName::new("cmd"), &[]),
        SCHEMA_V1,
        INPUTS,
    );

    assert!(metadata.inputs().iter().all(|input| matches!(
        input.kind(),
        InputKind::Positional | InputKind::Flag { .. } | InputKind::Group { .. }
    )));
}

#[test]
fn duplicate_names_are_rejected_without_shadowing() {
    const INPUTS: &[PublicInput<'static>] = &[
        PublicInput::new(
            CommandName::new("name"),
            InputKind::Positional,
            Validation::None,
        ),
        PublicInput::new(
            CommandName::new("name"),
            InputKind::Positional,
            Validation::None,
        ),
    ];

    let collision = first_input_collision(INPUTS).expect("collision");
    assert_eq!(collision.kind(), InputCollisionKind::DuplicateName);
    assert_eq!(collision.name(), "name");
}

#[test]
fn duplicate_short_flags_are_rejected_without_shadowing() {
    const INPUTS: &[PublicInput<'static>] = &[
        PublicInput::new(
            CommandName::new("verbose"),
            InputKind::Flag {
                mode: FlagMode::Value,
                short: Some(ShortFlag::new('v').unwrap()),
                aliases: &[],
                required: true,
            },
            Validation::None,
        ),
        PublicInput::new(
            CommandName::new("version"),
            InputKind::Flag {
                mode: FlagMode::Value,
                short: Some(ShortFlag::new('v').unwrap()),
                aliases: &[],
                required: true,
            },
            Validation::None,
        ),
    ];

    let collision = first_input_collision(INPUTS).expect("collision");
    assert_eq!(collision.kind(), InputCollisionKind::DuplicateShort);
}

#[test]
fn alias_name_collisions_are_rejected_without_shadowing() {
    const INPUTS: &[PublicInput<'static>] = &[
        PublicInput::new(
            CommandName::new("verbose"),
            InputKind::Flag {
                mode: FlagMode::Value,
                short: None,
                aliases: &[CommandName::new("name")],
                required: true,
            },
            Validation::None,
        ),
        PublicInput::new(
            CommandName::new("name"),
            InputKind::Positional,
            Validation::None,
        ),
    ];

    let collision = first_input_collision(INPUTS).expect("collision");
    assert_eq!(collision.kind(), InputCollisionKind::NameConflictsWithAlias);
    assert_eq!(collision.name(), "name");
}

#[test]
fn short_flag_rejects_non_single_character_cli_forms() {
    assert!(ShortFlag::new('v').is_some());
    assert!(ShortFlag::new('1').is_some());
    assert!(ShortFlag::new('-').is_none());
    assert!(ShortFlag::new(' ').is_none());
    assert!(ShortFlag::new('é').is_none());
}

#[test]
fn schema_version_is_independent_metadata() {
    let metadata = CommandMetadata::new(
        CommandIdentity::new(CommandName::new("a"), CommandName::new("a"), &[]),
        SchemaVersion::new(7),
        &[],
    );

    assert_eq!(metadata.schema_version().get(), 7);
}

#[test]
fn metadata_can_be_carried_as_command_declaration() {
    const INPUTS: &[PublicInput<'static>] = &[PublicInput::new(
        CommandName::new("tag"),
        InputKind::Flag {
            mode: FlagMode::Value,
            short: Some(match ShortFlag::new('t') {
                Some(value) => value,
                None => panic!("valid short"),
            }),
            aliases: &[],
            required: true,
        },
        Validation::CustomUnrepresentable,
    )];
    static META: CommandMetadata<'static> = CommandMetadata::new(
        CommandIdentity::new(
            CommandName::new("render-declaration"),
            CommandName::new("render"),
            &[CommandName::new("r")],
        ),
        SCHEMA_V1,
        INPUTS,
    );
    static DECLARATION: CommandDeclaration<CommandMetadata<'static>> =
        CommandDeclaration::new(META);

    assert_eq!(
        DECLARATION.meta().identity().declared_name().as_str(),
        "render-declaration"
    );
    assert_eq!(
        DECLARATION.meta().identity().effective_name().as_str(),
        "render"
    );
    assert_eq!(DECLARATION.meta().inputs()[0].name().as_str(), "tag");
    assert_eq!(
        DECLARATION.meta().inputs()[0].validation(),
        Validation::CustomUnrepresentable
    );
}

#[test]
fn public_input_help_text_is_optional_metadata() {
    const PLAIN: PublicInput<'static> = PublicInput::new(
        CommandName::new("name"),
        InputKind::Positional,
        Validation::None,
    );
    const DOCUMENTED: PublicInput<'static> = PLAIN.with_help("Name to greet");

    assert_eq!(PLAIN.help(), None);
    assert_eq!(DOCUMENTED.help(), Some("Name to greet"));
    assert_eq!(DOCUMENTED.name().as_str(), "name");
}
