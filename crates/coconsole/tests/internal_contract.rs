//! Direct-by-name pins for `__internal` ABI symbols with no by-name
//! regression test (issue #11 inventory; see
//! `docs/architecture/internal-contract-inventory.md`).
//!
//! These symbols were previously exercised only indirectly through
//! generated adapters. Naming them here makes a rename or signature
//! change fail a focused test instead of a macro expansion elsewhere.

use std::{any::Any, cell::Cell, error::Error as _, io};

use coconsole::__internal::{
    CommandError, CommandIdentity, CommandMetadata, CommandName, CommandOutcome,
    CommandSpellingCollision, FlagInput, FlagMode, FlagRules, GlobalFlags, InputKind, Invocation,
    NativeValue, OutputMode, PreparedValueFlag, PreservedNative, PublicInput, ResolveError,
    SchemaVersion, Validation, generated_globals, invoke_native, invoke_native_async,
    invoke_native_async_erased, invoke_native_async_with_mode, invoke_native_erased,
    invoke_native_with_mode, missing_service_registry, normalize_command_output_preserved,
    normalize_native_return, prepare_value_flag, resolve_service_error, take_globals,
    validate_command_spellings,
};
use coconsole::CommandOutput;
use coconsole_test_support::complete;

#[test]
fn invoke_native_rejects_unsupported_return_before_handler_runs() {
    // D28 runtime guard: an unsupported erased return type fails before
    // the handler closure is evaluated. The compile-checked generated
    // path is `invoke_native` (06.08 bound); this pins the erased layer.
    let ran = Cell::new(false);
    let result = invoke_native_erased(|| {
        ran.set(true);
        Ok(17_u16)
    });
    let error = result.expect_err("unsupported return must fail");
    assert!(!ran.get());
    assert!(error.message().contains("unsupported handler return"));
}

#[test]
fn invoke_native_boxes_supported_return_into_the_erasure_chain() {
    // Erasure chain pinned end to end: boxed native value ->
    // SyncOutcome::Returned -> normalize_native_return (06.08 seam).
    let boxed = invoke_native(|| Ok("hello".to_string())).expect("String return is supported");
    let value = boxed
        .downcast::<String>()
        .expect("boxed value keeps its native type");
    assert_eq!(*value, "hello");

    let outcome = normalize_native_return(Box::new("hello".to_string()));
    match outcome {
        CommandOutcome::Success(text) => assert_eq!(text, "hello\n"),
        other => panic!("expected success, got {other:?}"),
    }
}

#[test]
fn invoke_native_async_rejects_unsupported_return_before_handler_future() {
    let ran = Cell::new(false);
    let result = complete(invoke_native_async_erased(|| {
        ran.set(true);
        async move { Ok(17_u16) }
    }));
    let error = result.expect_err("unsupported return must fail");
    assert!(!ran.get());
    assert!(error.message().contains("unsupported handler return"));
}

#[test]
fn invoke_native_async_boxes_supported_return() {
    let boxed = complete(invoke_native_async(|| async { Ok("async".to_string()) }))
        .expect("String return is supported");
    let value = boxed.downcast::<String>().expect("native String boxes");
    assert_eq!(*value, "async");
}

/// Text-only custom type for the mode-guard pins (#20).
struct Words;

impl CommandOutput for Words {
    fn render_text(&self) -> Option<String> {
        Some("words".to_string())
    }
}

impl NativeValue for Words {
    fn preserved_value(self) -> PreservedNative {
        normalize_command_output_preserved(self)
    }
}

#[test]
fn output_mode_defaults_to_text() {
    assert_eq!(OutputMode::default(), OutputMode::Text);
    assert!(!OutputMode::Text.is_machine());
    assert!(OutputMode::Machine.is_machine());
}

#[test]
fn invoke_native_with_mode_rejects_text_only_before_the_handler() {
    let ran = Cell::new(false);
    let error = invoke_native_with_mode(OutputMode::Machine, || {
        ran.set(true);
        Ok::<Words, CommandError>(Words)
    })
    .expect_err("text-only return must be rejected in machine mode");
    assert!(!ran.get());
    assert!(error.message().contains("no JSON capability"));

    let boxed = invoke_native_with_mode(OutputMode::Text, || Ok::<Words, CommandError>(Words))
        .expect("text mode runs a text-only return");
    assert_eq!(
        *boxed
            .downcast::<PreservedNative>()
            .expect("custom boxes preserved"),
        PreservedNative::Custom {
            text: Some("words".to_string()),
            json: None,
        }
    );

    let ran = Cell::new(false);
    let error = complete(invoke_native_async_with_mode(OutputMode::Machine, || {
        ran.set(true);
        async move { Ok::<Words, CommandError>(Words) }
    }))
    .expect_err("async text-only return must be rejected in machine mode");
    assert!(!ran.get());
    assert!(error.message().contains("no JSON capability"));
}

#[test]
fn normalize_command_output_preserved_captures_json_only_when_capable() {
    struct Capable;
    impl CommandOutput for Capable {
        const JSON_CAPABLE: bool = true;

        fn render_text(&self) -> Option<String> {
            Some("words".to_string())
        }

        fn render_json(&self) -> Option<String> {
            Some("{\"words\":true}".to_string())
        }
    }

    assert_eq!(
        normalize_command_output_preserved(Capable),
        PreservedNative::Custom {
            text: Some("words".to_string()),
            json: Some("{\"words\":true}".to_string()),
        }
    );
    assert_eq!(
        normalize_command_output_preserved(Words),
        PreservedNative::Custom {
            text: Some("words".to_string()),
            json: None,
        }
    );
}

fn count_option() -> PublicInput<'static> {
    PublicInput::new(
        CommandName::new("count"),
        InputKind::Flag {
            mode: FlagMode::Value,
            short: None,
            aliases: &[],
            required: false,
            repeatable: false,
        },
        Validation::None,
    )
    .with_flag_rules(FlagRules::new(Some("7"), &[], &[]))
}

#[test]
fn prepared_value_flag_binds_decoded_default_and_explicit_value() {
    let prepared: PreparedValueFlag<'_, i32> =
        prepare_value_flag(&count_option()).expect("value option prepares");
    assert_eq!(prepared.bind(None).expect("default binds"), 7);

    let prepared: PreparedValueFlag<'_, i32> =
        prepare_value_flag(&count_option()).expect("value option prepares");
    let explicit = prepared
        .bind(Some(FlagInput::Value("9")))
        .expect("explicit value binds");
    assert_eq!(explicit, 9);
}

#[test]
fn prepared_value_flag_rejects_repeat_occurrence() {
    let prepared: PreparedValueFlag<'_, i32> =
        prepare_value_flag(&count_option()).expect("value option prepares");
    let values = vec!["1".to_string(), "2".to_string()];
    let error = prepared
        .bind(Some(FlagInput::Values(&values)))
        .expect_err("repeat occurrence must fail");
    assert_eq!(
        error.message(),
        "option '--count' cannot be used multiple times"
    );
    assert_eq!(error.exit_code(), 2);
}

fn bind_globals(_input: &Invocation) -> Result<Box<dyn Any>, CommandError> {
    Ok(Box::new(41_u32))
}

#[test]
fn generated_globals_constructs_by_signature() {
    let globals: GlobalFlags = generated_globals(&[], bind_globals);
    // Signature pin only: GlobalFlags fields are crate-private, so
    // pairing cannot be observed from here (macro fixtures cover it).
    let _ = globals;
}

#[test]
fn take_globals_moves_the_opted_in_group_and_rejects_mismatch() {
    let value = take_globals::<u32>(Some(Box::new(41_u32))).expect("matching type moves");
    assert_eq!(value, 41);

    let missing = take_globals::<u32>(None).expect_err("absent group must fail");
    assert!(
        missing
            .message()
            .contains("requires a declared application flag group")
    );

    let wrong = take_globals::<String>(Some(Box::new(41_u32)))
        .expect_err("different declared type must fail");
    assert!(wrong.message().contains("different #[globals] type"));
}

#[test]
fn missing_service_registry_reports_the_required_service() {
    let error = missing_service_registry("Reader");
    assert_eq!(
        error.message(),
        "command requires service 'Reader' but the application supplied no frozen \
         service registry"
    );
    assert_eq!(error.exit_code(), 1);
}

#[test]
fn resolve_service_error_preserves_message_and_source() {
    let error = resolve_service_error::<io::Error>(ResolveError::Missing { name: "Reader" });
    assert_eq!(error.message(), "service 'Reader' is not registered");
    assert_eq!(error.exit_code(), 1);
    assert!(error.source().is_some());
}

#[test]
fn spelling_collision_names_the_shared_spelling() {
    // CommandSpellingCollision is pinned by name: distinct declared
    // names sharing one effective spelling identify both declarations.
    let metadata = |declared: &'static str, effective: &'static str| {
        CommandMetadata::new(
            CommandIdentity::new(CommandName::new(declared), CommandName::new(effective), &[]),
            SchemaVersion::new(1),
            &[],
        )
    };
    let scope = [
        metadata("build-project", "build"),
        metadata("inspect-project", "build"),
    ];
    let collision: CommandSpellingCollision<'_> =
        validate_command_spellings(&scope).expect_err("duplicate spelling must fail");
    assert_eq!(collision.spelling.as_str(), "build");
    assert_eq!(collision.first.as_str(), "build-project");
    assert_eq!(collision.second.as_str(), "inspect-project");

    validate_command_spellings(&scope[..1]).expect("single declaration is valid");
}

/// Typed-secret boundary at the invoke seam (#26): secret-carrying
/// returns run the handler (no pre-handler capability rejection in
/// either mode) and box the fixed secret failure before rendering.
#[test]
fn secret_returns_box_the_fixed_failure_in_both_modes_sync_and_async() {
    use coconsole::Secret;

    for mode in [OutputMode::Text, OutputMode::Machine] {
        let ran = Cell::new(false);
        let boxed = invoke_native_with_mode(mode, || {
            ran.set(true);
            Ok(Secret::new("hunter2-secret-value".to_string()))
        })
        .expect("secret return reaches normalization");
        assert!(
            ran.get(),
            "handler runs so detection stays at normalization"
        );
        assert_eq!(
            *boxed
                .downcast::<PreservedNative>()
                .expect("secret boxes preserved failure"),
            PreservedNative::Failure(CommandError::general("typed secret reached command output"))
        );

        let boxed = complete(invoke_native_async_with_mode(mode, || async {
            Ok::<_, CommandError>(Secret::new("hunter2-secret-value".to_string()))
        }))
        .expect("async secret return reaches normalization");
        assert_eq!(
            *boxed
                .downcast::<PreservedNative>()
                .expect("async secret boxes preserved failure"),
            PreservedNative::Failure(CommandError::general("typed secret reached command output"))
        );
    }

    let boxed = invoke_native(|| {
        Ok(Ok::<_, CommandError>(Secret::new(
            "hunter2-secret-value".to_string(),
        )))
    })
    .expect("Ok(Secret) reaches normalization");
    assert_eq!(
        *boxed
            .downcast::<PreservedNative>()
            .expect("Ok(Secret) boxes preserved failure"),
        PreservedNative::Failure(CommandError::general("typed secret reached command output"))
    );
}

/// A genuine `Err` from a `Result<Secret<_>, CommandError>` return
/// keeps its own classification at the invoke seam (#26, Kodus):
/// only the success form becomes the fixed secret failure.
#[test]
fn secret_result_err_boxes_its_own_failure() {
    use coconsole::Secret;

    let boxed = invoke_native(|| {
        Ok(Err::<Secret<String>, CommandError>(
            CommandError::invalid_usage("--user is required"),
        ))
    })
    .expect("handler Err reaches preservation");
    assert_eq!(
        *boxed
            .downcast::<PreservedNative>()
            .expect("err boxes preserved failure"),
        PreservedNative::Failure(CommandError::invalid_usage("--user is required"))
    );
}
