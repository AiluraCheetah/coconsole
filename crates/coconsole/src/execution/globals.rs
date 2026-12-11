//! Declared application flag groups: metadata plus typed binder.

use std::any::Any;

use crate::core_contracts::error::CommandError;
use crate::core_contracts::metadata::PublicInput;

use crate::parser::Invocation;

/// Opaque application flag declaration produced by a flag-only `Args` derive.
#[doc(hidden)]
#[derive(Debug)]
pub struct GlobalFlags {
    pub(crate) inputs: &'static [PublicInput<'static>],
    pub(crate) bind: fn(&Invocation) -> Result<Box<dyn Any>, CommandError>,
}

/// Pairs the generated flag metadata and its typed binder.
#[doc(hidden)]
pub const fn generated_globals(
    inputs: &'static [PublicInput<'static>],
    bind: fn(&Invocation) -> Result<Box<dyn Any>, CommandError>,
) -> GlobalFlags {
    GlobalFlags { inputs, bind }
}

/// Moves the opted-in global group into the selected handler.
#[doc(hidden)]
pub fn take_globals<T: 'static>(value: Option<Box<dyn Any>>) -> Result<T, CommandError> {
    let value = value.ok_or_else(|| {
        CommandError::general("command requires a declared application flag group")
    })?;
    value.downcast::<T>().map(|typed| *typed).map_err(|_| {
        CommandError::general("command declares a different #[globals] type than the application")
    })
}
