//! Repeatable value flags bind every occurrence in invocation order.
//! Reproduce with `cargo test -p coconsole --test repeatable_value_flags --locked`.

use coconsole::{
    __internal::{
        CommandError, CommandName, FlagInput, FlagMode, InputKind, ParseOutcome, Parser,
        PublicInput, SyncOutcome, Validation, execute_root,
    },
    Application, Args, Commands, command,
};

#[command]
fn tags_only(#[flag(short = 't')] tags: Vec<String>) -> String {
    format!("tags={tags:?}")
}

#[command]
fn actors_only(#[flag] actors: Option<Vec<String>>) -> String {
    format!("actors={actors:?}")
}

#[command]
fn seeded(
    #[flag(default = "seed")] seeds: Vec<String>,
    #[flag(default = 1)] sizes: Vec<u32>,
) -> String {
    format!("seeds={seeds:?} sizes={sizes:?}")
}

#[command]
fn seeded_optional(#[flag(default = "seed")] actors: Option<Vec<String>>) -> String {
    format!("actors={actors:?}")
}

#[derive(Args)]
struct CollectInputs {
    #[flag]
    tags: Vec<String>,
}

#[command]
fn grouped(#[args] inputs: CollectInputs) -> String {
    format!("tags={:?}", inputs.tags)
}

fn run(args: &[&str]) -> Result<String, CommandError> {
    let app = Application::new("tool").root(tags_only::COMMAND).unwrap();
    let outcome = execute_root(&app, None, args)?;
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result");
    };
    Ok(*value.downcast::<String>().unwrap())
}

fn run_actors(args: &[&str]) -> Result<String, CommandError> {
    let app = Application::new("tool").root(actors_only::COMMAND).unwrap();
    let outcome = execute_root(&app, None, args)?;
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result");
    };
    Ok(*value.downcast::<String>().unwrap())
}

fn run_seeded(args: &[&str]) -> Result<String, CommandError> {
    let app = Application::new("tool").root(seeded::COMMAND).unwrap();
    let outcome = execute_root(&app, None, args)?;
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result");
    };
    Ok(*value.downcast::<String>().unwrap())
}

#[test]
fn absent_repeatable_flags_bind_empty_none_and_default_seed() {
    assert_eq!(run(&["tool"]).unwrap(), "tags=[]");
    assert_eq!(run_actors(&["tool"]).unwrap(), "actors=None");
    assert_eq!(run_seeded(&["tool"]).unwrap(), "seeds=[\"seed\"] sizes=[1]");
}

#[test]
fn repeated_occurrences_bind_all_values_in_invocation_order() {
    assert_eq!(
        run(&["tool", "--tags", "a", "-t", "b", "--tags=c"]).unwrap(),
        "tags=[\"a\", \"b\", \"c\"]"
    );
    assert_eq!(
        run_actors(&["tool", "--actors", "ada", "--actors", "grace"]).unwrap(),
        "actors=Some([\"ada\", \"grace\"])"
    );
}

#[test]
fn explicit_occurrences_replace_seeded_defaults() {
    assert_eq!(
        run_seeded(&[
            "tool", "--seeds", "x", "--seeds", "y", "--sizes", "2", "--sizes", "3",
        ])
        .unwrap(),
        "seeds=[\"x\", \"y\"] sizes=[2, 3]"
    );
}

#[test]
fn defaulted_optional_repeatable_binds_some_of_the_seed() {
    let app = Application::new("tool")
        .root(seeded_optional::COMMAND)
        .unwrap();
    let absent = execute_root(&app, None, ["tool"]).unwrap();
    let SyncOutcome::Returned(value) = absent else {
        panic!("expected native handler result");
    };
    assert_eq!(
        *value.downcast::<String>().unwrap(),
        "actors=Some([\"seed\"])"
    );
    let present = execute_root(&app, None, ["tool", "--actors", "x"]).unwrap();
    let SyncOutcome::Returned(value) = present else {
        panic!("expected native handler result");
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "actors=Some([\"x\"])");
}

#[test]
fn single_occurrence_binds_a_one_element_collection() {
    assert_eq!(run(&["tool", "--tags", "only"]).unwrap(), "tags=[\"only\"]");
}

#[test]
fn invalid_repeatable_typed_value_is_a_usage_error() {
    let error = run_seeded(&["tool", "--sizes", "nope"]).unwrap_err();
    assert_eq!(error.exit_code(), 2);
    assert!(
        error
            .message()
            .contains("invalid value for option '--sizes'"),
        "{}",
        error.message()
    );
}

#[test]
fn grouped_repeatable_flag_binds_every_occurrence() {
    let app = Application::new("tool").root(grouped::COMMAND).unwrap();
    let outcome = execute_root(&app, None, ["tool", "--tags", "a", "--tags", "b"]).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result");
    };
    assert_eq!(*value.downcast::<String>().unwrap(), "tags=[\"a\", \"b\"]");
}

#[test]
fn metadata_reflects_repeatable_cardinality() {
    let mut inputs = tags_only::COMMAND
        .__typed()
        .declaration()
        .meta()
        .inputs()
        .to_vec();
    inputs.extend(actors_only::COMMAND.__typed().declaration().meta().inputs());
    inputs.extend(seeded::COMMAND.__typed().declaration().meta().inputs());
    for name in ["tags", "actors", "seeds", "sizes"] {
        let input = inputs
            .iter()
            .find(|input| input.name().as_str() == name)
            .unwrap_or_else(|| panic!("{name} input"));
        let InputKind::Flag {
            repeatable,
            required,
            ..
        } = input.kind()
        else {
            panic!("{name} must be a flag");
        };
        assert!(repeatable, "{name} must be repeatable");
        assert!(!required, "{name} must not be required");
    }
}

#[test]
fn help_reflects_repeatable_cardinality() {
    let app = Application::new("tool").root(tags_only::COMMAND).unwrap();
    let help = Parser::root(&app).unwrap().help(&[]).unwrap();
    assert!(help.contains("--tags <tags>"), "{help}");
    assert!(
        help.contains("May be repeated; values are collected in invocation order"),
        "{help}"
    );
}

#[test]
fn repeatable_global_collects_occurrences_across_levels() {
    const TAG: PublicInput<'static> = PublicInput::new(
        CommandName::new("tag"),
        InputKind::Flag {
            mode: FlagMode::Value,
            short: None,
            aliases: &[],
            required: false,
            repeatable: true,
        },
        Validation::None,
    );
    let commands = Commands::compose(|scope| scope.register(grouped::COMMAND)).unwrap();
    let parser = Parser::nested("tool", &commands, &[TAG]).unwrap();
    let ParseOutcome::Invoke(invocation) = parser
        .parse(["tool", "--tag", "a", "grouped", "--tag", "b", "--tags", "x"])
        .unwrap()
    else {
        panic!("expected invocation");
    };
    assert!(matches!(
        invocation.option("tag"),
        Some(FlagInput::Values(values)) if values == ["a", "b"]
    ));
}
