//! Helpers shared by this crate's integration tests.
//!
//! Each integration test file is its own crate, so shared helpers live
//! here and are pulled in with `mod common;`. The facade must not take a
//! dev-dependency on `coconsole-testing` (see
//! `docs/architecture/crate-boundaries.md`), so this module is the
//! in-crate sharing point.

#![allow(dead_code, unused_imports)]

use std::sync::Mutex;

use coconsole::__internal::{
    CommandDescriptor, SyncOutcome, execute_nested, execute_nested_async, execute_root,
    execute_root_async,
};
use coconsole::{
    Application, CommandError, Commands, FrozenServices, HookSet, Services, command, service,
};

/// Shared call recorder for the hook-dispatch tests: one sequential test
/// owns the static so scenarios cannot race.
pub static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn record(value: impl Into<String>) {
    CALLS.lock().unwrap().push(value.into());
}

pub fn take_calls() -> Vec<String> {
    core::mem::take(&mut *CALLS.lock().unwrap())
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
    let mut services = Services::new();
    services.register(config::SERVICE).unwrap();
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

#[derive(Debug, PartialEq, Eq)]
pub struct BuildError(pub &'static str);

impl core::fmt::Display for BuildError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for BuildError {}

#[derive(Debug)]
pub struct RootError;

impl core::fmt::Display for RootError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("root boom")
    }
}

impl std::error::Error for RootError {}

#[derive(Debug)]
pub struct OuterError(pub RootError);

impl core::fmt::Display for OuterError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("outer boom")
    }
}

impl std::error::Error for OuterError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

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
#[command]
pub fn plain() -> String {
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
