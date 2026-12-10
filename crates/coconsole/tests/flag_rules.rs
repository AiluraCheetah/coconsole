//! Isolated normalized parser fixture; no production argument syntax is implied.
//! Reproduce with `cargo test -p coconsole --test flag_rules --locked`.

use std::{cell::Cell, collections::BTreeMap};

use coconsole::__internal::{
    CommandError, CommandName, FlagInput, FlagMode, FlagRules, InputKind, PublicInput, Validation,
    bind_value_flag, flag_switch, prepare_value_flag, validate_flag_rules,
};

const fn option(
    name: &'static str,
    mode: FlagMode,
    validation: Validation,
) -> PublicInput<'static> {
    PublicInput::new(
        CommandName::new(name),
        InputKind::Flag {
            mode,
            short: None,
            aliases: &[],
            required: matches!(mode, FlagMode::Value),
            repeatable: false,
        },
        validation,
    )
}

const PUBLISH: PublicInput<'static> = option("publish", FlagMode::Switch, Validation::None)
    .with_flag_rules(FlagRules::new(
        None,
        &[CommandName::new("target")],
        &[CommandName::new("format")],
    ));
const FORMAT: PublicInput<'static> = option("format", FlagMode::Value, Validation::None)
    .with_flag_rules(FlagRules::new(
        Some("text"),
        &[CommandName::new("profile")],
        &[],
    ));
const TARGET: PublicInput<'static> =
    option("target", FlagMode::Value, Validation::CustomUnrepresentable)
        .with_flag_rules(FlagRules::new(Some("staging"), &[], &[]));
const JOBS: PublicInput<'static> = option("jobs", FlagMode::Value, Validation::None)
    .with_flag_rules(FlagRules::new(Some("4"), &[], &[]));
const PROFILE: PublicInput<'static> = option("profile", FlagMode::Switch, Validation::None);
const INPUTS: &[PublicInput<'static>] = &[PUBLISH, FORMAT, TARGET, JOBS, PROFILE];

fn run(
    explicit: BTreeMap<&str, FlagInput<'_>>,
    calls: &Cell<u32>,
) -> Result<(String, String, u16, bool), CommandError> {
    // Resolve declaration defaults before consulting the invocation, even when values are explicit.
    let target_option = prepare_value_flag::<String>(&TARGET)?;
    let jobs_option = prepare_value_flag::<u16>(&JOBS)?;
    let format_option = prepare_value_flag::<String>(&FORMAT)?;
    validate_flag_rules(INPUTS, |name| explicit.contains_key(name))?;
    let mut explicit = explicit;
    let publish = flag_switch("publish", explicit.remove("publish"))?;
    let target = target_option.bind(explicit.remove("target"))?;
    let jobs = jobs_option.bind(explicit.remove("jobs"))?;
    let format = format_option.bind(explicit.remove("format"))?;
    // An application-specific validator with no representable metadata rule.
    if target == "blocked" {
        return Err(CommandError::invalid_usage(
            "target rejected by the fixture validator",
        ));
    }
    calls.set(calls.get() + 1);
    Ok((target, format, jobs, publish))
}

fn help(name: &str) -> String {
    let input = INPUTS
        .iter()
        .find(|input| input.name().as_str() == name)
        .unwrap();
    let mut help = format!("--{name}");
    if let Some(rules) = input.flag_rules() {
        if let Some(default) = rules.default_value() {
            help.push_str(&format!(" [default: {default}]"));
        }
        for target in rules.requires() {
            help.push_str(&format!(" [requires --{}]", target.as_str()));
        }
        for conflict in rules.conflicts() {
            help.push_str(&format!(" [conflicts with --{}]", conflict.as_str()));
        }
    }
    if input.validation() == Validation::CustomUnrepresentable {
        help.push_str(" [additional validation not represented]");
    }
    help
}

#[test]
fn defaults_and_explicit_values_follow_the_same_metadata_as_help() {
    let calls = Cell::new(0);
    // The format default must not activate its profile requirement.
    assert_eq!(
        run(BTreeMap::new(), &calls).unwrap(),
        ("staging".into(), "text".into(), 4, false)
    );
    // Supplied values must override defaults and still use typed conversion.
    let explicit = BTreeMap::from([
        ("format", FlagInput::Value("json")),
        ("jobs", FlagInput::Value("12")),
        ("profile", FlagInput::Present),
    ]);
    assert_eq!(
        run(explicit, &calls).unwrap(),
        ("staging".into(), "json".into(), 12, false)
    );
    // Help exposes the same default and relations, with no claim about the opaque validator.
    assert_eq!(
        help("format"),
        "--format [default: text] [requires --profile]"
    );
    assert_eq!(
        help("publish"),
        "--publish [requires --target] [conflicts with --format]"
    );
    assert_eq!(
        help("target"),
        "--target [default: staging] [additional validation not represented]"
    );
    assert_eq!(calls.get(), 2);
}

#[test]
fn only_explicit_occurrences_participate_in_requires_and_conflicts() {
    let calls = Cell::new(0);
    // The target default cannot satisfy a requirement from an explicit switch.
    let err = run(BTreeMap::from([("publish", FlagInput::Present)]), &calls).unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert_eq!(err.message(), "option '--publish' requires '--target'");
    // An explicit format activates its own requirement.
    let err = run(
        BTreeMap::from([("format", FlagInput::Value("json"))]),
        &calls,
    )
    .unwrap_err();
    assert_eq!(err.message(), "option '--format' requires '--profile'");
    // Supplying both mutually incompatible inputs is rejected before any handler activity.
    let err = run(
        BTreeMap::from([
            ("publish", FlagInput::Present),
            ("target", FlagInput::Value("prod")),
            ("profile", FlagInput::Present),
            ("format", FlagInput::Value("json")),
        ]),
        &calls,
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert_eq!(
        err.message(),
        "option '--publish' conflicts with '--format'"
    );
    assert_eq!(calls.get(), 0);
    // The absent format does not conflict merely because it acquires a default.
    let explicit = BTreeMap::from([
        ("publish", FlagInput::Present),
        ("target", FlagInput::Value("prod")),
    ]);
    assert_eq!(
        run(explicit, &calls).unwrap(),
        ("prod".into(), "text".into(), 4, true)
    );
    assert_eq!(calls.get(), 1);
}

#[test]
fn invalid_explicit_values_never_fall_back_or_invoke_the_handler() {
    let calls = Cell::new(0);
    for (raw, message) in [
        (
            FlagInput::Value("many"),
            "invalid value for option '--jobs'",
        ),
        (FlagInput::Present, "missing option '--jobs'"),
    ] {
        let err = run(BTreeMap::from([("jobs", raw)]), &calls).unwrap_err();
        assert_eq!(err.exit_code(), 2);
        assert_eq!(err.message(), message);
    }
    // The opaque validator still rejects its input even though help cannot express its rule.
    let err = run(
        BTreeMap::from([("target", FlagInput::Value("blocked"))]),
        &calls,
    )
    .unwrap_err();
    assert_eq!(err.exit_code(), 2);
    assert_eq!(calls.get(), 0);
}

#[test]
fn declaration_errors_are_distinct_from_user_input_errors() {
    // Bad defaults must be reported as declaration errors, not blamed on the CLI user.
    let broken = option("jobs", FlagMode::Value, Validation::None).with_flag_rules(FlagRules::new(
        Some("many"),
        &[],
        &[],
    ));
    let err = bind_value_flag::<u16>(&broken, None).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert_eq!(err.message(), "invalid default for option '--jobs'");
    // Reject a nonexistent requirement even when its source is absent.
    let targets = [CommandName::new("typo")];
    let broken = option("publish", FlagMode::Switch, Validation::None)
        .with_flag_rules(FlagRules::new(None, &targets, &[]));
    let err = validate_flag_rules(&[broken], |_| false).unwrap_err();
    assert_eq!(err.exit_code(), 1);
    assert_eq!(
        err.message(),
        "option '--publish' has an invalid constraint target '--typo'"
    );
    // Boolean switches do not accept a configurable value default.
    let broken = option("publish", FlagMode::Switch, Validation::None)
        .with_flag_rules(FlagRules::new(Some("true"), &[], &[]));
    assert_eq!(
        validate_flag_rules(&[broken], |_| false)
            .unwrap_err()
            .exit_code(),
        1
    );
}

#[test]
fn group_members_resolve_constraint_targets_in_the_enclosing_scope() {
    // Group labels add no CLI spelling; relations can target a group member.
    let group = PublicInput::new(
        CommandName::new("options"),
        InputKind::Group { members: &[TARGET] },
        Validation::None,
    );
    assert!(
        validate_flag_rules(&[PUBLISH, group, FORMAT, PROFILE], |name| {
            matches!(name, "publish" | "target")
        })
        .is_ok()
    );
}

#[test]
fn explicit_input_cannot_hide_a_malformed_default() {
    let malformed = option("jobs", FlagMode::Value, Validation::None)
        .with_flag_rules(FlagRules::new(Some("many"), &[], &[]));
    // A valid supplied number must not turn a broken declaration into a successful invocation.
    for raw in [None, Some(FlagInput::Value("4"))] {
        let error = bind_value_flag::<u16>(&malformed, raw).unwrap_err();
        assert_eq!(error.exit_code(), 1);
        assert_eq!(error.message(), "invalid default for option '--jobs'");
    }
    // Well-formed defaults still yield to an explicit value.
    let valid = prepare_value_flag::<u16>(&JOBS).unwrap();
    assert_eq!(valid.bind(Some(FlagInput::Value("8"))).unwrap(), 8);
}

#[test]
fn direct_contradictions_are_rejected_before_reading_explicit_input() {
    const REQUIRES_TARGET: &[CommandName<'static>] = &[CommandName::new("target")];
    const CONFLICTS_PUBLISH: &[CommandName<'static>] = &[CommandName::new("publish")];
    let publish = option("publish", FlagMode::Switch, Validation::None);
    let target = option("target", FlagMode::Value, Validation::None);
    let direct = publish.with_flag_rules(FlagRules::new(None, REQUIRES_TARGET, REQUIRES_TARGET));
    let reverse = publish.with_flag_rules(FlagRules::new(None, REQUIRES_TARGET, &[]));
    let conflicting_target = target.with_flag_rules(FlagRules::new(None, &[], CONFLICTS_PUBLISH));

    // Both the same-declaration conflict and a conflict declared on the required option are invalid.
    for inputs in [[direct, target], [conflicting_target, reverse]] {
        let error =
            validate_flag_rules(&inputs, |_| panic!("invocation must not be read")).unwrap_err();
        assert_eq!(error.exit_code(), 1);
        assert_eq!(
            error.message(),
            "option '--publish' requires '--target' but the two options conflict"
        );
    }
}
