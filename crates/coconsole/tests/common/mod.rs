//! Helpers shared by this crate's integration tests.
//!
//! Each integration test file is its own crate, so shared helpers live
//! here and are pulled in with `mod common;`. The facade must not take a
//! dev-dependency on `coconsole-testing` (see
//! `docs/architecture/crate-boundaries.md`), so this module is the
//! in-crate sharing point.

#![allow(dead_code, unused_imports)]

use std::sync::{Barrier, Mutex, MutexGuard, OnceLock};

/// The confined internal surface for integration tests: test files
/// name hidden items through this module only (TO-INT-01), never via
/// `coconsole::__internal` directly.
pub use coconsole::CommandError;

pub use coconsole::__internal::{
    Availability, CommandDescriptor, CommandIdentity, CommandMetadata, CommandName, CommandOutcome,
    ConstructorMode, ExecutionMode, FlagInput, FlagMode, FlagRules, InputKind, Invocation,
    LifecyclePhase, NativeReturn, NativeValue, ParseOutcome, Parser, PreservedNative,
    ProjectedOptions, PublicInput, SchemaVersion, ServiceDescriptor, ServiceIdentity,
    ServiceLifetime, ShortFlag, SyncOutcome, TypedServiceInvoker, Validation, bind_value_flag,
    execute_nested, execute_nested_async, execute_root, execute_root_async, flag_switch,
    generated_command, generated_invocation_context, invoke_native, invoke_native_async_erased,
    invoke_native_erased, invoke_native_with_mode, normalize_command_output,
    normalize_command_output_preserved, normalize_native_return, prepare_value_flag,
    preserve_erased_native_return, project_global_options, render_text, root_descriptor,
    validate_command_spellings, validate_flag_rules,
};

#[cfg(feature = "tokio")]
pub use coconsole::__internal::{TokioFlavor, execute_nested_tokio, execute_root_tokio};
use coconsole::{Application, Commands, FrozenServices, HookSet, Services, command, service};
use coconsole_test_support::SharedBuffer;

/// Shared call recorder for the hook-dispatch tests (generic log lives
/// in `coconsole-test-support`).
pub use coconsole_test_support::{record_call as record, take_calls};

/// Removes ANSI styling from raw parser display text, so usage
/// assertions read identically with and without the `color`
/// feature (ADR-31). Captured pipeline output is already plain.
pub fn plain(text: &str) -> String {
    if !text.as_bytes().contains(&0x1b) {
        return text.to_string();
    }
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != 0x1b {
            out.push(bytes[index]);
            index += 1;
            continue;
        }
        index += 1;
        match bytes.get(index) {
            Some(b'[') => {
                index += 1;
                while index < bytes.len() && !(0x40..=0x7e).contains(&bytes[index]) {
                    index += 1;
                }
                index += 1;
            }
            Some(b']') => {
                index += 1;
                while index < bytes.len()
                    && bytes[index] != 0x07
                    && !(bytes[index] == 0x1b && bytes.get(index + 1) == Some(&b'\\'))
                {
                    index += 1;
                }
                if index < bytes.len() && bytes[index] == 0x07 {
                    index += 1;
                } else if index + 1 < bytes.len() {
                    index += 2;
                }
            }
            Some(_) => index += 1,
            None => {}
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Unwrap a synchronous outcome that returned a `String` handler value.
pub fn returned(outcome: SyncOutcome) -> String {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected handler result")
    };
    *value.downcast::<String>().unwrap()
}

/// Unwrap a synchronous outcome that returned a `Result<String, CommandError>`.
pub fn returned_result(outcome: SyncOutcome) -> Result<String, CommandError> {
    let SyncOutcome::Returned(value) = outcome else {
        panic!("expected handler result")
    };
    *value.downcast::<Result<String, CommandError>>().unwrap()
}

#[service]
pub fn config() -> String {
    "ready".to_string()
}

/// Registry holding only the shared `config` service.
pub fn registry() -> FrozenServices {
    registry_with(|services| {
        services.register(config::SERVICE).unwrap();
    })
}

/// Builds a frozen registry by running `register` over a fresh
/// composition (service/hook descriptor registration for a scenario).
pub fn registry_with(register: impl FnOnce(&mut Services)) -> FrozenServices {
    let mut services = Services::new();
    register(&mut services);
    services.freeze()
}

#[command]
pub fn sync_leaf() -> String {
    record("handler");
    "sync-result".to_string()
}

#[command]
pub async fn async_leaf() -> String {
    record("handler");
    "async-result".to_string()
}

#[command]
pub fn sync_failing_leaf() -> Result<String, CommandError> {
    record("handler");
    Err(CommandError::invalid_usage("handler failed"))
}

#[command]
pub async fn async_failing_leaf() -> Result<String, CommandError> {
    record("handler");
    Err(CommandError::general("async handler failed"))
}

#[command]
pub fn sync_injected_leaf(config: String) -> String {
    record("handler");
    config
}

/// Message-only build error fixture (generic form in `coconsole-test-support`).
pub use coconsole_test_support::{MessageError, OuterError, RootError};

#[cfg(feature = "tokio")]
pub fn flavor() -> &'static str {
    use tokio::runtime::{Handle, RuntimeFlavor};

    match Handle::current().runtime_flavor() {
        RuntimeFlavor::CurrentThread => "current_thread",
        RuntimeFlavor::MultiThread => "multi_thread",
        _ => "other",
    }
}

#[cfg(feature = "tokio")]
pub fn outer_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
}

#[cfg(feature = "tokio")]
#[command]
pub async fn show() -> String {
    flavor().to_owned()
}

#[cfg(feature = "tokio")]
#[command(name = "plain")]
pub fn plain_leaf() -> String {
    "plain".to_owned()
}

#[cfg(feature = "tokio")]
#[command]
pub async fn greet(#[arg] name: String) -> String {
    format!("{name} on {}", flavor())
}

/// Drive `app` inside a caller-owned runtime and assert the framework
/// refuses to create a nested runtime or poll the handler.
#[cfg(feature = "tokio")]
pub fn assert_nested_runtime_rejected<D>(app: &coconsole::RootApplication<D>) {
    use coconsole::__internal::execute_root_tokio;

    outer_runtime().block_on(async {
        let outcome = execute_root_tokio(app, None, ["tool"]);
        let error = outcome.expect_err("nested runtime must be rejected, not silently created");
        assert!(
            error.message().contains("already inside a Tokio runtime"),
            "{error}"
        );
        assert!(error.message().contains("run_async"), "{error}");
        assert_eq!(error.exit_code(), 1);
    });
}

/// Drive `app` with `--help` inside a caller-owned runtime and assert the
/// display text returns without starting a runtime or polling a handler.
#[cfg(feature = "tokio")]
pub fn assert_help_inside_runtime<D>(app: &coconsole::RootApplication<D>) {
    use coconsole::__internal::{SyncOutcome, execute_root_tokio};

    outer_runtime().block_on(async {
        let outcome = execute_root_tokio(app, None, ["tool", "--help"]).unwrap();
        assert!(matches!(outcome, SyncOutcome::Display(text) if text.contains("tool")));
    });
}

/// Run a root leaf with the given hooks/services and return its outcome.
pub fn exec_root_sync<D>(
    services: Option<FrozenServices>,
    hooks: HookSet,
    descriptor: CommandDescriptor<D>,
) -> Result<SyncOutcome, CommandError> {
    let mut draft = Application::new("tool").hooks(hooks);
    if let Some(services) = services {
        draft = draft.services(services);
    }
    let app = draft.root(descriptor).unwrap();
    execute_root(&app, None, ["tool"])
}

/// Tokio counterpart of [`exec_root_sync`].
#[cfg(feature = "tokio")]
pub fn exec_root_tokio<D>(
    services: Option<FrozenServices>,
    hooks: HookSet,
    descriptor: CommandDescriptor<D>,
) -> Result<SyncOutcome, CommandError> {
    let mut draft = Application::new("tool").hooks(hooks);
    if let Some(services) = services {
        draft = draft.services(services);
    }
    let app = draft.root(descriptor).unwrap();
    coconsole::__internal::execute_root_tokio(&app, None, ["tool"])
}

/// Async counterpart of [`exec_root_sync`].
pub async fn exec_root_async<D>(
    services: Option<FrozenServices>,
    hooks: HookSet,
    descriptor: CommandDescriptor<D>,
) -> Result<SyncOutcome, CommandError> {
    let mut draft = Application::new("tool").hooks(hooks);
    if let Some(services) = services {
        draft = draft.services(services);
    }
    let app = draft.root(descriptor).unwrap();
    execute_root_async(&app, None, ["tool"]).await
}

/// Run a nested leaf with the given hooks/services and return its outcome.
pub fn exec_nested_sync<D>(
    services: Option<FrozenServices>,
    hooks: HookSet,
    descriptor: CommandDescriptor<D>,
    args: &[&str],
) -> Result<SyncOutcome, CommandError> {
    let commands = Commands::compose(|commands| {
        commands.register(descriptor);
    })
    .unwrap();
    execute_nested(
        "tool",
        &commands,
        &[],
        services.as_ref(),
        Some(&hooks),
        None,
        args.iter().copied(),
    )
}

/// Async counterpart of [`exec_nested_sync`].
pub async fn exec_nested_async<D>(
    services: Option<FrozenServices>,
    hooks: HookSet,
    descriptor: CommandDescriptor<D>,
    args: &[&str],
) -> Result<SyncOutcome, CommandError> {
    let commands = Commands::compose(|commands| {
        commands.register(descriptor);
    })
    .unwrap();
    execute_nested_async(
        "tool",
        &commands,
        &[],
        services.as_ref(),
        Some(&hooks),
        None,
        args.iter().copied(),
    )
    .await
}

/// Serializes tests that share process-wide counters/statics in this
/// binary. Poison-tolerant: a panicking holder does not wedge later cases.
pub static SERIAL: Mutex<()> = Mutex::new(());

pub fn lock_serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Per-binary holder for console pointer captures
/// (console_handler_injection cases).
pub static CONSOLE_PTRS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Per-binary hook call log (lifecycle_hooks record cases).
pub static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Shared capture barrier for concurrent machine-output cases.
pub static CAPTURE_BARRIER: OnceLock<Barrier> = OnceLock::new();

/// Shared stdout buffer for stream-injection cases (one per test binary).
pub fn stdout_buffer() -> SharedBuffer {
    static BUFFER: OnceLock<SharedBuffer> = OnceLock::new();
    BUFFER.get_or_init(SharedBuffer::new).clone()
}

/// Shared stderr buffer for stream-injection cases (one per test binary).
pub fn stderr_buffer() -> SharedBuffer {
    static BUFFER: OnceLock<SharedBuffer> = OnceLock::new();
    BUFFER.get_or_init(SharedBuffer::new).clone()
}
