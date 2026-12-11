//! Facade `CommandOutput` trait (#18 / 06.09): text rendering always,
//! JSON capability as an associated constant queryable before a handler
//! runs, through the single text pipeline.
//!
//! This target is deliberately named apart from `command_output`, which
//! the parallel typed-preservation issue (#17) owns.

use std::{cell::Cell, fmt, process::ExitCode};

use coconsole::__internal::{normalize_command_output, render_text};
use coconsole::CommandError;
use coconsole::CommandOutput;

/// Text-only custom output: no serialization capability, no serde.
struct Count(u32);

impl CommandOutput for Count {
    fn render_text(&self) -> Option<String> {
        Some(format!("count: {}", self.0))
    }
}

/// JSON-capable custom output.
struct JsonCount(u32);

impl CommandOutput for JsonCount {
    const JSON_CAPABLE: bool = true;

    fn render_text(&self) -> Option<String> {
        Some(format!("count: {}", self.0))
    }

    fn render_json(&self) -> Option<String> {
        Some(format!("{{\"count\":{}}}", self.0))
    }
}

/// Derived text-only custom output (#19): the unconditional derive
/// delegates text rendering to `Display` and stays JSON-incapable,
/// in every feature combination.
#[derive(CommandOutput)]
struct DerivedCount(u32);

impl fmt::Display for DerivedCount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "derived: {}", self.0)
    }
}

/// Silent custom output: renders no text payload.
struct Quiet;

impl CommandOutput for Quiet {
    fn render_text(&self) -> Option<String> {
        None
    }
}

fn render_through_pipeline<T: CommandOutput>(value: T) -> (ExitCode, Vec<u8>, Vec<u8>) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = render_text(normalize_command_output(value), &mut out, &mut err).unwrap();
    (status, out, err)
}

/// Trait-level pre-handler guard used by the mode wiring in #20: consult
/// the associated constant without constructing or running the handler.
fn run_if_capable<T: CommandOutput>(
    machine_mode: bool,
    handler: impl FnOnce() -> T,
) -> Result<T, CommandError> {
    if machine_mode && !T::JSON_CAPABLE {
        return Err(CommandError::general(
            "custom output has no JSON capability for machine mode",
        ));
    }
    Ok(handler())
}

#[test]
fn text_only_custom_type_renders_through_the_pipeline() {
    assert_eq!(
        render_through_pipeline(Count(3)),
        (ExitCode::SUCCESS, b"count: 3\n".to_vec(), Vec::new())
    );
}

#[test]
fn derived_text_only_type_renders_text_without_json_capability() {
    assert_eq!(
        DerivedCount(5).render_text(),
        Some("derived: 5".to_string())
    );
    assert_eq!(DerivedCount(5).render_json(), None);
    assert_eq!(
        render_through_pipeline(DerivedCount(5)),
        (ExitCode::SUCCESS, b"derived: 5\n".to_vec(), Vec::new())
    );
}

#[test]
fn custom_text_is_terminated_once_and_silent_types_write_nothing() {
    struct Terminated;

    impl CommandOutput for Terminated {
        fn render_text(&self) -> Option<String> {
            Some("done\n".to_string())
        }
    }

    assert_eq!(
        render_through_pipeline(Terminated),
        (ExitCode::SUCCESS, b"done\n".to_vec(), Vec::new())
    );
    assert_eq!(
        render_through_pipeline(Quiet),
        (ExitCode::SUCCESS, Vec::new(), Vec::new())
    );
}

#[test]
fn capability_defaults_false_and_is_queryable_without_an_instance() {
    const {
        assert!(!<Count as CommandOutput>::JSON_CAPABLE);
        assert!(!<Quiet as CommandOutput>::JSON_CAPABLE);
        assert!(!<DerivedCount as CommandOutput>::JSON_CAPABLE);
        assert!(<JsonCount as CommandOutput>::JSON_CAPABLE);
    }
}

#[test]
fn json_capable_type_supplies_both_renderings() {
    let value = JsonCount(7);
    assert_eq!(value.render_text(), Some("count: 7".to_string()));
    assert_eq!(value.render_json(), Some("{\"count\":7}".to_string()));
    // The text-only default supplies no JSON payload.
    assert_eq!(Count(7).render_json(), None);
}

#[test]
fn machine_guard_rejects_text_only_before_the_handler_runs() {
    let ran = Cell::new(false);
    let rejected = run_if_capable::<Count>(true, || {
        ran.set(true);
        Count(1)
    });
    assert!(rejected.is_err());
    assert!(!ran.get(), "handler must not run when capability is absent");

    let ran = Cell::new(false);
    let accepted = run_if_capable::<JsonCount>(true, || {
        ran.set(true);
        JsonCount(2)
    });
    assert!(accepted.is_ok());
    assert!(ran.get());
}

#[test]
fn text_mode_runs_the_handler_for_every_capability() {
    for capable in [true, false] {
        let ran = Cell::new(false);
        let result = if capable {
            run_if_capable::<JsonCount>(false, || {
                ran.set(true);
                JsonCount(4)
            })
            .map(|_| ())
        } else {
            run_if_capable::<Count>(false, || {
                ran.set(true);
                Count(4)
            })
            .map(|_| ())
        };
        assert!(result.is_ok());
        assert!(ran.get());
    }
}

/// Typed secret output (#26): a `Secret` is a text-only
/// `CommandOutput` whose renderings never emit the wrapped value.
#[test]
fn secret_output_renders_nothing_and_is_not_json_capable() {
    let secret = coconsole::Secret::new("hunter2-secret-value".to_string());

    const {
        assert!(!<coconsole::Secret<String> as CommandOutput>::JSON_CAPABLE);
    }
    assert_eq!(secret.render_text(), None);
    assert_eq!(secret.render_json(), None);
    assert_eq!(secret.expose(), "hunter2-secret-value");
    assert_eq!(format!("{secret}"), "<redacted>");
    assert_eq!(format!("{secret:?}"), "Secret(<redacted>)");
}
