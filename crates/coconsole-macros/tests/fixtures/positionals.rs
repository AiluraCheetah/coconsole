use ::renamed_facade::{__internal::CommandError, command};
use std::cell::Cell;

struct Recorder<'a>(&'a Cell<u32>);

// An injected service is interleaved to catch changes to positional order or public metadata.
#[command]
fn transfer(#[arg] origin: String, recorder: Recorder<'static>, #[arg] count: u16) -> String {
    recorder.0.set(recorder.0.get() + 1);
    format!("{origin}:{count}")
}

// The parser entry point for the `transfer` command in this fixture.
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
    // A shared counter makes accidental execution observable on every error path.
    let calls = Box::leak(Box::new(Cell::new(0)));
    let declaration = transfer::COMMAND.__typed();
    let meta = declaration.declaration().meta();
    // Help derives its ordered spellings from metadata, never from the injected service.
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
    // Missing, invalid and surplus values must all fail before the handler increments its counter.
    for (argv, message) in [
        // A missing second argument must name the missing field.
        (vec!["store"], "missing positional argument 'count'"),
        // An invalid second value must report conversion, not a missing argument.
        (
            vec!["store", "bad"],
            "invalid value for positional argument 'count'",
        ),
        // Extra tokens must not be silently discarded.
        (vec!["store", "7", "extra"], "too many positional arguments"),
    ] {
        let error = run(argv, Recorder(calls)).unwrap_err();
        assert_eq!(error.exit_code(), 2);
        assert_eq!(error.message(), message);
        assert_eq!(calls.get(), 0);
    }
    // Valid values bind in order, and direct Rust calls still bypass parsing.
    assert_eq!(run(["store", "7"], Recorder(calls)).unwrap(), "store:7");
    assert_eq!(calls.get(), 1);
    assert_eq!(transfer("direct".into(), Recorder(calls), 2), "direct:2");
    assert_eq!(calls.get(), 2);
}
