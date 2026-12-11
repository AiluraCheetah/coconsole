use super::{
    CommandIdentity, CommandMetadata, CommandName, FlagMode, FlagRules, InputCollisionKind,
    InputKind, PublicInput, SchemaVersion, ShortFlag, Validation, first_inherited_input_collision,
    first_input_collision, validate_command_identities, validate_command_spellings,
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
            repeatable: false,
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
                repeatable: false,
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
                repeatable: false,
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
                repeatable: false,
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
                repeatable: false,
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
                repeatable: false,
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
            repeatable: false,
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

fn pos_input(name: &str) -> PublicInput<'_> {
    PublicInput::new(
        CommandName::new(name),
        InputKind::Positional,
        Validation::None,
    )
}

fn flag_input<'a>(name: &'a str, aliases: &'a [CommandName<'a>]) -> PublicInput<'a> {
    PublicInput::new(
        CommandName::new(name),
        InputKind::Flag {
            mode: FlagMode::Value,
            repeatable: false,
            short: None,
            aliases,
            required: true,
        },
        Validation::None,
    )
}

#[test]
fn cli_token_classification_covers_empty_dash_and_whitespace() {
    for (value, expected) in [
        ("build", true),
        ("a-b", true),
        ("v1", true),
        ("", false),
        ("-", false),
        ("-x", false),
        ("--long", false),
        ("a b", false),
        ("a\tb", false),
        ("a\u{7}b", false),
        (" leading", false),
    ] {
        assert_eq!(
            CommandName::new(value).is_cli_token(),
            expected,
            "{value:?}"
        );
    }
}

#[test]
fn command_name_as_ref_returns_the_full_spelling() {
    let name = CommandName::new("render");
    assert_eq!(<CommandName<'_> as AsRef<str>>::as_ref(&name), "render");
    assert_eq!(name.as_str(), "render");
}

#[test]
fn identity_matches_effective_name_and_aliases_only() {
    let aliases = [CommandName::new("ship"), CommandName::new("release")];
    let identity = CommandIdentity::new(
        CommandName::new("deploy-project"),
        CommandName::new("deploy"),
        &aliases,
    );

    assert!(identity.matches("deploy"));
    assert!(identity.matches("ship"));
    assert!(identity.matches("release"));
    assert!(!identity.matches("deploy-project"));
    assert!(!identity.matches("shipx"));
    assert!(!identity.matches(""));
}

#[test]
fn validate_identities_rejects_self_and_cross_identity_collisions() {
    let dup_aliases = [CommandName::new("ship"), CommandName::new("ship")];
    let self_colliding = CommandIdentity::new(
        CommandName::new("deploy"),
        CommandName::new("deploy"),
        &dup_aliases,
    );
    let err = validate_command_identities(std::iter::once(&self_colliding))
        .expect_err("duplicate alias within one identity");
    assert_eq!(err.spelling.as_str(), "ship");
    assert_eq!(err.first.as_str(), "deploy");
    assert_eq!(err.second.as_str(), "deploy");

    let aliases = [CommandName::new("ship")];
    let first = CommandIdentity::new(
        CommandName::new("deploy-src"),
        CommandName::new("deploy"),
        &aliases,
    );
    let second = CommandIdentity::new(CommandName::new("ship-src"), CommandName::new("ship"), &[]);
    let err = validate_command_identities([&first, &second].iter().copied())
        .expect_err("alias of first collides with effective name of second");
    assert_eq!(err.spelling.as_str(), "ship");
    assert_eq!(err.first.as_str(), "deploy-src");
    assert_eq!(err.second.as_str(), "ship-src");

    let a = CommandIdentity::new(CommandName::new("build"), CommandName::new("build"), &[]);
    let b = CommandIdentity::new(CommandName::new("test"), CommandName::new("test"), &[]);
    assert!(validate_command_identities([&a, &b].iter().copied()).is_ok());
}

#[test]
fn validate_command_spellings_rejects_duplicate_effective_names() {
    let meta = |declared: &'static str, effective: &'static str| {
        CommandMetadata::new(
            CommandIdentity::new(CommandName::new(declared), CommandName::new(effective), &[]),
            SCHEMA_V1,
            &[],
        )
    };
    let first = meta("deploy-src", "deploy");
    let second = meta("ship-src", "deploy");
    let err = validate_command_spellings(&[first, second]).expect_err("duplicate effective name");
    assert_eq!(err.spelling.as_str(), "deploy");
    assert_eq!(err.first.as_str(), "deploy-src");
    assert_eq!(err.second.as_str(), "ship-src");

    let a = meta("build", "build");
    let b = meta("test", "test");
    assert!(validate_command_spellings(&[a, b]).is_ok());
}

#[test]
fn flag_rules_default_and_input_attachment_are_exact() {
    let rules = FlagRules::new(Some("4"), &[], &[]);
    assert_eq!(rules.default_value(), Some("4"));
    assert_eq!(FlagRules::new(None, &[], &[]).default_value(), None);

    let plain = flag_input("count", &[]);
    assert_eq!(plain.flag_rules(), None);
    assert_eq!(plain.with_flag_rules(rules).flag_rules(), Some(rules));
}

#[test]
fn group_internal_collision_is_reported() {
    let members = [pos_input("x"), pos_input("x")];
    let grouped = PublicInput::new(
        CommandName::new("options"),
        InputKind::Group { members: &members },
        Validation::None,
    );

    let inputs = [grouped];
    let collision = first_input_collision(&inputs).expect("group-internal duplicate");
    assert_eq!(collision.kind(), InputCollisionKind::DuplicateName);
    assert_eq!(collision.name(), "x");
}

#[test]
fn inherited_collision_covers_alias_and_direct_name() {
    let local = [pos_input("name")];
    let name_alias = [CommandName::new("name")];
    let inherited = [flag_input("verbose", &name_alias)];
    let collision = first_inherited_input_collision(&local, &inherited).expect("alias collision");
    assert_eq!(collision.kind(), InputCollisionKind::NameConflictsWithAlias);
    assert_eq!(collision.name(), "name");

    let local = [flag_input("mode", &[])];
    let inherited = [flag_input("mode", &[])];
    let collision = first_inherited_input_collision(&local, &inherited).expect("direct duplicate");
    assert_eq!(collision.kind(), InputCollisionKind::DuplicateName);

    let local = [pos_input("a")];
    let inherited = [pos_input("b")];
    assert_eq!(first_inherited_input_collision(&local, &inherited), None);
}

#[test]
fn input_conflicts_with_previous_respects_bounds_and_earlier_index() {
    let distinct = [pos_input("a"), pos_input("b"), pos_input("c")];
    assert!(!super::input_conflicts_with_previous(&distinct, 0));
    assert!(!super::input_conflicts_with_previous(&distinct, 1));
    assert!(!super::input_conflicts_with_previous(&distinct, 2));
    assert!(!super::input_conflicts_with_previous(&distinct, 3));

    let duplicated = [pos_input("a"), pos_input("b"), pos_input("b")];
    assert!(!super::input_conflicts_with_previous(&duplicated, 1));
    assert!(super::input_conflicts_with_previous(&duplicated, 2));
    assert_eq!(
        super::collision_with_previous(&duplicated, 2)
            .expect("collision with index 1")
            .name(),
        "b"
    );
    assert_eq!(super::collision_with_previous(&distinct, 2), None);
}

#[test]
fn overlap_reaches_later_group_members_and_aliases() {
    let members = [pos_input("one"), pos_input("two"), pos_input("three")];
    let grouped = PublicInput::new(
        CommandName::new("grp"),
        InputKind::Group { members: &members },
        Validation::None,
    );
    let dup = super::overlap(grouped, pos_input("three")).expect("group-a member 3");
    assert_eq!(dup.kind(), InputCollisionKind::DuplicateName);
    assert_eq!(dup.name(), "three");
    let dup = super::overlap(pos_input("three"), grouped).expect("group-b member 3");
    assert_eq!(dup.kind(), InputCollisionKind::DuplicateName);

    let aliases = [
        CommandName::new("a1"),
        CommandName::new("a2"),
        CommandName::new("target"),
    ];
    let flagged = flag_input("mode", &aliases);
    let hit = super::overlap(flagged, pos_input("target")).expect("alias loop reaches 3rd");
    assert_eq!(hit.kind(), InputCollisionKind::NameConflictsWithAlias);
    assert_eq!(hit.name(), "target");
    let hit = super::overlap(pos_input("target"), flagged).expect("aliases_contain reaches 3rd");
    assert_eq!(hit.kind(), InputCollisionKind::NameConflictsWithAlias);

    assert_eq!(super::overlap(pos_input("x"), pos_input("y")), None);
    assert_eq!(super::overlap(grouped, pos_input("missing")), None);
    assert_eq!(super::overlap(pos_input("missing"), grouped), None);
    assert!(super::aliases_contain(flagged.kind(), "target"));
    assert!(!super::aliases_contain(flagged.kind(), "missing"));
}

#[test]
fn self_alias_collision_covers_duplicate_and_own_name() {
    let dup_aliases = [CommandName::new("ship"), CommandName::new("ship")];
    let dup = flag_input("mode", &dup_aliases);
    let collision = super::self_alias_collision(dup).expect("duplicate alias");
    assert_eq!(collision.kind(), InputCollisionKind::DuplicateAlias);
    assert_eq!(collision.name(), "ship");

    let own_aliases = [CommandName::new("loud"), CommandName::new("verbose")];
    let own = flag_input("verbose", &own_aliases);
    let collision = super::self_alias_collision(own).expect("alias equals own name");
    assert_eq!(collision.kind(), InputCollisionKind::NameConflictsWithAlias);
    assert_eq!(collision.name(), "verbose");

    let clean_aliases = [CommandName::new("loud"), CommandName::new("quiet")];
    let clean = flag_input("verbose", &clean_aliases);
    assert_eq!(super::self_alias_collision(clean), None);
}

#[test]
fn machine_disabled_defaults_false_and_the_json_descriptor_is_a_plain_switch() {
    let name = CommandName::new("render");
    let metadata = CommandMetadata::new(CommandIdentity::new(name, name, &[]), SCHEMA_V1, &[]);
    assert!(!metadata.machine_disabled());
    assert!(metadata.with_machine_disabled(true).machine_disabled());
    assert!(!metadata.with_machine_disabled(false).machine_disabled());

    let flag = super::JSON_FLAG_INPUT;
    assert_eq!(flag.name().as_str(), "json");
    assert!(matches!(
        flag.kind(),
        InputKind::Flag {
            mode: FlagMode::Switch,
            short: None,
            required: false,
            repeatable: false,
            ..
        }
    ));
}

#[test]
fn str_eq_compares_full_byte_strings() {
    assert!(super::str_eq("hello", "hello"));
    assert!(super::str_eq("", ""));
    assert!(!super::str_eq("hello", "hallo"));
    assert!(!super::str_eq("abc", "abcd"));
    assert!(!super::str_eq("abcd", "abc"));
}
