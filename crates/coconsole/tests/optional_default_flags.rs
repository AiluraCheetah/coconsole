//! Optional and defaulted value flags bind through `#[flag]`.
//! Reproduce with `cargo test -p coconsole --test optional_default_flags --locked`.

use coconsole::{
    __internal::{SyncOutcome, execute_root},
    Application, command,
};

#[command]
fn greet(
    #[flag] name: Option<String>,
    #[flag(default = "human")] output: String,
    #[flag(default = 4)] jobs: u32,
) -> String {
    format!("name={name:?} output={output} jobs={jobs}")
}

fn run(args: &[&str]) -> String {
    let app = Application::new("tool").root(greet::COMMAND).unwrap();
    let outcome = execute_root(&app, None, args).unwrap();
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected native handler result");
    };
    *value.downcast::<String>().unwrap()
}

#[test]
fn absent_optional_and_defaulted_flags_use_none_and_defaults() {
    assert_eq!(run(&["tool"]), "name=None output=human jobs=4");
}

#[test]
fn explicit_values_override_defaults_and_fill_optionals() {
    assert_eq!(
        run(&["tool", "--name", "ada", "--output", "json", "--jobs", "8"]),
        "name=Some(\"ada\") output=json jobs=8"
    );
}

#[test]
fn optional_flag_alone_does_not_block_defaults() {
    assert_eq!(
        run(&["tool", "--name", "ada"]),
        "name=Some(\"ada\") output=human jobs=4"
    );
}
