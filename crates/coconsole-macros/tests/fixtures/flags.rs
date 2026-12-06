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
    assert_eq!(run(&["--jobs", "8", "--release"]).unwrap(), (8, true));
    assert_eq!(run(&["-j", "8", "--release"]).unwrap(), (8, true));
    assert_eq!(run(&["-j", "8"]).unwrap(), (8, false));
    assert_eq!(
        run(&["-j", "nope"]).unwrap_err().message(),
        "invalid value for option '--jobs'"
    );
    assert_eq!(
        run(&["--jobs"]).unwrap_err().message(),
        "missing option '--jobs'"
    );
    assert_eq!(
        run(&["-j", "8", "-r"]).unwrap_err().message(),
        "unknown option '-r'"
    );
    assert_eq!(
        run(&["-j", "8", "--no-release"]).unwrap_err().exit_code(),
        2
    );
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
    assert_eq!(build(8, Service, true), (8, true));
}
