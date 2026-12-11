//! `RootApplication` process entry points: run, run_async, and
//! framework-owned Tokio execution for a standalone root.

use super::*;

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
}
