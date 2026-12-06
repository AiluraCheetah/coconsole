use ::renamed_facade::{__internal::CommandError, command};
use std::cell::Cell;

struct Recorder<'a>(&'a Cell<u32>);

#[command]
fn transfer(#[arg] origin: String, recorder: Recorder<'static>, #[arg] count: u16) -> String {
    recorder.0.set(recorder.0.get() + 1);
    format!("{origin}:{count}")
}

// Isolated parser entry point until the production Clap adapter exists.
fn run<'a>(
    argv: impl IntoIterator<Item = &'a str>,
    recorder: Recorder<'static>,
) -> Result<String, CommandError> {
    let (origin, count) = transfer::COMMAND.__parse_positionals(argv)?;
    Ok((transfer::COMMAND.__typed().invoker().handler())(
        origin, recorder, count,
    ))
}

fn main() {
    let calls = Box::leak(Box::new(Cell::new(0)));
    let declaration = transfer::COMMAND.__typed();
    let meta = declaration.declaration().meta();
    let help = format!(
        "Usage: {} {}",
        meta.identity().effective_name().as_str(),
        meta.inputs()
            .iter()
            .map(|input| {
                assert!(matches!(
                    input.kind(),
                    ::renamed_facade::__internal::InputKind::Positional
                ));
                format!("<{}>", input.name().as_str())
            })
            .collect::<Vec<_>>()
            .join(" ")
    );
    assert_eq!(help, "Usage: transfer <origin> <count>");
    for (argv, message) in [
        (vec!["store"], "missing positional argument 'count'"),
        (
            vec!["store", "bad"],
            "invalid value for positional argument 'count'",
        ),
        (vec!["store", "7", "extra"], "too many positional arguments"),
    ] {
        let error = run(argv, Recorder(calls)).unwrap_err();
        assert_eq!(error.exit_code(), 2);
        assert_eq!(error.message(), message);
        assert_eq!(calls.get(), 0);
    }
    assert_eq!(run(["store", "7"], Recorder(calls)).unwrap(), "store:7");
    assert_eq!(calls.get(), 1);
    assert_eq!(transfer("direct".into(), Recorder(calls), 2), "direct:2");
    assert_eq!(calls.get(), 2);
}
