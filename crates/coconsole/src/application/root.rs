//! `RootApplication` process entry points: run, run_async, and
//! framework-owned Tokio execution for a standalone root.

use std::ffi::OsString;

use super::*;
use crate::console::{DiagnosticCapture, DiagnosticCaptureFuture};
use crate::core_contracts::command::ExecutionMode;
use crate::core_contracts::error::CommandError;
use crate::dispatch::{AsyncDispatch, SyncDispatch, invoke, invoke_async};
use crate::execution::{
    SyncOutcome, execute_full, execute_full_async, generated_invocation_context, parse,
    resolve_output_mode,
};
use crate::parser::{Invocation, Parser};

#[cfg(feature = "tokio")]
use crate::execution::execute_tokio_full_with;

/// A validated standalone root, separate from hierarchical composition.
///
/// There is no operation that adds a subcommand or a second root:
///
/// ```compile_fail,E0599
/// use coconsole::{Application, command};
///
/// #[command]
/// fn greet() {}
///
/// let root = Application::new("greet").root(greet::COMMAND).unwrap();
/// let _ = root.root(greet::COMMAND);
/// ```
pub struct RootApplication<D> {
    pub(super) application: Application,
    pub(super) descriptor: CommandDescriptor<D>,
}

impl<D> RootApplication<D> {
    /// Name of the executable invocation, independent of the Rust handler name.
    pub fn name(&self) -> &str {
        self.application.identity.name()
    }

    pub(crate) fn services(&self) -> Option<&FrozenServices> {
        self.application.services.as_ref()
    }

    pub(crate) fn hooks(&self) -> Option<&HookSet> {
        self.application.hooks.as_ref()
    }

    #[cfg(feature = "tokio")]
    pub(crate) fn tokio_flavor(&self) -> TokioFlavor {
        self.application.tokio_flavor
    }

    /// Runs one synchronous command from process arguments and returns its status.
    ///
    /// This entry point owns no executor and needs none. If the selected
    /// leaf is an asynchronous command, `run` returns a general failure
    /// without polling it — it never blocks on a hidden runtime and never
    /// silently switches to asynchronous execution.
    /// [`run_async`](Self::run_async) handles asynchronous leaves.
    pub fn run(self) -> ExitCode {
        self.run_inner(None)
    }

    /// Runs one synchronous command with an explicit per-call output
    /// mode.
    ///
    /// The per-call layer outranks the reserved `--json` global flag
    /// and is itself outranked only by the selected leaf's
    /// `#[command(machine = false)]` refusal, which always resolves
    /// text. Unlike [`run`](Self::run), absence of the flag never
    /// decides here: `Machine` selects machine mode even when argv has
    /// no `--json`, and `Text` overrides a present flag back to text.
    /// With the `json` feature off, `Machine` fails before hooks and
    /// handler (exit 1, text diagnostic) unless the leaf refused
    /// machine mode. Help and version stay display text on stdout.
    pub fn run_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_inner(Some(mode))
    }

    fn run_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        self.application.drive(|| {
            self.execute_full(
                self.application.version.as_deref(),
                per_call_mode,
                std::env::args_os(),
            )
        })
    }

    /// Runs one command from process arguments through the asynchronous
    /// path and returns its status when polled.
    ///
    /// The framework owns no runtime and never polls or blocks on behalf of
    /// the caller, so `run_async` only builds the execution future: the
    /// caller's own executor drives it (for example, an application blocks
    /// on this future with the runtime it already owns). Nothing runs until
    /// the future is first polled, and dropping the future cancels the
    /// execution cooperatively. Asynchronous leaves poll through their
    /// generated adapters and may resolve synchronous and asynchronous
    /// dependencies: async singleton waits park on wakers instead of
    /// blocking the executor. Synchronous leaves (and synchronous
    /// constructors) still run inline on the polling thread and may block
    /// it; the framework itself only guarantees it starts no runtime and
    /// calls no `block_on`. Help and version stay display-only and start
    /// neither a handler nor a runtime. An application whose commands are
    /// all synchronous runs through [`run`](Self::run) instead and needs no
    /// executor at all; no Tokio dependency is required by either path.
    pub async fn run_async(self) -> ExitCode {
        self.run_async_inner(None).await
    }

    /// Runs one command through the asynchronous path with an explicit
    /// per-call output mode; precedence and failure
    /// behavior match [`run_with_output_mode`](Self::run_with_output_mode).
    pub async fn run_async_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_async_inner(Some(mode)).await
    }

    async fn run_async_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        // Materialize argv first: `ArgsOs` is not `Send`, and holding it
        // across the await would make this future unspawnable.
        let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
        self.application
            .drive_async(|| {
                self.execute_async_full(self.application.version.as_deref(), per_call_mode, args)
            })
            .await
    }

    /// Runs one command from process arguments on a framework-owned Tokio
    /// runtime and returns its status.
    ///
    /// Available only with the `tokio` feature. This entry point creates
    /// the runtime, drives [`run_async`](Self::run_async) on it to
    /// completion, and drops it before returning — the application owns no
    /// executor setup and no runtime leaks into the caller. The flavor is
    /// `current_thread` unless the application opted in before running —
    /// on the draft with `.tokio_multithread()`, or with this type's
    /// composed setter — under the `tokio-multithread` feature, which
    /// selects `multi_thread` instead; the choice cannot change while an
    /// invocation is in flight and never becomes a runtime-time mutation.
    /// The synchronous
    /// contract is unchanged: [`run`](Self::run) still needs no runtime
    /// (and no Tokio dependency when the feature is off), and the
    /// asynchronous path keeps its caller-polled semantics.
    ///
    /// This entry point expects a synchronous context with no Tokio runtime
    /// current on the thread, typically `main`. Inside an existing runtime
    /// it creates no nested runtime and polls nothing: the call returns a
    /// general failure instead. In that context,
    /// [`run_async`](Self::run_async) runs on the existing runtime. Help and
    /// version return display
    /// text before any runtime is started.
    #[cfg(feature = "tokio")]
    pub fn run_tokio(self) -> ExitCode {
        self.run_tokio_inner(None)
    }

    /// Runs one command on a framework-owned Tokio runtime with an
    /// explicit per-call output mode; precedence and
    /// failure behavior match
    /// [`run_with_output_mode`](Self::run_with_output_mode).
    #[cfg(feature = "tokio")]
    pub fn run_tokio_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_tokio_inner(Some(mode))
    }

    #[cfg(feature = "tokio")]
    fn run_tokio_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        self.application.drive(|| {
            self.execute_tokio_full(
                self.application.version.as_deref(),
                per_call_mode,
                std::env::args_os(),
            )
        })
    }

    /// Opts into the multithread Tokio flavor on an already-composed
    /// application, before running it.
    ///
    /// Mirrors [`CommandApplication::tokio_multithread`]: the flavor
    /// may be declared on the draft with
    /// [`Application::tokio_multithread`] before composition, or set here
    /// after composition and before execution instead — after the terminal
    /// selection the draft setter itself is gone, so this composed setter
    /// is the way to opt in on either composed type. This needs `&mut`
    /// access, so it cannot run while an invocation is in flight (the
    /// entry points consume the application or borrow it); between
    /// repeated in-process invocations the holder of `&mut` may still
    /// change the flavor for later calls. Available only with the
    /// `tokio-multithread` feature.
    #[cfg(feature = "tokio-multithread")]
    pub fn tokio_multithread(&mut self) {
        // Declarative multithread opt-in.
        self.application.tokio_flavor = TokioFlavor::MultiThread;
    }

    /// Executes one command in-process with explicit arguments and
    /// captured framework output.
    ///
    /// This borrows the application instead of consuming it, so the
    /// same composed root can be invoked repeatedly — the entry
    /// point for a consumer-owned persistent loop:
    /// the consumer owns polling, scheduling, restart and
    /// supervision policy and calls this again for the next unit of
    /// work, while the framework starts no loop, supervisor,
    /// scheduler or queue of its own. Each call is one independent
    /// invocation with a fresh
    /// [`CancellationToken`](crate::CancellationToken), per-call hook
    /// execution and service resolution, and the shared frozen
    /// registry; explicit `args` normally start with the invocation
    /// name, like process arguments. With the `signals` opt-in the
    /// bridge is installed for the duration of the call, so a
    /// supported signal cancels the in-flight invocation; between
    /// calls the consumer's loop condition governs shutdown. Runs
    /// the synchronous path unless the multithread flavor was opted
    /// into, in which case it runs the Tokio path; hook `eprintln!`
    /// output is not captured.
    pub fn try_run_with_args<I, T>(&self, args: I) -> ProcessOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        self.try_run_inner(args, None)
    }

    /// Executes one command in-process with explicit arguments, captured
    /// framework output, and an explicit per-call output mode
    ///; precedence and failure behavior match
    /// [`run_with_output_mode`](Self::run_with_output_mode). This is
    /// the captured shape in-process consumers and tests use instead
    /// of forging a `--json` argv token.
    pub fn try_run_with_args_and_output_mode<I, T>(
        &self,
        args: I,
        mode: OutputMode,
    ) -> ProcessOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        self.try_run_inner(args, Some(mode))
    }

    fn try_run_inner<I, T>(&self, args: I, per_call_mode: Option<OutputMode>) -> ProcessOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        #[cfg(feature = "tokio")]
        let use_tokio = matches!(self.application.tokio_flavor, TokioFlavor::MultiThread);
        #[cfg(not(feature = "tokio"))]
        let _use_tokio = false;
        self.application.drive_captured(|| {
            #[cfg(feature = "tokio")]
            {
                if use_tokio {
                    self.execute_tokio_full(
                        self.application.version.as_deref(),
                        per_call_mode,
                        args,
                    )
                } else {
                    self.execute_full(self.application.version.as_deref(), per_call_mode, args)
                }
            }
            #[cfg(not(feature = "tokio"))]
            {
                self.execute_full(self.application.version.as_deref(), per_call_mode, args)
            }
        })
    }

    pub(crate) fn execute_full<I, T>(
        &self,
        version: Option<&str>,
        per_call_mode: Option<OutputMode>,
        args: I,
    ) -> ExecOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        execute_full(
            Parser::root_with_inputs(self.name(), root_descriptor(self).metadata().inputs())
                .and_then(|parser| parse(parser, version, args)),
            |input| {
                let mut context =
                    generated_invocation_context(self.name(), input, ExecutionMode::Sync);
                let descriptor = root_descriptor(self);
                let output_mode = resolve_output_mode(
                    per_call_mode,
                    input,
                    descriptor.metadata().machine_disabled(),
                );
                // Handler diagnostic capture: entered for the
                // whole synchronous dispatch when machine.
                let capture = DiagnosticCapture::for_mode(output_mode);
                let _capture_guard = capture.enter();
                let (result, secondary) = invoke(SyncDispatch {
                    context: &mut context,
                    input,
                    globals: None,
                    services: self.services(),
                    hooks: self.hooks(),
                    sync_adapter: descriptor.sync_adapter(),
                    mode_rejection: None,
                    output_mode,
                });
                (result, secondary, output_mode, capture.take())
            },
        )
    }

    pub(crate) async fn execute_async_full<I, T>(
        &self,
        version: Option<&str>,
        per_call_mode: Option<OutputMode>,
        args: I,
    ) -> ExecOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        execute_full_async(
            Parser::root_with_inputs(self.name(), root_descriptor(self).metadata().inputs())
                .and_then(|parser| parse(parser, version, args)),
            |input| async move { self.dispatch_async(&input, per_call_mode).await },
        )
        .await
    }

    #[cfg(feature = "tokio")]
    pub(crate) fn execute_tokio_full<I, T>(
        &self,
        version: Option<&str>,
        per_call_mode: Option<OutputMode>,
        args: I,
    ) -> ExecOutcome
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        execute_tokio_full_with(
            self.tokio_flavor(),
            Parser::root_with_inputs(self.name(), root_descriptor(self).metadata().inputs())
                .and_then(|parser| parse(parser, version, args)),
            per_call_mode,
            |_input| root_descriptor(self).metadata().machine_disabled(),
            |input| async move { self.dispatch_async(&input, per_call_mode).await },
        )
    }

    async fn dispatch_async(
        &self,
        input: &Invocation,
        per_call_mode: Option<OutputMode>,
    ) -> ExecOutcome {
        let mut context = generated_invocation_context(self.name(), input, ExecutionMode::Async);
        let descriptor = root_descriptor(self);
        let output_mode = resolve_output_mode(
            per_call_mode,
            input,
            descriptor.metadata().machine_disabled(),
        );
        // Handler diagnostic capture: entered per poll
        // segment by the wrapper future when machine.
        let capture = DiagnosticCapture::for_mode(output_mode);
        let (result, secondary) = DiagnosticCaptureFuture::new(
            capture.clone(),
            invoke_async(AsyncDispatch {
                context: &mut context,
                input,
                globals: None,
                services: self.services(),
                hooks: self.hooks(),
                sync_adapter: descriptor.sync_adapter(),
                async_adapter: descriptor.async_adapter(),
                output_mode,
            }),
        )
        .await;
        (result, secondary, output_mode, capture.take())
    }
}

/// Generate one plain (non-`_full`) root executor delegating to its
/// `_full` method counterpart, surfacing dropped diagnostics and
/// discarding secondary failures. The non-async arm also serves the
/// Tokio plain form (same signature and body; the caller passes the
/// `cfg` attribute in).
macro_rules! root_plain {
    ($(#[$attr:meta])* async fn $name:ident = $full:ident) => {
        $(#[$attr])*
        pub async fn $name<D, I, T>(
            root: &RootApplication<D>,
            version: Option<&str>,
            args: I,
        ) -> Result<SyncOutcome, CommandError>
        where
            I: IntoIterator<Item = T>,
            T: Into<OsString> + Clone,
        {
            crate::execution::plain_result(root.$full(version, None, args).await)
        }
    };
    ($(#[$attr:meta])* fn $name:ident = $full:ident) => {
        $(#[$attr])*
        pub fn $name<D, I, T>(
            root: &RootApplication<D>,
            version: Option<&str>,
            args: I,
        ) -> Result<SyncOutcome, CommandError>
        where
            I: IntoIterator<Item = T>,
            T: Into<OsString> + Clone,
        {
            crate::execution::plain_result(root.$full(version, None, args))
        }
    };
}

root_plain! {
 /// Parses and executes a declaratively composed root without an async runtime.
 ///
 /// The plain executor discards secondary after/finally failures;
 /// the crate-internal full form retains them. The application
 /// process paths use the full form.
    #[doc(hidden)]
    fn execute_root = execute_full
}

root_plain! {
 /// Parses and asynchronously executes a declaratively composed root.
 ///
 /// Help and version stay display-only: no handler is polled and no
 /// service is constructed for them. An asynchronous leaf runs
 /// through its generated async adapter; a synchronous leaf runs
/// inline on the polling thread and may block it. The framework
 /// starts no runtime and calls no `block_on`; the caller polls the
 /// returned future.
    #[doc(hidden)]
    async fn execute_root_async = execute_async_full
}

root_plain! {
 /// Parses and runs a root on a framework-owned Tokio runtime.
 ///
 /// The flavor is the one declared before running (see
 /// [`TokioFlavor`]); parsing runs first, so help and version return
 /// display text without starting a runtime or polling a handler. An
 /// invocation is driven with `block_on` on a runtime built for this
 /// call and dropped when it returns; see `block_on_tokio` for the
 /// nested-runtime refusal.
    #[cfg(feature = "tokio")]
    #[doc(hidden)]
    fn execute_root_tokio = execute_tokio_full
}
