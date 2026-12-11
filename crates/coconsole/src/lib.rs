//! Public declarative facade for Coconsole.

pub use coconsole_macros::{
    Args, after, app, before, cli, command, commands, compose_hooks, compose_services, finally,
    hooks, service, services,
};

/// Declares a singleton constructor. Named trait views use
/// `#[singleton(bind(key = dyn Trait))]`.
///
/// Trait conformance is checked by Rust's `Arc` coercion:
///
/// ```compile_fail,E0277
/// use coconsole::singleton;
/// trait Read {}
/// struct Unrelated;
/// #[singleton(bind(reader = dyn Read))]
/// fn build() -> Unrelated { Unrelated }
/// ```
///
/// Thread-safe trait bounds apply only when requested:
///
/// ```compile_fail,E0277
/// use coconsole::singleton;
/// use std::rc::Rc;
/// trait Read {}
/// struct Local(Rc<()>);
/// impl Read for Local {}
/// #[singleton(bind(reader = dyn Read + Send + Sync))]
/// fn build() -> Local { Local(Rc::new(())) }
/// ```
pub use coconsole_macros::singleton;
pub use commands::{CommandSet, Commands, RegistrationError};
pub use hooks::{HookEntry, HookRegistrationError, HookSet, Hooks};

pub use coconsole_core::capability::{Availability, Capability, CapabilityBoundary};
pub use coconsole_core::error::{CommandError, InvalidCustomCode};
pub use coconsole_core::lifecycle::{
    Authorization, CancellationToken, ExecutionContext, HookKind, LifecyclePhase, Plan,
    PlannedDecision, PlannedOutcome, planned_decision,
};
pub use coconsole_core::outcome::SecondaryFailure;

pub use application::{Application, CommandApplication, ProcessOutcome, RootApplication};
pub use coconsole_container::{
    ConstructorFailure, FrozenServices, ResolveError, ServiceRegistrationError, Services,
    SyncTransientConstructor, TraitResolveError, TypedInvokeError,
};
pub use coconsole_macros::console;
pub use command_output::CommandOutput;

/// Derives a [`CommandOutput`] implementation for a custom output type.
///
/// The derive is unconditional (no feature gate, D54) and shares the
/// trait's name in the macro namespace. A bare derive is text-only:
/// `render_text` delegates to the type's `Display` implementation,
/// the `JSON_CAPABLE` constant is `false`, and no serializer enters
/// the dependency graph. The `#[coconsole(json)]` helper attribute
/// opts into JSON capability (`JSON_CAPABLE` is `true` and
/// `render_json` delegates to the facade serializer, present only
/// under the `json` feature); the type then also needs its own
/// `serde::Serialize` implementation, and serde's grammar decides
/// which fields serialize. Malformed helper use is a spanned
/// compile error. Decision confirmed by the maintainer via the
/// stage coordinator on 2026-12-11; see SPEC-17. Compiled examples
/// live in the downstream macro fixtures and the facade
/// `command_output_trait` tests.
pub use coconsole_macros::CommandOutput;
pub use composition_error::CompositionError;
pub use console::{
    ColorChoice, Console, ConsoleInput, MessageLevel, Streams, TerminalCapabilities,
    TerminalEnvironment,
};
pub use execution::{Confirmer, run_planned};
pub use machine_error::{
    MachineDiagnostic, MachineError, MachineErrorDocument, MachineErrorKind,
    MachineSecondaryFailure,
};
pub use secret::Secret;
pub use text_output::OutputMode;

mod application;
mod command_output;
mod commands;
mod compose;
mod composition_error;
mod console;
mod core_contracts;
mod dispatch;
mod execution;
mod flag_rules;
mod hooks;
mod machine_error;
mod native_return;
mod parser;
mod secret;
#[cfg(feature = "signals")]
mod signals;
mod text_output;

#[cfg(test)]
mod machine_rendering_tests;

#[cfg(test)]
mod secondary_failure_reporting_tests;

#[cfg(all(test, feature = "tokio"))]
mod secondary_failure_reporting_tokio_tests;

#[doc(hidden)]
pub mod __internal {
    //! Coordinated generated-code ABI; not a supported extension API.
    //!
    //! This module exposes the minimum command contract needed by code
    //! generated from declarative command annotations. Its path and contents
    //! are coordinated with the macro implementation and may change without a
    //! semver-stable manual-API guarantee.

    pub use crate::application::root_descriptor;
    pub use crate::commands::declare_console_globals;
    pub use crate::commands::{
        CommandDescriptor, ProjectedOptions, generated_command, generated_registration,
        project_global_options,
    };
    pub use crate::execution::{
        AsyncAdapter, GlobalFlags, SyncAdapter, SyncOutcome, execute_nested, execute_nested_async,
        execute_root, execute_root_async, generated_globals, generated_invocation_context,
        missing_service_registry, resolve_service_error, take_globals, validate_sync_handler,
    };
    #[cfg(feature = "tokio")]
    pub use crate::execution::{TokioFlavor, execute_nested_tokio, execute_root_tokio};
    pub use crate::flag_rules::{
        PreparedValueFlag, bind_value_flag, prepare_value_flag, validate_flag_rules,
    };
    pub use crate::hooks::{AsyncHookAdapter, HookDescriptor, SyncHookAdapter, generated_hook};
    pub use crate::parser::{Invocation, ParseOutcome, Parser};
    pub use coconsole_core::command::{
        AsyncCommand, AsyncInvoker, CommandDeclaration, ExecutionMode, SyncCommand, SyncInvoker,
    };
    pub use coconsole_core::error::{CommandError, InvalidCustomCode};
    pub use coconsole_core::metadata::{
        CommandIdentity, CommandMetadata, CommandName, CommandSpellingCollision, FlagMode,
        FlagRules, InputKind, PublicInput, SchemaVersion, ShortFlag, Validation,
        input_conflicts_with_previous, validate_command_spellings,
    };

    #[cfg(feature = "json")]
    pub use crate::command_output::serialize_json;
    pub use crate::text_output::{
        MachineCapable, NativeReturn, NativeValue, OutputMode, PreservedNative, invoke_native,
        invoke_native_async, invoke_native_async_erased, invoke_native_async_with_mode,
        invoke_native_erased, invoke_native_with_mode, normalize_command_output,
        normalize_command_output_preserved, normalize_native_return, preserve_erased_native_return,
        render_text,
    };
    pub use coconsole_container::{
        CaptureConstructorFailure, ConstructorFailureValue, ConstructorMode, DependencyKind,
        DependencyOwnership, DependencyRequest, EraseErrorMessage, EraseErrorPayload,
        ErasedAsyncServiceInvoker, ErasedErrorValue, ErasedInvokeError, ErasedServiceInvoker,
        FrozenServices, ResolveError, ServiceDescriptor, ServiceIdentity, ServiceIdentityRef,
        ServiceLifetime, TypedAsyncServiceInvoker, TypedInvokeError, TypedServiceInvoker,
        erase_binding, erase_binding_async, erase_binding_none, erase_dependency_error,
        erase_error, erase_trait_resolution_error, generated_binding, generated_binding_with_async,
    };
    pub use coconsole_core::capability::{Availability, Capability, CapabilityBoundary};
    pub use coconsole_core::lifecycle::{
        AsyncHook, CancellationToken, ExecutionContext, HookDeclaration, HookKind, HookMetadata,
        LifecyclePhase, SyncHook,
    };
    pub use coconsole_core::outcome::{CommandOutcome, SecondaryFailure};

    type GroupBinder<T> = for<'a> fn(
        &mut dyn Iterator<Item = &'a str>,
        &mut dyn FnMut(&str) -> Option<FlagInput<'a>>,
    ) -> Result<T, CommandError>;

    /// Opaque group metadata and binder emitted together by `#[derive(Args)]`.
    pub struct ArgumentGroup<T> {
        inputs: &'static [PublicInput<'static>],
        bind: GroupBinder<T>,
    }

    impl<T> ArgumentGroup<T> {
        /// Canonical leaf metadata in declaration order.
        pub const fn inputs(&self) -> &'static [PublicInput<'static>] {
            self.inputs
        }

        /// Binds fields using the enclosing command's parser sources.
        pub fn bind<'a>(
            &self,
            positionals: &mut dyn Iterator<Item = &'a str>,
            flags: &mut dyn FnMut(&str) -> Option<FlagInput<'a>>,
        ) -> Result<T, CommandError> {
            (self.bind)(positionals, flags)
        }
    }

    /// Constructor used by derive expansions, not a manual grouping API.
    pub const fn generated_args<T>(
        inputs: &'static [PublicInput<'static>],
        bind: GroupBinder<T>,
    ) -> ArgumentGroup<T> {
        ArgumentGroup { inputs, bind }
    }

    /// Binds one required positional for generated adapters.
    pub fn required_positional<T: core::str::FromStr>(
        name: &str,
        input: Option<&str>,
    ) -> Result<T, CommandError> {
        parse_required(name, input, "positional argument", "")
    }

    /// The parser's normalized result for an option seen on the command line.
    pub enum FlagInput<'a> {
        /// A switch was supplied without a value.
        Present,
        /// A named option was supplied with its raw value.
        Value(&'a str),
        /// A repeatable named option was supplied with every raw value,
        /// in invocation order.
        Values(&'a [String]),
    }

    /// Binds a Boolean switch without interpreting text as a Boolean value.
    pub fn flag_switch(name: &str, input: Option<FlagInput<'_>>) -> Result<bool, CommandError> {
        match input {
            None => Ok(false),
            Some(FlagInput::Present) => Ok(true),
            Some(FlagInput::Value(_)) | Some(FlagInput::Values(_)) => Err(
                CommandError::invalid_usage(format!("option '--{name}' does not take a value")),
            ),
        }
    }

    /// Binds one required value-bearing flag for generated adapters.
    pub fn required_flag<T: core::str::FromStr>(
        name: &str,
        input: Option<FlagInput<'_>>,
    ) -> Result<T, CommandError> {
        let value = match input {
            Some(FlagInput::Value(value)) => Some(value),
            Some(FlagInput::Values(_)) => return Err(multiple_occurrences(name)),
            _ => None,
        };
        parse_required(name, value, "option", "--")
    }

    /// Binds one optional value-bearing flag for generated adapters.
    ///
    /// Absence binds `None`; a supplied value must parse for `T`.
    pub fn optional_flag<T: core::str::FromStr>(
        name: &str,
        input: Option<FlagInput<'_>>,
    ) -> Result<Option<T>, CommandError> {
        match input {
            Some(FlagInput::Value(value)) => value.parse().map(Some).map_err(|_| {
                CommandError::invalid_usage(format!("invalid value for option '--{name}'"))
            }),
            Some(FlagInput::Values(_)) => Err(multiple_occurrences(name)),
            Some(FlagInput::Present) => parse_required::<T>(name, None, "option", "--").map(Some),
            None => Ok(None),
        }
    }

    /// Binds one value-bearing flag with a declared default.
    ///
    /// Absence parses the default literal; a supplied value must parse for `T`.
    pub fn defaulted_flag<T: core::str::FromStr>(
        name: &str,
        default: &str,
        input: Option<FlagInput<'_>>,
    ) -> Result<T, CommandError> {
        match input {
            Some(FlagInput::Value(value)) => parse_required(name, Some(value), "option", "--"),
            Some(FlagInput::Values(_)) => Err(multiple_occurrences(name)),
            Some(FlagInput::Present) => parse_required(name, None, "option", "--"),
            None => default.parse().map_err(|_| {
                CommandError::general(format!("invalid default for option '--{name}'"))
            }),
        }
    }

    /// Binds every occurrence of a repeatable value-bearing flag.
    ///
    /// Absence binds an empty collection; a supplied value must parse
    /// for `T`, and values keep invocation order.
    pub fn repeatable_flag<T: core::str::FromStr>(
        name: &str,
        input: Option<FlagInput<'_>>,
    ) -> Result<Vec<T>, CommandError> {
        match input {
            None => Ok(Vec::new()),
            Some(FlagInput::Value(value)) => value
                .parse()
                .map(|parsed| vec![parsed])
                .map_err(|_| invalid_value(name)),
            Some(FlagInput::Values(values)) => values
                .iter()
                .map(|value| value.parse().map_err(|_| invalid_value(name)))
                .collect(),
            Some(FlagInput::Present) => {
                parse_required::<T>(name, None, "option", "--").map(|parsed| vec![parsed])
            }
        }
    }

    /// Binds an optional repeatable value-bearing flag.
    ///
    /// Absence binds `None`; any supplied occurrence binds `Some` of the
    /// collected values in invocation order.
    pub fn optional_repeatable_flag<T: core::str::FromStr>(
        name: &str,
        input: Option<FlagInput<'_>>,
    ) -> Result<Option<Vec<T>>, CommandError> {
        match input {
            None => Ok(None),
            Some(_) => repeatable_flag(name, input).map(Some),
        }
    }

    /// Binds a repeatable value-bearing flag with a declared default.
    ///
    /// Absence binds a one-element collection holding the parsed default;
    /// explicit occurrences replace the default entirely.
    pub fn defaulted_repeatable_flag<T: core::str::FromStr>(
        name: &str,
        default: &str,
        input: Option<FlagInput<'_>>,
    ) -> Result<Vec<T>, CommandError> {
        match input {
            None => default.parse().map(|parsed| vec![parsed]).map_err(|_| {
                CommandError::general(format!("invalid default for option '--{name}'"))
            }),
            Some(_) => repeatable_flag(name, input),
        }
    }

    fn invalid_value(name: &str) -> CommandError {
        CommandError::invalid_usage(format!("invalid value for option '--{name}'"))
    }

    fn multiple_occurrences(name: &str) -> CommandError {
        CommandError::invalid_usage(format!("option '--{name}' cannot be used multiple times"))
    }

    pub(crate) fn parse_required<T: core::str::FromStr>(
        name: &str,
        input: Option<&str>,
        kind: &str,
        prefix: &str,
    ) -> Result<T, CommandError> {
        let input = input.ok_or_else(|| {
            CommandError::invalid_usage(format!("missing {kind} '{prefix}{name}'"))
        })?;
        input.parse().map_err(|_| {
            CommandError::invalid_usage(format!("invalid value for {kind} '{prefix}{name}'"))
        })
    }
}
