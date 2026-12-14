//! Public declarative facade for Coconsole.
//!
//! Requires stable Rust 1.91 or newer (the declared MSRV).
//!
//! ## Example
//!
//! `examples/getting_started.rs` in this crate is a consumer-facing
//! synchronous application built only on the public API: composed
//! subcommands, a JSON-capable output behind the `json` feature,
//! and an error path exiting with code 2. Run it with
//! `cargo run -p coconsole --features json --example getting_started`.

pub use coconsole_macros::{
    Args, Config, after, app, before, cli, command, commands, compose_hooks, compose_services,
    finally, hooks, service, services,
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
pub use commands::command_output::CommandOutput;

/// Derives a [`CommandOutput`] implementation for a custom output type.
///
/// The derive is unconditional (no feature gate) and shares the
/// trait's name in the macro namespace. A bare derive is text-only:
/// `render_text` delegates to the type's `Display` implementation,
/// the `JSON_CAPABLE` constant is `false`, and no serializer enters
/// the dependency graph. The `#[coconsole(json)]` helper attribute
/// opts into JSON capability (`JSON_CAPABLE` is `true` and
/// `render_json` delegates to the facade serializer, present only
/// under the `json` feature); the type then also needs its own
/// `serde::Serialize` implementation, and serde's grammar decides
/// which fields serialize. Malformed helper use is a spanned
/// compile error.
///
/// The derive also generates the preservation implementation a
/// handler return requires, so a derived type is directly
/// returnable from a `#[command]` handler — plain, `Result`, sync
/// or async — with no hand-written glue. Do not hand-write that
/// implementation beside the derive (it would duplicate the
/// generated one); a hand-written `CommandOutput` implementation
/// keeps its manual preservation implementation. A derived type
/// that renders a [`Secret`] gets no secret detection from the
/// derive: do not derive on such a type; write its rendering and
/// preservation implementations by hand and declare the secret
/// on the latter, as documented on the internal seam.
pub use coconsole_macros::CommandOutput;
pub use composition_error::CompositionError;
pub use console::{
    ColorChoice, Console, ConsoleInput, MessageLevel, Streams, TerminalCapabilities,
    TerminalEnvironment,
};
pub use execution::{Confirmer, run_planned};
pub use input::Secret;
pub use machine_error::{
    MachineDiagnostic, MachineError, MachineErrorDocument, MachineErrorKind,
    MachineSecondaryFailure,
};
pub use output::OutputMode;

mod application;
mod commands;
mod compose;
mod composition_error;
mod console;
mod core_contracts;
mod dispatch;
mod execution;
mod hooks;
mod input;
mod machine_error;
mod output;
mod parser;

#[cfg(test)]
mod test_support;

#[doc(hidden)]
pub mod __internal {
    //! Coordinated generated-code ABI; not a supported extension API.
    //!
    //! This module exposes the minimum command contract needed by code
    //! generated from declarative command annotations. Its path and contents
    //! are coordinated with the macro implementation and may change without a
    //! semver-stable manual-API guarantee.
    //!
    //! The intermediate `CommandResult` alias was removed everywhere; it
    //! must not reappear on this surface:
    //!
    //! ```compile_fail
    //! use coconsole::__internal::CommandResult;
    //! ```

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
    pub use crate::hooks::{AsyncHookAdapter, HookDescriptor, SyncHookAdapter, generated_hook};
    pub use crate::input::flag_rules::{
        PreparedValueFlag, bind_value_flag, prepare_value_flag, validate_flag_presence_only,
        validate_flag_rules,
    };
    pub use crate::parser::{Invocation, ParseOutcome, Parser};
    pub use coconsole_core::command::{
        AsyncCommand, AsyncInvoker, CommandDeclaration, ExecutionMode, SyncCommand, SyncInvoker,
    };
    pub use coconsole_core::error::{CommandError, InvalidCustomCode};
    pub use coconsole_core::metadata::{
        CommandIdentity, CommandMetadata, CommandName, CommandSpellingCollision, FlagMode,
        FlagRules, InputKind, PublicInput, SchemaVersion, ShortFlag, Validation, ValueKind,
        input_conflicts_with_previous, validate_command_spellings,
    };

    #[cfg(feature = "json")]
    pub use crate::commands::command_output::serialize_json;
    pub use crate::output::{
        MachineCapable, NativeReturn, NativeValue, OutputMode, PreservedNative, invoke_native,
        invoke_native_async, invoke_native_async_erased, invoke_native_async_with_mode,
        invoke_native_erased, invoke_native_with_mode, normalize_command_output,
        normalize_command_output_preserved, normalize_command_output_preserved_for,
        normalize_native_return, preserve_erased_native_return, render_text,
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

    pub(crate) use crate::input::flag_bindings::parse_required;
    pub use crate::input::flag_bindings::{
        ArgumentGroup, FlagInput, defaulted_flag, defaulted_repeatable_flag, flag_switch,
        generated_args, optional_flag, optional_repeatable_flag, repeatable_flag, required_flag,
        required_positional,
    };
}
