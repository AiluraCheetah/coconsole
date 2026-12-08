use ::renamed_facade::{
    __internal::{CommandError, FlagInput, FlagMode, InputKind},
    command,
};
use std::collections::HashMap;

struct Service;

#[command]
fn build(#[flag(short = 'j')] jobs: u16, service: Service, #[flag] release: bool) -> (u16, bool) {
    let _ = service;
    (jobs, release)
}

// Resolve spellings from generated metadata instead of hard-coding fixture aliases.
fn run(args: &[&str]) -> Result<(u16, bool), CommandError> {
    let declaration = build::COMMAND.__typed();
    let inputs = declaration.declaration().meta().inputs();
    let mut found = HashMap::new();
    let mut args = args.iter().copied();
    while let Some(token) = args.next() {
        let Some((name, mode)) = inputs.iter().find_map(|input| {
            let InputKind::Flag { short, mode, .. } = input.kind() else {
                return None;
            };
            let name = input.name().as_str();
            let long_matches = token.strip_prefix("--") == Some(name);
            let short_matches = short.is_some_and(|short| token == format!("-{}", short.get()));
            (long_matches || short_matches).then_some((name, mode))
        }) else {
            return Err(CommandError::invalid_usage(format!(
                "unknown option '{token}'"
            )));
        };
        let raw = match mode {
            FlagMode::Switch => FlagInput::Present,
            FlagMode::Value => args.next().map_or(FlagInput::Present, FlagInput::Value),
        };
        found.insert(name, raw);
    }
    let (jobs, release) = build::COMMAND.__parse_flags(|name| found.remove(name))?;
    Ok((declaration.invoker().handler())(jobs, Service, release))
}

// Help lists only declared spellings and shows which option consumes a value.
fn main() {
    let declaration = build::COMMAND.__typed();
    let inputs = declaration.declaration().meta().inputs();
    let help: Vec<_> = inputs
        .iter()
        .map(|input| {
            let InputKind::Flag {
                short,
                mode,
                aliases,
                ..
            } = input.kind()
            else {
                panic!("unexpected input");
            };
            assert!(aliases.is_empty());
            let mut form = format!("--{}", input.name().as_str());
            if let Some(short) = short {
                form.push_str(&format!(", -{}", short.get()));
            }
            if mode == FlagMode::Value {
                form.push_str(" <VALUE>");
            }
            form
        })
        .collect();
    assert_eq!(help, ["--jobs, -j <VALUE>", "--release"]);
    // The declared long and short spellings must bind the same typed value.
    assert_eq!(run(&["--jobs", "8", "--release"]).unwrap(), (8, true));
    assert_eq!(run(&["-j", "8", "--release"]).unwrap(), (8, true));
    // An omitted Boolean switch binds false without consuming a value.
    assert_eq!(run(&["-j", "8"]).unwrap(), (8, false));
    // Reject text that cannot be converted to the declared numeric type.
    assert_eq!(
        run(&["-j", "nope"]).unwrap_err().message(),
        "invalid value for option '--jobs'"
    );
    // A value-taking option must not succeed without its required value.
    assert_eq!(
        run(&["--jobs"]).unwrap_err().message(),
        "missing option '--jobs'"
    );
    // The initial letter of a flag does not create an implicit short alias.
    assert_eq!(
        run(&["-j", "8", "-r"]).unwrap_err().message(),
        "unknown option '-r'"
    );
    // Negation is not part of the supported option grammar.
    assert_eq!(
        run(&["-j", "8", "--no-release"]).unwrap_err().exit_code(),
        2
    );
    // Reject a supplied Boolean value even if a future parser hands it to the binder.
    let unexpected_value = build::COMMAND
        .__parse_flags(|name| match name {
            "jobs" => Some(FlagInput::Value("8")),
            "release" => Some(FlagInput::Value("false")),
            _ => None,
        })
        .unwrap_err();
    assert_eq!(unexpected_value.exit_code(), 2);
    assert_eq!(
        unexpected_value.message(),
        "option '--release' does not take a value"
    );
    // The annotated function can still be called directly with Rust values.
    assert_eq!(build(8, Service, true), (8, true));
}
