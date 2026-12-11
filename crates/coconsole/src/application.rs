//! Declarative application composition with synchronous and asynchronous
//! entry points.

use std::process::ExitCode;

use coconsole_container::FrozenServices;
use coconsole_core::{ApplicationIdentity, metadata::CommandName};

use crate::{
    CommandSet, HookSet,
    commands::{CommandDescriptor, RegistrationError, validate_single_command},
    execution::{
        execute_application_async_full, execute_application_full, execute_root_async_full,
        execute_root_full,
    },
    text_output::{OutputMode, write_process_result_full},
};

#[cfg(feature = "tokio")]
use crate::execution::{TokioFlavor, execute_application_tokio_full, execute_root_tokio_full};

/// The invocation name supplied at the root must be one CLI token, exactly
/// like a command spelling: composition fails before any parser or handler
/// sees the application when it is empty, an option, or contains whitespace.
fn validate_application_name(name: &str) -> Result<(), RegistrationError> {
    if CommandName::new(name).is_cli_token() {
        Ok(())
    } else {
        Err(RegistrationError::InvalidApplicationName {
            name: name.to_owned(),
        })
    }
}

/// Starts composing a declarative root or explicitly registered command tree.
///
/// This is the one explicit entrypoint for application composition.
/// `Application::new` receives the invocation name; optional `.version(..)`,
/// `.services(..)`, `.hooks(..)`, and — with the `tokio-multithread` feature —
/// `.tokio_multithread()` supply root metadata, the frozen service
/// registry, the validated lifecycle hook set, and the declarative Tokio
/// runtime flavor; exactly one terminal selection completes the composition:
///
/// - [`root`](Self::root) selects one generated command declaration as a
///   standalone root without subcommands.
/// - [`commands`](Self::commands) selects a tree already validated by
///   [`Commands::compose`](crate::Commands::compose).
///
/// Both selections validate before publishing: the application name must be
/// a single non-option token, a root declaration must satisfy the same
/// spelling, collision, and input rules as explicit registration, and a
/// command tree arrives validated by `Commands::compose`. Those checks
/// report [`RegistrationError`] at selection time. Parser-specific checks
/// (such as rejecting reserved option spellings) still run when the parser
/// is built at the start of execution, before any handler runs. Composition
/// runs no handler and constructs no service; injected parameters resolve
/// only for the selected leaf, after CLI binding.
///
/// An empty command tree is a valid composition with no leaf to invoke:
/// `--help` displays the root, and when `.version(..)` is supplied
/// `--version`/`-V` displays the version; any other invocation is a usage
/// error.
pub struct Application {
    identity: ApplicationIdentity,
    version: Option<String>,
    services: Option<FrozenServices>,
    hooks: Option<HookSet>,
    #[cfg(feature = "tokio")]
    tokio_flavor: TokioFlavor,
    #[cfg(feature = "signals")]
    signals_enabled: bool,
}

/// Installs the signal-to-cancellation bridge for one process entry
/// when the application opted in; otherwise does nothing. On
/// installation failure the invocation does not run.
#[cfg(feature = "signals")]
fn begin_signal_bridge(enabled: bool) -> Result<(), crate::CommandError> {
    // Signal-to-cancellation bridge (#212).
    crate::signals::set_enabled(enabled);
    if enabled {
        crate::signals::install().map_err(|error| {
            crate::CommandError::general(format!("failed to install signal handler: {error}"))
        })
    } else {
        Ok(())
    }
}

/// Detaches the finished invocation from the signal bridge.
#[cfg(feature = "signals")]
fn end_signal_bridge(enabled: bool) {
    // Signal-to-cancellation bridge (#212).
    if enabled {
        crate::signals::clear();
    }
}

/// Installs the bridge for one in-process invocation, rendering
/// an installation failure as captured process output instead of
/// writing to the process streams like the `run*` entry points do.
#[cfg(feature = "signals")]
fn begin_captured_signal_bridge(enabled: bool) -> Result<(), ProcessOutcome> {
    // Persistent in-process invocations (#214).
    begin_signal_bridge(enabled).map_err(|error| {
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let exit_code = crate::text_output::render_captured(
            Err(error),
            &[],
            OutputMode::Text,
            &mut stdout,
            &mut stderr,
        );
        ProcessOutcome {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }
    })
}

impl Application {
    /// Sets the invocation name used by the standalone application.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            identity: ApplicationIdentity::new(name),
            version: None,
            services: None,
            hooks: None,
            #[cfg(feature = "tokio")]
            tokio_flavor: TokioFlavor::CurrentThread,
            #[cfg(feature = "signals")]
            signals_enabled: false,
        }
    }

    /// Supplies the frozen registry unannotated handler parameters resolve from.
    ///
    /// Declaration does not change: command, CLI-argument, and global
    /// metadata stay in `#[command]` signatures, and an unannotated parameter
    /// names its service. Only the selected handler's parameters resolve,
    /// after CLI binding and before the handler runs; help, version, and
    /// parser or input-binding errors construct nothing. An
    /// `invalid_usage` error returned by the handler itself occurs after
    /// construction. Asynchronous handlers run only through the `run_async`
    /// entry points; the synchronous `run` rejects them without polling
    /// instead of blocking or switching execution modes.
    pub fn services(mut self, services: FrozenServices) -> Self {
        self.services = Some(services);
        self
    }

    /// Supplies the validated lifecycle hook set for every invocation.
    ///
    /// The set arrives already validated by
    /// [`Hooks::compose`](crate::Hooks::compose). Before hooks run in
    /// registration order after parsing and global binding and before the
    /// selected handler, on the synchronous, asynchronous, and Tokio entry
    /// points alike; injected hook parameters resolve from the same frozen
    /// registry as handler parameters. A failing before hook is returned as
    /// the invocation's primary failure: later before hooks and the handler
    /// do not run. An asynchronous before hook on the synchronous path is
    /// rejected without being polled; such hooks run through
    /// [`run_async`](RootApplication::run_async) instead, while synchronous
    /// hooks run inline on the asynchronous path.
    /// Help and version run no hooks. Once the handler outcome exists,
    /// after hooks run in reverse registration order on every entry point
    /// and leave that outcome unchanged; hooks receive only the frozen
    /// service registry, never the outcome itself. An asynchronous after
    /// hook never runs on the synchronous path, while synchronous after
    /// hooks still run. Finally hooks run in reverse registration order
    /// at the end of every initiated invocation — after handler success
    /// or failure, a failing before hook, a failed global binding, or a
    /// missing execution path alike — and likewise leave the primary
    /// outcome unchanged; an asynchronous finally hook never runs on the
    /// synchronous path, while synchronous finally hooks still run.
    /// A second call replaces the previously supplied set.
    pub fn hooks(mut self, hooks: HookSet) -> Self {
        self.hooks = Some(hooks);
        self
    }

    /// Enables the built-in root version display with this application version.
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    /// Opts in to a Tokio `multi_thread` runtime for [`run_tokio`](RootApplication::run_tokio).
    ///
    /// Available only with the `tokio-multithread` feature (which implies
    /// `tokio`). The choice is declarative and is made before running:
    /// here, on the draft, before [`root`](Self::root) or
    /// [`commands`](Self::commands) publishes the application, or afterwards
    /// through the `tokio_multithread` setter both composed application
    /// types expose (`RootApplication::tokio_multithread` and
    /// `CommandApplication::tokio_multithread`). A composed setter
    /// needs `&mut` access, while the entry points consume the application
    /// or borrow it for an in-flight invocation, so the flavor cannot
    /// change while an invocation is running. Applications that never opt
    /// in keep the `current_thread` default;
    /// [`run`](RootApplication::run) and [`run_async`](RootApplication::run_async)
    /// are unaffected, and a synchronous build without the `tokio`
    /// features resolves no Tokio dependency because this option exists.
    #[cfg(feature = "tokio-multithread")]
    pub fn tokio_multithread(mut self) -> Self {
        // Declarative multithread opt-in (#308).
        self.tokio_flavor = TokioFlavor::MultiThread;
        self
    }

    /// Opts in to bridging process signals to cooperative cancellation.
    ///
    /// Available only with the `signals` feature. The choice is declarative
    /// and fixed at composition time: made here on the
    /// draft, before [`root`](Self::root) or [`commands`](Self::commands)
    /// publishes the application, with no way to change it afterwards.
    ///
    /// When an opted-in application runs through a process entry point
    /// (`run`, `run_async`, `run_tokio`), the bridge installs its handler
    /// once per process and translates supported signals into a
    /// cancellation request on the invocation's
    /// [`CancellationToken`](crate::CancellationToken): SIGINT, SIGTERM
    /// and SIGHUP on Unix; console Ctrl+C and Ctrl+Break events on
    /// Windows. The request is cooperative only and is observed exactly
    /// like any other cancellation: dispatch checks it before the
    /// handler, and running work observes it through a `#[cancellation]`
    /// parameter. It never forcibly terminates blocking work and is not
    /// a supervisor. Without this opt-in (or the feature) no handler is
    /// installed and default signal disposition applies; if the handler
    /// cannot be installed — for example because the consumer already
    /// installed their own — the invocation does not run and the entry
    /// point reports a general failure.
    ///
    /// ```compile_fail,E0599
    /// use coconsole::{Application, command};
    ///
    /// #[command]
    /// fn greet() {}
    ///
    /// let root = Application::new("greet").root(greet::COMMAND).unwrap();
    /// let _ = root.signals();
    /// ```
    #[cfg(feature = "signals")]
    pub fn signals(mut self) -> Self {
        // Signal bridging (#212); cooperative cancellation (#211).
        self.signals_enabled = true;
        self
    }

    /// Selects the command tree validated by `Commands::compose`.
    ///
    /// The set is already validated by `Commands::compose`; this root checks
    /// the application name supplied through `Application::new`, so an
    /// invalid composed application is reported here, before execution,
    /// rather than when the parser is built. An empty set is a valid
    /// composition with no leaf to invoke: `--help` displays the root and,
    /// when `.version(..)` is supplied, `--version`/`-V` displays the
    /// version; any other invocation is a usage error.
    pub fn commands(self, commands: CommandSet) -> Result<CommandApplication, RegistrationError> {
        validate_application_name(self.identity.name())?;
        Ok(CommandApplication {
            application: self,
            commands,
        })
    }

    /// Selects one `#[command]` companion as the root, without a subcommand.
    ///
    /// This consumes the draft and validates the application name and the
    /// declaration — effective name and alias spellings, collisions within
    /// the declaration, and CLI inputs, under the same rules
    /// [`Commands::compose`](crate::Commands::compose) applies — without
    /// parsing any arguments or invoking the handler.
    ///
    /// A raw handler cannot replace the generated declaration:
    ///
    /// ```compile_fail,E0308
    /// use coconsole::Application;
    ///
    /// fn plain() {}
    /// let _ = Application::new("plain").root(plain);
    /// ```
    pub fn root<D>(
        self,
        descriptor: CommandDescriptor<D>,
    ) -> Result<RootApplication<D>, RegistrationError> {
        validate_application_name(self.identity.name())?;
        validate_single_command(&descriptor.metadata())?;
        Ok(RootApplication {
            application: self,
            descriptor,
        })
    }
}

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
    application: Application,
    descriptor: CommandDescriptor<D>,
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
    /// mode (SPEC-16, #20).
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
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.application.signals_enabled) {
            return write_process_result_full(Err(error), &[], OutputMode::Text);
        }
        let (result, secondary, mode) = execute_root_full(
            &self,
            self.application.version.as_deref(),
            per_call_mode,
            std::env::args_os(),
        );
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        write_process_result_full(result, &secondary, mode)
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
    /// per-call output mode (SPEC-16, #20); precedence and failure
    /// behavior match [`run_with_output_mode`](Self::run_with_output_mode).
    pub async fn run_async_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_async_inner(Some(mode)).await
    }

    async fn run_async_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.application.signals_enabled) {
            return write_process_result_full(Err(error), &[], OutputMode::Text);
        }
        // Materialize argv first: `ArgsOs` is not `Send`, and holding it
        // across the await would make this future unspawnable.
        let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
        let (result, secondary, mode) = execute_root_async_full(
            &self,
            self.application.version.as_deref(),
            per_call_mode,
            args,
        )
        .await;
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        write_process_result_full(result, &secondary, mode)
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
    /// explicit per-call output mode (SPEC-16, #20); precedence and
    /// failure behavior match
    /// [`run_with_output_mode`](Self::run_with_output_mode).
    #[cfg(feature = "tokio")]
    pub fn run_tokio_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_tokio_inner(Some(mode))
    }

    #[cfg(feature = "tokio")]
    fn run_tokio_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.application.signals_enabled) {
            return write_process_result_full(Err(error), &[], OutputMode::Text);
        }
        let (result, secondary, mode) = execute_root_tokio_full(
            &self,
            self.application.version.as_deref(),
            per_call_mode,
            std::env::args_os(),
        );
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        write_process_result_full(result, &secondary, mode)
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
        // Declarative multithread opt-in (#308).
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
    /// (SPEC-16, #20); precedence and failure behavior match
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
        // Consumer-owned persistent applications (#214, SPEC-23).
        #[cfg(feature = "signals")]
        if let Err(outcome) = begin_captured_signal_bridge(self.application.signals_enabled) {
            return outcome;
        }
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        #[cfg(feature = "tokio")]
        let use_tokio = matches!(self.application.tokio_flavor, TokioFlavor::MultiThread);
        #[cfg(not(feature = "tokio"))]
        let use_tokio = false;
        let exit_code = if use_tokio {
            #[cfg(feature = "tokio")]
            {
                let (result, secondary, mode) = execute_root_tokio_full(
                    self,
                    self.application.version.as_deref(),
                    per_call_mode,
                    args,
                );
                crate::text_output::render_captured(
                    result,
                    &secondary,
                    mode,
                    &mut stdout,
                    &mut stderr,
                )
            }
            #[cfg(not(feature = "tokio"))]
            {
                unreachable!("multithread flavor requires the tokio feature")
            }
        } else {
            let (result, secondary, mode) = execute_root_full(
                self,
                self.application.version.as_deref(),
                per_call_mode,
                args,
            );
            crate::text_output::render_captured(result, &secondary, mode, &mut stdout, &mut stderr)
        };
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        ProcessOutcome {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }
    }
}

/// A validated hierarchical application, without a standalone root command.
pub struct CommandApplication {
    application: Application,
    commands: CommandSet,
}

/// Captured result of one in-process execution.
///
/// Produced by `try_run_with_args` on either composed application
/// type ([`RootApplication::try_run_with_args`] or
/// [`CommandApplication::try_run_with_args`]): the framework's own
/// rendered stdout/stderr (hook `eprintln!` output is process stderr
/// and is NOT captured) plus the process status the same invocation
/// would have returned through `run`/`run_tokio`.
pub struct ProcessOutcome {
    /// The process status for this invocation.
    pub exit_code: ExitCode,
    /// Everything the framework itself wrote to stdout.
    pub stdout: String,
    /// Everything the framework itself wrote to stderr.
    pub stderr: String,
}

impl CommandApplication {
    /// Selects and runs one synchronous leaf from process arguments.
    ///
    /// As on the standalone root, an asynchronous leaf is rejected here
    /// without being polled; [`run_async`](Self::run_async) is the entry
    /// point for trees containing asynchronous leaves.
    pub fn run(self) -> ExitCode {
        self.run_inner(None)
    }

    /// Runs one synchronous leaf with an explicit per-call output mode
    /// (SPEC-16, #20); precedence and failure behavior match
    /// [`RootApplication::run_with_output_mode`].
    pub fn run_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_inner(Some(mode))
    }

    fn run_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.application.signals_enabled) {
            return write_process_result_full(Err(error), &[], OutputMode::Text);
        }
        let (result, secondary, mode) = execute_application_full(
            self.application.identity.name(),
            &self.commands,
            self.commands.global_flags(),
            self.application.services.as_ref(),
            self.application.hooks.as_ref(),
            self.application.version.as_deref(),
            per_call_mode,
            std::env::args_os(),
        );
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        write_process_result_full(result, &secondary, mode)
    }

    /// Selects and runs one leaf from process arguments through the
    /// asynchronous path and returns its status when polled.
    ///
    /// Like the standalone root's `run_async`, this builds the execution
    /// future without polling or blocking: dropping it before completion
    /// cancels cooperatively, asynchronous leaves resolve sync and async
    /// dependencies (async singleton waits park on wakers; synchronous
    /// constructors run inline and may block the polling thread), and no
    /// runtime is required by the framework itself.
    pub async fn run_async(self) -> ExitCode {
        self.run_async_inner(None).await
    }

    /// Runs one leaf through the asynchronous path with an explicit
    /// per-call output mode (SPEC-16, #20); precedence and failure
    /// behavior match [`RootApplication::run_async_with_output_mode`].
    pub async fn run_async_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_async_inner(Some(mode)).await
    }

    async fn run_async_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.application.signals_enabled) {
            return write_process_result_full(Err(error), &[], OutputMode::Text);
        }
        let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
        let (result, secondary, mode) = execute_application_async_full(
            self.application.identity.name(),
            &self.commands,
            self.commands.global_flags(),
            self.application.services.as_ref(),
            self.application.hooks.as_ref(),
            self.application.version.as_deref(),
            per_call_mode,
            args,
        )
        .await;
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        write_process_result_full(result, &secondary, mode)
    }

    /// Selects and runs one leaf from process arguments on a framework-owned
    /// Tokio runtime and returns its status.
    ///
    /// The `tokio`-feature counterpart of [`run_async`](Self::run_async):
    /// this entry owns runtime creation, `block_on` driving, and runtime
    /// drop for the duration of the call. The flavor is `current_thread`
    /// unless the application opted in before running — on the draft with
    /// `.tokio_multithread()`, or with this type's composed setter — under
    /// the `tokio-multithread` feature. From a thread already inside a Tokio
    /// runtime it creates no nested runtime and polls nothing, returning a
    /// general failure; [`run_async`](Self::run_async) runs on the existing
    /// runtime in that context instead. Help and version need no runtime, and
    /// [`run`](Self::run) remains the runtime-free synchronous entry.
    #[cfg(feature = "tokio")]
    pub fn run_tokio(self) -> ExitCode {
        self.run_tokio_inner(None)
    }

    /// Runs one leaf on a framework-owned Tokio runtime with an
    /// explicit per-call output mode (SPEC-16, #20); precedence and
    /// failure behavior match
    /// [`RootApplication::run_tokio_with_output_mode`].
    #[cfg(feature = "tokio")]
    pub fn run_tokio_with_output_mode(self, mode: OutputMode) -> ExitCode {
        self.run_tokio_inner(Some(mode))
    }

    #[cfg(feature = "tokio")]
    fn run_tokio_inner(self, per_call_mode: Option<OutputMode>) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.application.signals_enabled) {
            return write_process_result_full(Err(error), &[], OutputMode::Text);
        }
        let (result, secondary, mode) = execute_application_tokio_full(
            self.application.identity.name(),
            &self.commands,
            self.commands.global_flags(),
            self.application.services.as_ref(),
            self.application.hooks.as_ref(),
            self.application.version.as_deref(),
            self.application.tokio_flavor,
            per_call_mode,
            std::env::args_os(),
        );
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        write_process_result_full(result, &secondary, mode)
    }

    /// Opts into the multithread Tokio flavor on an already-composed
    /// application, before running it.
    ///
    /// Mirrors [`RootApplication::tokio_multithread`]: the flavor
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
        // Declarative multithread opt-in (#308).
        self.application.tokio_flavor = TokioFlavor::MultiThread;
    }

    /// Executes one leaf in-process with explicit arguments and captured
    /// framework output.
    ///
    /// This borrows the application instead of consuming it, so the
    /// same composed application can be invoked repeatedly — the
    /// entry point for a consumer-owned persistent loop:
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

    /// Executes one leaf in-process with explicit arguments, captured
    /// framework output, and an explicit per-call output mode
    /// (SPEC-16, #20); precedence and failure behavior match
    /// [`RootApplication::try_run_with_args_and_output_mode`].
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
        // Consumer-owned persistent applications (#214, SPEC-23).
        #[cfg(feature = "signals")]
        if let Err(outcome) = begin_captured_signal_bridge(self.application.signals_enabled) {
            return outcome;
        }
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        #[cfg(feature = "tokio")]
        let use_tokio = matches!(self.application.tokio_flavor, TokioFlavor::MultiThread);
        #[cfg(not(feature = "tokio"))]
        let use_tokio = false;
        let exit_code = if use_tokio {
            #[cfg(feature = "tokio")]
            {
                let (result, secondary, mode) = execute_application_tokio_full(
                    self.application.identity.name(),
                    &self.commands,
                    self.commands.global_flags(),
                    self.application.services.as_ref(),
                    self.application.hooks.as_ref(),
                    self.application.version.as_deref(),
                    self.application.tokio_flavor,
                    per_call_mode,
                    args,
                );
                crate::text_output::render_captured(
                    result,
                    &secondary,
                    mode,
                    &mut stdout,
                    &mut stderr,
                )
            }
            #[cfg(not(feature = "tokio"))]
            {
                unreachable!("multithread flavor requires the tokio feature")
            }
        } else {
            let (result, secondary, mode) = execute_application_full(
                self.application.identity.name(),
                &self.commands,
                self.commands.global_flags(),
                self.application.services.as_ref(),
                self.application.hooks.as_ref(),
                self.application.version.as_deref(),
                per_call_mode,
                args,
            );
            crate::text_output::render_captured(result, &secondary, mode, &mut stdout, &mut stderr)
        };
        #[cfg(feature = "signals")]
        end_signal_bridge(self.application.signals_enabled);
        ProcessOutcome {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
        }
    }
}

#[doc(hidden)]
pub fn root_descriptor<D>(application: &RootApplication<D>) -> &CommandDescriptor<D> {
    // Technical read access for the parser-neutral integration fixture;
    // not a standalone runner or a supported handwritten adapter contract.
    &application.descriptor
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::__internal::{
        CommandIdentity, CommandMetadata, CommandName, InputKind, PublicInput, SchemaVersion,
        Validation, generated_command,
    };

    #[test]
    fn rejects_bad_root_metadata_before_binding() {
        // Malformed technical descriptor: repeated positionals cannot be published.
        const NAME: CommandName<'static> = CommandName::new("value");
        const INPUT: PublicInput<'static> =
            PublicInput::new(NAME, InputKind::Positional, Validation::None);
        const INPUTS: &[PublicInput<'static>] = &[INPUT, INPUT];
        let descriptor = generated_command(
            (),
            |_| {
                let name = CommandName::new("calculate");
                CommandMetadata::new(
                    CommandIdentity::new(name, name, &[]),
                    SchemaVersion::new(1),
                    INPUTS,
                )
            },
            None,
            None,
        );
        assert!(matches!(
            Application::new("sum").root(descriptor),
            Err(RegistrationError::DuplicateInput {
                command: "calculate",
                input: "value"
            })
        ));
    }

    #[cfg(feature = "tokio-multithread")]
    #[test]
    fn tokio_multithread_opt_in_records_multi_thread_flavor() {
        fn descriptor() -> crate::__internal::CommandDescriptor<()> {
            generated_command(
                (),
                |_| {
                    let name = CommandName::new("calculate");
                    CommandMetadata::new(
                        CommandIdentity::new(name, name, &[]),
                        SchemaVersion::new(1),
                        &[],
                    )
                },
                None,
                None,
            )
        }

        let plain = Application::new("sum")
            .root(descriptor())
            .expect("plain root");
        assert_eq!(plain.tokio_flavor(), TokioFlavor::CurrentThread);

        let multi = Application::new("sum")
            .tokio_multithread()
            .root(descriptor())
            .expect("multi root");
        assert_eq!(multi.tokio_flavor(), TokioFlavor::MultiThread);
    }
}
