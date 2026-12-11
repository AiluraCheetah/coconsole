//! Declarative application composition with synchronous and asynchronous
//! entry points.

use std::process::ExitCode;

use crate::core_contracts::{ApplicationIdentity, metadata::CommandName};
use coconsole_container::FrozenServices;

use crate::{
    CommandSet, HookSet,
    commands::{CommandDescriptor, RegistrationError, validate_single_command},
    execution::{ExecOutcome, TreeExec},
    text_output::{OutputMode, write_process_result_full_with_rendering},
};

#[cfg(feature = "signals")]
use crate::text_output::PipelineRendering;

#[cfg(feature = "tokio")]
use crate::execution::TokioFlavor;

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
        let exit_code = crate::text_output::render_captured_with_rendering(
            Err(error),
            &[],
            &[],
            PipelineRendering::Text,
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

    #[cfg(feature = "signals")]
    fn signals_enabled(&self) -> bool {
        self.signals_enabled
    }

    /// Drive one synchronous process entry: install the signal bridge
    /// when enabled, run `execute`, detach the bridge, and write its
    /// result with its resolved rendering.
    fn drive(&self, execute: impl FnOnce() -> ExecOutcome) -> ExitCode {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.signals_enabled()) {
            return write_process_result_full_with_rendering(
                Err(error),
                &[],
                &[],
                PipelineRendering::Text,
            );
        }
        let (result, secondary, mode, diagnostics) = execute();
        #[cfg(feature = "signals")]
        end_signal_bridge(self.signals_enabled());
        write_process_result_full_with_rendering(result, &secondary, &diagnostics, mode.into())
    }

    /// Asynchronous counterpart of [`drive`](Self::drive).
    async fn drive_async<Fut>(&self, execute: impl FnOnce() -> Fut) -> ExitCode
    where
        Fut: std::future::Future<Output = ExecOutcome>,
    {
        #[cfg(feature = "signals")]
        if let Err(error) = begin_signal_bridge(self.signals_enabled()) {
            return write_process_result_full_with_rendering(
                Err(error),
                &[],
                &[],
                PipelineRendering::Text,
            );
        }
        let (result, secondary, mode, diagnostics) = execute().await;
        #[cfg(feature = "signals")]
        end_signal_bridge(self.signals_enabled());
        write_process_result_full_with_rendering(result, &secondary, &diagnostics, mode.into())
    }

    /// Drive one captured in-process entry: install the signal bridge
    /// (rendering an installation failure as captured output), run
    /// `execute`, detach the bridge, and render the captured result.
    fn drive_captured(&self, execute: impl FnOnce() -> ExecOutcome) -> ProcessOutcome {
        #[cfg(feature = "signals")]
        if let Err(outcome) = begin_captured_signal_bridge(self.signals_enabled()) {
            return outcome;
        }
        let (result, secondary, mode, diagnostics) = execute();
        #[cfg(feature = "signals")]
        end_signal_bridge(self.signals_enabled());
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let exit_code = crate::text_output::render_captured_with_rendering(
            result,
            &secondary,
            &diagnostics,
            mode.into(),
            &mut stdout,
            &mut stderr,
        );
        ProcessOutcome {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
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

mod command;
mod root;

/// Technical read access for the parser-neutral integration fixture;
/// not a standalone runner or a supported handwritten adapter contract.
#[doc(hidden)]
pub fn root_descriptor<D>(application: &RootApplication<D>) -> &CommandDescriptor<D> {
    // Technical read access for the parser-neutral integration fixture;
    // not a standalone runner or a supported handwritten adapter contract.
    &application.descriptor
}

#[cfg(test)]
mod tests;
