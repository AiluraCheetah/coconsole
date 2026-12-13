//! Return-shape contracts: machine capability and the native-value
//! preservation seam generated adapters compile-check against.

use std::process::ExitCode;

use crate::commands::command_output::CommandOutput;
use crate::core_contracts::error::CommandError;

use super::preserved::PreservedNative;

/// Single machine-capability authority for handler returns:
/// whether a return type may be selected in machine mode, consultable
/// on the type before any handler runs. Custom types delegate to
/// their public [`CommandOutput::JSON_CAPABLE`] declaration — the
/// same constant payload capture reads, so guard and capture can
/// never diverge — while the native shapes (`()`, `String`,
/// `ExitCode`) are always capable (silent or verbatim per the truth
/// table). This is what lets the generated adapter reject a
/// text-only return in machine mode pre-handler.
#[doc(hidden)]
pub trait MachineCapable {
    /// Whether machine mode may select this return type.
    const JSON_CAPABLE: bool;
}

impl<T: CommandOutput> MachineCapable for T {
    const JSON_CAPABLE: bool = <T as CommandOutput>::JSON_CAPABLE;
}

impl MachineCapable for () {
    const JSON_CAPABLE: bool = true;
}

impl MachineCapable for String {
    const JSON_CAPABLE: bool = true;
}

impl MachineCapable for ExitCode {
    const JSON_CAPABLE: bool = true;
}

impl<V: MachineCapable> MachineCapable for Result<V, CommandError> {
    const JSON_CAPABLE: bool = <V as MachineCapable>::JSON_CAPABLE;
}

/// A native success value that can be preserved to the output layer.
///
/// Implemented by the facade for `()`, `String` and `ExitCode`. The
/// doc-hidden internal seam also lets a text-only custom type render
/// through preservation (see the `command_output` target); custom
/// values using the public `CommandOutput` trait normalize
/// through [`normalize_command_output`] instead. The `CommandOutput`
/// derive generates this preservation implementation for derived
/// types, delegating to the preserved normalization, so a derived
/// type is a handler return with no hand-written glue.
#[doc(hidden)]
pub trait NativeValue {
    /// Whether this value carries a typed secret: the internal
    /// detection marker the pipeline reads at normalization, before
    /// any rendering is captured. `Secret<T>` sets it; a custom
    /// output type carrying a `Secret` declares it on its own manual
    /// `NativeValue` implementation. Unmarked wrappers that leak a
    /// secret through their own rendering are the documented bypass
    /// (see `Secret`).
    const CONTAINS_SECRET: bool = false;

    /// Preserves this value without stringification.
    fn preserved_value(self) -> PreservedNative;

    /// Mode-aware preservation: `want_json` mirrors the resolved
    /// output mode, so a JSON-capable value renders its JSON payload
    /// only when machine rendering selected it. The default delegates
    /// to [`NativeValue::preserved_value`], keeping existing manual
    /// implementations working unchanged; implementations that render
    /// through `normalize_command_output_preserved_for` override this
    /// to skip the payload the resolved mode will not select.
    fn preserved_value_for(self, _want_json: bool) -> PreservedNative
    where
        Self: Sized,
    {
        self.preserved_value()
    }
}

/// A compatible handler return: a native value, or
/// `Result<T, CommandError>` where `T` is a native value. No other
/// error type is compatible.
#[doc(hidden)]
pub trait NativeReturn {
    /// Whether this return carries a typed secret, propagated
    /// from the success value's [`NativeValue::CONTAINS_SECRET`].
    const CONTAINS_SECRET: bool;

    /// Preserves this return without stringification.
    fn preserved(self) -> PreservedNative;

    /// Mode-aware preservation: `want_json` mirrors the resolved
    /// output mode (see [`NativeValue::preserved_value_for`]). The
    /// default delegates to [`NativeReturn::preserved`].
    fn preserved_for(self, _want_json: bool) -> PreservedNative
    where
        Self: Sized,
    {
        self.preserved()
    }
}

impl<T: NativeValue> NativeReturn for T {
    const CONTAINS_SECRET: bool = T::CONTAINS_SECRET;

    fn preserved(self) -> PreservedNative {
        self.preserved_value()
    }

    fn preserved_for(self, want_json: bool) -> PreservedNative {
        self.preserved_value_for(want_json)
    }
}

impl<V: NativeValue> NativeReturn for Result<V, CommandError> {
    const CONTAINS_SECRET: bool = V::CONTAINS_SECRET;

    fn preserved(self) -> PreservedNative {
        match self {
            Ok(value) => value.preserved_value(),
            Err(error) => PreservedNative::Failure(error),
        }
    }

    fn preserved_for(self, want_json: bool) -> PreservedNative {
        match self {
            Ok(value) => value.preserved_value_for(want_json),
            Err(error) => PreservedNative::Failure(error),
        }
    }
}

impl NativeValue for () {
    fn preserved_value(self) -> PreservedNative {
        PreservedNative::Silent
    }
}

impl NativeValue for String {
    fn preserved_value(self) -> PreservedNative {
        // An empty String writes nothing in text mode, like ().
        if self.is_empty() {
            PreservedNative::Silent
        } else {
            PreservedNative::Text(self)
        }
    }
}

impl NativeValue for ExitCode {
    fn preserved_value(self) -> PreservedNative {
        PreservedNative::Status(self)
    }
}
