//! Plain nested executors generated over [`TreeExec`](super::tree::TreeExec):
//! parse, execute, and surface dropped diagnostics like the root forms.

use std::ffi::OsString;

use crate::core_contracts::error::CommandError;
use crate::core_contracts::metadata::PublicInput;
use coconsole_container::FrozenServices;

use crate::{CommandSet, HookSet};

use super::abi::SyncOutcome;
#[cfg(feature = "tokio")]
use super::abi::TokioFlavor;
use super::fold::plain_result;
use super::tree::TreeExec;

/// Generate one plain nested executor delegating to [`TreeExec`] and
/// surfacing any dropped diagnostics on stderr like the handwritten
/// forms did.
macro_rules! nested_plain {
    (sync { $(#[$a:meta])* $pn:ident }) => {
        $(#[$a])*
        pub fn $pn<I, T>(
            name: &str,
            commands: &CommandSet,
            globals: &'static [PublicInput<'static>],
            services: Option<&FrozenServices>,
            hooks: Option<&HookSet>,
            version: Option<&str>,
            args: I,
        ) -> Result<SyncOutcome, CommandError>
        where
            I: IntoIterator<Item = T>,
            T: Into<OsString> + Clone,
        {
            plain_result(
                TreeExec::new(name, commands, globals, None, services, hooks, version, None)
                    .exec_sync(args),
            )
        }
    };
    (async { $(#[$a:meta])* $pn:ident }) => {
        $(#[$a])*
        pub async fn $pn<I, T>(
            name: &str,
            commands: &CommandSet,
            globals: &'static [PublicInput<'static>],
            services: Option<&FrozenServices>,
            hooks: Option<&HookSet>,
            version: Option<&str>,
            args: I,
        ) -> Result<SyncOutcome, CommandError>
        where
            I: IntoIterator<Item = T>,
            T: Into<OsString> + Clone,
        {
            plain_result(
                TreeExec::new(name, commands, globals, None, services, hooks, version, None)
                    .exec_async(args)
                    .await,
            )
        }
    };
    (tokio { $(#[$a:meta])* $pn:ident }) => {
        $(#[$a])*
        pub fn $pn<I, T>(
            name: &str,
            commands: &CommandSet,
            globals: &'static [PublicInput<'static>],
            services: Option<&FrozenServices>,
            hooks: Option<&HookSet>,
            version: Option<&str>,
            flavor: TokioFlavor,
            args: I,
        ) -> Result<SyncOutcome, CommandError>
        where
            I: IntoIterator<Item = T>,
            T: Into<OsString> + Clone,
        {
            plain_result(
                TreeExec::new(name, commands, globals, None, services, hooks, version, None)
                    .exec_tokio(flavor, args),
            )
        }
    };
}

nested_plain! {
    sync {
 /// Parses and executes a leaf in the explicitly registered command hierarchy.
        #[doc(hidden)]
        execute_nested
    }
}

nested_plain! {
    async {
 /// Parses and asynchronously executes a leaf in the registered command
 /// hierarchy under the caller's executor; see [`execute_root_async`].
        #[doc(hidden)]
        execute_nested_async
    }
}

nested_plain! {
    tokio {
 /// Parses and runs a leaf of the registered hierarchy on a framework-owned
 /// Tokio runtime of the declared flavor; see [`execute_root_tokio`].
        #[cfg(feature = "tokio")]
        #[doc(hidden)]
        #[expect(clippy::too_many_arguments, reason = "generated entry point mirrors the root executor signature")]
        execute_nested_tokio
    }
}
