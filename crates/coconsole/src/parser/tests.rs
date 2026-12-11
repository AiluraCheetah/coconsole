use super::collect::needs_value;
use super::scope::check_long;
use super::*;
use crate::__internal::FlagInput;
use crate::core_contracts::metadata::{
    CommandName, FlagMode, FlagRules, InputKind, PublicInput, Validation,
};

const fn flag(name: &'static str, required: bool) -> PublicInput<'static> {
    PublicInput::new(
        CommandName::new(name),
        InputKind::Flag {
            mode: FlagMode::Value,
            repeatable: false,
            short: None,
            aliases: &[],
            required,
        },
        Validation::None,
    )
}

#[test]
fn scope_with_help_child_is_reserved() {
    let child = Scope::new("help", &[], &[], &[], None).expect("child scope");
    let scope = Scope::new("app", &[], &[], &[], Some(vec![child])).expect("root scope");

    let err = scope.validate(true).expect_err("help child reserved");
    assert!(
        err.message().contains("reserved subcommand 'help'"),
        "{}",
        err.message()
    );
}

#[test]
fn scope_with_help_alias_child_is_reserved() {
    const HELP_ALIAS: &[CommandName<'static>] = &[CommandName::new("help")];
    let child = Scope::new("build", HELP_ALIAS, &[], &[], None).expect("child scope");
    let scope = Scope::new("app", &[], &[], &[], Some(vec![child])).expect("root scope");

    let err = scope.validate(true).expect_err("help alias child reserved");
    assert!(
        err.message().contains("reserved subcommand 'help'"),
        "{}",
        err.message()
    );
}

#[test]
fn collect_allows_local_option_already_present_as_global() {
    const GLOBALS: &[PublicInput<'static>] = &[flag("glob", false)];
    const LOCALS: &[PublicInput<'static>] = &[flag("local", false)];
    let scope = Scope::new("app", &[], GLOBALS, LOCALS, None).expect("scope");
    let matches = scope
        .clap()
        .try_get_matches_from(["app", "--local", "x"])
        .expect("matches");
    let mut invocation = Invocation {
        path: Vec::new(),
        positionals: Vec::new(),
        options: std::collections::BTreeMap::from([("local", Some(vec!["pre".to_string()]))]),
        json_present: false,
    };

    scope
        .collect(&matches, &mut invocation)
        .expect("collect ok");
    assert!(matches!(
        invocation.option("local"),
        Some(FlagInput::Value("x"))
    ));
}

#[test]
fn scope_clap_marks_only_the_leading_globals() {
    const GLOBALS: &[PublicInput<'static>] = &[flag("glob", true)];
    const LOCALS: &[PublicInput<'static>] = &[flag("local", true)];
    let scope = Scope::new("app", &[], GLOBALS, LOCALS, None).expect("scope");
    let command = scope.clap();

    let glob = command
        .get_arguments()
        .find(|arg| arg.get_id() == "glob")
        .expect("global arg");
    let glob_help = glob
        .get_help()
        .map(|help| help.to_string())
        .unwrap_or_default();
    assert!(
        glob_help.contains("Required when invoking a command"),
        "{glob_help}"
    );
    assert!(!glob.is_required_set());

    let local = command
        .get_arguments()
        .find(|arg| arg.get_id() == "local")
        .expect("local arg");
    assert!(local.is_required_set());
    let local_help = local
        .get_help()
        .map(|help| help.to_string())
        .unwrap_or_default();
    assert!(
        !local_help.contains("Required when invoking a command"),
        "{local_help}"
    );
}

#[cfg(feature = "json")]
#[test]
fn scope_reserves_the_json_spelling_by_name_and_alias_when_the_feature_is_on() {
    const JSON_NAME: &[CommandName<'static>] = &[CommandName::new("json")];
    const ALIASED: PublicInput<'static> = PublicInput::new(
        CommandName::new("output"),
        InputKind::Flag {
            mode: FlagMode::Switch,
            repeatable: false,
            short: None,
            aliases: JSON_NAME,
            required: false,
        },
        Validation::None,
    );
    const BY_NAME: &[PublicInput<'static>] = &[flag("json", false)];
    const BY_ALIAS: &[PublicInput<'static>] = &[ALIASED];
    for inputs in [BY_NAME, BY_ALIAS] {
        let scope = Scope::new("app", &[], &[], inputs, None).expect("scope");
        let err = scope.validate(true).expect_err("json spelling is reserved");
        assert!(
            err.message().contains("reserved option '--json'"),
            "{}",
            err.message()
        );
        assert_eq!(err.exit_code(), 1);
    }
}

#[cfg(feature = "json")]
#[test]
fn collect_records_the_reserved_flag_as_presence_without_binding_it() {
    let scope = Scope::new("app", &[], &[], &[], None).expect("scope");
    let matches = scope
        .clap()
        .try_get_matches_from(["app", "--json", "--json"])
        .expect("repeated reserved flag parses");
    let mut invocation = Invocation::default();
    scope
        .collect(&matches, &mut invocation)
        .expect("collect ok");
    assert!(invocation.json_present());
    assert!(invocation.option("json").is_none());
}

#[test]
fn check_long_rejects_equals_and_needs_value_tracks_defaults() {
    assert!(check_long("verbose").is_ok());
    assert!(check_long("a=b").is_err());

    assert!(needs_value(&flag("count", true)));

    let with_default = flag("count", true).with_flag_rules(FlagRules::new(Some("4"), &[], &[]));
    assert!(!needs_value(&with_default));

    assert!(!needs_value(&flag("count", false)));

    let switch = PublicInput::new(
        CommandName::new("loud"),
        InputKind::Flag {
            mode: FlagMode::Switch,
            repeatable: false,
            short: None,
            aliases: &[],
            required: true,
        },
        Validation::None,
    );
    assert!(!needs_value(&switch));
}
