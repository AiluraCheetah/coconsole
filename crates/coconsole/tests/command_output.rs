//! Slice B typed native returns (06.08, #17): typed handler values reach
//! the output layer unstringified through the single 06.02 pipeline,
//! native aliases behave as their underlying types, unsupported returns
//! are rejected at compile time (macro fixtures in
//! `crates/coconsole-macros/tests/run-fixtures.py`) and by the runtime
//! guard before the handler runs, and text-only custom types render
//! through the internal preserved seam without serde. The public
//! `CommandOutput` trait itself belongs to #18; the seam used here is
//! the doc-hidden `__internal` `NativeValue`/`NativeReturn` contract
//! that generated adapters compile-check against.

use std::{any::Any, cell::Cell, process::ExitCode};

use coconsole::__internal::{
    CommandError, CommandOutcome, NativeReturn, NativeValue, PreservedNative, invoke_native,
    invoke_native_async_erased, invoke_native_erased, invoke_native_with_mode,
    normalize_native_return, preserve_erased_native_return, render_text,
};
use coconsole::OutputMode;
use coconsole::{Application as App, Commands as AppCommands, command};
use coconsole_test_support::complete;

fn render_preserved(preserved: PreservedNative) -> (ExitCode, Vec<u8>, Vec<u8>) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let status = render_text(preserved.into_outcome(), &mut out, &mut err).unwrap();
    (status, out, err)
}

#[test]
fn non_string_success_value_reaches_output_layer_unstringified() {
    // A success ExitCode is preserved as a status at the output layer,
    // never stringified into text such as "7" or "Success".
    let preserved = preserve_erased_native_return(Box::new(ExitCode::from(7)) as Box<dyn Any>);
    assert_eq!(preserved, PreservedNative::Status(ExitCode::from(7)));
    // Preservation keeps the typed status; rendering reduces it
    // to binary success/failure (D25, 06.14).
    assert_eq!(
        render_preserved(preserve_erased_native_return(Box::new(ExitCode::from(7)))),
        (ExitCode::FAILURE, Vec::new(), Vec::new())
    );

    // The typed (non-erased) seam preserves the same way.
    assert_eq!(
        ExitCode::from(9).preserved(),
        PreservedNative::Status(ExitCode::from(9))
    );

    #[command]
    fn status_cmd() -> ExitCode {
        ExitCode::from(7)
    }

    let commands = AppCommands::compose(|commands| {
        commands.register(status_cmd::COMMAND);
    })
    .unwrap();
    let app = App::new("tool").commands(commands).unwrap();
    let outcome = app.try_run_with_args(["tool", "status-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::FAILURE);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "");
}

#[test]
fn native_aliases_behave_as_underlying_types() {
    type TextValue = String;
    type TextResult = Result<String, CommandError>;
    type UnitResult = Result<(), CommandError>;
    type CodeResult = Result<ExitCode, CommandError>;

    // Erased preserved seam: aliases resolve by Rust type identity.
    assert_eq!(
        preserve_erased_native_return(Box::new(TextValue::from("hi"))),
        PreservedNative::Text("hi".to_string())
    );
    let text: TextResult = Ok("hello".into());
    assert_eq!(
        preserve_erased_native_return(Box::new(text)),
        PreservedNative::Text("hello".to_string())
    );
    let unit: UnitResult = Ok(());
    assert_eq!(
        preserve_erased_native_return(Box::new(unit)),
        PreservedNative::Silent
    );
    let code: CodeResult = Ok(ExitCode::from(9));
    assert_eq!(
        preserve_erased_native_return(Box::new(code)),
        PreservedNative::Status(ExitCode::from(9))
    );
    let failed: TextResult = Err(CommandError::invalid_usage("bad argument"));
    match preserve_erased_native_return(Box::new(failed)) {
        PreservedNative::Failure(error) => {
            assert_eq!(error.message(), "bad argument");
            assert_eq!(error.exit_code(), 2);
        }
        other => panic!("expected preserved failure, got {other:?}"),
    }

    // Through a generated adapter: a handler declared with the alias
    // return type renders exactly like the underlying String return.
    #[command]
    fn aliased_cmd() -> TextResult {
        Ok("aliased".into())
    }

    let commands = AppCommands::compose(|commands| {
        commands.register(aliased_cmd::COMMAND);
    })
    .unwrap();
    let app = App::new("tool").commands(commands).unwrap();
    let outcome = app.try_run_with_args(["tool", "aliased-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "aliased\n");
    assert_eq!(outcome.stderr, "");
}

#[test]
fn unsupported_returns_are_rejected_by_runtime_guard_before_handler() {
    // Sync erased guard: the handler closure is never evaluated.
    let ran = Cell::new(false);
    let result = invoke_native_erased(|| {
        ran.set(true);
        Ok(17_u16)
    });
    let error = result.expect_err("unsupported return must fail");
    assert!(!ran.get());
    assert!(error.message().contains("unsupported handler return"));

    // Async erased guard: the handler future is never constructed.
    let ran = Cell::new(false);
    let result = complete(invoke_native_async_erased(|| {
        ran.set(true);
        async move { Ok(17_u16) }
    }));
    let error = result.expect_err("unsupported async return must fail");
    assert!(!ran.get());
    assert!(error.message().contains("unsupported handler return"));

    // Erased registered shape reaching normalization is rejected as a
    // classified failure instead of being rendered.
    let preserved = preserve_erased_native_return(Box::new(17_u16));
    match preserved {
        PreservedNative::Failure(error) => {
            assert!(error.message().contains("unsupported handler return"));
            assert_eq!(error.exit_code(), 1);
        }
        other => panic!("expected preserved unsupported failure, got {other:?}"),
    }

    // A nested result shape is not a compatible native return.
    let nested: Result<Result<String, CommandError>, CommandError> = Ok(Ok("x".into()));
    match preserve_erased_native_return(Box::new(nested)) {
        PreservedNative::Failure(error) => {
            assert!(error.message().contains("unsupported handler return"));
        }
        other => panic!("expected nested result rejection, got {other:?}"),
    }

    // Text mode preserves a custom value through the with-mode seam.
    let boxed = invoke_native_with_mode(OutputMode::Text, || Ok::<Count, CommandError>(Count(3)))
        .expect("text mode runs a text-only return");
    assert_eq!(
        *boxed
            .downcast::<PreservedNative>()
            .expect("custom boxes preserved"),
        PreservedNative::Text("count: 3".to_string())
    );

    // The compat shim keeps the old erased contract for text_output.
    match normalize_native_return(Box::new(17_u16)) {
        CommandOutcome::Failure(error) => {
            assert!(error.message().contains("unsupported handler return"));
        }
        other => panic!("expected outcome failure, got {other:?}"),
    }
}

#[derive(Debug, PartialEq)]
struct Count(u32);

// Text-only custom type: no serde derive, no JSON capability. It
// renders through the internal preserved seam; its public
// CommandOutput declaration (capability defaulted off) is the
// single machine-capability authority since #20.
impl coconsole::CommandOutput for Count {
    fn render_text(&self) -> Option<String> {
        Some(format!("count: {}", self.0))
    }
}

impl NativeValue for Count {
    fn preserved_value(self) -> PreservedNative {
        PreservedNative::Text(format!("count: {}", self.0))
    }
}

#[test]
fn text_only_custom_type_renders_through_preserved_seam_without_serde() {
    assert_eq!(
        Count(3).preserved(),
        PreservedNative::Text("count: 3".to_string())
    );
    assert_eq!(
        render_preserved(Count(3).preserved()),
        (ExitCode::SUCCESS, b"count: 3\n".to_vec(), Vec::new())
    );

    let ok: Result<Count, CommandError> = Ok(Count(4));
    assert_eq!(
        render_preserved(ok.preserved()),
        (ExitCode::SUCCESS, b"count: 4\n".to_vec(), Vec::new())
    );
    let failed: Result<Count, CommandError> = Err(CommandError::general("count failed"));
    match failed.preserved() {
        PreservedNative::Failure(error) => assert_eq!(error.message(), "count failed"),
        other => panic!("expected preserved failure, got {other:?}"),
    }

    // Through a generated adapter end to end: the custom value reaches
    // the pipeline preserved and renders as text on stdout.
    #[command]
    fn count_cmd() -> Count {
        Count(5)
    }

    let commands = AppCommands::compose(|commands| {
        commands.register(count_cmd::COMMAND);
    })
    .unwrap();
    let app = App::new("tool").commands(commands).unwrap();
    let outcome = app.try_run_with_args(["tool", "count-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "count: 5\n");
    assert_eq!(outcome.stderr, "");
}

#[test]
fn checked_invoke_boxes_native_raw_and_custom_preserved() {
    // Native returns keep the raw erased chain Stage 05 tests pin:
    // the boxed value downcasts to the handler's native type.
    let boxed = invoke_native(|| Ok("hello".to_string())).expect("String return is supported");
    let value = boxed.downcast::<String>().expect("native String boxes raw");
    assert_eq!(*value, "hello");

    let boxed = invoke_native(|| Ok(ExitCode::from(3))).expect("ExitCode return is supported");
    let value = boxed
        .downcast::<ExitCode>()
        .expect("native ExitCode boxes raw");
    assert_eq!(*value, ExitCode::from(3));

    // A custom seam type boxes its preserved form so the erased
    // pipeline can render it without knowing the concrete type.
    let boxed = invoke_native(|| Ok(Count(6))).expect("custom seam return is supported");
    let value = boxed
        .downcast::<PreservedNative>()
        .expect("custom seam boxes preserved");
    assert_eq!(*value, PreservedNative::Text("count: 6".to_string()));
}

#[test]
fn native_string_termination_truth_table_in_text_mode() {
    // Non-empty String: verbatim interior, exactly one trailing \n
    // added only when missing.
    assert_eq!(
        render_preserved(String::from("hello\nworld").preserved()),
        (ExitCode::SUCCESS, b"hello\nworld\n".to_vec(), Vec::new())
    );
    assert_eq!(
        render_preserved("plain\n".to_string().preserved()),
        (ExitCode::SUCCESS, b"plain\n".to_vec(), Vec::new())
    );
    assert_eq!(
        render_preserved("x\n\n".to_string().preserved()),
        (ExitCode::SUCCESS, b"x\n\n".to_vec(), Vec::new())
    );
    // Empty String, unit and ExitCode write nothing in text mode.
    assert_eq!(
        render_preserved(String::new().preserved()),
        (ExitCode::SUCCESS, Vec::new(), Vec::new())
    );
    assert_eq!(
        render_preserved(().preserved()),
        (ExitCode::SUCCESS, Vec::new(), Vec::new())
    );
    assert_eq!(
        render_preserved(ExitCode::from(8).preserved()),
        (ExitCode::FAILURE, Vec::new(), Vec::new())
    );

    // Preservation itself does not mutate the String value;
    // termination is the text rendering stage's policy.
    assert_eq!(
        "hello".to_string().preserved(),
        PreservedNative::Text("hello".to_string())
    );
    assert_eq!(String::new().preserved(), PreservedNative::Silent);

    #[command]
    fn hello_cmd() -> String {
        "hello".into()
    }

    #[command]
    fn empty_cmd() -> String {
        String::new()
    }

    let commands = AppCommands::compose(|commands| {
        commands.register(hello_cmd::COMMAND);
        commands.register(empty_cmd::COMMAND);
    })
    .unwrap();
    let app = App::new("tool").commands(commands).unwrap();
    let outcome = app.try_run_with_args(["tool", "hello-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "hello\n");
    assert_eq!(outcome.stderr, "");

    let outcome = app.try_run_with_args(["tool", "empty-cmd"]);
    assert_eq!(outcome.exit_code, ExitCode::SUCCESS);
    assert_eq!(outcome.stdout, "");
    assert_eq!(outcome.stderr, "");
}

// Keep the by-name pins for the compat shim and adapter entry points
// explicit even where a case above exercises them indirectly.
#[test]
fn compat_shim_and_checked_async_entry_points_agree() {
    let boxed = complete(invoke_native_async_erased(|| async {
        Ok("async".to_string())
    }))
    .expect("erased async String return is supported");
    let value = boxed.downcast::<String>().expect("native String boxes raw");
    assert_eq!(*value, "async");

    match normalize_native_return(Box::new("hello".to_string())) {
        CommandOutcome::Success(text) => assert_eq!(text, "hello\n"),
        other => panic!("expected success, got {other:?}"),
    }
}
