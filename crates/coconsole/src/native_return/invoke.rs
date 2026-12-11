//! Native-return invocation entry points and the preserver registry
//! behind erased resolution.

use std::any::{Any, TypeId};
use std::future::Future;
use std::process::ExitCode;

use crate::core_contracts::error::CommandError;
use crate::core_contracts::outcome::CommandOutcome;
use crate::text_output::OutputMode;

use super::preserved::{PreservedNative, text_only_output_rejection};
use super::traits::{MachineCapable, NativeReturn, NativeValue};

/// Preserves an erased native return to its typed form by Rust
/// identity, without comparing source spellings. A type alias
/// behaves exactly like its underlying type. Unsupported erased
/// shapes preserve as the classified unsupported-return failure.
#[doc(hidden)]
pub fn preserve_erased_native_return(value: Box<dyn Any>) -> PreservedNative {
    if value.as_ref().type_id() == TypeId::of::<PreservedNative>() {
        return match value.downcast::<PreservedNative>() {
            Ok(preserved) => *preserved,
            Err(_) => PreservedNative::Failure(unsupported_return()),
        };
    }
    match native_return_preserver(value.as_ref().type_id()) {
        Some(preserve) => preserve(value),
        None => PreservedNative::Failure(unsupported_return()),
    }
}

/// Normalizes native return types by their Rust identity without comparing
/// source spellings. A type alias behaves exactly like its underlying type.
///
/// Compatibility shim over [`preserve_erased_native_return`] for the
/// existing text pipeline and generated-code callers; new typed
/// preservation goes through the preserved seam above.
#[doc(hidden)]
pub fn normalize_native_return(value: Box<dyn Any>) -> CommandOutcome<String> {
    preserve_erased_native_return(value).into_outcome()
}

/// Invokes a generated handler closure under the compile-time bound.
///
/// `T` must implement the internal [`NativeReturn`] seam, so an
/// unsupported handler return is rejected at compile time at the
/// generated adapter. The compatible shapes are `()`, `String`,
/// `ExitCode`, `Result<T, CommandError>` of those, and any user type
/// implementing the internal [`NativeValue`] seam; custom values
/// using the public `CommandOutput` trait normalize through
/// [`normalize_command_output`] at the same stage. Native returns
/// keep boxing raw (the Stage 05 erasure chain tests pin); a custom
/// seam type boxes its preserved form so the erased pipeline can
/// render it without knowing the concrete type.
#[doc(hidden)]
pub fn invoke_native<T: NativeReturn + MachineCapable + 'static>(
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    invoke_native_with_mode(OutputMode::Text, handler)
}

/// Like [`invoke_native`], but for an invocation whose resolved mode
/// is machine: a return type without JSON capability is rejected
/// before the handler closure is evaluated, so the handler never runs
///. The capability is the return type's associated constant,
/// consultable without an instance. A secret-carrying return is
/// exempt from this pre-handler rejection: its handler runs and the
/// invocation fails at normalization with the fixed secret message.
#[doc(hidden)]
pub fn invoke_native_with_mode<T: NativeReturn + MachineCapable + 'static>(
    mode: OutputMode,
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    // A secret-carrying return is exempt: it is not rejected
    // pre-handler for lacking JSON capability, so detection stays at
    // normalization with the one fixed secret message in both modes.
    if mode.is_machine() && !<T as MachineCapable>::JSON_CAPABLE && !T::CONTAINS_SECRET {
        return Err(text_only_output_rejection());
    }
    handler().map(box_native_return)
}

/// Asynchronous counterpart of [`invoke_native`].
#[doc(hidden)]
pub async fn invoke_native_async<
    T: NativeReturn + MachineCapable + 'static,
    F: Future<Output = Result<T, CommandError>>,
>(
    handler: impl FnOnce() -> F,
) -> Result<Box<dyn Any>, CommandError> {
    invoke_native_async_with_mode(OutputMode::Text, handler).await
}

/// Asynchronous counterpart of [`invoke_native_with_mode`]; the guard
/// runs before the handler closure evaluates, so an async text-only
/// return in machine mode never constructs the handler future. As in
/// the synchronous form, a secret-carrying return is exempt and
/// fails at normalization with the fixed secret message.
#[doc(hidden)]
pub async fn invoke_native_async_with_mode<
    T: NativeReturn + MachineCapable + 'static,
    F: Future<Output = Result<T, CommandError>>,
>(
    mode: OutputMode,
    handler: impl FnOnce() -> F,
) -> Result<Box<dyn Any>, CommandError> {
    if mode.is_machine() && !<T as MachineCapable>::JSON_CAPABLE && !T::CONTAINS_SECRET {
        return Err(text_only_output_rejection());
    }
    handler().await.map(box_native_return)
}

/// Runtime guard for erased registrations that bypass the generated
/// compile-checked adapters: rejects unsupported types by identity
/// before evaluating the handler closure, so the handler never runs.
#[doc(hidden)]
pub fn invoke_native_erased<T: 'static>(
    handler: impl FnOnce() -> Result<T, CommandError>,
) -> Result<Box<dyn Any>, CommandError> {
    if native_return_preserver(TypeId::of::<T>()).is_none() {
        return Err(unsupported_return());
    }
    handler().map(|value| Box::new(value) as Box<dyn Any>)
}

/// Asynchronous counterpart of [`invoke_native_erased`]; it rejects
/// unsupported types before evaluating the handler future, so an
/// unsupported async return type never constructs dependencies or
/// polled handler work.
#[doc(hidden)]
pub async fn invoke_native_async_erased<T: 'static, F: Future<Output = Result<T, CommandError>>>(
    handler: impl FnOnce() -> F,
) -> Result<Box<dyn Any>, CommandError> {
    if native_return_preserver(TypeId::of::<T>()).is_none() {
        return Err(unsupported_return());
    }
    handler().await.map(|value| Box::new(value) as Box<dyn Any>)
}

fn box_native_return<T: NativeReturn + 'static>(value: T) -> Box<dyn Any> {
    // Typed-secret boundary: only the success form is
    // replaced by the fixed secret failure, here at normalization and
    // before any rendering is written. A genuine `Err` from a
    // `Result<Secret<_>, CommandError>` return keeps its own failure
    // (kind, message, exit code) so source-chain replacement downstream
    // can still inspect it.
    if T::CONTAINS_SECRET {
        return match value.preserved() {
            PreservedNative::Failure(error) => {
                Box::new(PreservedNative::Failure(error)) as Box<dyn Any>
            }
            _ => {
                Box::new(PreservedNative::Failure(crate::secret::secret_failure())) as Box<dyn Any>
            }
        };
    }
    if native_return_preserver(TypeId::of::<T>()).is_some() {
        Box::new(value) as Box<dyn Any>
    } else {
        Box::new(value.preserved()) as Box<dyn Any>
    }
}

type NativeReturnPreserver = fn(Box<dyn Any>) -> PreservedNative;

fn native_return_preserver(id: TypeId) -> Option<NativeReturnPreserver> {
    [
        preserver_for::<()>(),
        preserver_for::<String>(),
        preserver_for::<ExitCode>(),
        preserver_for::<Result<(), CommandError>>(),
        preserver_for::<Result<String, CommandError>>(),
        preserver_for::<Result<ExitCode, CommandError>>(),
    ]
    .into_iter()
    .find_map(|(candidate, preserve)| (candidate == id).then_some(preserve))
}

fn preserver_for<T: NativeReturn + 'static>() -> (TypeId, NativeReturnPreserver) {
    (TypeId::of::<T>(), |value| match value.downcast::<T>() {
        Ok(value) => value.preserved(),
        Err(_) => PreservedNative::Failure(unsupported_return()),
    })
}

fn unsupported_return() -> CommandError {
    CommandError::general(
        "unsupported handler return; use (), String, ExitCode or Result of one of those types with CommandError",
    )
}
